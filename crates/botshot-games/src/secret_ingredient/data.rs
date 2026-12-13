//! Everything made before the reveal (section 2): the dataset, the validation slices and the
//! service path, each from its own `ctx.rng` label, and their digests for the commitment.

use botshot_kit::Rng;
use sha2::{Digest, Sha256};

use super::ingredient::{FEEDS, Ingredient, Path, Tick, letter};
use super::market::{HISTORY, MarketRules, Row, SiMarket, WARMUP_STEPS, to_csv};

/// Unrecorded steps each scratch episode runs first, so the book has settled.
pub const SETTLE_STEPS: u64 = 20;

/// The sizes the settings give.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub data_episodes: u32,
    pub episode_steps: u32,
    pub slices: u32,
    pub slice_steps: u32,
    pub service_steps: u64,
}

/// Runs the market alone along a fresh path for `steps` recorded rows.
pub fn episode(
    ingredient: &Ingredient,
    mut rng: Rng,
    episode: u32,
    steps: u32,
    rules: MarketRules,
) -> Vec<Row> {
    let exchange_seed = rng.next_u64();
    let mut market = SiMarket::new(exchange_seed, rules);
    let mut path = Path::new(ingredient, rng, None);
    for _ in 0..SETTLE_STEPS {
        market.step(&path.next_tick());
    }
    (1..=steps)
        .map(|step| {
            market.step(&path.next_tick());
            market.row(episode, step)
        })
        .collect()
}

/// `si-dataset.csv`'s rows: `data_episodes` episodes of `episode_steps`, episodes from 1.
pub fn dataset(
    ingredient: &Ingredient,
    rng: &Rng,
    layout: &Layout,
    rules: MarketRules,
) -> Vec<Row> {
    let mut rows = Vec::new();
    for e in 1..=layout.data_episodes {
        let mut stream = rng.clone();
        // Each episode draws from its own stream, so episodes do not depend on each other.
        for _ in 0..e {
            stream.next_u64();
        }
        let seed = stream.next_u64();
        rows.extend(episode(
            ingredient,
            Rng::new(seed, "episode"),
            e,
            layout.episode_steps,
            rules,
        ));
    }
    rows
}

/// Validation slice `k`: 16 rows of history, then `slice_steps` rows tasted. The episode column
/// holds `k`.
pub fn slice(
    ingredient: &Ingredient,
    rng: Rng,
    k: u32,
    layout: &Layout,
    rules: MarketRules,
) -> Vec<Row> {
    episode(
        ingredient,
        rng,
        k,
        HISTORY as u32 + layout.slice_steps,
        rules,
    )
}

/// The service path: the warm-up steps, then `service_steps`, the twist from its step.
pub fn service_path(ingredient: &Ingredient, mut rng: Rng, layout: &Layout) -> (u64, Vec<Tick>) {
    let exchange_seed = rng.next_u64();
    let twist_from = ingredient
        .twist
        .as_ref()
        .map(|twist| WARMUP_STEPS + twist.step);
    let mut path = Path::new(ingredient, rng, twist_from);
    let ticks = (0..WARMUP_STEPS + layout.service_steps)
        .map(|_| path.next_tick())
        .collect();
    (exchange_seed, ticks)
}

/// `si-service.csv`: the service path as committed, one row a step (warm-up steps first, from
/// step 1): the feeds and `fair_ret`, at the precision of the dataset.
pub fn service_csv(ticks: &[Tick]) -> Vec<u8> {
    let mut out = String::from("step");
    for i in 0..FEEDS {
        out.push(',');
        out.push(letter(i));
    }
    out.push_str(",fair_ret\n");
    for (i, tick) in ticks.iter().enumerate() {
        out.push_str(&(i + 1).to_string());
        for f in tick.feeds {
            out.push_str(&format!(",{f:.4}"));
        }
        out.push_str(&format!(",{:.6}\n", tick.ret * 100.0));
    }
    out.into_bytes()
}

/// What the settings ask the kitchen to make.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Recipe {
    pub layout: Layout,
    pub structures: usize,
    pub signal: f64,
    pub twist: bool,
    pub rules: MarketRules,
}

/// Everything made before the reveal.
pub struct Pantry {
    pub ingredient: Ingredient,
    pub dataset: Vec<Row>,
    pub slices: Vec<Vec<Row>>,
    /// The service exchange's seed, from the `service` stream.
    pub service_seed: u64,
    /// The warm-up steps, then service.
    pub path: Vec<Tick>,
}

impl Pantry {
    /// Makes it all, each part from its own stream: `rng(label)` is the stage's `ctx.rng`.
    pub fn make(rng: &dyn Fn(&str) -> Rng, recipe: &Recipe) -> Self {
        let layout = recipe.layout;
        let ingredient = Ingredient::draw(
            &mut rng("ingredient"),
            recipe.structures,
            recipe.signal,
            recipe.twist,
            layout.service_steps,
        );
        let dataset = dataset(&ingredient, &rng("data"), &layout, recipe.rules);
        let slices = (1..=layout.slices)
            .map(|k| {
                slice(
                    &ingredient,
                    rng(&format!("validation/{k}")),
                    k,
                    &layout,
                    recipe.rules,
                )
            })
            .collect();
        let (service_seed, path) = service_path(&ingredient, rng("service"), &layout);
        Self {
            ingredient,
            dataset,
            slices,
            service_seed,
            path,
        }
    }

    /// The service as the market alone plays it, no seats: the warm-up rows, then a row a
    /// step. The sweep tastes models on it; a match's own tape differs by what the seats did.
    pub fn quiet_service(&self, rules: MarketRules) -> Vec<Row> {
        let mut market = SiMarket::new(self.service_seed, rules);
        self.path
            .iter()
            .enumerate()
            .map(|(i, tick)| {
                market.step(tick);
                market.row(0, i as u32 + 1)
            })
            .collect()
    }
}

/// Lowercase hex SHA-256.
pub fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The validation slices as one file, `si-validation.csv`.
pub fn validation_csv(slices: &[Vec<Row>]) -> Vec<u8> {
    let rows: Vec<Row> = slices.iter().flatten().copied().collect();
    to_csv(&rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        Layout {
            data_episodes: 2,
            episode_steps: 200,
            slices: 2,
            slice_steps: 100,
            service_steps: 150,
        }
    }

    #[test]
    fn the_data_is_a_function_of_its_streams() {
        let rules = MarketRules { taker_fee_bps: 5 };
        let ing = Ingredient::draw(&mut Rng::new(4, "ingredient"), 3, 1.0, true, 150);
        let a = dataset(&ing, &Rng::new(4, "data"), &layout(), rules);
        let b = dataset(&ing, &Rng::new(4, "data"), &layout(), rules);
        assert_eq!(a.len(), 400);
        assert_eq!(a, b);
        assert_eq!(a[200].episode, 2);
        assert_eq!(a[200].step, 1);
        // Spread and imbalance come from a real book.
        assert!(a.iter().all(|row| row.spread > 0.0 && row.spread < 0.5));
        assert!(a.iter().any(|row| row.imbalance != 0.0));
        let s = slice(&ing, Rng::new(4, "validation/1"), 1, &layout(), rules);
        assert_eq!(s.len(), 116);
        let (_, path) = service_path(&ing, Rng::new(4, "service"), &layout());
        assert_eq!(path.len(), 170);
        let csv = String::from_utf8(service_csv(&path)).unwrap();
        assert_eq!(csv.lines().count(), 171);
    }
}
