//! The committed schedule: when fair value jumps and by how much, when the decoy herds run, and
//! the salt the tip lottery draws with; and the draw itself, which anyone can redo once the
//! salt is opened.

use botshot_exchange::Side;
use botshot_kit::Rng;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::settings::Rules;

/// One hidden jump. `step` is the exchange step it applies in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JumpPlan {
    pub id: u32,
    pub step: u64,
    /// Fair value is multiplied by `1 + fraction`.
    pub fraction: f64,
}

impl JumpPlan {
    /// The step its tip goes out in.
    pub fn tip_step(&self, rules: &Rules) -> u64 {
        self.step.saturating_sub(rules.tip_lead_steps())
    }

    pub fn up(&self) -> bool {
        self.fraction > 0.0
    }

    pub fn pct(&self) -> f64 {
        self.fraction * 100.0
    }
}

/// A decoy: for `steps` steps from `step`, noise takers lean to `side`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Herd {
    pub step: u64,
    pub steps: u64,
    pub side: Side,
}

impl Herd {
    pub fn covers(&self, step: u64) -> bool {
        (self.step..self.step + self.steps).contains(&step)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Schedule {
    pub jumps: Vec<JumpPlan>,
    pub herds: Vec<Herd>,
    pub salt: [u8; 32],
}

/// Seconds as whole steps, never fewer than one.
fn steps_of(rules: &Rules, seconds: f64) -> u64 {
    ((seconds * 1000.0) / rules.step_ms as f64).round().max(1.0) as u64
}

impl Schedule {
    /// Draws the schedule. `fair_before(step)` is fair value just before a step, with the jumps
    /// drawn so far already scheduled; a jump is forced down above 1.3 × the start and up below
    /// 0.77 ×, so the price never wanders off the screen.
    pub fn draw(
        rules: &Rules,
        rng: &mut Rng,
        mut fair_before: impl FnMut(&[JumpPlan], u64) -> f64,
    ) -> Self {
        let every = rules.jump_every_ms as f64 / 1000.0;
        let lead = rules.tip_lead_ms as f64 / 1000.0;
        let warm = rules.warmup_ms as f64 / 1000.0;
        let last_ok = rules
            .total_steps()
            .saturating_sub(steps_of(rules, lead + 5.0));
        let mut jumps: Vec<JumpPlan> = Vec::new();
        let mut at = warm + lead + every * rng.range(0.5, 1.0);
        loop {
            let step = steps_of(rules, at);
            if step > last_ok {
                break;
            }
            let size = rng.range(rules.jump_min_pct, rules.jump_max_pct) / 100.0;
            let coin = rng.chance(0.5);
            let fair = fair_before(&jumps, step);
            let up = if fair > 1.3 * rules.start_ref {
                false
            } else if fair < 0.77 * rules.start_ref {
                true
            } else {
                coin
            };
            jumps.push(JumpPlan {
                id: jumps.len() as u32 + 1,
                step,
                fraction: if up { size } else { -size },
            });
            at += every * rng.range(0.7, 1.3);
        }

        let mut herds = Vec::new();
        if rules.herd_every_ms > 0 {
            let every = rules.herd_every_ms as f64 / 1000.0;
            let len = rules.steps(rules.herd_ms).max(1);
            let mut at = warm + every * rng.range(0.5, 1.0);
            loop {
                let mut step = steps_of(rules, at);
                // A herd never overlaps a tip window: it waits until the jump has passed.
                while let Some(jump) = jumps
                    .iter()
                    .find(|j| step <= j.step && step + len > j.tip_step(rules))
                {
                    step = jump.step + 1;
                }
                if step + len > rules.total_steps() {
                    break;
                }
                let side = if rng.chance(0.5) {
                    Side::Buy
                } else {
                    Side::Sell
                };
                herds.push(Herd {
                    step,
                    steps: len,
                    side,
                });
                at = (step as f64 * rules.step_ms as f64 / 1000.0) + every * rng.range(0.7, 1.3);
            }
        }

        let mut salt = [0u8; 32];
        for chunk in salt.chunks_mut(8) {
            chunk.copy_from_slice(&rng.next_u64().to_le_bytes());
        }
        Self { jumps, herds, salt }
    }

    pub fn salt_hex(&self) -> String {
        hex(&self.salt)
    }

    /// What is committed before step 1 and opened at the end.
    pub fn to_json(&self) -> Value {
        json!({
            "jumps": self.jumps.iter().map(|j| json!({
                "id": j.id, "step": j.step, "fraction": j.fraction,
            })).collect::<Vec<_>>(),
            "herds": self.herds.iter().map(|h| json!({
                "step": h.step, "steps": h.steps, "side": side_word(h.side),
            })).collect::<Vec<_>>(),
            "salt": self.salt_hex(),
        })
    }

    pub fn herd_at(&self, step: u64) -> Option<&Herd> {
        self.herds.iter().find(|h| h.covers(step))
    }
}

pub fn side_word(side: Side) -> &'static str {
    match side {
        Side::Buy => "buy",
        Side::Sell => "sell",
    }
}

/// How many of a pool a tip goes to: `min(|pool|, max(tip_min, round(tip_share × |pool|)))`.
pub fn tip_count(rules: &Rules, pool: usize) -> usize {
    let share = (rules.tip_share * pool as f64).round() as usize;
    pool.min(rules.tip_min.max(share))
}

/// The lottery's key for one account: SHA-256 of the 32 salt bytes, then the UTF-8 bytes of
/// `"<jump id>:<account>"`.
pub fn ticket(salt: &[u8; 32], jump: u32, account: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(salt);
    hasher.update(format!("{jump}:{account}").as_bytes());
    hasher.finalize().into()
}

/// The first `k` of the pool, ordered by ticket: equal chances for everyone in it, fixed by
/// the committed salt.
pub fn draw(salt: &[u8; 32], jump: u32, pool: &[String], k: usize) -> Vec<String> {
    let mut keyed: Vec<([u8; 32], &String)> = pool
        .iter()
        .map(|account| (ticket(salt, jump, account), account))
        .collect();
    keyed.sort();
    keyed.into_iter().take(k).map(|(_, a)| a.clone()).collect()
}

/// A jump's size as the tip says it: the whole percent, one either side. 3.6 % is 3–5 %.
pub fn size_band(pct: f64) -> [i64; 2] {
    let whole = pct.abs().round() as i64;
    [(whole - 1).max(0), whole + 1]
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
