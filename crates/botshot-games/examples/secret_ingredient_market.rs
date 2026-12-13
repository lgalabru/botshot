//! Secret Ingredient's market, offline (`docs/games/secret-ingredient.md`, section 4).
//!
//! ```text
//! cargo run --release -p botshot-games --example secret_ingredient_market -- dump --seed 7 --out <dir> [--preset show] [--hidden]
//! cargo run --release -p botshot-games --example secret_ingredient_market -- sweep --seeds 1-40 [--signal 1.0]
//! cargo run --release -p botshot-games --example secret_ingredient_market -- taste --model <file> --data <csv>
//! cargo run --release -p botshot-games --example secret_ingredient_market -- pits --seeds 1-40 [--preset demo]
//! ```
//!
//! `dump` writes a reveal's files for a seed as a match makes them: `si-card.json` and
//! `si-dataset.csv`; with `--hidden`, also what a match publishes only at the end,
//! `si-validation.csv` and `si-service.csv`, and `si-service-tape.csv`, the service as the market
//! alone plays it. A text seed (`--seed last-year`) is read the way a match's seed setting is.
//!
//! `sweep` runs section 2's skill checks on the show's sizes, a seed at a time on every core:
//! the house's recipes trained on the dataset, tasted on the validation slices and paper-traded
//! on the quiet service with the idle fee, before and after the twist, and a retrain on the pit
//! tape after it.
//!
//! `pits` asks whether a pit stop pays, on a preset's sizes (the demo's by default): the forager's
//! recipe at 128 units paper-trades the quiet service with the idle fee, left alone, or stopped
//! at half of service, or at the window's opening, flat for the few steps a team needs to
//! retrain and come back, then running the sous-chef's retrain on the tape so far.
//!
//! `taste` paper-trades a model file on each episode of a tape as a tasting does (the first 16
//! rows of each only observed) and prints the profits and val as JSON, the same JSON as the
//! training kit's `chef.py taste`, so the two can be compared.

use std::path::PathBuf;
use std::sync::Mutex;

use botshot_games::secret_ingredient::data::{
    Layout, Pantry, Recipe, digest, service_csv, validation_csv,
};
use botshot_games::secret_ingredient::ingredient::Structure;
use botshot_games::secret_ingredient::learn::{self, predict, table};
use botshot_games::secret_ingredient::market::{
    Account, HISTORY, MarketRules, Row, WARMUP_STEPS, observe, parse_csv, to_csv,
};
use botshot_games::secret_ingredient::taste::{Paper, desired, taste};
use botshot_games::secret_ingredient::{card, house, seed_from_text};
use botshot_kit::Rng;
use botshot_proto::policy::TraderPolicy;
use botshot_runner::Dense;
use serde_json::json;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("dump") => dump(&args),
        Some("sweep") => sweep(&args),
        Some("taste") => taste_file(&args),
        Some("pits") => pits(&args),
        _ => {
            eprintln!(
                "usage: secret_ingredient_market dump --seed <s> --out <dir> [--preset p] [--hidden] | sweep --seeds 1-40 [--signal 1.0] | taste --model <file> --data <csv>"
            );
            std::process::exit(2);
        }
    }
}

/// The show's sizes, or a preset's.
fn recipe(preset: &str, signal: Option<f64>) -> Recipe {
    let (layout, structures, s) = match preset {
        "demo" => (
            Layout {
                data_episodes: 8,
                episode_steps: 1000,
                slices: 9,
                slice_steps: 300,
                service_steps: 720,
            },
            3,
            1.2,
        ),
        "quick_test" => (
            Layout {
                data_episodes: 2,
                episode_steps: 400,
                slices: 6,
                slice_steps: 150,
                service_steps: 180,
            },
            2,
            1.5,
        ),
        _ => (
            Layout {
                data_episodes: 24,
                episode_steps: 2000,
                slices: 40,
                slice_steps: 400,
                service_steps: 2100,
            },
            3,
            1.0,
        ),
    };
    Recipe {
        layout,
        structures,
        signal: signal.unwrap_or(s),
        twist: true,
        rules: MarketRules { taker_fee_bps: 3 },
    }
}

fn dump(args: &[String]) {
    let seed_text = arg(args, "--seed").unwrap_or_else(|| "1".into());
    let out = PathBuf::from(arg(args, "--out").expect("--out <dir>"));
    let preset = arg(args, "--preset").unwrap_or_else(|| "show".into());
    let recipe = recipe(
        &preset,
        arg(args, "--signal").map(|s| s.parse().expect("a number")),
    );
    let seed = seed_from_text(&seed_text);
    let pantry = Pantry::make(&|label| Rng::new(seed, label), &recipe);
    std::fs::create_dir_all(&out).expect("the output directory");
    let dataset = to_csv(&pantry.dataset);
    let files = vec![(
        "si-dataset.csv".to_string(),
        dataset.len(),
        digest(&dataset),
    )];
    let card = card(&pantry.ingredient, &recipe, "", &files);
    std::fs::write(
        out.join("si-card.json"),
        serde_json::to_vec_pretty(&card).unwrap(),
    )
    .unwrap();
    std::fs::write(out.join("si-dataset.csv"), &dataset).unwrap();
    if args.iter().any(|a| a == "--hidden") {
        std::fs::write(
            out.join("si-validation.csv"),
            validation_csv(&pantry.slices),
        )
        .unwrap();
        std::fs::write(out.join("si-service.csv"), service_csv(&pantry.path)).unwrap();
        std::fs::write(
            out.join("si-service-tape.csv"),
            to_csv(&pantry.quiet_service(recipe.rules)),
        )
        .unwrap();
        std::fs::write(
            out.join("si-ingredient.json"),
            serde_json::to_vec_pretty(&json!({
                "ingredient": pantry.ingredient.to_json(),
                "twist": pantry.ingredient.twist.as_ref().map(|t| t.to_json()),
                "sentence": pantry.ingredient.sentence(),
            }))
            .unwrap(),
        )
        .unwrap();
    }
    eprintln!(
        "{} rows, {} slices, {} service steps → {}",
        pantry.dataset.len(),
        pantry.slices.len(),
        recipe.layout.service_steps,
        out.display()
    );
}

fn taste_file(args: &[String]) {
    let model =
        std::fs::read(arg(args, "--model").expect("--model <file>")).expect("the model file");
    let text =
        std::fs::read_to_string(arg(args, "--data").expect("--data <csv>")).expect("the tape");
    let rows = parse_csv(&text).expect("a tape in the dataset's columns");
    let mut policy = botshot_runner::load(&model, std::time::Duration::from_secs(2))
        .expect("an si/1 model file");
    let mut slices = Vec::new();
    let mut profits = Vec::new();
    let mut start = 0;
    while start < rows.len() {
        let end = rows[start..]
            .iter()
            .position(|r| r.episode != rows[start].episode)
            .map_or(rows.len(), |n| start + n);
        TraderPolicy::reset(&mut policy);
        let tasted = taste(
            &mut |obs| {
                let obs: &[f32; 24] = obs.try_into().ok()?;
                policy.decide(obs).ok().map(|a| a.target)
            },
            &rows[start..end],
            HISTORY,
            paper_rules(),
        );
        profits.push(tasted.profit);
        slices.push(
            json!({"episode": rows[start].episode, "profit": tasted.profit,
                           "trades": tasted.trades, "turnover": tasted.turnover}),
        );
        start = end;
    }
    println!(
        "{}",
        json!({"slices": slices, "val": botshot_games::secret_ingredient::taste::val(&profits)})
    );
}

/// What one seat earned on part of a tape.
#[derive(Debug, Clone, Copy, Default)]
struct Run {
    profit: f64,
    steps: u64,
}

impl Run {
    fn per_step(&self) -> f64 {
        self.profit / self.steps.max(1) as f64
    }
}

fn paper_rules() -> Paper {
    Paper {
        max_position: 400,
        start_equity: 10_000.0,
        taker_fee_bps: 3,
    }
}
/// The idle fee per step at the show's 1-second steps: 40 credits a minute.
const IDLE_PER_STEP: f64 = 40.0 / 60.0;
const MIN_EXPOSURE: f64 = 0.1;

/// A model the sweep trades: the house's networks in f64, or a file through the runner.
enum Cook<'a> {
    Layers(&'a [Dense]),
    File(&'a [u8]),
}

/// Paper-trades `model` on service rows `from..to` (indexes into `rows`, the whole tape), with
/// the idle fee. `None` trades nothing.
fn paper(model: Option<Cook>, rows: &[Row], from: usize, to: usize, total: usize) -> Run {
    let mut file = match &model {
        Some(Cook::File(bytes)) => Some(
            botshot_runner::load(bytes, std::time::Duration::from_secs(2)).expect("a model file"),
        ),
        _ => None,
    };
    let fee = paper_rules().taker_fee_bps as f64 / 10_000.0;
    let (mut pos, mut equity) = (0i64, paper_rules().start_equity);
    let start = equity;
    for t in from..to.min(rows.len() - 1) {
        if model.is_some() {
            let account = Account {
                time_left: 1.0 - (t - WARMUP_STEPS as usize) as f64 / total as f64,
                position: pos as f64 / paper_rules().max_position as f64,
                equity: equity / paper_rules().start_equity,
            };
            let obs = observe(rows, t, account);
            let target = match (&model, file.as_mut()) {
                (Some(Cook::Layers(layers)), _) => predict(layers, &obs),
                (_, Some(policy)) => policy.decide(&obs).map_or(0.0, |a| a.target),
                _ => 0.0,
            };
            let want = desired(target, paper_rules().max_position);
            let change = (want - pos).abs();
            equity -= change as f64 * rows[t].mark * (rows[t].spread / 200.0 + fee);
            pos = want;
        }
        equity += pos as f64 * (rows[t + 1].mark - rows[t].mark);
        if (pos.abs() as f64) < MIN_EXPOSURE * paper_rules().max_position as f64 {
            equity -= IDLE_PER_STEP;
        }
    }
    Run {
        profit: equity - start,
        steps: (to.min(rows.len() - 1) - from) as u64,
    }
}

fn val(layers: &[Dense], slices: &[Vec<Row>]) -> f64 {
    let total: f64 = slices
        .iter()
        .map(|rows| {
            taste(
                &mut |obs| Some(predict(layers, obs)),
                rows,
                HISTORY,
                paper_rules(),
            )
            .profit
        })
        .sum();
    total / slices.len() as f64
}

struct SeedResult {
    seed: u64,
    kinds: String,
    twist: String,
    nonlinear: bool,
    val_line: f64,
    val_forager: f64,
    old: Run,
    flat: Run,
    before: Run,
    after: Run,
    line_before: Run,
    stale_rest: Run,
    retrained_rest: Run,
}

fn one_seed(seed: u64, recipe: &Recipe) -> SeedResult {
    let pantry = Pantry::make(&|label| Rng::new(seed, label), recipe);
    let data = table(&pantry.dataset, None);
    let line = learn::linear(&data);
    let forager = learn::rff(&data, house::FORAGER_MAX_WIDTH, house::FORAGER_SEED);
    let tape = pantry.quiet_service(recipe.rules);
    let steps = recipe.layout.service_steps as usize;
    let w = WARMUP_STEPS as usize;
    let b = pantry
        .ingredient
        .twist
        .as_ref()
        .map_or(steps, |t| t.step as usize);
    let end = w + steps;
    let twist_at = w + b;
    // The stop: soon after the twist, as a team watching the board might, within the window.
    let stop = (twist_at + steps * 20 / 100).min(w + steps * 75 / 100);
    let pit = 240usize;
    let back = (stop + pit).min(end);
    let retrained = house::retrain(&data, &tape[..stop], house::FORAGER_MAX_WIDTH);
    let kinds: Vec<&str> = pantry
        .ingredient
        .structures
        .iter()
        .map(Structure::kind)
        .collect();
    SeedResult {
        seed,
        kinds: kinds.join("+"),
        twist: pantry
            .ingredient
            .twist
            .as_ref()
            .map_or("none".into(), |t| format!("{}@{}", t.kind.as_str(), t.step)),
        nonlinear: kinds.iter().any(|k| *k == "pair" || *k == "regime"),
        val_line: val(&line, &pantry.slices),
        val_forager: val(&forager, &pantry.slices),
        old: paper(Some(Cook::File(house::OLD_RECIPE)), &tape, w, end, steps),
        flat: paper(None, &tape, w, end, steps),
        before: paper(Some(Cook::Layers(&forager)), &tape, w, twist_at, steps),
        after: paper(Some(Cook::Layers(&forager)), &tape, twist_at, end, steps),
        line_before: paper(Some(Cook::Layers(&line)), &tape, w, twist_at, steps),
        stale_rest: paper(Some(Cook::Layers(&forager)), &tape, back, end, steps),
        retrained_rest: paper(Some(Cook::Layers(&retrained)), &tape, back, end, steps),
    }
}

/// Paper-trades a plan on service rows `from..to`: each part a model, or `None` for flat (the
/// position closed at the part's first step, as a pit stop flattens), with the idle fee.
fn paper_plan(parts: &[(Option<&[Dense]>, usize, usize)], rows: &[Row], total: usize) -> f64 {
    let fee = paper_rules().taker_fee_bps as f64 / 10_000.0;
    let (mut pos, mut equity) = (0i64, paper_rules().start_equity);
    let start = equity;
    for &(model, from, to) in parts {
        for t in from..to.min(rows.len() - 1) {
            let want = match model {
                Some(layers) => {
                    let account = Account {
                        time_left: 1.0 - (t - WARMUP_STEPS as usize) as f64 / total as f64,
                        position: pos as f64 / paper_rules().max_position as f64,
                        equity: equity / paper_rules().start_equity,
                    };
                    desired(
                        predict(layers, &observe(rows, t, account)),
                        paper_rules().max_position,
                    )
                }
                None => 0,
            };
            let change = (want - pos).abs();
            equity -= change as f64 * rows[t].mark * (rows[t].spread / 200.0 + fee);
            pos = want;
            equity += pos as f64 * (rows[t + 1].mark - rows[t].mark);
            if (pos.abs() as f64) < MIN_EXPOSURE * paper_rules().max_position as f64 {
                equity -= IDLE_PER_STEP;
            }
        }
    }
    equity - start
}

/// Steps a team is out in a stop it ends with `pit_return`: the tape fetched, a retrain, an
/// upload and its check, at a demo's four steps a second.
const STOP_STEPS: usize = 12;

struct PitResult {
    seed: u64,
    twist: String,
    twist_step: usize,
    stay: f64,
    half: f64,
    open: f64,
}

fn pit_seed(seed: u64, recipe: &Recipe, window_open: f64) -> PitResult {
    let pantry = Pantry::make(&|label| Rng::new(seed, label), recipe);
    let data = table(&pantry.dataset, None);
    let width = 128;
    let model = learn::rff(&data, width, house::FORAGER_SEED);
    let tape = pantry.quiet_service(recipe.rules);
    let steps = recipe.layout.service_steps as usize;
    let w = WARMUP_STEPS as usize;
    let end = w + steps;
    let stop_at = |at: usize| -> f64 {
        let retrained = house::retrain(&data, &tape[..at], width);
        let back = (at + STOP_STEPS).min(end);
        paper_plan(
            &[
                (Some(&model), w, at),
                (None, at, back),
                (Some(&retrained), back, end),
            ],
            &tape,
            steps,
        )
    };
    let twist_step = pantry.ingredient.twist.as_ref().map_or(steps, |t| t.step as usize);
    if std::env::var("SI_DEBUG").ok().and_then(|v| v.parse::<u64>().ok()) == Some(seed) {
        let at = w + steps / 2;
        let retrained = house::retrain(&data, &tape[..at], width);
        let oracle = house::retrain(&data, &tape[w + twist_step..at], width);
        let lin_tape = learn::linear(&table(&tape[w + twist_step..at].iter().map(|r| Row { episode: 0, ..*r }).collect::<Vec<_>>(), None));
        let corr = |layers: &[Dense], from: usize, to: usize| {
            let (mut xs, mut ys) = (Vec::new(), Vec::new());
            for t in from..to.min(tape.len() - 5) {
                let a = Account { time_left: 0.5, position: 0.0, equity: 1.0 };
                xs.push(predict(layers, &observe(&tape, t, a)));
                ys.push((1..=4).map(|h| tape[t + h].fair_ret).sum::<f64>());
            }
            let n = xs.len() as f64;
            let (mx, my) = (xs.iter().sum::<f64>() / n, ys.iter().sum::<f64>() / n);
            let c: f64 = xs.iter().zip(&ys).map(|(x, y)| (x - mx) * (y - my)).sum();
            let vx: f64 = xs.iter().map(|x| (x - mx).powi(2)).sum();
            let vy: f64 = ys.iter().map(|y| (y - my).powi(2)).sum();
            c / (vx * vy).sqrt()
        };
        println!("{:?}", pantry.ingredient.to_json());
        for (name, l) in [("stale", &model), ("retrained", &retrained), ("oracle", &oracle), ("linear on post-twist", &lin_tape)] {
            println!("{name}: before the twist {:+.3}, twist to stop {:+.3}, after the stop {:+.3}", corr(l, w, w + twist_step), corr(l, w + twist_step, at), corr(l, at, end));
        }
    }
    PitResult {
        seed,
        twist: pantry
            .ingredient
            .twist
            .as_ref()
            .map_or("none".into(), |t| format!("{}@{}", t.kind.as_str(), t.step)),
        twist_step,
        stay: paper_plan(&[(Some(&model), w, end)], &tape, steps),
        half: if std::env::var("SI_ORACLE").is_ok() && twist_step < steps / 2 {
            let at = w + steps / 2;
            let retrained = house::retrain(&data, &tape[w + twist_step..at], width);
            let back = (at + STOP_STEPS).min(end);
            paper_plan(&[(Some(&model), w, at), (None, at, back), (Some(&retrained), back, end)], &tape, steps)
        } else if std::env::var("SI_NOSTOP").is_ok() {
            let at = w + steps / 2;
            let back = (at + STOP_STEPS).min(end);
            paper_plan(&[(Some(&model), w, at), (None, at, back), (Some(&model), back, end)], &tape, steps)
        } else {
            stop_at(w + steps / 2)
        },
        open: stop_at(w + (window_open * steps as f64).ceil() as usize),
    }
}

fn pits(args: &[String]) {
    let range = arg(args, "--seeds").unwrap_or_else(|| "1-40".into());
    let (lo, hi) = range
        .split_once('-')
        .map(|(a, b)| (a.parse::<u64>().unwrap(), b.parse::<u64>().unwrap()))
        .expect("--seeds a-b");
    let recipe = recipe(&arg(args, "--preset").unwrap_or_else(|| "demo".into()), None);
    let seeds: Vec<u64> = (lo..=hi).collect();
    let results = Mutex::new(Vec::new());
    let next = Mutex::new(0usize);
    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(12);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let i = {
                        let mut n = next.lock().unwrap();
                        let i = *n;
                        *n += 1;
                        i
                    };
                    let Some(&seed) = seeds.get(i) else { break };
                    let result = pit_seed(seed, &recipe, 0.2);
                    results.lock().unwrap().push(result);
                }
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|r| r.seed);
    let half = recipe.layout.service_steps as usize / 2;
    println!("| seed | twist | never stops | stops at half | stops at the window's opening |");
    println!("| --- | --- | --- | --- | --- |");
    for r in &results {
        println!(
            "| {} | {} | {:+.0} | {:+.0} ({}) | {:+.0} |",
            r.seed,
            r.twist,
            r.stay,
            r.half,
            if r.twist_step < half { "after the twist" } else { "before it" },
            r.open,
        );
    }
    let after: Vec<&PitResult> = results.iter().filter(|r| r.twist_step < half).collect();
    let before: Vec<&PitResult> = results.iter().filter(|r| r.twist_step >= half).collect();
    let paid = after.iter().filter(|r| r.half > r.stay).count();
    let cost_half = before.iter().filter(|r| r.half < r.stay).count();
    let cost_open = results.iter().filter(|r| r.open < r.stay).count();
    let best_stay = results
        .iter()
        .filter(|r| r.stay >= r.half && r.stay >= r.open)
        .count();
    let mean = |xs: &[&PitResult], f: &dyn Fn(&PitResult) -> f64| {
        xs.iter().map(|r| f(r)).sum::<f64>() / xs.len().max(1) as f64
    };
    let all: Vec<&PitResult> = results.iter().collect();
    println!(
        "a stop at half after the twist paid {paid} of {} (mean {:+.0} against staying)",
        after.len(),
        mean(&after, &|r| r.half - r.stay)
    );
    println!(
        "a stop at half before the twist cost {cost_half} of {} (mean {:+.0})",
        before.len(),
        mean(&before, &|r| r.half - r.stay)
    );
    println!(
        "a stop at the window's opening, always before the twist, cost {cost_open} of {} (mean {:+.0})",
        results.len(),
        mean(&all, &|r| r.open - r.stay)
    );
    println!("never stopping was best {best_stay} of {}", results.len());
}

fn sweep(args: &[String]) {
    let range = arg(args, "--seeds").unwrap_or_else(|| "1-40".into());
    let (lo, hi) = range
        .split_once('-')
        .map(|(a, b)| (a.parse::<u64>().unwrap(), b.parse::<u64>().unwrap()))
        .unwrap_or_else(|| {
            let s = range.parse().unwrap();
            (s, s)
        });
    let signal = arg(args, "--signal").map(|s| s.parse().expect("a number"));
    let recipe = recipe(
        &arg(args, "--preset").unwrap_or_else(|| "show".into()),
        signal.or(Some(1.0)),
    );
    let seeds: Vec<u64> = (lo..=hi).collect();
    let results = Mutex::new(Vec::new());
    let next = Mutex::new(0usize);
    let threads = std::thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(12);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let i = {
                        let mut n = next.lock().unwrap();
                        let i = *n;
                        *n += 1;
                        i
                    };
                    let Some(&seed) = seeds.get(i) else { break };
                    let result = one_seed(seed, &recipe);
                    results.lock().unwrap().push(result);
                }
            });
        }
    });
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|r| r.seed);
    println!(
        "| seed | drawn | twist | val line | val forager | old / flat | before / after a step | rest stale / retrained a step |"
    );
    println!("| --- | --- | --- | --- | --- | --- | --- | --- |");
    for r in &results {
        println!(
            "| {} | {} | {} | {:+.1} | {:+.1} | {:+.0} / {:+.0} | {:+.3} / {:+.3} | {:+.3} / {:+.3} |",
            r.seed,
            r.kinds,
            r.twist,
            r.val_line,
            r.val_forager,
            r.old.profit,
            r.flat.profit,
            r.before.per_step(),
            r.after.per_step(),
            r.stale_rest.per_step(),
            r.retrained_rest.per_step()
        );
    }
    let n = results.len() as f64;
    let nonlinear: Vec<&SeedResult> = results.iter().filter(|r| r.nonlinear).collect();
    let forager_wins = nonlinear
        .iter()
        .filter(|r| r.val_forager > r.val_line)
        .count();
    let forager_service = nonlinear
        .iter()
        .filter(|r| r.before.profit > r.line_before.profit)
        .count();
    let old_below = results
        .iter()
        .filter(|r| r.old.profit < r.flat.profit)
        .count();
    let mean = |f: &dyn Fn(&SeedResult) -> f64| results.iter().map(f).sum::<f64>() / n;
    let before = mean(&|r| r.before.per_step());
    let after = mean(&|r| r.after.per_step());
    let stale = mean(&|r| r.stale_rest.per_step());
    let retrained = mean(&|r| r.retrained_rest.per_step());
    let mut lines = Vec::new();
    lines.push(format!(
        "forager above line_cook where a pair or regime is drawn: {forager_wins} of {} by val, {forager_service} of {} by service before the twist",
        nonlinear.len(),
        nonlinear.len()
    ));
    lines.push(format!(
        "old_recipe below a flat seat (both paying the idle fee): {old_below} of {} ({:.0} %)",
        results.len(),
        100.0 * old_below as f64 / n
    ));
    lines.push(format!(
        "forager's edge a step: {before:+.3} before the twist, {after:+.3} after ({:.0} % kept)",
        100.0 * after / before
    ));
    lines.push(format!(
        "after a pit stop: stale {stale:+.3} a step, retrained on the tape {retrained:+.3}: {:.0} % of the lost edge won back",
        100.0 * (retrained - stale) / (before - stale)
    ));
    for line in &lines {
        println!("{line}");
    }
}
