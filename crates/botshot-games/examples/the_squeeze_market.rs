//! The Squeeze's market, offline: the training dump the house ladders are fitted to, and the
//! sweep that says whether size matters (`docs/games/the-squeeze.md`, section 4).
//!
//! ```text
//! cargo run --release -p botshot-games --example the_squeeze_market -- dump --seeds 1-40 --steps 6000 --out <dir>
//! cargo run --release -p botshot-games --example the_squeeze_market -- sweep --ladders <dir> --seeds 1-20
//! ```
//!
//! `dump` writes `observations.bin`: little-endian float32 rows of the 24 observation values,
//! then the next 48 one-step log returns of the mark in percent. No seat trades; indexes 19 to
//! 23 are seeded uniform draws. `sweep` runs every rung of every ladder in `<dir>` beside a flat
//! seat for one show ring per seed and prints the mean and deviation of ring score.
//!
//! The dump and the sweep draw their markets from different streams of the same seed numbers,
//! so the sweep judges the ladders on markets they were not fitted to.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use botshot_games::the_squeeze::market::{
    self, LAGS, MarketRules, OBS_LEN, SeatView, SqMarket, UNITS, WARMUP_STEPS,
};
use botshot_kit::Rng;
use botshot_proto::policy::{TraderAction, TraderPolicy};

/// The show preset's ring and money, which the sweep plays.
const RING_STEPS: u64 = 600;
const START_EQUITY: i64 = 10_000;
const MAX_POSITION: i64 = 400;
const MIN_EXPOSURE: f64 = 0.1;
const IDLE_FEE: i64 = 400;
const TAKER_FEE_BPS: i64 = 5;
/// The returns after each row the dump writes, for the teachers' horizons.
const AHEAD: usize = 48;
const LADDERS: [&str; 5] = ["trend", "echo", "whisper", "full", "scalper"];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(mode) = args.first() else {
        usage();
    };
    let flag = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let seeds = parse_seeds(&flag("--seeds").unwrap_or_else(|| "1-20".into()));
    let signal: f64 = flag("--signal").map_or(1.0, |s| s.parse().expect("--signal is a number"));
    match mode.as_str() {
        "dump" => {
            let steps: u64 = flag("--steps").map_or(6000, |s| s.parse().expect("--steps"));
            let out = PathBuf::from(flag("--out").unwrap_or_else(|| usage()));
            dump(&seeds, steps, signal, &out);
        }
        "sweep" => {
            let dir = PathBuf::from(flag("--ladders").unwrap_or_else(|| usage()));
            let only = flag("--ladder");
            sweep(&dir, &seeds, signal, only.as_deref());
        }
        _ => usage(),
    }
}

fn usage() -> ! {
    eprintln!(
        "usage: the_squeeze_market dump --seeds 1-40 --steps 6000 --out <dir> [--signal 1.0]\n       \
         the_squeeze_market sweep --ladders <dir> --seeds 1-20 [--signal 1.0] [--ladder full]"
    );
    std::process::exit(2);
}

fn parse_seeds(text: &str) -> Vec<u64> {
    let mut out = Vec::new();
    for part in text.split(',') {
        match part.split_once('-') {
            Some((a, b)) => out.extend(a.parse::<u64>().unwrap()..=b.parse::<u64>().unwrap()),
            None => out.push(part.parse().unwrap()),
        }
    }
    out
}

/// A market for `seed`, drawn from the stream `purpose` so the dump and the sweep differ.
fn market_for(seed: u64, purpose: &str, steps: u64, signal: f64) -> SqMarket {
    let exchange = Rng::new(seed, &format!("{purpose}/exchange")).next_u64();
    let episodes = Rng::new(seed, &format!("{purpose}/market")).next_u64();
    SqMarket::new(
        exchange,
        MarketRules {
            taker_fee_bps: TAKER_FEE_BPS,
        },
        market::draw(episodes, steps, signal),
    )
}

fn dump(seeds: &[u64], steps: u64, signal: f64, out: &Path) {
    std::fs::create_dir_all(out).expect("the output directory can be made");
    let path = out.join("observations.bin");
    let file = std::fs::File::create(&path).expect("observations.bin can be written");
    let mut file = std::io::BufWriter::new(file);
    let mut rows = 0u64;
    for &seed in seeds {
        let total = WARMUP_STEPS + steps + AHEAD as u64;
        let mut m = market_for(seed, "dump", total, signal);
        let mut draws = Rng::new(seed, "dump/account");
        for _ in 0..WARMUP_STEPS {
            m.place_flow();
            m.step();
        }
        let mut observations: Vec<[f32; OBS_LEN]> = Vec::new();
        let mut returns: Vec<f32> = Vec::new();
        for t in 0..steps + AHEAD as u64 {
            let mut obs = [0.0f32; OBS_LEN];
            obs[0] = ((RING_STEPS - t % RING_STEPS) as f64 / RING_STEPS as f64) as f32;
            m.market_part(&mut obs);
            obs[19] = draws.range(-1.0, 1.0) as f32;
            obs[20] = draws.range(0.8, 1.2) as f32;
            obs[21] = draws.range(0.0, 0.4) as f32;
            obs[22] = draws.range(-0.1, 0.1) as f32;
            obs[23] = if draws.chance(0.5) { 1.0 } else { 0.0 };
            observations.push(obs);
            m.place_flow();
            m.step();
            returns.push(m.returns().next().unwrap_or(0.0));
        }
        for t in 0..steps as usize {
            for v in observations[t] {
                file.write_all(&v.to_le_bytes()).unwrap();
            }
            for r in &returns[t..t + AHEAD] {
                file.write_all(&r.to_le_bytes()).unwrap();
            }
            rows += 1;
        }
    }
    file.flush().unwrap();
    println!(
        "{rows} rows of {} float32 ({} observation values, {AHEAD} returns ahead, {LAGS} lags) in {}",
        OBS_LEN + AHEAD,
        OBS_LEN,
        path.display()
    );
}

/// One seat that keeps its last action when a call gives none, as the stage does.
struct Seat {
    account: botshot_exchange::AccountId,
    policy: Option<Box<dyn TraderPolicy>>,
    action: TraderAction,
    working: Option<botshot_exchange::OrderId>,
    idle_charged: bool,
}

/// One show ring for one rung beside a flat seat: (rung's ring score, flat seat's), in credits.
fn ring(seed: u64, signal: f64, bytes: &[u8]) -> (f64, f64) {
    let mut m = market_for(seed, "sweep", WARMUP_STEPS + RING_STEPS, signal);
    let mut seats = Vec::new();
    for policy in [Some(bytes), None] {
        let account = m.open_seat(START_EQUITY, MAX_POSITION);
        let policy = policy.map(|bytes| {
            Box::new(botshot_runner::load(bytes, Duration::from_secs(1)).expect("the rung loads"))
                as Box<dyn TraderPolicy>
        });
        seats.push(Seat {
            account,
            policy,
            action: TraderAction {
                target: 0.0,
                urgency: 0.5,
            },
            working: None,
            idle_charged: false,
        });
    }
    for _ in 0..WARMUP_STEPS {
        m.place_flow();
        m.step();
    }
    let e0: Vec<i128> = seats.iter().map(|s| m.equity_units(s.account)).collect();
    let fee_step = i128::from(IDLE_FEE) * UNITS / i128::from(RING_STEPS as i64);
    let fee_last = i128::from(IDLE_FEE) * UNITS - fee_step * (RING_STEPS as i128 - 1);
    let flat_below = MIN_EXPOSURE * MAX_POSITION as f64;
    for t in 0..RING_STEPS {
        for (i, seat) in seats.iter_mut().enumerate() {
            let Some(policy) = seat.policy.as_mut() else {
                continue;
            };
            let view = SeatView {
                time_left: (RING_STEPS - t) as f64 / RING_STEPS as f64,
                e0: e0[i],
                max_position: MAX_POSITION,
                idle_charged: seat.idle_charged,
            };
            let obs = m.observe(seat.account, &view);
            if let Ok(action) = policy.decide(&obs) {
                seat.action = action;
            }
            let (target, urgency) = (seat.action.target, seat.action.urgency);
            let mut working = seat.working.take();
            m.work(seat.account, &mut working, target, urgency, MAX_POSITION);
            seat.working = working;
        }
        m.place_flow();
        m.step();
        let fee = if t + 1 == RING_STEPS {
            fee_last
        } else {
            fee_step
        };
        for seat in &mut seats {
            seat.idle_charged = (m.position(seat.account).abs() as f64) < flat_below;
            if seat.idle_charged {
                m.charge_idle(seat.account, fee);
            }
        }
    }
    let score = |i: usize| (m.equity_units(seats[i].account) - e0[i]) as f64 / UNITS as f64;
    (score(0), score(1))
}

fn mean_sd(xs: &[f64]) -> (f64, f64) {
    let n = xs.len() as f64;
    let mean = xs.iter().sum::<f64>() / n;
    let var = xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0).max(1.0);
    (mean, var.sqrt())
}

/// One ladder's sweep: its name, each rung's ring scores, and the flat seat's.
type LadderRun = (String, Vec<(u64, Vec<f64>)>, Vec<f64>);

fn sweep(dir: &Path, seeds: &[u64], signal: f64, only: Option<&str>) {
    let ladders: Vec<&str> = LADDERS
        .iter()
        .copied()
        .filter(|l| only.is_none_or(|o| o == *l))
        .collect();
    let results: Vec<LadderRun> = std::thread::scope(|scope| {
        let handles: Vec<_> = ladders
            .iter()
            .map(|ladder| {
                scope.spawn(move || {
                    let mut rungs = Vec::new();
                    let mut flat = Vec::new();
                    for k in 1..=7 {
                        let path = dir.join(ladder).join(format!("r{k}.onnx"));
                        let bytes = std::fs::read(&path)
                            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                        let mut scores = Vec::new();
                        for &seed in seeds {
                            let (score, idle) = ring(seed, signal, &bytes);
                            scores.push(score);
                            flat.push(idle);
                        }
                        rungs.push((bytes.len() as u64, scores));
                    }
                    (ladder.to_string(), rungs, flat)
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    println!(
        "Ring score in credits, mean ± deviation over {} seeds (signal {signal}):\n",
        seeds.len()
    );
    println!("| Ladder | r1 | r2 | r3 | r4 | r5 | r6 | r7 | r1 / r7 | r7 / r1 |");
    println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
    let mut flat_all = Vec::new();
    for (ladder, rungs, flat) in &results {
        let means: Vec<f64> = rungs.iter().map(|(_, s)| mean_sd(s).0).collect();
        let cells: Vec<String> = rungs
            .iter()
            .map(|(_, s)| {
                let (m, sd) = mean_sd(s);
                format!("{m:.0} ± {sd:.0}")
            })
            .collect();
        println!(
            "| `{ladder}` | {} | {:.2} | {:.2} |",
            cells.join(" | "),
            means[0] / means[6],
            means[6] / means[0]
        );
        flat_all.extend(flat);
    }
    let (m, sd) = mean_sd(&flat_all);
    println!("| flat seat | {m:.0} ± {sd:.0} | | | | | | | | |");
    if let Some((_, rungs, _)) = results.first() {
        let sizes: Vec<String> = rungs.iter().map(|(b, _)| b.to_string()).collect();
        println!("\nBytes, first ladder: {}", sizes.join(", "));
    }
}
