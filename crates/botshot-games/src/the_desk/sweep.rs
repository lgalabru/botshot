//! The offline sweep the design page asks for (`desk_sweep`): each role in each market
//! condition over many seeds, alone and four together, on the same exchange, strategies and
//! changes the game runs, at tempo 1 with the `show` preset's numbers. It answers whether the
//! stock agents make money where they should and lose where they should.

use std::sync::Arc;

use botshot_exchange::AccountConfig;
use botshot_kit::offline::OfflineModels;
use botshot_kit::{Env, Rng, Settings};
use serde_json::Value;

use super::bots::{self, ArbState, Bot, Duty, Place, Role, Tune};
use super::schedule::{self, Change, Kind};
use super::settings::{self, Rules};
use super::world::{CharState, Character, SPECS, Spec, World};

/// Capital each agent in the sweep starts with, in credits.
pub const SWEEP_CAPITAL: f64 = 20_000.0;

/// The page's rules with the `show` preset, plus any overrides.
pub fn rules_with(overrides: &[(&str, Value)]) -> Result<Rules, String> {
    let env = Env {
        models: Arc::new(OfflineModels::new()),
        loader: None,
        data_dir: None,
    };
    let mut raw: Settings = settings::presets()
        .into_iter()
        .find(|p| p.id == "show")
        .map(|p| p.settings)
        .unwrap_or_default();
    for (k, v) in overrides {
        raw.insert((*k).into(), v.clone());
    }
    let checked = settings::check(&raw, &env)?;
    Ok(Rules::read(&checked))
}

/// What a cell measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Condition {
    Range,
    Trend,
    Volatile,
    AfterTurn,
    HaltGap,
    VolShift,
    Listing,
    Linked,
    Decoupling,
    FourRange,
    FourTrend,
    FourLinked,
}

/// A column: a role and where it works.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    MakerThick,
    MakerThin,
    Trend,
    ArbThick,
    ArbThin,
}

impl Column {
    pub fn label(self) -> &'static str {
        match self {
            Self::MakerThick => "maker thick",
            Self::MakerThin => "maker thin",
            Self::Trend => "trend",
            Self::ArbThick => "arb OIL/GAS",
            Self::ArbThin => "arb CUP/TIN",
        }
    }

    fn role(self) -> Role {
        match self {
            Self::MakerThick | Self::MakerThin => Role::Maker,
            Self::Trend => Role::Trend,
            Self::ArbThick | Self::ArbThin => Role::Arb,
        }
    }
}

pub const COLUMNS: [Column; 5] = [
    Column::MakerThick,
    Column::MakerThin,
    Column::Trend,
    Column::ArbThick,
    Column::ArbThin,
];

/// One cell over every seed: mean profit per minute before wages, and how many seeds made money.
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub per_min: f64,
    pub sd: f64,
    pub positive: usize,
    pub seeds: usize,
}

/// The market a column trades in a condition, its book and the pair for an arb.
fn market_for(
    column: Column,
    condition: Condition,
) -> Option<(&'static str, Option<&'static str>)> {
    use Column as K;
    use Condition as C;
    let pair = if column == K::ArbThick {
        "OIL/GAS"
    } else {
        "CUP/TIN"
    };
    let arb = matches!(column, K::ArbThick | K::ArbThin);
    let on_pair = matches!(
        condition,
        C::Linked | C::Decoupling | C::HaltGap | C::FourLinked
    );
    Some(match (column, condition) {
        _ if arb && on_pair => (
            if column == K::ArbThick { "OIL" } else { "CUP" },
            Some(pair),
        ),
        _ if arb => return None,
        (_, C::Linked | C::Decoupling | C::FourLinked) => {
            (if column == K::MakerThin { "TIN" } else { "GAS" }, None)
        }
        (K::MakerThick, C::Listing) => return None,
        (_, C::Listing) => ("SUN", None),
        (K::MakerThick, _) => ("ORE", None),
        (K::MakerThin, _) => ("WHT", None),
        _ => ("CHP", None),
    })
}

/// The steps a run lasts and the window measured, in steps at tempo 1 (one step a second).
struct Plan {
    steps: u64,
    from: u64,
    to: u64,
    agents: usize,
    character: Character,
    change: Option<Kind>,
    change_at: u64,
    hire_at: u64,
}

fn plan(condition: Condition, rules: &Rules) -> Plan {
    let halt = rules.steps(rules.halt_ms);
    let decouple = rules.steps(rules.decouple_ms);
    let base = Plan {
        steps: 600,
        from: 0,
        to: 600,
        agents: 1,
        character: Character::Range,
        change: None,
        change_at: 0,
        hire_at: 0,
    };
    match condition {
        Condition::Range => base,
        Condition::Trend => Plan {
            character: Character::Trend,
            ..base
        },
        Condition::Volatile => Plan {
            character: Character::Volatile,
            ..base
        },
        Condition::AfterTurn => Plan {
            steps: 360,
            from: 300,
            to: 360,
            character: Character::Trend,
            change: Some(Kind::TrendTurn),
            change_at: 300,
            ..base
        },
        Condition::HaltGap => Plan {
            steps: 240 + halt + 30,
            from: 238,
            to: 240 + halt + 30,
            change: Some(Kind::Halt),
            change_at: 240,
            ..base
        },
        Condition::VolShift => Plan {
            steps: 360,
            from: 240,
            to: 360,
            change: Some(Kind::VolShift),
            change_at: 240,
            ..base
        },
        Condition::Listing => Plan {
            steps: 121,
            from: 61,
            to: 121,
            change: Some(Kind::Listing),
            change_at: 60,
            hire_at: 61,
            ..base
        },
        Condition::Linked => base,
        Condition::Decoupling => Plan {
            steps: 240 + decouple + 30,
            from: 240,
            to: 240 + decouple,
            change: Some(Kind::Decouple),
            change_at: 240,
            ..base
        },
        Condition::FourRange => Plan { agents: 4, ..base },
        Condition::FourTrend => Plan {
            agents: 4,
            character: Character::Trend,
            ..base
        },
        Condition::FourLinked => Plan { agents: 4, ..base },
    }
}

/// One run: profit per minute of each agent over the measured window.
pub fn run(column: Column, condition: Condition, seed: u64, rules: &Rules) -> Option<Vec<f64>> {
    let (sym, pair) = market_for(column, condition)?;
    let plan = plan(condition, rules);
    let tune = Tune::read(rules);
    let mut rng = Rng::new(seed, "sweep");
    let dir = if rng.chance(0.5) { 1.0 } else { -1.0 };
    let wanted: Vec<&str> = match pair {
        Some(p) => schedule::legs(p),
        None => {
            let mut v = vec![sym];
            if let Some((leader, _)) = SPECS.iter().find(|s| s.sym == sym).and_then(|s| s.follows) {
                v.push(leader);
            }
            v
        }
    };
    let character = plan.character;
    let chars = move |s: &Spec| {
        if s.follows.is_some() {
            CharState::new(Character::Follower, 1.0)
        } else if !s.listed {
            CharState::new(Character::Unlisted, 1.0)
        } else if wanted.contains(&s.sym) && (s.sym == sym || pair.is_some()) {
            CharState::new(character, dir)
        } else {
            // A leader traded through its follower moves as a range.
            CharState::new(Character::Range, dir)
        }
    };
    let include_list: Vec<&str> = match pair {
        Some(p) => schedule::legs(p),
        None => {
            let mut v = vec![sym];
            if let Some((leader, _)) = SPECS.iter().find(|s| s.sym == sym).and_then(|s| s.follows) {
                v.push(leader);
            }
            v
        }
    };
    let link = [("OIL/GAS", rng.next_u64()), ("CUP/TIN", rng.next_u64())];
    let mut world = World::new(
        rng.next_u64(),
        rules,
        |s| include_list.contains(&s.sym),
        chars,
        &link,
    );
    let place = match pair {
        Some(p) => Place::Pair(world.pair_index(p)?),
        None => Place::Market(world.index(sym)?),
    };
    let mut changes: Vec<Change> = Vec::new();
    if let Some(kind) = plan.change {
        let target = match (kind, pair) {
            (Kind::Decouple, Some(p)) => p.to_string(),
            (Kind::Decouple, None) => super::world::pair_of(sym).unwrap_or("OIL/GAS").to_string(),
            _ => sym.to_string(),
        };
        let m = world.index(schedule::legs(&target)[0])?;
        let before = world.mkts[m].state;
        let tick = plan.change_at;
        let mut change = Change {
            id: 1,
            kind,
            target: target.clone(),
            sector: "energy",
            at_ms: tick * rules.step_ms,
            tick,
            end_tick: None,
            size: 0.0,
            after: None,
            detail: Value::Null,
        };
        let sign = if rng.chance(0.5) { 1.0 } else { -1.0 };
        match kind {
            Kind::TrendTurn => {
                change.after = Some(CharState {
                    dir: -before.dir,
                    ..before
                });
            }
            Kind::VolShift => {
                change.after = Some(CharState {
                    vol_up: true,
                    ..before
                });
            }
            Kind::Halt => {
                change.size = rng.range(0.03, 0.08) * sign;
                change.end_tick = Some(tick + rules.steps(rules.halt_ms));
            }
            Kind::Listing => {
                let mut after = CharState::new(Character::Trend, sign);
                after.boosted = true;
                change.after = Some(after);
                change.end_tick = Some(tick + rules.steps(60_000));
            }
            Kind::Decouple => {
                change.size = rng.range(0.04, 0.08) * sign;
                change.end_tick = Some(tick + rules.steps(rules.decouple_ms));
            }
        }
        changes.push(change);
    }
    schedule::program(&mut world, &changes, rules);

    let mut bots: Vec<Bot> = (0..plan.agents)
        .map(|_| Bot {
            account: world
                .ex
                .open_account(AccountConfig::new(SWEEP_CAPITAL))
                .expect("an account opens"),
            role: column.role(),
            place,
            arb: ArbState::Flat,
        })
        .collect();
    let mut start = vec![SWEEP_CAPITAL; bots.len()];
    let mut order: Vec<usize> = (0..bots.len()).collect();
    for tick in 0..plan.steps {
        for c in &changes {
            let pair_ix = world.pair_index(&c.target);
            match (c.kind, pair_ix) {
                (Kind::Decouple, Some(p)) if c.tick == tick => {
                    let steps = rules.steps(rules.decouple_ms);
                    world.decouple(p, c.size, steps);
                }
                (Kind::Halt, _) if c.end_tick == Some(tick) => {
                    if let Some(m) = world.index(&c.target)
                        && world.mkts[m].spec.follows.is_some()
                    {
                        world.shock_follower(m, c.size);
                    }
                }
                _ => {}
            }
        }
        world.link();
        if tick == plan.from {
            for (i, bot) in bots.iter().enumerate() {
                start[i] = world.ex.equity(bot.account).unwrap_or(0.0);
            }
        }
        if tick >= plan.hire_at {
            order.rotate_left(1);
            for &i in &order {
                bots::act(&mut world, &mut bots[i], Duty::Work, &tune);
            }
        }
        world.advance();
        for c in &changes {
            if c.tick == tick
                && let (Some(after), Some(m)) = (c.after, world.index(&c.target))
            {
                world.mkts[m].state = after;
            }
        }
        if tick + 1 == plan.to {
            break;
        }
    }
    let minutes = (plan.to - plan.from) as f64 * rules.step_ms as f64 / 60_000.0;
    Some(
        bots.iter()
            .zip(start)
            .map(|(bot, s)| (world.ex.equity(bot.account).unwrap_or(0.0) - s) / minutes)
            .collect(),
    )
}

/// Every cell over `seeds` seeds.
pub fn cell(column: Column, condition: Condition, seeds: u64, rules: &Rules) -> Option<Cell> {
    let mut xs = Vec::new();
    for seed in 1..=seeds {
        let per = run(column, condition, seed, rules)?;
        xs.push(per.iter().sum::<f64>() / per.len() as f64);
    }
    let n = xs.len() as f64;
    let mean = xs.iter().sum::<f64>() / n;
    let sd = (xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n).sqrt();
    Some(Cell {
        per_min: mean,
        sd,
        positive: xs.iter().filter(|x| **x > 0.0).count(),
        seeds: xs.len(),
    })
}

/// The rows of the page's table and what each column should show: `+` must beat the wage,
/// `−` must lose, `±` and `·` are not held to a sign.
pub const ROWS: [(&str, Condition, [&str; 5]); 12] = [
    ("range", Condition::Range, ["+", "+", "−", "", ""]),
    ("trend", Condition::Trend, ["−", "−", "+", "", ""]),
    ("volatile", Condition::Volatile, ["−", "−", "−", "", ""]),
    (
        "after a trend_turn (60 s)",
        Condition::AfterTurn,
        ["−", "−", "−", "", ""],
    ),
    (
        "across a halt gap",
        Condition::HaltGap,
        ["−", "−", "±", "−", "−"],
    ),
    ("vol_shift up", Condition::VolShift, ["−", "−", "±", "", ""]),
    (
        "a listing's first 60 s",
        Condition::Listing,
        ["", "−", "+", "", ""],
    ),
    (
        "pair linked (on the follower)",
        Condition::Linked,
        ["+", "+", "−", "+", "+"],
    ),
    (
        "decoupling (on the follower)",
        Condition::Decoupling,
        ["−", "−", "+", "−", "−"],
    ),
    (
        "four in one range market, each",
        Condition::FourRange,
        ["+", "+", "·", "", ""],
    ),
    (
        "four in one trend market, each",
        Condition::FourTrend,
        ["·", "·", "·", "", ""],
    ),
    (
        "four on one linked pair, each",
        Condition::FourLinked,
        ["", "", "", "·", "·"],
    ),
];

/// The table as Markdown: profit per minute before wages, the share of seeds that made money,
/// and whether the sign is the page's.
pub fn table(seeds: u64, rules: &Rules) -> String {
    let wages = |c: Column| rules.wages[c.role().index()] as f64;
    let mut out = String::new();
    out.push_str(&format!(
        "Profit per minute before wages, mean over {seeds} seeds (seeds in profit); capital {} each, tempo {}.\n\n",
        SWEEP_CAPITAL as i64, rules.tempo
    ));
    out.push_str("| Condition |");
    for c in COLUMNS {
        out.push_str(&format!(" {} ({}/min) |", c.label(), wages(c) as i64));
    }
    out.push_str("\n| --- |");
    for _ in COLUMNS {
        out.push_str(" --- |");
    }
    out.push('\n');
    for (label, condition, expect) in ROWS {
        out.push_str(&format!("| {label} |"));
        for (i, column) in COLUMNS.into_iter().enumerate() {
            let want = expect[i];
            match cell(column, condition, seeds, rules) {
                Some(cell) if !want.is_empty() => {
                    let ok = match want {
                        "+" => cell.per_min > wages(column),
                        "−" => cell.per_min < 0.0,
                        _ => true,
                    };
                    let mark = match (want, ok) {
                        ("±" | "·", _) => "",
                        (_, true) => " ✓",
                        (_, false) => " ✗",
                    };
                    out.push_str(&format!(
                        " {want} {:+.0} ({}/{}){mark} |",
                        cell.per_min, cell.positive, cell.seeds
                    ));
                }
                _ => out.push_str(" |"),
            }
        }
        out.push('\n');
    }
    out
}
