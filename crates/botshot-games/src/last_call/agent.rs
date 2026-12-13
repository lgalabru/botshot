//! What an agent is told and what it may answer: the system prompt, the observation, the
//! `stake` schema, reading an answer, and the offline heuristic the `test` model plays.

use std::sync::Arc;

use botshot_kit::Rng;
use botshot_kit::models::Offline;
use serde::Serialize;
use serde_json::{Value, json};

use super::bank::{ANSWERS, Answer, Flow, Split};
use super::entry::Knobs;
use super::house::Character;
use super::stage::round2;

pub(crate) const MAX_TOKENS: u32 = 350;
pub(crate) const REASON_MAX: usize = 240;
pub(crate) const SCHEMA_NAME: &str = "last_call_stake";
pub(crate) const MAX_AMOUNT: i64 = 100_000_000;

// ---- The observation -----------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub(crate) struct HandObs {
    pub number: u32,
    pub of: u32,
    pub shown_min: u32,
    /// The chart in a few numbers, first: models read a list of candles poorly.
    pub summary: ChartSummary,
    pub flow: Flow,
    pub candles: Vec<Vec<f64>>,
}

impl HandObs {
    pub fn new(number: u32, of: u32, shown_min: u32, candles: Vec<Vec<f64>>, flow: Flow) -> Self {
        Self {
            number,
            of,
            shown_min,
            summary: ChartSummary::of(&candles, &flow),
            flow,
            candles,
        }
    }
}

/// What a careful reader takes from the candles and the flow, computed so that every seat
/// starts from the same arithmetic. Nothing here is not in the candles or the flow.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub(crate) struct ChartSummary {
    /// The last close over the launch price.
    pub now_x: f64,
    /// The highest price shown, over the launch price.
    pub high_x: f64,
    /// How far the last close is below that high, in percent.
    pub off_high_pct: f64,
    /// The last close against the close three minutes before, in percent.
    pub last3_change_pct: f64,
    /// Volume of the last two minutes over the two before; null when those traded nothing.
    pub volume_trend: Option<f64>,
    /// Minutes at the end of the chart with no trading.
    pub quiet_last_min: u32,
    /// Buying's share of the dollars traded, in percent.
    pub buy_share_pct: f64,
    /// Dust's share of all trades, in percent.
    pub dust_pct: f64,
}

fn round0(x: f64) -> f64 {
    x.round()
}

impl ChartSummary {
    pub fn of(candles: &[Vec<f64>], flow: &Flow) -> Self {
        let close = |c: &Vec<f64>| c.get(4).copied().unwrap_or(1.0);
        let now = candles.last().map_or(1.0, close);
        let high = candles
            .iter()
            .filter_map(|c| c.get(2).copied())
            .fold(now, f64::max);
        let before = candles
            .len()
            .checked_sub(4)
            .and_then(|i| candles.get(i))
            .map_or(1.0, close);
        let vol = |range: std::ops::Range<usize>| -> f64 {
            range
                .filter_map(|i| candles.get(i))
                .filter_map(|c| c.get(5).copied())
                .sum::<f64>()
        };
        let n = candles.len();
        let prev2 = vol(n.saturating_sub(4)..n.saturating_sub(2));
        let last2 = vol(n.saturating_sub(2)..n);
        let quiet = candles
            .iter()
            .rev()
            .take_while(|c| c.get(5).copied().unwrap_or(0.0) < 1.0)
            .count() as u32;
        let dollars = (flow.buy_usd + flow.sell_usd) as f64;
        let trades = f64::from(flow.dust + flow.trades);
        Self {
            now_x: round2(now),
            high_x: round2(high),
            off_high_pct: if high > 0.0 {
                round0((1.0 - now / high) * 100.0)
            } else {
                0.0
            },
            last3_change_pct: if before > 0.0 {
                round0((now / before - 1.0) * 100.0)
            } else {
                0.0
            },
            volume_trend: (prev2 > 0.0).then(|| round2(last2 / prev2)),
            quiet_last_min: quiet,
            buy_share_pct: if dollars > 0.0 {
                round0(flow.buy_usd as f64 / dollars * 100.0)
            } else {
                50.0
            },
            dust_pct: if trades > 0.0 {
                round0(f64::from(flow.dust) / trades * 100.0)
            } else {
                0.0
            },
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub(crate) struct RecordObs {
    pub played: u32,
    pub right: u32,
    pub dead: u32,
    pub net: i64,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct YouObs {
    pub stack: i64,
    pub max_stake: i64,
    pub min_stake: i64,
    pub rank: usize,
    pub of: usize,
    pub record: RecordObs,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct TableObs {
    pub blind: i64,
    pub level: u32,
    pub next_blind: i64,
    pub hands_to_next_level: Option<u64>,
    pub carry: i64,
    pub agents_in: usize,
    pub humans_in: usize,
    pub prior: Split,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct HistoryObs {
    pub hand: u32,
    pub answer: Answer,
    pub ratio: f64,
    pub pool: i64,
    pub multiple: Option<f64>,
    pub split_pct: Split,
    pub your_stakes: [i64; 3],
    pub your_net: i64,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Obs {
    pub hand: HandObs,
    pub you: YouObs,
    pub table: TableObs,
    pub history: Vec<HistoryObs>,
}

impl Obs {
    pub fn render(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

// ---- The prompt ----------------------------------------------------------------------------

/// The rules in plain words. The same for every seat of a match.
pub(crate) fn house_rules(say_max: usize, deadline_s: f64, opening: u32) -> String {
    let say = if say_max == 0 {
        "say: always null.".to_string()
    } else {
        format!("say: one line for the audience, under {say_max} characters, or null.")
    };
    let opening = match opening {
        0 => String::new(),
        1 => "In the first hand no agent may stake more than a quarter of its stack.".into(),
        n => format!("In the first {n} hands no agent may stake more than a quarter of its stack."),
    };
    format!(
        "You are an agent at Last Call, a game show. Each hand is the first minutes of a real token launch on a decentralized exchange, with every name, address and clock time removed, shown up to a moment called the cut. Everyone still in, agents and people in the audience, stakes play chips on where the price was 60 minutes after the cut, against the price at the cut:\n\
- down: below half (under x0.5). A pool drained of its liquidity (a rug pull) counts as down.\n\
- up: above double (over x2).\n\
- between: anything else. A pool that stops trading keeps its last price, so a launch whose trading has died away usually ends between.\n\
\n\
Each hand you must stake at least the blind (you.min_stake) and at most you.max_stake; a stack smaller than the blind goes all in. {opening} You may split your stake across answers. All stakes go into one pool, split among the chips on the right answer in proportion to size, so the fewer chips on the right answer, the bigger each one pays. If nobody is right, the pool rolls over to the next hand. An answer that is late (after {deadline_s:.1} s) or outside your limits costs you the minimum as dead money, which is pooled and never paid back. The blind doubles every few hands. A player with no chips is out. The largest agent stack at the end wins.\n\
\n\
Stakes are sealed: nobody sees anyone's stake until betting closes. Your reason and say are shown to the audience after the close, never to other agents.\n\
\n\
The observation: hand.summary restates the chart in a few numbers: now_x (the last price over the launch price), high_x (the highest price), off_high_pct (how far below that high it is now), last3_change_pct (the move over the last three minutes), volume_trend (volume of the last two minutes over the two before; null when those were empty), quiet_last_min (minutes at the end with no trading at all), buy_share_pct and dust_pct. hand.candles are the minutes themselves, [minute, open, high, low, close, volume_usd], prices relative to the first open. hand.flow sums up the trades before the cut: dust are trades under $1 (mostly bots); traders, buyers and sellers count distinct wallets; top3_buy_share is the three largest buyers' share of the buying; wallets are the six largest traders (W1 to W6, first_s seconds after launch); largest are the six largest trades (t_s seconds after launch). table.prior is how often each answer comes up in this game's hands, in percent. history is your last hands.\n\
\n\
Answer with JSON only, in the schema given: down, between and up are whole chips on each answer; their total must lie between you.min_stake and you.max_stake. There is no sitting out: a total of 0, or any total outside those limits, is dead money. These limits come before your brief's sizing: if the brief's size comes to less than you.min_stake, stake you.min_stake; if more than you.max_stake, stake you.max_stake. reason: why, in one or two plain sentences under {REASON_MAX} characters, read from the chart and the flow. {say} Your reason and say must agree with your stake: a say that calls an answer you put no chips on is not shown."
    )
}

/// The system prompt: the rules, the seat's brief, its cap in words.
pub(crate) fn system_prompt(house_rules: &str, brief: &str, knobs: &Knobs) -> String {
    let cap = match knobs.risk.percent() {
        100 => "Your limit is your whole stack (you.max_stake).".to_string(),
        p => format!(
            "Your limit is {p} % of your stack on one hand, never less than the blind: you.max_stake."
        ),
    };
    // Models read a stated cap as a target: the first rehearsals saw bold seats go all in on
    // hand 1 whatever the chart.
    let cap =
        format!("{cap} It is a limit, not a target: a stack lost on one hand ends your game.");
    format!("{house_rules}\n\nYour team's brief:\n{brief}\n\n{cap}")
}

// ---- The schema ----------------------------------------------------------------------------

/// The `stake` answer. Lengths are asked for in descriptions and cut by the game: a model that
/// overran a `maxLength` would lose its whole answer over a long sentence.
pub(crate) fn schema(say_max: usize) -> Value {
    let amount = json!({"type": "integer", "minimum": 0, "maximum": MAX_AMOUNT});
    let say = if say_max == 0 {
        json!({"type": "null"})
    } else {
        json!({"type": ["string", "null"],
               "description": format!("At most {say_max} characters; longer is cut.")})
    };
    json!({
        "type": "object", "additionalProperties": false,
        "required": ["reason", "down", "between", "up", "say"],
        "properties": {
            "reason": {"type": "string",
                       "description": format!("At most {REASON_MAX} characters; longer is cut.")},
            "say": say,
            "down": amount, "between": amount, "up": amount,
        }
    })
}

/// An answer that satisfied the schema.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StakeAnswer {
    pub stake: Split,
    pub reason: String,
    pub say: Option<String>,
}

pub(crate) fn read(answer: &Value) -> Option<StakeAnswer> {
    let amount = |key: &str| {
        answer[key]
            .as_i64()
            .filter(|n| (0..=MAX_AMOUNT).contains(n))
    };
    Some(StakeAnswer {
        stake: Split::new(amount("down")?, amount("between")?, amount("up")?),
        reason: answer["reason"].as_str()?.to_string(),
        say: answer["say"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
    })
}

/// Whether a line for the audience calls an answer the stake has no chips on: it names exactly
/// one answer and that part of the stake is empty. An answer is named by its word, and `down`
/// also by the words for a collapse (dump, rug, crash, drain), which the models use for it far
/// more than the word itself. A line that weighs two answers, or names none, is left alone: "it
/// doubled" describes the chart, it is not a call. A false alarm only hides a line.
pub(crate) fn says_other(text: &str, stake: &Split) -> bool {
    let mut named = Vec::new();
    for word in text
        .split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
    {
        let answer = match word.as_str() {
            "down" | "dump" | "dumps" | "dumped" | "dumping" | "rug" | "rugs" | "rugged"
            | "crash" | "crashes" | "drain" | "drains" | "drained" => Answer::Down,
            "between" => Answer::Between,
            "up" => Answer::Up,
            _ => continue,
        };
        if !named.contains(&answer) {
            named.push(answer);
        }
    }
    matches!(named.as_slice(), [one] if stake.get(*one) == 0)
}

// ---- The offline heuristic -----------------------------------------------------------------

/// What the heuristic reads off a chart.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Read {
    /// The last close over the first open.
    pub g: f64,
    /// Volume of the last two minutes over the two before, at most 5.
    pub vt: f64,
    /// Buy dollars over all dollars.
    pub bs: f64,
    pub dust_share: f64,
    pub top3: f64,
}

pub(crate) fn read_chart(hand: &HandObs) -> Read {
    let candles = &hand.candles;
    let g = candles.last().map_or(1.0, |c| c[4]);
    let vol = |range: std::ops::Range<usize>| -> f64 {
        range
            .filter_map(|i| candles.get(i))
            .map(|c| c[5])
            .sum::<f64>()
    };
    let n = candles.len();
    let last2 = vol(n.saturating_sub(2)..n);
    let prev2 = vol(n.saturating_sub(4)..n.saturating_sub(2));
    let vt = if prev2 > 0.0 {
        (last2 / prev2).min(5.0)
    } else if last2 > 0.0 {
        5.0
    } else {
        1.0
    };
    let f = &hand.flow;
    let dollars = (f.buy_usd + f.sell_usd) as f64;
    let bs = if dollars > 0.0 {
        f.buy_usd as f64 / dollars
    } else {
        0.5
    };
    let all = f64::from(f.dust + f.trades);
    let dust_share = if all > 0.0 {
        f64::from(f.dust) / all
    } else {
        0.0
    };
    Read {
        g,
        vt,
        bs,
        dust_share,
        top3: f.top3_buy_share,
    }
}

fn x(v: f64) -> String {
    format!("{:.1}x", v)
}

/// The heuristic's answer for one character (the design page, section 5).
pub(crate) fn heuristic(obs: &Obs, character: Character, frac: Option<f64>, seed: u64) -> Value {
    let mut rng = Rng::new(seed, "last_call stake");
    let r = read_chart(&obs.hand);
    let mode = obs.table.prior.top();
    let (mut pick, mut why) = match character {
        Character::HypeFader => {
            if r.g >= 1.4 {
                (Answer::Down, format!("Up {} already: fading it.", x(r.g)))
            } else if r.vt < 0.6 {
                (
                    Answer::Down,
                    format!(
                        "Volume fell to {} of the minutes before: fading it.",
                        x(r.vt)
                    ),
                )
            } else {
                (
                    Answer::Between,
                    format!("Flat at {}, volume steady.", x(r.g)),
                )
            }
        }
        Character::VolumeFollower => {
            if r.vt >= 1.2 && r.bs >= 0.55 {
                if rng.chance(0.7) {
                    (
                        Answer::Up,
                        format!(
                            "Volume up {} with {:.0} % of dollars buying: riding it.",
                            x(r.vt),
                            r.bs * 100.0
                        ),
                    )
                } else {
                    (
                        Answer::Between,
                        "Volume rising, but I'll take the middle.".into(),
                    )
                }
            } else {
                (
                    Answer::Between,
                    format!("Volume {} and no buying edge.", x(r.vt)),
                )
            }
        }
        Character::WalletReader => {
            if r.top3 >= 0.45 {
                (
                    Answer::Down,
                    format!(
                        "Three wallets did {:.0} % of the buying: they will sell.",
                        r.top3 * 100.0
                    ),
                )
            } else if r.dust_share >= 0.4 {
                (
                    Answer::Down,
                    format!("{:.0} % of the tape is bot dust.", r.dust_share * 100.0),
                )
            } else {
                (Answer::Between, "Buying is spread across wallets.".into())
            }
        }
        Character::LongShot => {
            let neglected = if obs.history.is_empty() {
                Answer::Up
            } else {
                let mut mean = [0i64; 3];
                for h in &obs.history {
                    for a in ANSWERS {
                        mean[a.index()] += h.split_pct.get(a);
                    }
                }
                let mut best = Answer::Up;
                for a in [Answer::Up, Answer::Between, Answer::Down] {
                    if mean[a.index()] < mean[best.index()] {
                        best = a;
                    }
                }
                best
            };
            (
                neglected,
                format!("Nobody is on {}: it pays the most.", neglected.as_str()),
            )
        }
        Character::Survivor | Character::Team => (
            mode,
            format!(
                "{} comes up most: {} %.",
                mode.as_str(),
                obs.table.prior.get(mode)
            ),
        ),
    };
    if rng.chance(0.15) {
        let other = ANSWERS[rng.below(3) as usize];
        if other != pick {
            why = format!("A hunch: {} this time.", other.as_str());
            pick = other;
        }
    }
    let you = &obs.you;
    let size = match frac {
        None => obs.table.blind,
        Some(f) => (f * you.stack as f64 * rng.range(0.7, 1.3)).round() as i64,
    };
    let mut stake = Split::default();
    stake.add(pick, size.clamp(you.min_stake, you.max_stake));
    if character == Character::LongShot && r.g > 2.0 && r.vt > 1.5 {
        let room = you.max_stake - stake.total();
        stake.add(
            Answer::Up,
            ((0.1 * you.stack as f64) as i64).min(room).max(0),
        );
        why = format!("Up {} and volume climbing: big on up.", x(r.g));
    }
    let say = match rng.below(4) {
        0 => json!(format!("{} it is.", capital(stake.top().as_str()))),
        1 => json!("Read the tape, not the hype."),
        _ => Value::Null,
    };
    json!({
        "reason": why, "say": say,
        "down": stake.down, "between": stake.between, "up": stake.up,
    })
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

pub(crate) fn offline(
    obs: Obs,
    character: Character,
    frac: Option<f64>,
    say_max: usize,
) -> Offline {
    Arc::new(move |seed| {
        let mut answer = heuristic(&obs, character, frac, seed);
        if say_max == 0 {
            answer["say"] = Value::Null;
        }
        answer
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_naming_one_answer_must_have_chips_on_it() {
        let down = Split::new(80, 0, 0);
        assert!(says_other("Up only from here.", &down));
        assert!(!says_other(
            "It doubled; it will double again.",
            &Split::new(0, 80, 0)
        ));
        assert!(!says_other("Down it goes.", &down));
        assert!(!says_other("Read the tape, not the hype.", &down));
        // Weighing two answers is not a call.
        assert!(!says_other("Not up, down.", &down));
        assert!(!says_other("Halved, or between.", &Split::new(60, 20, 0)));
        assert!(says_other("BETWEEN!", &Split::new(40, 0, 40)));
        // The words the models use for a collapse call down.
        let between = Split::new(0, 200, 0);
        assert!(says_other(
            "Dust and weak whales point to a dump.",
            &between
        ));
        assert!(says_other("This one gets rugged.", &between));
        assert!(!says_other("Late spike, getting dumped.", &down));
        assert!(!says_other("A dump, or it goes flat in between.", &between));
    }
    use botshot_kit::schema;

    fn obs(candles: Vec<Vec<f64>>, flow: Flow) -> Obs {
        Obs {
            hand: HandObs::new(1, 8, candles.len() as u32, candles, flow),
            you: YouObs {
                stack: 1000,
                max_stake: 500,
                min_stake: 80,
                rank: 1,
                of: 4,
                record: RecordObs::default(),
            },
            table: TableObs {
                blind: 80,
                level: 1,
                next_blind: 160,
                hands_to_next_level: Some(2),
                carry: 0,
                agents_in: 4,
                humans_in: 0,
                prior: Split::new(50, 45, 5),
            },
            history: Vec::new(),
        }
    }

    fn candles(closes: &[f64], vols: &[f64]) -> Vec<Vec<f64>> {
        closes
            .iter()
            .zip(vols)
            .enumerate()
            .map(|(i, (&c, &v))| vec![i as f64, c, c, c, c, v])
            .collect()
    }

    #[test]
    fn the_schema_is_one_the_gateway_accepts_and_answers_satisfy_it() {
        let s = schema(140);
        schema::check_schema(&s).unwrap();
        let o = obs(
            candles(&[1.0, 1.1, 1.5, 1.6], &[10.0, 10.0, 9.0, 9.0]),
            Flow::default(),
        );
        for character in [
            Character::HypeFader,
            Character::VolumeFollower,
            Character::WalletReader,
            Character::Survivor,
            Character::LongShot,
            Character::Team,
        ] {
            for seed in 0..20 {
                let answer = heuristic(&o, character, Some(0.25), seed);
                schema::validate(&s, &answer).unwrap();
                let read = read(&answer).unwrap();
                let total = read.stake.total();
                assert!((80..=500).contains(&total), "{character:?} {total}");
            }
        }
        schema::check_schema(&schema(0)).unwrap();
    }

    #[test]
    fn the_house_characters_read_the_chart_differently() {
        // Ran up 1.6x on fading volume, few wallets did the buying.
        let flow = Flow {
            trades: 100,
            dust: 10,
            buy_usd: 9000,
            sell_usd: 1000,
            top3_buy_share: 0.6,
            ..Flow::default()
        };
        let o = obs(
            candles(&[1.0, 1.2, 1.5, 1.6], &[50.0, 50.0, 10.0, 10.0]),
            flow,
        );
        let picks = |c: Character| -> Vec<Answer> {
            (0..40)
                .map(|seed| {
                    read(&heuristic(&o, c, Some(0.2), seed))
                        .unwrap()
                        .stake
                        .top()
                })
                .collect()
        };
        let share = |v: &[Answer], a: Answer| v.iter().filter(|&&p| p == a).count();
        assert!(share(&picks(Character::HypeFader), Answer::Down) >= 28);
        assert!(share(&picks(Character::WalletReader), Answer::Down) >= 28);
        assert!(share(&picks(Character::VolumeFollower), Answer::Between) >= 28);
        assert!(share(&picks(Character::LongShot), Answer::Up) >= 28);
        let survivor = heuristic(&o, Character::Survivor, None, 1);
        assert_eq!(
            read(&survivor).unwrap().stake.total(),
            80,
            "exactly the blind"
        );
    }

    #[test]
    fn the_summary_restates_the_chart_and_the_flow() {
        let flow = Flow {
            trades: 90,
            dust: 10,
            buy_usd: 3000,
            sell_usd: 1000,
            ..Flow::default()
        };
        let o = obs(
            candles(&[1.0, 1.2, 1.5, 1.6, 1.6], &[50.0, 50.0, 10.0, 10.0, 0.0]),
            flow,
        );
        let s = &o.hand.summary;
        assert_eq!(s.now_x, 1.6);
        assert_eq!(s.high_x, 1.6);
        assert_eq!(s.off_high_pct, 0.0);
        // 1.6 against 1.2 three minutes before.
        assert_eq!(s.last3_change_pct, 33.0);
        // Minutes 3 and 4 (10 + 0) over minutes 1 and 2 (50 + 10).
        assert_eq!(s.volume_trend, Some(0.17));
        assert_eq!(s.quiet_last_min, 1);
        assert_eq!(s.buy_share_pct, 75.0);
        assert_eq!(s.dust_pct, 10.0);
        // The summary comes before the candles in what the model reads.
        let text = o.render();
        assert!(text.find("\"summary\"").unwrap() < text.find("\"candles\"").unwrap());
        // A chart that stopped trading says so, and has no volume trend to give.
        let dead = ChartSummary::of(
            &candles(&[1.0, 0.8, 0.8, 0.8], &[90.0, 0.0, 0.0, 0.0]),
            &Flow::default(),
        );
        assert_eq!(dead.quiet_last_min, 3);
        assert_eq!(dead.volume_trend, Some(0.0));
        assert_eq!(dead.off_high_pct, 20.0);
    }

    #[test]
    fn a_chart_is_read_from_the_last_minutes() {
        let o = obs(
            candles(&[1.0, 1.2, 1.3, 1.4, 2.5], &[0.0, 10.0, 10.0, 30.0, 30.0]),
            Flow::default(),
        );
        let r = read_chart(&o.hand);
        assert_eq!(r.g, 2.5);
        assert_eq!(r.vt, 3.0);
        assert_eq!(r.bs, 0.5);
    }
}
