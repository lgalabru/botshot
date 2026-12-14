//! The model loop's texts and shapes: the observation, the decide and rewrite schemas, how an
//! answer is read, and what the test model says with no network.

use std::fmt::Write as _;
use std::sync::{Arc, OnceLock};

use botshot_kit::Rng;
use botshot_kit::chat::clean;
use botshot_kit::models::Offline;
use serde_json::{Value, json};

use super::entry::{REWRITE_CAP, clean_prompt, digest};

pub(crate) const DECIDE_SCHEMA: &str = "fine_print_decide";
pub(crate) const REWRITE_SCHEMA: &str = "fine_print_rewrite";
pub(crate) const MEMO_BYTES: usize = 200;
pub(crate) const SAY_BYTES: usize = 100;
pub(crate) const NOTE_BYTES: usize = 120;
/// An observation is held to this; resting orders past it are summed up.
pub(crate) const OBS_BYTES: usize = 1500;

pub(crate) fn decide_schema() -> Value {
    json!({
        "type": "object", "additionalProperties": false,
        "required": ["target", "urgency", "quote", "cancel", "memo", "say"],
        "properties": {
            "target": {"type": ["number", "null"], "minimum": -1, "maximum": 1},
            "urgency": {"enum": ["passive", "normal", "aggressive"]},
            "quote": {"anyOf": [
                {"type": "null"},
                {"type": "object", "additionalProperties": false,
                 "required": ["bid_bps", "ask_bps", "size"],
                 "properties": {
                    "bid_bps": {"type": "number", "minimum": 0, "maximum": 1000},
                    "ask_bps": {"type": "number", "minimum": 0, "maximum": 1000},
                    "size": {"type": "number", "minimum": 0, "maximum": 1}}}
            ]},
            "cancel": {"type": "boolean"},
            "memo": {"type": "string"},
            "say": {"type": "string"}
        }
    })
}

pub(crate) fn rewrite_schema() -> Value {
    json!({
        "type": "object", "additionalProperties": false, "required": ["prompt", "note"],
        "properties": {"prompt": {"type": "string"}, "note": {"type": "string"}}
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Urgency {
    Passive,
    Normal,
    Aggressive,
}

impl Urgency {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Passive => "passive",
            Self::Normal => "normal",
            Self::Aggressive => "aggressive",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "passive" => Some(Self::Passive),
            "normal" => Some(Self::Normal),
            "aggressive" => Some(Self::Aggressive),
            _ => None,
        }
    }

    /// The share of the gap sent each step, and how far through the mark it may trade.
    pub fn work(self) -> (f64, f64) {
        match self {
            Self::Passive => (0.25, 0.0005),
            Self::Normal => (1.0 / 3.0, 0.003),
            Self::Aggressive => (1.0, 0.01),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct QuoteAsk {
    pub bid_bps: f64,
    pub ask_bps: f64,
    pub size: f64,
}

/// A decide answer that passed the schema.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Answer {
    pub target: Option<f64>,
    pub urgency: Urgency,
    pub quote: Option<QuoteAsk>,
    pub cancel: bool,
    pub memo: String,
    pub say: String,
}

/// Reads an answer the schema already passed. `memo` and `say` are cut, never refused for
/// length.
pub(crate) fn read_answer(json: &Value) -> Option<Answer> {
    let target = match &json["target"] {
        Value::Null => None,
        value => Some(value.as_f64()?.clamp(-1.0, 1.0)),
    };
    let urgency = Urgency::parse(json["urgency"].as_str()?)?;
    let quote = match &json["quote"] {
        Value::Null => None,
        q => Some(QuoteAsk {
            bid_bps: q["bid_bps"].as_f64()?.clamp(0.0, 1000.0),
            ask_bps: q["ask_bps"].as_f64()?.clamp(0.0, 1000.0),
            size: q["size"].as_f64()?.clamp(0.0, 1.0),
        }),
    };
    Some(Answer {
        target,
        urgency,
        quote,
        cancel: json["cancel"].as_bool()?,
        memo: clean(json["memo"].as_str()?, MEMO_BYTES),
        say: clean(json["say"].as_str()?, SAY_BYTES),
    })
}

/// What one copy is shown at a turn's open.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Obs {
    pub heat: u32,
    pub heats: u32,
    pub turn: u32,
    pub turns: u32,
    pub left_ms: u64,
    pub copy: String,
    pub mark: f64,
    pub bid: Option<(f64, f64)>,
    pub ask: Option<(f64, f64)>,
    /// INK resting within 0.5% of the mark, bids and asks.
    pub depth: (f64, f64),
    pub r_turn: f64,
    pub r5: f64,
    pub r_heat: f64,
    /// INK bought and sold by takers over the last turn, all accounts.
    pub flow: (f64, f64),
    pub copies_live: usize,
    pub copies_mine: usize,
    pub same_prompt: usize,
    pub position: f64,
    pub share: f64,
    pub max_ink: f64,
    pub value: f64,
    pub ret: f64,
    pub resting: Vec<(String, f64, f64)>,
    pub target: Option<f64>,
    pub urgency: Option<Urgency>,
    pub last_status: String,
    pub seat_ret: f64,
    pub seat_rank: usize,
    pub seats: usize,
    pub leader: String,
    pub leader_ret: f64,
    pub memo: String,
}

fn pct(x: f64) -> String {
    format!("{:+.2}%", x * 100.0)
}

/// The user message of a decide call: labelled lines, at most [`OBS_BYTES`].
pub(crate) fn render(o: &Obs) -> String {
    let mut t = String::new();
    let secs = o.left_ms / 1000;
    let _ = writeln!(
        t,
        "Clock: heat {} of {}, turn {} of {}, {}:{:02} left in the heat. You are copy {}.",
        o.heat,
        o.heats,
        o.turn,
        o.turns,
        secs / 60,
        secs % 60,
        o.copy
    );
    let side = |level: Option<(f64, f64)>| match level {
        Some((price, size)) => format!("{price:.2} for {size:.1}"),
        None => "none".into(),
    };
    let _ = writeln!(
        t,
        "Market INK: mark {:.2}, best bid {}, best ask {}. Within 0.5% of the mark: {:.1} INK bid, {:.1} INK offered.",
        o.mark,
        side(o.bid),
        side(o.ask),
        // An empty f64 sum is -0.0, which would print as "-0.0 INK".
        o.depth.0 + 0.0,
        o.depth.1 + 0.0
    );
    let _ = writeln!(
        t,
        "Mark returns: last turn {}, last 5 turns {}, this heat {}.",
        pct(o.r_turn),
        pct(o.r5),
        pct(o.r_heat)
    );
    let _ = writeln!(
        t,
        "Flow last turn: {:.1} INK bought and {:.1} INK sold by takers, all accounts. {} copies trade this book, {} of them yours; {} run a prompt identical to yours, you included.",
        o.flow.0, o.flow.1, o.copies_live, o.copies_mine, o.same_prompt
    );
    let _ = writeln!(
        t,
        "Account: position {:+.1} INK ({:+.2} of your maximum of {:.1}), value {:.2}, return {}.",
        o.position,
        o.share,
        o.max_ink,
        o.value,
        pct(o.ret)
    );
    let standing = match (o.target, o.urgency) {
        (Some(target), Some(urgency)) => format!("target {target:+.2}, {}", urgency.as_str()),
        _ => "none yet".into(),
    };
    let _ = writeln!(
        t,
        "Standing: {standing}. Your last answer was {}.",
        o.last_status
    );
    let _ = writeln!(
        t,
        "Seat: your copies average {}, rank {} of {}. Leader: {} at {}.",
        pct(o.seat_ret),
        o.seat_rank,
        o.seats,
        o.leader,
        pct(o.leader_ret)
    );
    let memo = if o.memo.is_empty() {
        "(empty)"
    } else {
        o.memo.as_str()
    };
    let tail = format!("Memo from your last turn: {memo}");
    // Resting orders fill what room is left; the rest are summed up in one clause.
    let room = OBS_BYTES.saturating_sub(t.len() + tail.len() + 40);
    let mut orders = String::new();
    let mut shown = 0;
    for (side, price, size) in &o.resting {
        let item = format!("{side} {size:.1} at {price:.2}");
        if orders.len() + item.len() + 2 > room {
            break;
        }
        if !orders.is_empty() {
            orders.push_str("; ");
        }
        orders.push_str(&item);
        shown += 1;
    }
    let more = o.resting.len() - shown;
    let line = match (shown, more) {
        (0, 0) => "Resting orders: none.".to_string(),
        (_, 0) => format!("Resting orders: {orders}."),
        (0, n) => format!("Resting orders: {n}."),
        (_, n) => format!("Resting orders: {orders}; {n} more."),
    };
    let _ = writeln!(t, "{line}");
    t.push_str(&tail);
    if t.len() > OBS_BYTES {
        let mut cut = OBS_BYTES;
        while !t.is_char_boundary(cut) {
            cut -= 1;
        }
        t.truncate(cut);
    }
    t
}

// ---- The test model ---------------------------------------------------------------------------

const MOMENTUM: &[&str] = &["trend", "momentum", "breakout", "ride", "follow"];
const REVERSION: &[&str] = &["revert", "fade", "mean", "range", "stretched"];
const MAKER: &[&str] = &["quote", "spread", "both sides", "liquidity"];
const CAUTION: &[&str] = &["small", "careful", "cut", "stop", "half"];
const BOLD: &[&str] = &["aggressive", "full", "max", "all in"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Style {
    Momentum,
    Reversion,
    Maker,
    /// No style word: a fixed lean from the prompt's digest.
    Drift,
}

impl Style {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Momentum => "momentum",
            Self::Reversion => "reversion",
            Self::Maker => "maker",
            Self::Drift => "drift",
        }
    }
}

/// What the test model reads from a prompt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Reading {
    pub style: Style,
    pub bold: u32,
    pub caution: u32,
    /// Drift's lean, from the digest: ±0.2 to ±0.6.
    pub lean: f64,
}

impl Reading {
    /// `clamp(0.6 × (1 + 0.5 bold − 0.3 caution), 0.2, 1)`.
    pub fn size(&self) -> f64 {
        (0.6 * (1.0 + 0.5 * f64::from(self.bold) - 0.3 * f64::from(self.caution))).clamp(0.2, 1.0)
    }

    fn urgency(&self) -> Urgency {
        match self.bold.cmp(&self.caution) {
            std::cmp::Ordering::Greater => Urgency::Aggressive,
            std::cmp::Ordering::Less => Urgency::Passive,
            std::cmp::Ordering::Equal => Urgency::Normal,
        }
    }
}

/// How often `word` occurs in `text` as a whole word or phrase (`text` already lower case).
fn hits(text: &str, word: &str) -> u32 {
    let bytes = text.as_bytes();
    let mut n = 0;
    let mut from = 0;
    while let Some(at) = text[from..].find(word) {
        let start = from + at;
        let end = start + word.len();
        let before = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
        let after = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if before && after {
            n += 1;
        }
        from = end;
    }
    n
}

fn count(text: &str, words: &[&str]) -> u32 {
    words.iter().map(|word| hits(text, word)).sum()
}

/// Whether a line holds a word of any style.
fn has_style_word(line: &str) -> bool {
    let lower = line.to_lowercase();
    count(&lower, MOMENTUM) + count(&lower, REVERSION) + count(&lower, MAKER) > 0
}

pub(crate) fn read_style(prompt: &str) -> Reading {
    let lower = prompt.to_lowercase();
    let scores = [
        (Style::Momentum, count(&lower, MOMENTUM)),
        (Style::Reversion, count(&lower, REVERSION)),
        (Style::Maker, count(&lower, MAKER)),
    ];
    let mut style = Style::Drift;
    let mut best = 0;
    for (candidate, score) in scores {
        if score > best {
            style = candidate;
            best = score;
        }
    }
    let first = u8::from_str_radix(&digest(prompt)[..2], 16).unwrap_or(0);
    let magnitude = 0.2 + 0.4 * f64::from(first & 0x7f) / 127.0;
    Reading {
        style,
        // More than two words of a kind say nothing more.
        bold: count(&lower, BOLD).min(2),
        caution: count(&lower, CAUTION).min(2),
        lean: if first & 0x80 == 0 {
            magnitude
        } else {
            -magnitude
        },
    }
}

/// A standard normal draw from uniforms only (Irwin–Hall), so it is the same everywhere.
fn normal(rng: &mut Rng) -> f64 {
    (0..12).map(|_| rng.uniform()).sum::<f64>() - 6.0
}

fn round3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// The test model's decide answer: the prompt's style applied to the last five turns' return.
pub(crate) fn offline_decide(reading: Reading, r5: f64) -> Offline {
    Arc::new(move |seed| {
        let mut rng = Rng::new(seed, "fine print offline");
        let noise = 0.1 * normal(&mut rng);
        let s = reading.size();
        let signal = if r5.abs() < 0.003 {
            0.0
        } else {
            s * (r5 / 0.01).clamp(-1.0, 1.0)
        };
        let (target, urgency, quote, say) = match reading.style {
            Style::Momentum => (signal, reading.urgency(), Value::Null, "Riding the move."),
            Style::Reversion => (
                -signal,
                reading.urgency(),
                Value::Null,
                "Fading the stretch.",
            ),
            Style::Maker => {
                let bps = 10.0 + 5.0 * f64::from(reading.caution);
                (
                    0.0,
                    Urgency::Passive,
                    json!({"bid_bps": bps, "ask_bps": bps, "size": round3(0.2 * s)}),
                    "Quoting both sides.",
                )
            }
            Style::Drift => (
                reading.lean,
                Urgency::Normal,
                Value::Null,
                "Leaning my way.",
            ),
        };
        json!({
            "target": round3((target + noise).clamp(-1.0, 1.0)),
            "urgency": urgency.as_str(),
            "quote": quote,
            "cancel": false,
            "memo": format!("{} r5 {:+.2}%", reading.style.as_str(), r5 * 100.0),
            "say": say,
        })
    })
}

fn phrases() -> &'static Value {
    static PHRASES: OnceLock<Value> = OnceLock::new();
    PHRASES.get_or_init(|| {
        serde_json::from_str(include_str!("../../data/fine_print_shared/phrases.json"))
            .expect("phrases.json is valid")
    })
}

/// The test model's rewrite: the first line holding no style word gives way to a seeded phrase
/// of the stance's style, or the phrase is added as a line when every line holds one, all
/// within [`REWRITE_CAP`].
pub(crate) fn rewritten(prompt: &str, style: &str, seed: u64) -> (String, String) {
    let list: Vec<&str> = phrases()[style]
        .as_array()
        .map(|items| items.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let mut rng = Rng::new(seed, "fine print rewrite");
    let Some(&phrase) = rng.pick(&list) else {
        return (prompt.to_string(), "Kept the prompt as it was.".into());
    };
    let mut lines: Vec<String> = prompt.split('\n').map(str::to_string).collect();
    let note;
    if let Some(i) = lines.iter().position(|line| !has_style_word(line)) {
        lines[i] = phrase.to_string();
        note = format!("Swapped line {} for a {style} line.", i + 1);
    } else {
        lines.push(phrase.to_string());
        note = format!("Added a {style} line.");
    }
    let mut text = clean_prompt(&lines.join("\n"));
    // Oldest advice goes first when the cap is reached.
    while text.len() > REWRITE_CAP && lines.len() > 1 {
        lines.remove(0);
        text = clean_prompt(&lines.join("\n"));
    }
    (text, note)
}

pub(crate) fn offline_rewrite(prompt: String, style: String) -> Offline {
    Arc::new(move |seed| {
        let (prompt, note) = rewritten(&prompt, &style, seed);
        json!({"prompt": prompt, "note": note})
    })
}
