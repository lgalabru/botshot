//! The house seats (section 4): five built-in kitchens that train in the host, a thread each,
//! and upload through the same path as a team. Checkpoint `k` is a pure function of the
//! dataset, the recipe and `k`, so a checkpoint is the same file however the threads ran.

use botshot_kit::HouseOption;
use botshot_runner::{Dense, write_mlp};

use super::learn::{self, Table};
use super::market::Row;

/// The forager's widest network.
pub const FORAGER_MAX_WIDTH: usize = 256;
/// The forager's random features.
pub const FORAGER_SEED: u64 = 0xF0_8A6E;

/// Last year's recipe (section 4): the training kit's `rff` recipe, 128 units, on the dataset of
/// ingredient seed `last-year` at the show's sizes, written by
/// `apps/harness/kit/secret_ingredient/chef.py`. It knows the family, not this market.
pub const OLD_RECIPE: &[u8] = include_bytes!("house/old_recipe.onnx");
/// Its SHA-256, so a changed file is noticed.
pub const OLD_RECIPE_DIGEST: &str =
    "36134a8fc33f726c6723cbcb8e3281d6a2c8a0f04eac5eed06739269613f6662";

/// The rows at the end of a pit tape a retrain weights more, and by how much: the last hundred
/// steps or the last quarter of the tape, whichever is longer, ten times. At a quarter weighted
/// five times the retrain still mostly learned the market before the twist, and in the demo a
/// stop after it paid 9 times in 32.
pub const RETRAIN_TAIL_ROWS: usize = 100;
pub const RETRAIN_TAIL_SHARE: f64 = 0.25;
pub const RETRAIN_WEIGHT: f64 = 10.0;

/// How many rows at the end of a tape of `rows` a retrain weights.
pub fn retrain_tail(rows: usize) -> usize {
    RETRAIN_TAIL_ROWS.max((rows as f64 * RETRAIN_TAIL_SHARE) as usize)
}

/// The sous-chef's retrain in a pit stop: the forager's network on the dataset, refitted to
/// the tape so far, its tail ([`retrain_tail`]) weighted ten times.
pub fn retrain(data: &Table, tape: &[Row], width: usize) -> Vec<Dense> {
    let rows: Vec<Row> = tape.iter().map(|r| Row { episode: 0, ..*r }).collect();
    let tail = retrain_tail(rows.len());
    let tape_table = learn::table(&rows, Some((tail, RETRAIN_WEIGHT)));
    learn::adapt(data, &tape_table, width, FORAGER_SEED)
}

/// A built-in seat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct House {
    pub id: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    pub urgency: f32,
}

pub(crate) const HOUSES: [House; 5] = [
    House {
        id: "line_cook",
        label: "Line cook",
        description: "A straight line through the 22 market inputs, refitted every tasting on more of the dataset: quick, then flat.",
        urgency: 0.5,
    },
    House {
        id: "forager",
        label: "Forager",
        description: "Random tanh features and a ridge readout, wider every fourth tasting: slow, then better.",
        urgency: 0.5,
    },
    House {
        id: "taster",
        label: "Taster",
        description: "Draws eight tanh units a tasting and keeps those that fit held-out episodes better: grows in steps.",
        urgency: 0.6,
    },
    House {
        id: "old_recipe",
        label: "Last year's recipe",
        description: "A network trained on last year's ingredient, uploaded once at the start. It knows the family, not this market.",
        urgency: 0.5,
    },
    House {
        id: "sous_chef",
        label: "Sous-chef",
        description: "The forager's recipe; in the pit window, when its profit falls 150 over a tenth of service, it stops and retrains on the tape.",
        urgency: 0.5,
    },
];

pub(crate) fn house(id: &str) -> Option<&'static House> {
    HOUSES.iter().find(|h| h.id == id)
}

pub(crate) fn options() -> Vec<HouseOption> {
    HOUSES
        .iter()
        .map(|h| HouseOption {
            id: h.id.into(),
            label: h.label.into(),
            description: h.description.into(),
        })
        .collect()
}

/// The forager's width at its checkpoint for tasting boundary `k` of `tastings`: 32 × 2^⌊4(k+1)/K⌋,
/// at most [`FORAGER_MAX_WIDTH`].
pub(crate) fn forager_width(k: u32, tastings: u32) -> usize {
    let doublings = (4 * (k + 1) / tastings.max(1)).min(8);
    (32usize << doublings).min(FORAGER_MAX_WIDTH)
}

/// The tasting boundaries at which a house seat submits, 0 being training's start: the line cook
/// and the taster at every one before the buzzer, the forager and sous-chef at every fourth,
/// last year's recipe at the start only.
pub(crate) fn boundaries(id: &str, tastings: u32) -> Vec<u32> {
    match id {
        "line_cook" | "taster" => (0..tastings).collect(),
        "forager" | "sous_chef" => (0..tastings).filter(|k| k % 4 == 0).collect(),
        _ => vec![0],
    }
}

/// Writes `layers` as a file, narrowing a network by halves until it fits nine tenths of `cap`.
fn fitted(
    mut make: impl FnMut(usize) -> Vec<Dense>,
    width: usize,
    urgency: f32,
    cap: u64,
) -> (Vec<u8>, usize) {
    let mut width = width;
    loop {
        let bytes = write_mlp(&make(width), urgency);
        if bytes.len() as u64 * 10 <= cap * 9 || width <= 8 {
            return (bytes, width);
        }
        width /= 2;
    }
}

/// Trains a house seat's checkpoints in order, handing each to `out` with its boundary as soon
/// as it is made. Stops early when `out` says nobody is listening.
pub(crate) fn train(
    id: &str,
    rows: &[Row],
    tastings: u32,
    cap: u64,
    out: &mut dyn FnMut(u32, Vec<u8>, usize) -> bool,
) {
    let Some(house) = house(id) else { return };
    let urgency = house.urgency;
    match id {
        "line_cook" => {
            for k in boundaries(id, tastings) {
                // Checkpoint k+1 sees min(1, 4(k+1)/K) of the rows.
                let share = (4.0 * f64::from(k + 1) / f64::from(tastings.max(1))).min(1.0);
                let n =
                    ((rows.len() as f64 * share) as usize).clamp(learn::HORIZON + 2, rows.len());
                let layers = learn::linear(&learn::table(&rows[..n], None));
                if !out(k, write_mlp(&layers, urgency), 0) {
                    return;
                }
            }
        }
        "forager" | "sous_chef" => {
            let data = learn::table(rows, None);
            for k in boundaries(id, tastings) {
                let (bytes, width) = fitted(
                    |w| learn::rff(&data, w, FORAGER_SEED),
                    forager_width(k, tastings),
                    urgency,
                    cap,
                );
                if !out(k, bytes, width) {
                    return;
                }
            }
        }
        "taster" => {
            let data = learn::table(rows, None);
            let rounds = learn::select(&data, tastings as usize, FORAGER_SEED ^ 0x7A57E);
            for (k, units) in boundaries(id, tastings).into_iter().zip(rounds) {
                let layers = learn::selected(&data, &units);
                if !out(k, write_mlp(&layers, urgency), units.len()) {
                    return;
                }
            }
        }
        _ => {
            let _ = out(0, old_recipe_file(), 0);
        }
    }
}

/// The sous-chef's stop upload: the retrain on the tape so far, at the width it was running,
/// fitted to the cap like its checkpoints.
pub(crate) fn stop_upload(rows: &[Row], tape: &[Row], width: usize, cap: u64) -> Vec<u8> {
    let data = learn::table(rows, None);
    let urgency = house("sous_chef").map_or(0.5, |h| h.urgency);
    fitted(|w| retrain(&data, tape, w), width.max(22), urgency, cap).0
}

/// Last year's recipe as a file.
pub(crate) fn old_recipe_file() -> Vec<u8> {
    OLD_RECIPE.to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_years_recipe_is_the_kits_file_and_fits_every_preset() {
        assert_eq!(super::super::data::digest(OLD_RECIPE), OLD_RECIPE_DIGEST);
        // quick_test's cap is the smallest of the presets'.
        assert!(OLD_RECIPE.len() <= 32_768, "{} bytes", OLD_RECIPE.len());
        let shape = botshot_runner::describe(OLD_RECIPE).expect("an ONNX file");
        assert_eq!(shape.depth, 2);
        assert!(!shape.stateful);
    }
}
