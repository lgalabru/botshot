//! The committed schedule of changes: drawn from the seed at stage start, programmed into the
//! exchange, announced on time, and opened at the end.

use std::collections::BTreeMap;

use botshot_exchange::Event;
use botshot_kit::Rng;
use serde::Serialize;
use serde_json::{Value, json};

use super::settings::Rules;
use super::world::{CharState, Character, FREE, PAIRS, SPECS, World, pair_legs, regime, sector_of};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    Listing,
    Halt,
    VolShift,
    TrendTurn,
    Decouple,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Listing => "listing",
            Self::Halt => "halt",
            Self::VolShift => "vol_shift",
            Self::TrendTurn => "trend_turn",
            Self::Decouple => "decouple",
        }
    }

    /// The event kind when it lands.
    pub fn landed(self) -> &'static str {
        match self {
            Self::Listing => "listed",
            Self::Halt => "halted",
            Self::VolShift => "vol_shift",
            Self::TrendTurn => "trend_turn",
            Self::Decouple => "decoupled",
        }
    }
}

/// One change. Times are trading ticks: tick `k` runs at `setup + k × step` on the show clock
/// and moves the exchange to step `k + 1`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Change {
    pub id: u32,
    pub kind: Kind,
    pub target: String,
    pub sector: &'static str,
    /// Show clock when it lands.
    pub at_ms: u64,
    pub tick: u64,
    /// A halt's resume, a decouple's end, a listing's first minute.
    pub end_tick: Option<u64>,
    /// A halt's jump or a decouple's gap, as a fraction.
    pub size: f64,
    /// The market's character after it lands.
    pub after: Option<CharState>,
    pub detail: Value,
}

impl Change {
    /// What the commitment and the record carry.
    pub fn public(&self) -> Value {
        json!({"id": self.id, "kind": self.kind.as_str(), "target": self.target,
               "at_ms": self.at_ms, "detail": self.detail})
    }
}

/// The characters dealt to the eight free markets: three trends, three ranges, two volatile.
pub(crate) fn deal(rng: &mut Rng) -> BTreeMap<&'static str, CharState> {
    let mut kinds = [
        Character::Trend,
        Character::Trend,
        Character::Trend,
        Character::Range,
        Character::Range,
        Character::Range,
        Character::Volatile,
        Character::Volatile,
    ];
    rng.shuffle(&mut kinds);
    let mut out = BTreeMap::new();
    for (sym, kind) in FREE.iter().zip(kinds) {
        let dir = if rng.chance(0.5) { 1.0 } else { -1.0 };
        out.insert(*sym, CharState::new(kind, dir));
    }
    for spec in SPECS {
        if spec.follows.is_some() {
            out.insert(spec.sym, CharState::new(Character::Follower, 1.0));
        } else if !spec.listed {
            out.insert(spec.sym, CharState::new(Character::Unlisted, 1.0));
        }
    }
    out
}

/// Draws the schedule: the two listings, then `round(changes_per_min × minutes)` changes over
/// the first 90% of trading, one in each of that many equal slots and each at least 20 s ÷ tempo
/// from the others, targets chosen in time
/// order among what is eligible then.
pub(crate) fn draw(
    rules: &Rules,
    trading_ms: u64,
    chars: &BTreeMap<&'static str, CharState>,
    rng: &mut Rng,
) -> Vec<Change> {
    let step = rules.step_ms.max(1);
    let ticks = trading_ms / step;
    let tick_of = |ms: u64| ms.div_ceil(step).min(ticks.saturating_sub(1));
    let mut slots: Vec<(u64, Option<&'static str>)> = Vec::new();
    for sym in ["SUN", "BOT"] {
        let at = (trading_ms as f64 * rng.range(0.15, 0.60)) as u64;
        slots.push((at, Some(sym)));
    }
    let n = (rules.changes_per_min * trading_ms as f64 / 60_000.0).round() as usize;
    let apart = rules.scaled(20_000);
    let mut times: Vec<u64> = Vec::new();
    // One change in each of n equal slots, so a stage never goes quiet for long while another
    // stretch gets three changes in a row.
    let slot = trading_ms as f64 * 0.9 / n.max(1) as f64;
    for k in 0..n {
        for _ in 0..50 {
            let at = (slot * (k as f64 + rng.uniform())) as u64;
            if times.iter().all(|t| t.abs_diff(at) >= apart) {
                times.push(at);
                break;
            }
        }
    }
    slots.extend(times.into_iter().map(|t| (t, None)));
    slots.sort_by_key(|(t, sym)| (*t, *sym));

    let mut state = chars.clone();
    let mut listed_at: BTreeMap<&str, u64> = BTreeMap::new();
    for (at, sym) in &slots {
        if let Some(sym) = sym {
            listed_at.insert(sym, tick_of(*at));
        }
    }
    let mut busy: BTreeMap<String, u64> = BTreeMap::new();
    let halt_ticks = rules.steps(rules.halt_ms);
    let decouple_ticks = rules.steps(rules.decouple_ms);
    let boost_ticks = rules.steps(60_000);
    let mut out = Vec::new();
    for (at, listing) in slots {
        let tick = tick_of(at);
        let listed = |sym: &str| listed_at.get(sym).is_none_or(|t| *t < tick);
        let free_now = |key: &str, busy: &BTreeMap<String, u64>| {
            busy.get(key).is_none_or(|until| *until < tick)
        };
        let (kind, target) = if let Some(sym) = listing {
            (Kind::Listing, sym.to_string())
        } else {
            let weights = [
                (Kind::Halt, 25.0),
                (Kind::VolShift, 25.0),
                (Kind::TrendTurn, 30.0),
                (Kind::Decouple, 20.0),
            ];
            let mut roll = rng.uniform() * 100.0;
            let mut kind = Kind::Halt;
            for (k, w) in weights {
                if roll < w {
                    kind = k;
                    break;
                }
                roll -= w;
            }
            let candidates: Vec<String> = match kind {
                Kind::Decouple => PAIRS
                    .iter()
                    .filter(|p| free_now(p, &busy))
                    .map(|p| p.to_string())
                    .collect(),
                Kind::Halt => SPECS
                    .iter()
                    .filter(|s| listed(s.sym) && free_now(s.sym, &busy))
                    .map(|s| s.sym.to_string())
                    .collect(),
                _ => SPECS
                    .iter()
                    .filter(|s| s.follows.is_none() && listed(s.sym))
                    .map(|s| s.sym.to_string())
                    .collect(),
            };
            let Some(target) = rng.pick(&candidates).cloned() else {
                continue;
            };
            (kind, target)
        };
        let sector = sector_of(&target).unwrap_or("energy");
        let mut change = Change {
            id: 0,
            kind,
            target: target.clone(),
            sector,
            at_ms: rules.setup_ms + tick * step,
            tick,
            end_tick: None,
            size: 0.0,
            after: None,
            detail: Value::Null,
        };
        match kind {
            Kind::Listing => {
                let dir = if rng.chance(0.5) { 1.0 } else { -1.0 };
                let mut after = CharState::new(Character::Trend, dir);
                after.boosted = true;
                change.after = Some(after);
                change.end_tick = Some(tick + boost_ticks);
                change.detail = json!({"dir": if dir > 0.0 { "up" } else { "down" }});
                state.insert(SPECS[spec_of(&target)].sym, after);
            }
            Kind::Halt => {
                let gap = rng.range(0.03, 0.08) * if rng.chance(0.5) { 1.0 } else { -1.0 };
                change.size = gap;
                change.end_tick = Some(tick + halt_ticks);
                change.detail = json!({"halt_s": rules.scaled(rules.halt_ms) / 1000,
                                       "gap_pct": round1(gap * 100.0)});
                busy.insert(target.clone(), tick + halt_ticks);
            }
            Kind::VolShift => {
                let sym = SPECS[spec_of(&target)].sym;
                let mut after = state[sym];
                after.vol_up = !after.vol_up;
                after.boosted = false;
                change.after = Some(after);
                change.detail = json!({"factor": if after.vol_up { 3.0 } else { 1.0 / 3.0 }});
                state.insert(sym, after);
            }
            Kind::TrendTurn => {
                let sym = SPECS[spec_of(&target)].sym;
                let before = state[sym];
                let dir = if before.character == Character::Trend {
                    -before.dir
                } else if rng.chance(0.5) {
                    1.0
                } else {
                    -1.0
                };
                let after = CharState {
                    character: Character::Trend,
                    dir,
                    vol_up: before.vol_up,
                    boosted: false,
                };
                change.after = Some(after);
                change.detail = json!({"from": before.label(), "to": after.label(),
                                       "dir": if dir > 0.0 { "up" } else { "down" }});
                state.insert(sym, after);
            }
            Kind::Decouple => {
                let gap = rng.range(0.04, 0.08) * if rng.chance(0.5) { 1.0 } else { -1.0 };
                change.size = gap;
                change.end_tick = Some(tick + decouple_ticks);
                change.detail = json!({"gap_pct": round1(gap * 100.0),
                                       "decouple_s": rules.scaled(rules.decouple_ms) / 1000});
                busy.insert(target.clone(), tick + decouple_ticks);
            }
        }
        out.push(change);
    }
    for (i, change) in out.iter_mut().enumerate() {
        change.id = i as u32 + 1;
    }
    out
}

fn spec_of(sym: &str) -> usize {
    SPECS.iter().position(|s| s.sym == sym).unwrap_or(0)
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// Puts every change the exchange carries out on its schedule: listings, halts, resumes, gaps
/// and every new fair-value regime. Decouples and a follower's gap are the game's, step by step.
pub(crate) fn program(world: &mut World, changes: &[Change], rules: &Rules) {
    // Regime changes, in time order, on a copy of each market's character.
    let mut timeline: Vec<(u64, usize, Option<CharState>, bool)> = Vec::new();
    for c in changes {
        let Some(m) = world.index(&c.target) else {
            continue;
        };
        let step = c.tick + 1;
        let id = world.mkts[m].id;
        match c.kind {
            Kind::Listing => {
                let _ = world.ex.schedule(id, step, Event::List);
                timeline.push((step, m, c.after, false));
                if let Some(end) = c.end_tick {
                    timeline.push((end + 1, m, None, true));
                }
            }
            Kind::Halt => {
                let _ = world.ex.schedule(id, step, Event::Halt);
                if let Some(end) = c.end_tick {
                    let _ = world.ex.schedule(id, end + 1, Event::Resume);
                    if world.mkts[m].spec.follows.is_none() {
                        let _ = world
                            .ex
                            .schedule(id, end + 1, Event::Jump { fraction: c.size });
                    }
                }
            }
            Kind::VolShift | Kind::TrendTurn => timeline.push((step, m, c.after, false)),
            Kind::Decouple => {}
        }
    }
    timeline.sort_by_key(|(step, m, _, _)| (*step, *m));
    let mut states: Vec<CharState> = world.mkts.iter().map(|m| m.state).collect();
    for (step, m, after, unboost) in timeline {
        if let Some(after) = after {
            states[m] = after;
        }
        if unboost {
            states[m].boosted = false;
        }
        let spec = world.mkts[m].spec;
        let regime = regime(&states[m], spec, rules);
        let _ = world
            .ex
            .schedule(world.mkts[m].id, step, Event::Regime { regime });
    }
}

/// The value the stage commits to.
pub(crate) fn commitment_value(
    stage: u32,
    chars: &BTreeMap<&'static str, CharState>,
    changes: &[Change],
    link_seeds: &[(&str, u64)],
    exchange_seed: u64,
) -> Value {
    json!({
        "stage": stage,
        "characters": chars.iter().map(|(k, v)| (k.to_string(), json!(v.label()))).collect::<serde_json::Map<_, _>>(),
        "changes": changes.iter().map(Change::public).collect::<Vec<_>>(),
        "link_seeds": link_seeds.iter().map(|(k, v)| (k.to_string(), json!(v.to_string()))).collect::<serde_json::Map<_, _>>(),
        "exchange_seed": exchange_seed.to_string(),
    })
}

/// The pair's legs, for a decouple's target.
pub(crate) fn legs(target: &str) -> Vec<&'static str> {
    match pair_legs(target) {
        Some((l, f)) => vec![l, f],
        None => SPECS
            .iter()
            .filter(|s| s.sym == target)
            .map(|s| s.sym)
            .collect(),
    }
}
