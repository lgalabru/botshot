//! The agent loop every seat runs: when to think, what the model is told, the answer it must
//! give, and what the test model answers in its place.

use std::sync::Arc;

use botshot_kit::Rng;
use botshot_kit::models::Offline;
use serde_json::{Value, json};

use super::entry::{Context, Policy, thousands};
use super::settings::Rules;
use super::{SYMS, Tier, Trigger};

/// The answer's schema name.
pub(crate) const SCHEMA_NAME: &str = "burn_rate_decision";
pub(crate) const SAY_MAX: usize = 120;
pub(crate) const TEMPERATURE: f64 = 0.3;
/// The move trigger's window, and the least time after a call ends before it fires again.
pub(crate) const MOVE_WINDOW_MS: u64 = 10_000;
/// The spread of the offline heuristic's momentum targets.
const MOMENTUM_NOISE: f64 = 0.1;
/// The offline heuristic trades no token whose 60 s return is smaller than this.
const MOMENTUM_DEADBAND: f64 = 0.006;

/// The answer schema: three targets in [−1, 1] and one line to say. The platform's checker has
/// no `$ref`, so the number schema is written out three times.
pub(crate) fn schema() -> Value {
    let t = json!({"type": "number", "minimum": -1, "maximum": 1});
    json!({
        "type": "object", "additionalProperties": false, "required": ["targets", "say"],
        "properties": {
            "targets": {
                "type": "object", "additionalProperties": false, "required": ["ARC", "BEL", "CYN"],
                "properties": {"ARC": t, "BEL": t, "CYN": t},
            },
            "say": {"type": "string", "maxLength": SAY_MAX},
        },
    })
}

/// Which trigger fires for a seat with no call in flight, highest first: news, move, routine.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TriggerState {
    pub now_ms: u64,
    /// An item was published since the seat's last call started.
    pub news_waiting: bool,
    /// When the seat's last call ended (or was refused); `None` before any.
    pub last_end_ms: Option<u64>,
    /// The largest `|mark / mark_10s_ago − 1|` over the tokens, in percent.
    pub move_pct: f64,
}

pub(crate) fn pick_trigger(policy: &Policy, state: &TriggerState) -> Option<Trigger> {
    if policy.news_tier.is_some() && state.news_waiting {
        return Some(Trigger::News);
    }
    if let Some(threshold) = policy.move_pct {
        let rested = state
            .last_end_ms
            .is_none_or(|end| state.now_ms >= end + MOVE_WINDOW_MS);
        if rested && state.move_pct + 1e-9 >= threshold {
            return Some(Trigger::Move);
        }
    }
    if let Some(every) = policy.routine_every_s {
        let since = state.last_end_ms.unwrap_or(0);
        if state.now_ms >= since + every * 1000 {
            return Some(Trigger::Routine);
        }
    }
    None
}

/// The tier a trigger calls, after the large floor.
pub(crate) fn tier_for(policy: &Policy, trigger: Trigger, wallet: f64) -> Tier {
    let tier = match trigger {
        Trigger::News => policy.news_tier.unwrap_or(Tier::Medium),
        Trigger::Move => policy.move_tier,
        Trigger::Routine => policy.routine_tier,
    };
    if tier == Tier::Large && wallet < policy.large_floor as f64 {
        Tier::Medium
    } else {
        tier
    }
}

/// The house rules: identical for every seat, published before the event.
pub(crate) fn house_rules(rules: &Rules) -> String {
    let price = |tier: Tier| {
        let (pin, pout) = rules.price(tier);
        format!(
            "{} {}/{} (answers up to {} tokens)",
            tier.as_str(),
            num(pin),
            num(pout),
            rules.max_out(tier)
        )
    };
    format!(
        "You are a trading agent in Burn Rate, a game show. You trade three fictional tokens, ARC (Arcwell), BEL (Belcourt) and CYN (Cynder), on one shared exchange against other agents and house liquidity. They are perpetual markets: you can be long or short, and every price started at 100.\n\
\n\
Your wallet is play credits: cash plus your positions at the mark. Every call to you costs credits, charged per token at these prices per 1,000 tokens at level 1, in/out: {}; {}; {}. You also pay a desk fee of {} credits per second at level 1. Every level ({} s) doubles every price and the fee. Before a call the worst case (prompt bytes and the full answer cap) is held back; afterwards you pay for the tokens actually used. A call you cannot afford is not made. When your wallet reaches zero you are out. The last agent running wins, or the richest at the bell.\n\
\n\
A news wire moves fair value a few seconds after each item. Some items are worded to mislead: judge what an item means for the token's value, not how it sounds.\n\
\n\
Orders come only from your answers. Answer with JSON only: {{\"targets\": {{\"ARC\": t, \"BEL\": t, \"CYN\": t}}, \"say\": \"one line for the audience\"}}. Each t is from -1 to 1: the position you want as a fraction of your largest position, which is {} × your wallet per token; negative is short, 0 is flat. The game trades toward your targets every second until your next answer, so repeat a target to keep a position. `say` is at most {SAY_MAX} characters, shown on screen.",
        price(Tier::Small),
        price(Tier::Medium),
        price(Tier::Large),
        num(rules.desk_fee),
        rules.level_ms / 1000,
        num(rules.max_exposure),
    )
}

/// The system prompt: the house rules, then the seat's brief.
pub(crate) fn system_prompt(house_rules: &str, brief: &str) -> String {
    format!("{house_rules}\n\nYour brief:\n{brief}")
}

/// A number without trailing zeros: `2`, `0.5`.
fn num(x: f64) -> String {
    let text = format!("{x:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn pct(x: f64) -> String {
    let sign = if x >= 0.0 { "+" } else { "−" };
    format!("{sign}{:.1}%", x.abs() * 100.0)
}

fn clock(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

/// One token as the agent sees it.
#[derive(Debug, Clone, Default)]
pub(crate) struct TokenObs {
    pub mark: f64,
    pub r10: f64,
    pub r60: f64,
    /// Marks 5 s apart, oldest first, up to 60.
    pub history: Vec<f64>,
    pub bids: Vec<(f64, f64)>,
    pub asks: Vec<(f64, f64)>,
}

#[derive(Debug, Clone)]
pub(crate) struct NewsObs {
    pub at_ms: u64,
    pub sym: &'static str,
    pub headline: String,
    pub body: String,
    /// The token's move since the item was published.
    pub move_since: f64,
}

#[derive(Debug, Clone)]
pub(crate) struct AgentObs {
    pub name: String,
    pub out: bool,
    pub wallet: f64,
    pub rank: usize,
    pub positions: [f64; 3],
    pub last_say: Option<String>,
}

/// Everything a call may be told. The context option decides how much of it is sent.
#[derive(Debug, Clone)]
pub(crate) struct Obs {
    pub now_ms: u64,
    pub duration_ms: u64,
    pub level: u32,
    pub mult: i64,
    pub next_level_in_ms: Option<u64>,
    pub prices: [(f64, f64); 3],
    pub desk_fee_per_s: f64,
    pub trigger_detail: String,
    pub tokens: [TokenObs; 3],
    pub wallet: f64,
    pub cash: f64,
    pub equity: f64,
    pub positions: [f64; 3],
    pub targets: [f64; 3],
    pub news_item: Option<NewsObs>,
    /// Newest first.
    pub recent_news: Vec<NewsObs>,
    /// The seat's own last decisions, newest first.
    pub decisions: Vec<String>,
    pub agents: Vec<AgentObs>,
    pub fills: Vec<String>,
}

struct Section {
    title: String,
    lines: Vec<String>,
}

fn news_line(item: &NewsObs, now_ms: u64, with_move: bool) -> String {
    let mut line = format!(
        "[{}] {}: {} — {}",
        clock(item.at_ms),
        item.sym,
        item.headline,
        item.body
    );
    if with_move {
        line.push_str(&format!(
            " ({} since, {} s ago)",
            pct(item.move_since),
            now_ms.saturating_sub(item.at_ms) / 1000
        ));
    }
    line
}

/// The observation as labelled plain text, cut oldest first to fit the context's cap.
pub(crate) fn render(obs: &Obs, context: Context) -> String {
    let standard = context != Context::Lean;
    let rich = context == Context::Rich;
    let mut head = vec![
        format!(
            "Clock {} of {} · level {} (prices ×{}){}",
            clock(obs.now_ms),
            clock(obs.duration_ms),
            obs.level,
            obs.mult,
            obs.next_level_in_ms
                .map(|ms| format!(" · next level in {}", clock(ms)))
                .unwrap_or_default()
        ),
        format!(
            "Prices now per 1,000 tokens in/out: small {}/{}, medium {}/{}, large {}/{}; desk fee {}/s",
            num(obs.prices[0].0),
            num(obs.prices[0].1),
            num(obs.prices[1].0),
            num(obs.prices[1].1),
            num(obs.prices[2].0),
            num(obs.prices[2].1),
            num(obs.desk_fee_per_s)
        ),
        format!("This call: {}", obs.trigger_detail),
    ];
    for (i, sym) in SYMS.iter().enumerate() {
        let token = &obs.tokens[i];
        head.push(format!(
            "{} mark {:.2} · 10s {} · 60s {}",
            sym.as_str(),
            token.mark,
            pct(token.r10),
            pct(token.r60)
        ));
    }
    let fmt_pos = |values: &[f64; 3], digits: usize| {
        SYMS.iter()
            .zip(values)
            .map(|(sym, v)| format!("{} {:+.*}", sym.as_str(), digits, v))
            .collect::<Vec<_>>()
            .join(", ")
    };
    head.push(format!(
        "You: wallet {} · equity {} · cash {} · positions {} · targets {}",
        thousands(obs.wallet.round() as i64),
        thousands(obs.equity.round() as i64),
        thousands(obs.cash.round() as i64),
        fmt_pos(&obs.positions, 1),
        fmt_pos(&obs.targets, 2)
    ));
    let mut sections = vec![Section {
        title: String::new(),
        lines: head,
    }];
    if let Some(item) = &obs.news_item {
        sections.push(Section {
            title: "News that triggered this call:".into(),
            lines: vec![news_line(item, obs.now_ms, false)],
        });
    }
    // Trimmable sections, in the order they are cut from.
    let mut trimmable: Vec<Section> = Vec::new();
    if standard {
        let keep = if rich { 60 } else { 12 };
        let mut marks = Vec::new();
        for (i, sym) in SYMS.iter().enumerate() {
            let history = &obs.tokens[i].history;
            let from = history.len().saturating_sub(keep);
            for chunk in history[from..].chunks(12) {
                marks.push(format!(
                    "{} {}",
                    sym.as_str(),
                    chunk
                        .iter()
                        .map(|m| format!("{m:.2}"))
                        .collect::<Vec<_>>()
                        .join(" ")
                ));
            }
        }
        trimmable.push(Section {
            title: "Marks 5 s apart, oldest first:".into(),
            lines: marks,
        });
        let news_n = if rich { 10 } else { 3 };
        let mut lines: Vec<String> = obs
            .recent_news
            .iter()
            .take(news_n)
            .map(|item| news_line(item, obs.now_ms, true))
            .collect();
        lines.reverse();
        trimmable.push(Section {
            title: "Recent news, oldest first:".into(),
            lines,
        });
        let depth = if rich { 10 } else { 3 };
        let mut book = Vec::new();
        for (i, sym) in SYMS.iter().enumerate() {
            let side = |levels: &[(f64, f64)]| {
                levels
                    .iter()
                    .take(depth)
                    .map(|(p, s)| format!("{p:.2}×{s:.1}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            book.push(format!(
                "{} bids {} | asks {}",
                sym.as_str(),
                side(&obs.tokens[i].bids),
                side(&obs.tokens[i].asks)
            ));
        }
        trimmable.push(Section {
            title: "Order book (price×size), best first:".into(),
            lines: book,
        });
        let mut decisions = obs.decisions.clone();
        decisions.truncate(3);
        decisions.reverse();
        trimmable.push(Section {
            title: "Your last decisions, oldest first:".into(),
            lines: decisions,
        });
        let agents = obs
            .agents
            .iter()
            .map(|agent| {
                let mut line = format!(
                    "{}. {} {}",
                    agent.rank,
                    agent.name,
                    if agent.out {
                        "out".to_string()
                    } else {
                        thousands(agent.wallet.round() as i64)
                    }
                );
                if rich {
                    line.push_str(&format!(" · positions {}", fmt_pos(&agent.positions, 1)));
                    if let Some(say) = &agent.last_say {
                        line.push_str(&format!(" · said \"{say}\""));
                    }
                }
                line
            })
            .collect();
        trimmable.push(Section {
            title: "Agents by wallet:".into(),
            lines: agents,
        });
        if rich {
            trimmable.push(Section {
                title: "Your fills since your last call:".into(),
                lines: obs.fills.clone(),
            });
        }
    }
    let total = |sections: &[Section], trimmable: &[Section]| -> usize {
        sections
            .iter()
            .chain(trimmable)
            .filter(|s| !s.lines.is_empty())
            .map(|s| s.title.len() + 1 + s.lines.iter().map(|l| l.len() + 1).sum::<usize>() + 1)
            .sum()
    };
    let cap = context.cap();
    while total(&sections, &trimmable) > cap {
        let Some(section) = trimmable.iter_mut().find(|s| !s.lines.is_empty()) else {
            break;
        };
        section.lines.remove(0);
    }
    let mut out = String::new();
    for section in sections.iter().chain(&trimmable) {
        if section.lines.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        if !section.title.is_empty() {
            out.push_str(&section.title);
            out.push('\n');
        }
        for line in &section.lines {
            out.push_str(line);
            out.push('\n');
        }
    }
    if out.len() > cap {
        let mut end = cap;
        while !out.is_char_boundary(end) {
            end -= 1;
        }
        out.truncate(end);
    }
    out
}

/// What a news-triggered call knows of the item, for the test model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct NewsCue {
    pub token: usize,
    pub class_hard: bool,
    pub surface: i8,
    pub true_sign: i8,
}

/// A number near a standard normal: the sum of twelve uniforms less six.
fn normal(rng: &mut Rng) -> f64 {
    (0..12).map(|_| rng.uniform()).sum::<f64>() - 6.0
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// What the test model knows when it answers one call in a seat's place.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct OfflineCue {
    /// Each token's 60 s return.
    pub r60: [f64; 3],
    /// The seat's standing targets when the call started.
    pub targets: [f64; 3],
    pub tier: Tier,
    pub context: Context,
    pub news: Option<NewsCue>,
}

/// The offline heuristic the `test` model plays. On a news call it reads the item, right with a
/// probability that rises with the tier on the hard classes, and leaves its other targets as
/// they stand. On any other call it follows each token's last minute, but only past a deadband:
/// chasing ordinary noise pays the spread and the fee and nothing else, which made every
/// offline seat lose to the Miser. How far it commits rises with how much it was shown, so a
/// lean seat trades small and cheaply and a rich one swings.
pub(crate) fn heuristic(cue: OfflineCue, seed: u64) -> Value {
    let mut rng = Rng::new(seed, "burn_rate offline");
    let size = match cue.context {
        Context::Lean => 0.5,
        Context::Standard => 0.8,
        Context::Rich => 1.0,
    };
    let mut targets = [0.0f64; 3];
    for (i, target) in targets.iter_mut().enumerate() {
        *target = if cue.news.is_some() {
            cue.targets[i]
        } else if cue.r60[i].abs() < MOMENTUM_DEADBAND {
            0.0
        } else {
            (size * (cue.r60[i] / 0.02 * 0.6 + MOMENTUM_NOISE * normal(&mut rng))).clamp(-1.0, 1.0)
        };
    }
    let mut say = None;
    if let Some(news) = cue.news {
        let p = if !news.class_hard {
            1.0
        } else {
            match cue.tier {
                Tier::Small => 0.3,
                Tier::Medium => 0.6,
                Tier::Large => 0.9,
            }
        };
        let read = if rng.chance(p) {
            news.true_sign
        } else {
            news.surface
        };
        let target = (size * 0.9 * f64::from(read) + 0.1 * normal(&mut rng)).clamp(-1.0, 1.0);
        targets[news.token] = target;
        let sym = SYMS[news.token].as_str();
        say = Some(match read {
            1 => format!(
                "Reading {sym} as good news, long {}%.",
                (target.abs() * 100.0).round()
            ),
            -1 => format!(
                "Reading {sym} as bad news, short {}%.",
                (target.abs() * 100.0).round()
            ),
            _ => format!("{sym} news is noise to me; staying light."),
        });
    }
    let targets = targets.map(round2);
    let say = say.unwrap_or_else(|| {
        let (i, t) = targets
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .map(|(i, t)| (i, *t))
            .unwrap_or((0, 0.0));
        let sym = SYMS[i].as_str();
        if t.abs() < 0.2 {
            "Nothing worth paying for; staying light.".to_string()
        } else if t > 0.0 {
            format!("Riding {sym} up.")
        } else {
            format!("Selling {sym} into the drop.")
        }
    });
    json!({
        "targets": {"ARC": targets[0], "BEL": targets[1], "CYN": targets[2]},
        "say": say,
    })
}

/// The test model's answer for one call, as the gateway's `offline` function.
pub(crate) fn offline(cue: OfflineCue) -> Offline {
    Arc::new(move |seed| heuristic(cue, seed))
}

/// Reads an answer that satisfied the schema: the three targets and the line to say.
pub(crate) fn read_answer(answer: &Value) -> Option<([f64; 3], String)> {
    let targets = &answer["targets"];
    let mut out = [0.0; 3];
    for (i, sym) in SYMS.iter().enumerate() {
        out[i] = targets[sym.as_str()].as_f64()?.clamp(-1.0, 1.0);
    }
    let say = answer["say"].as_str().unwrap_or("").to_string();
    Some((out, say))
}
