//! The simulated traders (`docs/games/paper-trail.md`, section 6): their characters, fixed at
//! stage start, and the arithmetic of their orders. The stage decides each order with these
//! and the market as it stands.

use botshot_kit::Rng;

use super::OUTCOME_LIST;
use super::lottery::Style;

/// What a simulated trader does when it is not an insider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Character {
    /// A random company and side.
    Noise,
    /// The company with the largest move over the last 30 s, with the move.
    Momentum,
    /// The pooled cell over [`FOLLOW_ABOVE`] with the highest belief, in its event's direction:
    /// how the readers' boards move prices.
    Follower,
    /// A decoy company and side each round, traded like a careful insider: false trails.
    Trail,
}

impl Character {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Noise => "noise",
            Self::Momentum => "momentum",
            Self::Follower => "follower",
            Self::Trail => "trail",
        }
    }
}

/// The share of each character, in [`Character`] order.
pub const MIX: [(Character, f64); 4] = [
    (Character::Noise, 0.55),
    (Character::Momentum, 0.20),
    (Character::Follower, 0.20),
    (Character::Trail, 0.05),
];

/// A follower acts on a pooled cell only above this.
pub const FOLLOW_ABOVE: f64 = 0.15;
/// Seconds between a follower's orders, on average, while it has a cell to follow: a room that
/// lights up draws a rush, which is how the readers' boards move prices.
pub const FOLLOW_GAP_S: f64 = 20.0;
/// How far back a momentum trader looks.
pub const MOMENTUM_MS: u64 = 30_000;
/// How far through the touch a simulated order goes.
pub const REACH: f64 = 0.005;
/// Seconds between an insider's orders, on average, whatever the ordinary traders' gap: a careful
/// insider (and a false trail) every 10 s, an obvious one every 3 s, as the harness's drawn
/// spectators trade.
pub const CAREFUL_GAP_S: f64 = 10.0;
pub const OBVIOUS_GAP_S: f64 = 3.0;
/// The share of a careful insider's orders sent somewhere else, as cover.
pub const CAREFUL_COVER: f64 = 0.4;
/// The share of its target a careful insider stops at.
pub const CAREFUL_SHARE: f64 = 0.6;
/// Each trader's character, drawn once at stage start.
pub fn characters(rng: &mut Rng, n: usize) -> Vec<Character> {
    (0..n)
        .map(|_| {
            let mut x = rng.uniform();
            for (character, share) in MIX {
                if x < share {
                    return character;
                }
                x -= share;
            }
            Character::Noise
        })
        .collect()
}

/// An ordinary order's size: 5, 20 or 50 lots, weights .6, .3, .1.
pub fn size(rng: &mut Rng) -> f64 {
    let x = rng.uniform();
    if x < 0.6 {
        5.0
    } else if x < 0.9 {
        20.0
    } else {
        50.0
    }
}

/// A careful insider's size: 5 or 20 lots, evenly.
pub fn careful_size(rng: &mut Rng) -> f64 {
    if rng.chance(0.5) { 5.0 } else { 20.0 }
}

/// The chance an ordinary trader orders in one step.
pub fn per_step(step_ms: u64, gap_s: f64) -> f64 {
    (step_ms as f64 / (1000.0 * gap_s)).min(1.0)
}

/// The jump an insider bets its whole cap on; a smaller jump, a smaller bet.
pub const FULL_BET_JUMP: f64 = 0.20;

/// The share of its cap an insider bets on `event`: its jump against [`FULL_BET_JUMP`], so a
/// merger is bet in full and a beat at two fifths. A bet sized to the news is what lets the tape
/// tell a merger from a beat.
pub fn bet_share(event: usize) -> f64 {
    (OUTCOME_LIST[event].jump.abs() / FULL_BET_JUMP).min(1.0)
}

/// The position an insider works toward for `event`, in lots: its cap times
/// [`bet_share`], and a careful insider [`CAREFUL_SHARE`] of that.
pub fn target_lots(cap: i64, event: usize, style: Style) -> i64 {
    let scale = bet_share(event);
    let share = match style {
        Style::Careful => CAREFUL_SHARE,
        Style::Obvious => 1.0,
    };
    (cap as f64 * scale * share).floor() as i64
}

/// +1 for an event that lifts the price, −1 for one that sinks it, 0 for `none`.
pub fn direction(event: usize) -> i8 {
    let jump = OUTCOME_LIST[event].jump;
    if jump > 0.0 {
        1
    } else if jump < 0.0 {
        -1
    } else {
        0
    }
}
