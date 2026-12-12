//! Pick-Off's market, offline: the training dump the fitted house makers learn from, and the
//! sweep that says whether reading flow pays (`docs/games/pick-off.md`, section 4).
//!
//! ```text
//! cargo run --release -p botshot-games --example pick_off_market -- dump --seeds 1-40 --out <dir>
//! cargo run --release -p botshot-games --example pick_off_market -- sweep --makers <dir> --seeds 1-20
//! ```
//!
//! `dump` plays a `demo` stage per seed with five `skewer`s and full backfill, and writes
//! `observations.bin`: little-endian float32 rows of seat 0's 32 observation values, then the
//! change of `ref` over the next 1 to 24 steps in percent. `sweep` plays the five house makers
//! (from `<dir>`, or the built-in ones without `--makers`) in a `demo` stage per seed with full
//! backfill and prints each one's means, its wins, and the ledger check.
//!
//! The dump and the sweep draw their stages from different streams of the same seed numbers, so
//! the sweep judges the fitted makers on stages they were not fitted to.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use botshot_games::pick_off::house::HOUSES;
use botshot_games::pick_off::market::{Engine, LAYOUT, MakerSeed, credits};
use botshot_games::pick_off::settings::{Rules, preset_rules};
use botshot_kit::{Policy, PolicyError, Rng};
use botshot_proto::policy::PolicyError as RunnerError;

/// The change of `ref` after each dumped row, for the teacher's horizon.
const AHEAD: usize = 24;
/// Offline there is no stage to stall, so a slow call must not turn into a late one and make
/// the run depend on the machine.
const DEADLINE: Duration = Duration::from_secs(5);
/// Steps after a fill at which a herd fill is marked.
const HERD_MARK: usize = 20;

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
    let preset = flag("--preset").unwrap_or_else(|| "demo".into());
    let rules = preset_rules(&preset).unwrap_or_else(|| usage());
    match mode.as_str() {
        "dump" => {
            let out = PathBuf::from(flag("--out").unwrap_or_else(|| usage()));
            let maker = flag("--maker").unwrap_or_else(|| "skewer".into());
            dump(&rules, &seeds, &out, &maker);
        }
        "sweep" => sweep(&rules, &seeds, flag("--makers").as_deref().map(Path::new)),
        _ => usage(),
    }
}

fn usage() -> ! {
    eprintln!(
        "usage: pick_off_market dump --seeds 1-40 --out <dir> [--preset demo]\n       \
         pick_off_market sweep [--makers <dir>] --seeds 1-20 [--preset demo]"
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

struct Model(botshot_runner::OnnxModel);

impl Policy for Model {
    fn call(&mut self, input: &[f32]) -> Result<Vec<f32>, PolicyError> {
        self.0.call(input).map_err(|error| match error {
            RunnerError::Late { limit_ms } => PolicyError::Late { limit_ms },
            RunnerError::Invalid(detail) => PolicyError::Invalid(detail),
            RunnerError::Failed(detail) => PolicyError::Failed(detail),
        })
    }

    fn reset(&mut self) {
        self.0.reset();
    }
}

fn model(bytes: &[u8]) -> Box<dyn Policy> {
    let model = botshot_runner::load_layout(bytes, &LAYOUT, DEADLINE).expect("a maker/1 model");
    Box::new(Model(model))
}

fn seat(n: usize, name: &str, bytes: &[u8]) -> MakerSeed {
    MakerSeed {
        seat_id: format!("s{}", n + 1),
        name: name.into(),
        policy: Some(model(bytes)),
    }
}

fn play(engine: &mut Engine) -> Vec<Pulls> {
    let mut pulls = vec![Pulls::default(); engine.makers.len()];
    let lead = engine.rules.tip_lead_steps();
    for _ in 0..engine.rules.total_steps() {
        engine.step();
        assert!(engine.ledger.ok, "the ledger broke at step {}", engine.step);
        let k = engine.step;
        // The side informed flow (or a herd) would hit: an up move hits asks.
        let tipped = engine
            .schedule
            .jumps
            .iter()
            .find(|j| j.step > k && j.step <= k + lead)
            .map(|j| j.up());
        let herd = engine
            .schedule
            .herd_at(k + 1)
            .map(|h| h.side == botshot_exchange::Side::Buy);
        for (i, maker) in engine.makers.iter().enumerate() {
            let far = |d: i64, posted: bool| !posted || d >= PULLED;
            let bid = far(maker.posted.d_bid, maker.posted.bid.is_some());
            let ask = far(maker.posted.d_ask, maker.posted.ask.is_some());
            let p = &mut pulls[i];
            match (tipped, herd) {
                (Some(up), _) => p.tip.add(if up { ask } else { bid }),
                (None, Some(up)) => p.herd.add(if up { ask } else { bid }),
                (None, None) => p.calm.add(bid || ask),
            }
        }
    }
    pulls
}

/// Offsets this far count as a pulled side.
const PULLED: i64 = 10;

#[derive(Default, Clone, Copy)]
struct Rate(u64, u64);

impl Rate {
    fn add(&mut self, yes: bool) {
        self.0 += u64::from(yes);
        self.1 += 1;
    }
    fn merge(&mut self, other: Rate) {
        self.0 += other.0;
        self.1 += other.1;
    }
    fn pct(self) -> f64 {
        self.0 as f64 * 100.0 / self.1.max(1) as f64
    }
}

/// How often a maker had the side about to be hit pulled: before a jump, in a herd, and
/// either side at other times.
#[derive(Default, Clone, Copy)]
struct Pulls {
    tip: Rate,
    herd: Rate,
    calm: Rate,
}

fn dump(rules: &Rules, seeds: &[u64], out: &Path, maker: &str) {
    let house = HOUSES
        .iter()
        .find(|h| h.id == maker)
        .unwrap_or_else(|| usage());
    std::fs::create_dir_all(out).expect("the output directory");
    // The same stages with the decoy herds left out, for a maker that never learned of them.
    let calm = Rules {
        herd_every_ms: 0,
        ..rules.clone()
    };
    for (rules, file) in [(rules, "observations.bin"), (&calm, "no_herds.bin")] {
        let path = out.join(file);
        let rows = dump_one(rules, seeds, house.label, house.bytes, &path);
        println!("{rows} rows of {} values to {}", 32 + AHEAD, path.display());
    }
}

fn dump_one(rules: &Rules, seeds: &[u64], name: &str, bytes: &[u8], path: &Path) -> usize {
    let mut file = std::io::BufWriter::new(std::fs::File::create(path).expect("the dump file"));
    let mut rows = 0usize;
    for &seed in seeds {
        let base = Rng::new(seed, "pick_off/dump").next_u64();
        let seats = (0..5).map(|n| seat(n, name, bytes)).collect();
        let mut engine = Engine::new(rules.clone(), base, seats);
        engine.seat0_seen = Some(Vec::new());
        play(&mut engine);
        let seen = engine.seat0_seen.take().unwrap_or_default();
        // The observation of step k sees `ref` after step k, which is `refs[k]`.
        for (n, observation) in seen.iter().enumerate() {
            let k = n + 1;
            if k + AHEAD >= engine.refs.len() {
                break;
            }
            let now = engine.refs[k] as f64;
            for value in observation {
                file.write_all(&value.to_le_bytes()).unwrap();
            }
            for h in 1..=AHEAD {
                let change = ((engine.refs[k + h] as f64 / now - 1.0) * 100.0) as f32;
                file.write_all(&change.to_le_bytes()).unwrap();
            }
            rows += 1;
        }
    }
    file.flush().unwrap();
    rows
}

#[derive(Default, Clone)]
struct Tally {
    profit: f64,
    bonus: f64,
    score: f64,
    share: f64,
    picked: f64,
    picked_loss: f64,
    herd: f64,
    wins: u32,
    pulls: Pulls,
}

fn sweep(rules: &Rules, seeds: &[u64], dir: Option<&Path>) {
    let files: Vec<(String, Vec<u8>)> = HOUSES
        .iter()
        .map(|h| {
            let bytes = match dir {
                Some(dir) => std::fs::read(dir.join(format!("{}.onnx", h.id)))
                    .unwrap_or_else(|e| panic!("{}.onnx: {e}", h.id)),
                None => h.bytes.to_vec(),
            };
            (h.id.to_string(), bytes)
        })
        .collect();
    let mut tally = vec![Tally::default(); files.len()];
    let mut jumps = 0usize;
    let mut tipped_take = 0.0;
    for &seed in seeds {
        let base = Rng::new(seed, "pick_off/sweep").next_u64();
        // A different seating each seed, so no maker always requotes first.
        let shift = seed as usize % files.len();
        let order: Vec<usize> = (0..files.len())
            .map(|n| (n + shift) % files.len())
            .collect();
        let seats = order
            .iter()
            .enumerate()
            .map(|(n, &h)| seat(n, &files[h].0, &files[h].1))
            .collect();
        let mut engine = Engine::new(rules.clone(), base, seats);
        let pulls = play(&mut engine);
        let volume = engine.volume.max(1) as f64;
        let herd = herd_markouts(&engine);
        let mut best = (i128::MIN, 0usize);
        for (seat, &h) in order.iter().enumerate() {
            let maker = &engine.makers[seat];
            let t = &mut tally[h];
            t.profit += credits(engine.profit(seat));
            t.bonus += credits(maker.bonus);
            t.score += credits(engine.score(seat));
            t.share += maker.volume as f64 / volume * 100.0;
            t.picked += maker.picked_lots as f64;
            t.picked_loss += credits(maker.picked_loss);
            t.herd += herd[seat];
            t.pulls.tip.merge(pulls[seat].tip);
            t.pulls.herd.merge(pulls[seat].herd);
            t.pulls.calm.merge(pulls[seat].calm);
            if engine.score(seat) > best.0 {
                best = (engine.score(seat), h);
            }
        }
        tally[best.1].wins += 1;
        if std::env::var_os("PICK_OFF_SEEDS").is_some() {
            let scores: Vec<String> = order
                .iter()
                .enumerate()
                .map(|(seat, &h)| format!("{} {:+.0}", files[h].0, credits(engine.score(seat))))
                .collect();
            eprintln!("seed {seed}: {}", scores.join(", "));
        }
        jumps += engine.jumps_done.len();
        tipped_take += engine
            .jumps_done
            .iter()
            .map(|j| credits(j.tipped_take))
            .sum::<f64>();
    }
    let n = seeds.len().max(1) as f64;
    println!(
        "{} seeds of {} steps, {:.1} jumps a stage, tipped take {:.0} a jump; every ledger check held",
        seeds.len(),
        rules.total_steps(),
        jumps as f64 / n,
        tipped_take / jumps.max(1) as f64
    );
    println!(
        "| Maker | Profit | Bonus | Score | Share | Picked-off lots | Pick-off loss | Herd markout | \
         Pulled before jumps | in herds | otherwise | Wins |"
    );
    println!(
        "| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |"
    );
    let mut rows: Vec<(usize, &Tally)> = tally.iter().enumerate().collect();
    rows.sort_by(|a, b| b.1.score.total_cmp(&a.1.score));
    for (h, t) in rows {
        println!(
            "| `{}` | {:+.0} | {:.0} | {:+.0} | {:.1} % | {:.0} | {:.0} | {:+.0} | {:.0} % | {:.0} % | {:.0} % | {} |",
            files[h].0,
            t.profit / n,
            t.bonus / n,
            t.score / n,
            t.share / n,
            t.picked / n,
            t.picked_loss / n,
            t.herd / n,
            t.pulls.tip.pct(),
            t.pulls.herd.pct(),
            t.pulls.calm.pct(),
            t.wins
        );
    }
}

/// Per seat: what its fills during decoy herds were worth `HERD_MARK` steps later, in credits
/// from the maker's side.
fn herd_markouts(engine: &Engine) -> Vec<f64> {
    let mut out = vec![0.0; engine.makers.len()];
    for fill in &engine.fills {
        if engine.schedule.herd_at(fill.step).is_none() {
            continue;
        }
        let later = (fill.step as usize + HERD_MARK).min(engine.refs.len() - 1);
        let edge = if fill.taker_buys {
            fill.price - engine.refs[later]
        } else {
            engine.refs[later] - fill.price
        };
        out[fill.maker] += edge as f64 * fill.size as f64 / 100.0;
    }
    out
}
