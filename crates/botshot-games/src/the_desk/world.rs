//! The shared exchange: the twelve markets, their characters, the two linked pairs, and what
//! the stock agents and the screens read of each market (marks, averages, the pair's z-score,
//! the public `look`).

use std::collections::VecDeque;

use botshot_exchange::{
    Event, Exchange, FairRegime, Fees, MakerConfig, MarketConfig, MarketId, MarketKind,
    MarketStatus, NoiseConfig,
};
use botshot_kit::Rng;
use serde::Serialize;

use super::settings::Rules;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Book {
    Thick,
    Thin,
}

impl Book {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Thick => "thick",
            Self::Thin => "thin",
        }
    }

    /// The house maker's half-spread, as a fraction of the price.
    pub fn half_spread(self) -> f64 {
        match self {
            Self::Thick => 0.001,
            Self::Thin => 0.004,
        }
    }

    /// The house makers. Tempo compresses time: they refill that much faster.
    fn makers(self, tempo: f64) -> MakerConfig {
        let mut config = match self {
            Self::Thick => MakerConfig {
                enabled: true,
                half_spread: 0.001,
                level_spacing: 0.002,
                depth: (0..10)
                    .map(|i| 8_000.0 * (1.0 + 0.5 * f64::from(i)))
                    .collect(),
                refill_rate: 0.1,
                mid_weight: 0.5,
            },
            Self::Thin => MakerConfig {
                enabled: true,
                half_spread: 0.004,
                level_spacing: 0.006,
                depth: (0..6)
                    .map(|i| 3_000.0 * (1.0 + 0.5 * f64::from(i)))
                    .collect(),
                refill_rate: 0.04,
                mid_weight: 0.5,
            },
        };
        config.refill_rate = (config.refill_rate * tempo).min(1.0);
        config
    }

    /// The noise traders. Tempo compresses time: that many more orders a step.
    fn noise(self, tempo: f64) -> NoiseConfig {
        let mut config = match self {
            Self::Thick => NoiseConfig {
                enabled: true,
                orders_per_step: 4.0,
                mean_notional: 1_000.0,
                max_slippage: 0.02,
            },
            Self::Thin => NoiseConfig {
                enabled: true,
                orders_per_step: 1.5,
                mean_notional: 600.0,
                max_slippage: 0.02,
            },
        };
        config.orders_per_step *= tempo;
        config
    }
}

/// One of the twelve markets, as the design page lists them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Spec {
    pub sym: &'static str,
    pub name: &'static str,
    pub sector: &'static str,
    pub book: Book,
    pub start: f64,
    pub listed: bool,
    /// A follower's leader and ratio: its fair is the leader's × ratio, give or take the gap.
    pub follows: Option<(&'static str, f64)>,
}

const fn spec(
    sym: &'static str,
    name: &'static str,
    sector: &'static str,
    book: Book,
    start: f64,
) -> Spec {
    Spec {
        sym,
        name,
        sector,
        book,
        start,
        listed: true,
        follows: None,
    }
}

pub(crate) const SPECS: [Spec; 12] = [
    spec("OIL", "Crude oil", "energy", Book::Thick, 100.0),
    Spec {
        follows: Some(("OIL", 0.5)),
        ..spec("GAS", "Natural gas", "energy", Book::Thick, 50.0)
    },
    Spec {
        listed: false,
        ..spec("SUN", "Solar", "energy", Book::Thin, 20.0)
    },
    spec("ORE", "Iron ore", "metals", Book::Thick, 80.0),
    spec("CUP", "Copper", "metals", Book::Thin, 40.0),
    Spec {
        follows: Some(("CUP", 1.5)),
        ..spec("TIN", "Tin", "metals", Book::Thin, 60.0)
    },
    spec("CRN", "Corn", "farm", Book::Thick, 30.0),
    spec("WHT", "Wheat", "farm", Book::Thin, 25.0),
    spec("SOY", "Soybeans", "farm", Book::Thin, 45.0),
    spec("CHP", "Chips", "tech", Book::Thick, 120.0),
    spec("NET", "Networks", "tech", Book::Thick, 150.0),
    Spec {
        listed: false,
        ..spec("BOT", "Robotics", "tech", Book::Thin, 10.0)
    },
];

pub(crate) const SECTORS: [&str; 4] = ["energy", "metals", "farm", "tech"];
pub(crate) const PAIRS: [&str; 2] = ["OIL/GAS", "CUP/TIN"];
/// The markets whose character is dealt at stage start.
pub(crate) const FREE: [&str; 8] = ["OIL", "ORE", "CUP", "CRN", "WHT", "SOY", "CHP", "NET"];

pub(crate) fn pair_legs(pair: &str) -> Option<(&'static str, &'static str)> {
    let (leader, follower) = pair.split_once('/')?;
    let l = SPECS.iter().find(|s| s.sym == leader)?;
    let f = SPECS.iter().find(|s| s.sym == follower)?;
    (f.follows.map(|(x, _)| x) == Some(l.sym)).then_some((l.sym, f.sym))
}

pub(crate) fn pair_of(sym: &str) -> Option<&'static str> {
    PAIRS
        .iter()
        .copied()
        .find(|p| pair_legs(p).is_some_and(|(l, f)| l == sym || f == sym))
}

/// The sector a market, a pair or a sector name belongs to.
pub(crate) fn sector_of(target: &str) -> Option<&'static str> {
    if let Some(s) = SECTORS.iter().find(|s| **s == target) {
        return Some(s);
    }
    let leg = target.split('/').next().unwrap_or(target);
    SPECS.iter().find(|s| s.sym == leg).map(|s| s.sector)
}

/// How a market moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Character {
    Trend,
    Range,
    Volatile,
    Follower,
    Unlisted,
}

impl Character {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Trend => "trend",
            Self::Range => "range",
            Self::Volatile => "volatile",
            Self::Follower => "follower",
            Self::Unlisted => "unlisted",
        }
    }
}

/// A market's character with its direction and whether its volatility is shifted up.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub(crate) struct CharState {
    pub character: Character,
    /// +1 or −1 for a trend.
    pub dir: f64,
    pub vol_up: bool,
    /// A fresh listing's first minute: drift and volatility doubled.
    pub boosted: bool,
}

impl CharState {
    pub fn new(character: Character, dir: f64) -> Self {
        Self {
            character,
            dir,
            vol_up: false,
            boosted: false,
        }
    }

    /// `trend up`, `range`, `volatile ×3`.
    pub fn label(&self) -> String {
        let mut out = self.character.as_str().to_string();
        if self.character == Character::Trend {
            out.push_str(if self.dir > 0.0 { " up" } else { " down" });
        }
        if self.vol_up {
            out.push_str(" ×3");
        }
        out
    }
}

/// The fair-value process for a character, at the stage's tempo.
pub(crate) fn regime(state: &CharState, spec: &Spec, rules: &Rules) -> FairRegime {
    let start = spec.start;
    let scale = match spec.book {
        Book::Thick => 1.0,
        Book::Thin => THIN_SCALE,
    };
    let t = rules.tempo;
    let shift = if state.vol_up { 3.0 } else { 1.0 };
    let boost = if state.boosted { 2.0 } else { 1.0 };
    let vol = |base: f64| base * t.sqrt() * shift * boost * scale;
    match state.character {
        Character::Trend => FairRegime {
            drift: state.dir * rules.drift_bps / 10_000.0 * t * boost * scale,
            volatility: vol(TREND_VOL),
            reversion: 0.0,
            anchor: None,
        },
        Character::Range => FairRegime {
            drift: 0.0,
            volatility: vol(RANGE_VOL),
            reversion: (RANGE_REVERSION * t).min(0.5),
            anchor: Some(start),
        },
        Character::Volatile => FairRegime {
            volatility: vol(VOLATILE_VOL),
            ..FairRegime::still()
        },
        Character::Follower | Character::Unlisted => FairRegime::still(),
    }
}

/// Per-step volatility at tempo 1 of each character on a thick book, and the range's pull to
/// its start.
pub(crate) const TREND_VOL: f64 = 0.0005;
pub(crate) const RANGE_VOL: f64 = 0.0005;
pub(crate) const RANGE_REVERSION: f64 = 0.02;
pub(crate) const VOLATILE_VOL: f64 = 0.003;
/// The pair's gap: kept per step, noise per step.
pub(crate) const GAP_KEEP: f64 = 0.95;
pub(crate) const GAP_NOISE: f64 = 0.005;
/// A thin market's drift and volatility, as a multiple of a thick one's: without it a thin
/// book's wide spread would shelter a maker from every trend.
pub(crate) const THIN_SCALE: f64 = 2.5;

/// One market as the world tracks it.
#[derive(Debug, Clone)]
pub(crate) struct Mkt {
    pub spec: &'static Spec,
    pub id: MarketId,
    pub state: CharState,
    /// Marks after each exchange step, newest last.
    pub marks: VecDeque<f64>,
    pub ema_fast: f64,
    pub ema_slow: f64,
}

/// A linked pair: the follower's fair is the leader's × ratio × (1 + gap). Plain arithmetic
/// rather than `exp` and `ln`, whose last bit can differ between maths libraries.
#[derive(Debug, Clone)]
pub(crate) struct Pair {
    pub name: &'static str,
    pub leader: usize,
    pub follower: usize,
    pub ratio: f64,
    pub gap: f64,
    /// Added to the gap each step while the pair decouples.
    pub push: f64,
    pub push_left: u64,
    /// `follower mark / (leader mark × ratio) − 1` after each step, newest last.
    pub xs: VecDeque<f64>,
    rng: Rng,
}

/// The exchange and everything the game reads off it each step.
#[derive(Debug, Clone)]
pub(crate) struct World {
    pub ex: Exchange,
    pub mkts: Vec<Mkt>,
    pub pairs: Vec<Pair>,
    /// Steps of history kept per market.
    keep: usize,
    /// The pair gap's decay and noise per step, at the stage's tempo.
    gap_keep: f64,
    gap_noise: f64,
    fast_alpha: f64,
    slow_alpha: f64,
}

impl World {
    /// The markets of `SPECS` for which `include` holds, each with the character `chars` gives
    /// it, and the pairs whose two legs are both in.
    pub fn new(
        seed: u64,
        rules: &Rules,
        include: impl Fn(&Spec) -> bool,
        chars: impl Fn(&Spec) -> CharState,
        link_seeds: &[(&str, u64)],
    ) -> Self {
        let mut ex = Exchange::new(seed);
        let lev = rules.leverage.max(1.0);
        let mut mkts = Vec::new();
        for spec in SPECS.iter().filter(|s| include(s)) {
            let state = chars(spec);
            let cfg = MarketConfig {
                name: spec.sym.into(),
                kind: MarketKind::Perpetual {
                    initial_margin: 1.0 / lev,
                    maintenance_margin: 0.0,
                    liquidation_penalty: 0.0,
                },
                tick_size: 0.01,
                lot_size: 0.01,
                initial_fair: spec.start,
                regime: regime(&state, spec, rules),
                makers: spec.book.makers(rules.tempo),
                noise: spec.book.noise(rules.tempo),
                fees: Fees {
                    maker: 0.0,
                    taker: rules.taker_fee_bps as f64 / 10_000.0,
                },
                mark_weight: 0.3,
                listed: spec.listed,
                position_cap: None,
            };
            let id = ex.add_market(cfg).expect("the desk's markets are valid");
            mkts.push(Mkt {
                spec,
                id,
                state,
                marks: VecDeque::from([spec.start]),
                ema_fast: spec.start,
                ema_slow: spec.start,
            });
        }
        let index = |sym: &str| mkts.iter().position(|m: &Mkt| m.spec.sym == sym);
        let mut pairs = Vec::new();
        for name in PAIRS {
            let (l, f) = pair_legs(name).expect("a known pair");
            let (Some(leader), Some(follower)) = (index(l), index(f)) else {
                continue;
            };
            let ratio = mkts[follower].spec.follows.map_or(1.0, |(_, r)| r);
            let seed = link_seeds
                .iter()
                .find(|(n, _)| *n == name)
                .map_or(0, |(_, s)| *s);
            pairs.push(Pair {
                name,
                leader,
                follower,
                ratio,
                gap: 0.0,
                push: 0.0,
                push_left: 0,
                xs: VecDeque::new(),
                rng: Rng::new(seed, "gap"),
            });
        }
        let steps = |ms: u64| (rules.scaled(ms) as f64 / rules.step_ms as f64).max(1.0);
        // Enough history for the slow average, the arb's window and the look's five minutes.
        let keep = [
            rules.steps(rules.trend_slow_ms),
            rules.steps(rules.arb_window_ms),
            300_000 / rules.step_ms.max(1),
        ]
        .into_iter()
        .max()
        .unwrap_or(600) as usize
            + 2;
        Self {
            ex,
            mkts,
            pairs,
            keep,
            // Tempo compresses time: the gap reverts and wanders that much faster a step.
            gap_keep: (1.0 - (1.0 - GAP_KEEP) * rules.tempo).max(0.5),
            gap_noise: GAP_NOISE * rules.tempo.sqrt(),
            fast_alpha: 2.0 / (steps(rules.trend_fast_ms) + 1.0),
            slow_alpha: 2.0 / (steps(rules.trend_slow_ms) + 1.0),
        }
    }

    pub fn index(&self, sym: &str) -> Option<usize> {
        self.mkts.iter().position(|m| m.spec.sym == sym)
    }

    pub fn pair_index(&self, name: &str) -> Option<usize> {
        self.pairs.iter().position(|p| p.name == name)
    }

    pub fn status(&self, m: usize) -> MarketStatus {
        self.ex
            .status(self.mkts[m].id)
            .unwrap_or(MarketStatus::NotListed)
    }

    pub fn trading(&self, m: usize) -> bool {
        self.status(m) == MarketStatus::Trading
    }

    pub fn mark(&self, m: usize) -> f64 {
        self.ex
            .mark(self.mkts[m].id)
            .unwrap_or(self.mkts[m].spec.start)
    }

    /// Step (4) of the design page: the followers' fair values for the next step.
    pub fn link(&mut self) {
        let next = self.ex.current_step() + 1;
        for p in &mut self.pairs {
            let mut push = 0.0;
            if p.push_left > 0 {
                push = p.push;
                p.push_left -= 1;
            }
            p.gap = self.gap_keep * p.gap + self.gap_noise * p.rng.normal() + push;
            let leader = self.ex.peek_fair(self.mkts[p.leader].id, 1).unwrap_or(1.0);
            let value = p.ratio * leader * (1.0 + p.gap).max(0.05);
            let _ = self
                .ex
                .schedule(self.mkts[p.follower].id, next, Event::SetFair { value });
        }
    }

    /// A pair comes apart: `gap_pct` more over `steps` steps.
    pub fn decouple(&mut self, pair: usize, gap: f64, steps: u64) {
        let keep = self.gap_keep;
        let p = &mut self.pairs[pair];
        let mut kept = 1.0;
        for _ in 0..steps.max(1) {
            kept *= keep;
        }
        // The push that lands the whole gap by the end, against the gap's decay.
        p.push = gap * (1.0 - keep) / (1.0 - kept);
        p.push_left = steps.max(1);
    }

    /// A gap that lands on a follower at a halt's resume goes into the pair's gap, since the
    /// follower's fair is set from the leader's each step.
    pub fn shock_follower(&mut self, m: usize, fraction: f64) {
        if let Some(p) = self.pairs.iter_mut().find(|p| p.follower == m) {
            p.gap += fraction;
        }
    }

    /// Step (6): the exchange moves one step; marks, averages and pair series follow.
    pub fn advance(&mut self) -> botshot_exchange::StepReport {
        let report = self.ex.step();
        let keep = self.keep;
        for i in 0..self.mkts.len() {
            let mark = self.mark(i);
            let (fa, sa) = (self.fast_alpha, self.slow_alpha);
            let m = &mut self.mkts[i];
            m.marks.push_back(mark);
            while m.marks.len() > keep {
                m.marks.pop_front();
            }
            m.ema_fast += fa * (mark - m.ema_fast);
            m.ema_slow += sa * (mark - m.ema_slow);
        }
        for p in 0..self.pairs.len() {
            let (l, f, r) = (
                self.pairs[p].leader,
                self.pairs[p].follower,
                self.pairs[p].ratio,
            );
            let x = self.mark(f) / (self.mark(l) * r) - 1.0;
            let pair = &mut self.pairs[p];
            pair.xs.push_back(x);
            while pair.xs.len() > keep {
                pair.xs.pop_front();
            }
        }
        report
    }

    /// The pair's z-score over the last `window` steps; `None` until there are enough.
    pub fn z(&self, pair: usize, window: usize) -> Option<f64> {
        let xs = &self.pairs[pair].xs;
        let n = window.min(xs.len());
        if n < 10.min(window).max(2) {
            return None;
        }
        let tail: Vec<f64> = xs.iter().rev().take(n).copied().collect();
        let mean = tail.iter().sum::<f64>() / n as f64;
        let var = tail.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n as f64;
        let sd = var.sqrt();
        (sd > 1e-9).then(|| (tail[0] - mean) / sd)
    }

    /// The mark `steps` ago, or the oldest kept.
    pub fn mark_ago(&self, m: usize, steps: usize) -> f64 {
        let marks = &self.mkts[m].marks;
        let i = marks.len().saturating_sub(steps + 1);
        marks.get(i).copied().unwrap_or(self.mark(m))
    }

    /// The return over the last `steps` steps.
    pub fn ret(&self, m: usize, steps: usize) -> f64 {
        let then = self.mark_ago(m, steps);
        if then > 0.0 {
            self.mark(m) / then - 1.0
        } else {
            0.0
        }
    }

    /// The deviation of one-step returns over the last `steps` steps.
    pub fn vol(&self, m: usize, steps: usize) -> f64 {
        let marks = &self.mkts[m].marks;
        let n = steps.min(marks.len().saturating_sub(1));
        if n < 2 {
            return 0.0;
        }
        let start = marks.len() - n - 1;
        let rs: Vec<f64> = (start..marks.len() - 1)
            .map(|i| marks[i + 1] / marks[i] - 1.0)
            .collect();
        let mean = rs.iter().sum::<f64>() / rs.len() as f64;
        (rs.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / rs.len() as f64).sqrt()
    }

    /// The deviation of one-step returns over the last `steps` steps, estimated from returns
    /// over `k` steps: the mark is smoothed toward the mid, which hides some of each step's
    /// move but little of ten steps'.
    pub fn vol_k(&self, m: usize, steps: usize, k: usize) -> f64 {
        let marks = &self.mkts[m].marks;
        let n = steps.min(marks.len().saturating_sub(1));
        let k = k.max(1);
        if n < k + 2 {
            return self.vol(m, steps);
        }
        let start = marks.len() - 1 - n;
        let rs: Vec<f64> = (start..marks.len() - k)
            .map(|i| marks[i + k] / marks[i] - 1.0)
            .collect();
        let mean = rs.iter().sum::<f64>() / rs.len() as f64;
        let var = rs.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / rs.len() as f64;
        (var / k as f64).sqrt()
    }

    /// The spread in basis points of the mid, when both sides are quoted.
    pub fn spread_bps(&self, m: usize) -> Option<f64> {
        let id = self.mkts[m].id;
        let (bid, ask) = (self.ex.best_bid(id)?, self.ex.best_ask(id)?);
        Some((ask - bid) / ((ask + bid) / 2.0) * 10_000.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_reads_as_the_page_lists_it() {
        assert_eq!(SPECS.len(), 12);
        assert_eq!(pair_legs("OIL/GAS"), Some(("OIL", "GAS")));
        assert_eq!(pair_legs("GAS/OIL"), None);
        assert_eq!(pair_of("TIN"), Some("CUP/TIN"));
        assert_eq!(pair_of("ORE"), None);
        assert_eq!(sector_of("CUP/TIN"), Some("metals"));
        assert_eq!(sector_of("farm"), Some("farm"));
        assert_eq!(sector_of("BOT"), Some("tech"));
        for spec in SPECS {
            if let Some((leader, ratio)) = spec.follows {
                let l = SPECS.iter().find(|s| s.sym == leader).unwrap();
                assert!((l.start * ratio - spec.start).abs() < 1e-9, "{}", spec.sym);
            }
        }
    }
}
