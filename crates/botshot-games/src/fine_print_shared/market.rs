//! One heat's market: a fresh exchange with one perpetual, `INK`, house makers deep enough to
//! read and shallow enough that a crowd of copies moves it, and a regime schedule drawn and
//! committed to at the heat's start.

use botshot_exchange::{
    Event, Exchange, FairRegime, Fees, MakerConfig, MarketConfig, MarketId, MarketKind,
};
use botshot_kit::Rng;
use botshot_kit::commit::{Commitment, Opening};
use serde_json::{Value, json};

use super::settings::Rules;

pub(crate) const INK: &str = "INK";
pub(crate) const FAIR_START: f64 = 100.0;
pub(crate) const TICK: f64 = 0.01;
pub(crate) const LOT: f64 = 0.1;
/// Cash units (hundred-millionths) per credit, as the exchange keeps cash.
pub(crate) const UNITS: f64 = 1e8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Regime {
    Up,
    Down,
    Range,
    Shock,
}

impl Regime {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
            Self::Range => "range",
            Self::Shock => "shock",
        }
    }
}

/// One segment of a heat's schedule.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Segment {
    pub regime: Regime,
    /// The heat step the segment starts at (0 for the first).
    pub start_step: u64,
    /// A shock's jump: the step it lands at and its signed fraction.
    pub jump: Option<(u64, f64)>,
}

/// The regimes of a heat, in order. From four segments up each heat holds one `up`, `down`,
/// `range` and `shock`, the rest `up`, `down` or `range`; with fewer, distinct kinds are drawn.
pub(crate) fn draw_schedule(rules: &Rules, rng: &mut Rng) -> Vec<Segment> {
    let n = rules.segments() as usize;
    let mut kinds = vec![Regime::Up, Regime::Down, Regime::Range, Regime::Shock];
    rng.shuffle(&mut kinds);
    let mut regimes: Vec<Regime> = kinds.into_iter().take(n).collect();
    while regimes.len() < n {
        let extra = [Regime::Up, Regime::Down, Regime::Range];
        regimes.push(*rng.pick(&extra).expect("not empty"));
    }
    if n > 4 {
        rng.shuffle(&mut regimes);
    }
    let seg_steps = (rules.segment_ms / rules.step_ms).max(1);
    let steps = rules.steps();
    regimes
        .into_iter()
        .enumerate()
        .map(|(i, regime)| {
            let start_step = i as u64 * seg_steps;
            let end_step = ((i as u64 + 1) * seg_steps).min(steps);
            let jump = (regime == Regime::Shock).then(|| {
                // Mid-segment: somewhere in its middle half.
                let len = end_step.saturating_sub(start_step).max(1);
                let at = start_step + len / 4 + rng.below((len / 2).max(1));
                let sign = if rng.chance(0.5) { 1.0 } else { -1.0 };
                (at.max(1), sign * rules.shock_pct / 100.0)
            });
            Segment {
                regime,
                start_step,
                jump,
            }
        })
        .collect()
}

pub(crate) fn schedule_json(segments: &[Segment]) -> Value {
    Value::Array(
        segments
            .iter()
            .map(|s| {
                json!({"regime": s.regime.as_str(), "start_step": s.start_step,
                       "jump": s.jump.map(|(step, fraction)| json!({"step": step, "fraction": fraction}))})
            })
            .collect(),
    )
}

/// Commits to a heat's schedule; the same seed gives the same salt on a re-run.
pub(crate) fn commit(segments: &[Segment], seed: u64, label: &str) -> (Commitment, Opening) {
    Commitment::commit(&schedule_json(segments), seed, label)
}

/// The fair-value regime a segment runs under. Drift and volatility are per step.
fn fair_regime(rules: &Rules, regime: Regime) -> FairRegime {
    let step_s = rules.step_ms as f64 / 1000.0;
    let volatility = rules.noise_bps / 10_000.0 * step_s.sqrt();
    let drift = rules.trend_bps / 10_000.0 * step_s;
    match regime {
        Regime::Up => FairRegime {
            drift,
            volatility,
            ..FairRegime::still()
        },
        Regime::Down => FairRegime {
            drift: -drift,
            volatility,
            ..FairRegime::still()
        },
        // Back toward where the segment began, 2% of the gap a step.
        Regime::Range => FairRegime {
            volatility,
            reversion: 0.02,
            anchor: None,
            ..FairRegime::still()
        },
        Regime::Shock => FairRegime {
            volatility,
            ..FairRegime::still()
        },
    }
}

/// The house makers: ten levels of `book_depth × (1 + 0.5 i)` notional, 0.1% from the reference
/// and 0.2% apart, refilling `refill` a step, the reference halfway to the mid.
pub(crate) fn makers(rules: &Rules) -> MakerConfig {
    MakerConfig {
        enabled: true,
        half_spread: 0.001,
        level_spacing: 0.002,
        depth: (0..10)
            .map(|i| rules.book_depth * (1.0 + 0.5 * f64::from(i)))
            .collect(),
        refill_rate: rules.refill,
        mid_weight: 0.5,
    }
}

/// A fresh exchange for one heat, its regimes scheduled. The first segment's regime is in force
/// from the start; each later one is set at the step its segment starts.
pub(crate) fn open(rules: &Rules, seed: u64, segments: &[Segment]) -> (Exchange, MarketId) {
    let mut ex = Exchange::new(seed);
    let mut cfg = MarketConfig::perpetual(INK, FAIR_START);
    // No margin and no keeper: the game sizes positions itself and closes a copy worth nothing.
    cfg.kind = MarketKind::Perpetual {
        initial_margin: 0.0,
        maintenance_margin: 0.0,
        liquidation_penalty: 0.0,
    };
    cfg.tick_size = TICK;
    cfg.lot_size = LOT;
    cfg.regime = segments
        .first()
        .map_or_else(FairRegime::still, |s| fair_regime(rules, s.regime));
    cfg.makers = makers(rules);
    cfg.fees = Fees {
        maker: 0.0,
        taker: rules.taker_fee_bps as f64 / 10_000.0,
    };
    let market = ex
        .add_market(cfg)
        .expect("the market configuration is valid");
    for segment in segments {
        if segment.start_step > 0 {
            let _ = ex.schedule(
                market,
                segment.start_step,
                Event::Regime {
                    regime: fair_regime(rules, segment.regime),
                },
            );
        }
        if let Some((step, fraction)) = segment.jump {
            let _ = ex.schedule(market, step, Event::Jump { fraction });
        }
    }
    (ex, market)
}

/// The regime in force at a heat step.
#[cfg(test)]
pub(crate) fn regime_at(segments: &[Segment], step: u64) -> Option<Regime> {
    segments
        .iter()
        .rev()
        .find(|s| s.start_step <= step)
        .map(|s| s.regime)
}

/// A price on the tick grid, rounded down (bids) or up (asks).
pub(crate) fn tick_floor(price: f64) -> f64 {
    (price * 100.0 + 1e-9).floor() / 100.0
}

pub(crate) fn tick_ceil(price: f64) -> f64 {
    (price * 100.0 - 1e-9).ceil() / 100.0
}

/// A whole number of lots, toward zero.
pub(crate) fn trunc_lot(x: f64) -> i64 {
    (x + 1e-9 * x.signum()).trunc() as i64
}

pub(crate) fn lots_to_ink(lots: i64) -> f64 {
    lots as f64 * LOT
}

/// Cash units of one lot at `price`, as the exchange rounds a mark per lot.
pub(crate) fn lot_units(price: f64) -> i128 {
    (price * LOT * UNITS).round() as i128
}
