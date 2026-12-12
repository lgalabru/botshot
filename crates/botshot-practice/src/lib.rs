//! The practice market: a synthetic perpetual market behind the arena seam.
//!
//! It exists so that a whole match can be rehearsed, tested and tried in seconds, with no
//! simulator to start. It is not MTX and says nothing about how an entry would do on MTX: there
//! are no other traders, no order book beyond the top level, no funding and no Solana programs.
//! Every arena reports [`MarketKind::Practice`].
//!
//! # Scenarios
//!
//! | id | Path | Margin |
//! | --- | --- | --- |
//! | `trend` | Four impulses and three pullbacks (each 35–60% of the impulse before it), netting 8–15% up or down | no |
//! | `range` | Noise around the start price only, pulled 3% of the way back each step | no |
//! | `shock` | Calm; a 4–8% gap, either way, at a step 30–60% of the way through; then volatility about seven times higher | no |
//! | `squeeze` | A 2.5–4% grind one way until 45–75% of the way through, then a 15–22% reversal over 4% of the session, then high volatility | yes |
//! | `whipsaw` | Legs of 6–14% of the session each, between turning points 3–6% above and below the start, alternating | yes |
//!
//! The seed draws every choice in that column. Distances are shares of the session's length, so
//! a scenario keeps its shape at any length from 1 step to 100,000. A spec with no length runs 600.
//!
//! # The market
//!
//! One instrument, `SOL-PERP`. The index starts at $150 and is
//!
//! ```text
//! index[k] = 150 × anchor[k] × (1 + deviation[k])
//! deviation[k] = clamp((1 − θ) × deviation[k−1] + σ × z[k], ±4%)
//! ```
//!
//! where `anchor` is the scenario's piecewise-linear script and `z` an approximately standard
//! normal draw. Per-step volatility σ and pull θ:
//!
//! | | trend | range | shock | squeeze | whipsaw |
//! | --- | --- | --- | --- | --- | --- |
//! | σ | 0.08% | 0.12% | 0.04%, then 0.30% after the gap | 0.06%, then 0.25% from the reversal | 0.15% |
//! | θ | 0.05 | 0.03 | 0.05 | 0.05 | 0.05 |
//!
//! The mark is the index times `1 + basis`, a small noise (kept at 0.7 per step, volatility
//! 0.015%, at most ±0.1%). The book around the mark:
//!
//! - **Volatility estimate:** an exponentially weighted average of squared one-step mark returns,
//!   weight 0.94 on the past, starting at the scenario's opening σ. It looks only backwards.
//! - **Spread** (ask − bid, as a fraction of the mark): 0.02% + 1 × the volatility estimate, at
//!   most 1.5%. Bid and ask sit half a spread either side of the mark.
//! - **Top-of-book size**, each side, independently: $150,000 ÷ (1 + volatility / 0.2%), times a
//!   draw between 0.5 and 1.5, in SOL at the mark. The account's own trades do not deplete it.
//!
//! The tape is generated one step at a time, so nothing past the current step exists to be seen.
//!
//! # The account
//!
//! Starts with $10,000 and no position. The largest position, long or short, is fixed at the
//! first mark: 3 × starting equity in the scenarios without margin, 12 × in the margin ones.
//!
//! - **Without margin** (`trend`, `range`, `shock`): there is no keeper and
//!   [`AccountView::margin`](botshot_proto::arena::AccountView::margin) is `None`. The paths stay
//!   within about 20% of the start, so the price alone cannot take a 3× position's equity to zero.
//! - **With margin** (`squeeze`, `whipsaw`): the maintenance requirement is **4%** of position
//!   value at the mark. When equity falls below it, the keeper closes the whole position at the
//!   mark, cancels resting orders and charges a **1%** penalty on the value closed, never more than
//!   the equity left; a loss beyond zero is written off by the venue, so the account ends at zero
//!   rather than below it. The next observation has `liquidated: true`, the report has a
//!   `ForcedClose` with the step and equity before and after, and the session carries on with the
//!   account flat. At full 12× leverage from the start, the keeper acts after the price moves about
//!   4.5% against a long or 4.2% against a short.
//! - A starting position (`ArenaSpec.start`) is accepted only with margin, at a leverage above 0
//!   and at most 12. It is credited at the first mark, without cost, and is not a fill.
//!
//! In any scenario, an account whose equity is zero or less may only reduce its position.
//!
//! # Orders
//!
//! Intents in a sheet are applied in order, at the current step's prices.
//!
//! | Urgency | Share of the gap to the target traded this step | Price | Fee |
//! | --- | --- | --- | --- |
//! | `passive` | 10% | the mark | none |
//! | `normal` | 35% | the touch: mark ± half the spread | 0.05% taker |
//! | `aggressive` | 100% | mark ± (the full spread + impact) | 0.05% taker |
//!
//! Impact is 0.1% of the mark for each whole top-of-book level an aggressive trade takes
//! (quantity ÷ displayed size at the touch), at most 5%. When the urgency's share of the gap would
//! be under 0.5% of the maximum position, the whole gap is traded so a target is reached rather
//! than approached forever. The engine re-sends a standing target every step.
//!
//! A `Quote` cancels everything resting, then rests a bid `bid_bps` below the mark and an ask
//! `ask_bps` above it, each of `size × max_position`. A resting order fills in full, at its own
//! price and with no fee, at a later step whose mark is strictly beyond it: below a bid, above an
//! ask. A fill removes it; it is not re-posted. `CancelAll` cancels everything resting.
//!
//! Everything is cut to the position cap, with resting orders counted against it on their side,
//! so that no fill can ever take the position past the cap. A target outside −1 to 1 or a quote
//! size outside 0 to 1 is clamped; a number that is not finite, or a negative quote distance,
//! refuses that intent. Every cut, clamp and refusal is explained in
//! [`Receipt::notes`](botshot_proto::arena::Receipt::notes). `Receipt::sent` counts trades,
//! rested quote sides and cancels. Only [`Actor::Principal`](botshot_proto::arena::Actor) may
//! act; there is no guest.
//!
//! # A step
//!
//! `observe` shows step *k*. Orders sent with `act` trade at step *k*'s prices. `release` moves
//! the world to step *k* + 1: the market moves, resting orders the new mark trades through fill,
//! then the keeper checks margin at the new mark. A session of *n* steps has *n* observations,
//! steps 0 to *n* − 1; after the last release `observe` returns `None`. A call out of that order
//! is [`ArenaError::OutOfTurn`]. `abandon` cancels resting orders, then runs the remaining steps
//! with the position held (the keeper still acts); `observe` returns `None` from then on, and
//! abandoning again changes nothing. `finish` is accepted once the last step has been reached.
//!
//! # Report and digest
//!
//! `fills` counts the account's own fills, not the keeper's. `max_drawdown` is the deepest fall
//! below the running high of equity, measured after every trade and every move. The audit fails
//! if the position ever passed the cap, if equity ever stopped matching starting equity plus
//! realized and unrealized profit less fees and penalties (two ledgers kept independently), or if
//! an account without margin was liquidated.
//!
//! The digest is a SHA-256 over a version tag, the spec as run (scenario, seed, steps, starting
//! position) and, for every step, its number, mark, position and equity at the end of the step,
//! and each fill (kind, signed quantity, price, fee), with integers and the bits of every `f64`
//! little-endian. The generator is xoshiro256\*\* seeded by SplitMix64 from the seed and a stream
//! name, and the path uses only arithmetic that IEEE 754 rounds identically on every machine, so
//! equal specs and equal orders give equal digests anywhere.

#![forbid(unsafe_code)]

mod account;
mod arena;
mod market;
mod rng;
mod scenario;

use std::sync::Arc;

use botshot_proto::arena::{Arena, ArenaError, ArenaFactory, ArenaSpec, MarketKind, ScenarioInfo};

use crate::arena::PracticeArena;
use crate::scenario::Scenario;

/// The practice market's factory. Cheap to call; holds no state between arenas.
pub fn factory() -> Arc<dyn ArenaFactory> {
    Arc::new(Practice)
}

struct Practice;

impl ArenaFactory for Practice {
    fn kind(&self) -> MarketKind {
        MarketKind::Practice
    }

    fn scenarios(&self) -> Vec<ScenarioInfo> {
        Scenario::ALL.into_iter().map(Scenario::info).collect()
    }

    fn start(&self, spec: &ArenaSpec) -> Result<Box<dyn Arena>, ArenaError> {
        Ok(Box::new(PracticeArena::start(spec)?))
    }
}
