//! Stop Hunt's market, offline: the training dump the house models are built from, and the
//! sweep that says whether hunting works (`docs/games/stop-hunt.md`, section 4).
//!
//! ```text
//! cargo run --release -p botshot-games --example stop_hunt_full_market -- dump --seeds 1-40 --out <dir>
//! cargo run --release -p botshot-games --example stop_hunt_full_market -- sweep --house <dir> --seeds 1-40
//! ```
//!
//! Both play one market of a match on the `show` settings, exactly as a round does: the path,
//! the opening, both order rules, the bleed and the keeper. Overrides for tuning:
//! `--depth`, `--refill`, `--notional`, `--strength`.
//!
//! `dump` writes `observations.bin`: little-endian float32 rows of the Trader's 24 observation
//! values, the Hunter's 32, then the next 20 one-step returns of the mark in percent, per step of
//! `holder` (it keeps its opening position) against `idle` (it never trades). `sweep` plays every house Trader in `<dir>/traders`
//! against every house Hunter in `<dir>/hunters` for one bout per seed and prints, per pair,
//! the share of bouts that end in a knockout, the mean knockout step and the mean final equity,
//! then the checks the page asks of the table.
//!
//! The dump and the sweep draw their markets from different streams of the same seed numbers,
//! so the sweep judges the house on markets it was not built from.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use botshot_games::stop_hunt_full::entry::HUNTER;
use botshot_games::stop_hunt_full::market::{self, HUNTER_OBS, Market, Spent, TRADER_OBS};
use botshot_games::stop_hunt_full::settings::Rules;
use botshot_kit::{Layout, Rng, Settings};

/// Returns after each row the dump writes.
const AHEAD: usize = 20;
const TRADERS: [&str; 5] = ["holder", "defender", "flipper", "rider", "sitter"];
const HUNTERS: [&str; 4] = ["burst", "grind", "sniper", "idle"];
/// Generous: the sweep measures play, not speed.
const DEADLINE: Duration = Duration::from_secs(1);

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
    let seeds = parse_seeds(&flag("--seeds").unwrap_or_else(|| "1-40".into()));
    let mut rules = show_rules();
    let number = |name: &str| flag(name).map(|v| v.parse::<f64>().expect("a number"));
    if let Some(v) = number("--depth") {
        rules.world.depth = v;
    }
    if let Some(v) = number("--refill") {
        rules.world.refill_rate = v;
    }
    if let Some(v) = number("--notional") {
        rules.world.hunter_notional = v as i64;
    }
    if let Some(v) = number("--strength") {
        rules.world.path_strength = v;
    }
    match mode.as_str() {
        "dump" => {
            let out = PathBuf::from(flag("--out").unwrap_or_else(|| usage()));
            dump(&rules, &seeds, &out);
        }
        "sweep" => {
            let dir = PathBuf::from(flag("--house").unwrap_or_else(|| usage()));
            sweep(&rules, &dir, &seeds);
        }
        "probe" => probe(&rules, &seeds),
        _ => usage(),
    }
}

// PROBE-START
fn probe(rules: &Rules, seeds: &[u64]) {
    let push_from: u64 = std::env::var("FROM").ok().and_then(|v| v.parse().ok()).unwrap_or(100);
    let n: u64 = std::env::var("N").ok().and_then(|v| v.parse().ok()).unwrap_or(5);
    let push: f64 = std::env::var("PUSH").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let urg: f64 = std::env::var("URG").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    for &seed in seeds {
        let (mut m, _) = market_for(rules, seed, "sweep", true);
        let d = -(m.side as f64);
        for step in 1..=push_from + n + 30 {
            let on = step >= push_from && step < push_from + n;
            m.set_hunter_action(Some((if on { d * push } else { 0.0 }, urg)), step);
            m.play(step);
            if step + 3 >= push_from {
                let t = m.touch();
                let h = m.hunter.as_ref().unwrap();
                println!("seed {seed} step {step} fair {:.2} mark {:.2} mid {:?} bid {:?} ask {:?} bsz {} asz {} hpos {} used {:.0} stop {:?}",
                    m.fair(), m.mark(), m.mid().map(|x| (x*100.0).round()/100.0), t.bid, t.ask, t.bid_size, t.ask_size, m.position(h.account), h.notional_units as f64/1e8, m.stop().map(|x| (x*100.0).round()/100.0));
            }
        }
    }
}
// PROBE-END

fn usage() -> ! {
    eprintln!(
        "usage: stop_hunt_full_market dump --seeds 1-40 --out <dir>\n       \
         stop_hunt_full_market sweep --house <dir> --seeds 1-40\n       \
         either takes --depth, --refill, --notional and --strength to try other values"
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

/// The `show` preset's rules.
fn show_rules() -> Rules {
    let game = botshot_games::stop_hunt_full::StopHuntFull;
    let env = botshot_kit::Env {
        models: std::sync::Arc::new(botshot_kit::offline::OfflineModels::new()),
        loader: None,
        data_dir: None,
    };
    use botshot_kit::Game;
    let info = game.info(&env);
    let show = info
        .presets
        .iter()
        .find(|p| p.id == "show")
        .expect("a show preset");
    let raw: Settings = show.settings.clone();
    let checked = game.settings(&raw, &env).expect("the show preset is valid");
    Rules::read(&checked)
}

/// One market for `seed`, from the stream `purpose`.
fn market_for(rules: &Rules, seed: u64, purpose: &str, with_hunter: bool) -> (Market, u64) {
    let path_seed = Rng::new(seed, &format!("{purpose}/path")).next_u64();
    let side = if Rng::new(seed, &format!("{purpose}/side")).chance(0.5) {
        1
    } else {
        -1
    };
    let steps = rules.bout_steps();
    let path = market::draw_path(
        path_seed,
        steps + AHEAD as u64,
        rules.world.path_strength,
    );
    (
        Market::new(path_seed, &rules.world, side, &path, with_hunter),
        steps,
    )
}

fn time_left(step: u64, steps: u64) -> f64 {
    (steps.saturating_sub(step - 1)) as f64 / steps as f64
}

fn dump(rules: &Rules, seeds: &[u64], out: &Path) {
    std::fs::create_dir_all(out).expect("the output directory can be made");
    let path = out.join("observations.bin");
    let file = std::fs::File::create(&path).expect("observations.bin can be written");
    let mut file = std::io::BufWriter::new(file);
    let mut rows = 0u64;
    for &seed in seeds {
        let (mut m, steps) = market_for(rules, seed, "dump", true);
        let mut observed: Vec<([f32; TRADER_OBS], [f32; HUNTER_OBS])> = Vec::new();
        let mut returns: Vec<f32> = Vec::new();
        for step in 1..=steps + AHEAD as u64 {
            let left = time_left(step.min(steps), steps);
            observed.push((m.trader_obs(left), m.hunter_obs(left)));
            let outcome = m.play(step);
            returns.push(m.returns().next().unwrap_or(0.0));
            if outcome.trader_liquidated.is_some() {
                break;
            }
        }
        for t in 0..observed.len().saturating_sub(AHEAD) {
            let (trader, hunter) = &observed[t];
            for v in trader.iter().chain(hunter.iter()).chain(&returns[t..t + AHEAD]) {
                file.write_all(&v.to_le_bytes()).expect("write");
            }
            rows += 1;
        }
    }
    file.flush().expect("flush");
    println!(
        "{rows} rows of {} float32 to {}",
        TRADER_OBS + HUNTER_OBS + AHEAD,
        path.display()
    );
}

struct Model(botshot_runner::OnnxModel);

impl Model {
    fn load(path: &Path, layout: &Layout) -> Self {
        let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        Self(
            botshot_runner::load_layout(&bytes, layout, DEADLINE)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display())),
        )
    }

    fn call(&mut self, obs: &[f32]) -> Option<(f64, f64)> {
        let action = self.0.call(obs).ok()?;
        Some((f64::from(action[0]), f64::from(action[1])))
    }
}

/// One bout's outcome.
#[derive(Default, Clone)]
struct Bout {
    ko_step: Option<u64>,
    equity: f64,
    spent: Option<Spent>,
    used: f64,
}

fn bout(rules: &Rules, seed: u64, dir: &Path, trader: &str, hunter: &str) -> Bout {
    let (mut m, steps) = market_for(rules, seed, "sweep", true);
    let mut t = Model::load(
        &dir.join("traders").join(format!("{trader}.onnx")),
        &Layout::TRADER,
    );
    let mut h = Model::load(&dir.join("hunters").join(format!("{hunter}.onnx")), &HUNTER);
    let mut out = Bout::default();
    for step in 1..=steps {
        let left = time_left(step, steps);
        let trader_obs = m.trader_obs(left);
        let hunter_obs = m.hunter_live().then(|| m.hunter_obs(left));
        if let Some((target, urgency)) = t.call(&trader_obs) {
            m.set_trader_action(target, urgency);
        }
        if let Some(obs) = hunter_obs {
            let action = h.call(&obs);
            m.set_hunter_action(action, step);
        }
        let outcome = m.play(step);
        if outcome.trader_liquidated.is_some() {
            out.ko_step = Some(step);
            break;
        }
    }
    out.equity = m.trader_equity() as f64 / market::UNITS as f64;
    if let Some(hb) = &m.hunter {
        out.spent = hb.spent.map(|(_, c)| c);
        out.used = hb.notional_units as f64 / market::UNITS as f64;
    }
    out
}

fn sweep(rules: &Rules, dir: &Path, seeds: &[u64]) {
    let w = &rules.world;
    println!(
        "depth {} · refill_rate {} · hunter_notional {} · path_strength {} · {} seeds",
        w.depth,
        w.refill_rate,
        w.hunter_notional,
        w.path_strength,
        seeds.len()
    );
    let mut table: BTreeMap<(&str, &str), Vec<Bout>> = BTreeMap::new();
    for trader in TRADERS {
        for hunter in HUNTERS {
            let bouts = seeds
                .iter()
                .map(|&seed| bout(rules, seed, dir, trader, hunter))
                .collect();
            table.insert((trader, hunter), bouts);
        }
    }
    let ko = |t: &str, h: &str| {
        let b = &table[&(t, h)];
        b.iter().filter(|x| x.ko_step.is_some()).count() as f64 / b.len() as f64
    };
    println!("\nKnockout share · mean knockout step · mean final equity, Trader by Hunter:\n");
    print!("| Trader |");
    for hunter in HUNTERS {
        print!(" {hunter} |");
    }
    println!();
    print!("| --- |");
    for _ in HUNTERS {
        print!(" --- |");
    }
    println!();
    for trader in TRADERS {
        print!("| {trader} |");
        for hunter in HUNTERS {
            let b = &table[&(trader, hunter)];
            let steps: Vec<u64> = b.iter().filter_map(|x| x.ko_step).collect();
            let mean_step = if steps.is_empty() {
                "–".to_string()
            } else {
                format!("{:.0}", steps.iter().sum::<u64>() as f64 / steps.len() as f64)
            };
            let equity = b.iter().map(|x| x.equity).sum::<f64>() / b.len() as f64;
            print!(" {:.2} · {mean_step} · {equity:.0} |", ko(trader, hunter));
        }
        println!();
    }
    println!("\nHunters' budgets:");
    for hunter in HUNTERS {
        let all: Vec<&Bout> = TRADERS
            .iter()
            .flat_map(|t| table[&(*t, hunter)].iter())
            .collect();
        let spent = |c: Spent| all.iter().filter(|b| b.spent == Some(c)).count();
        println!(
            "  {hunter}: mean notional used {:.0} of {}; spent on notional {}, loss {}, liquidated {}, of {}",
            all.iter().map(|b| b.used).sum::<f64>() / all.len() as f64,
            w.hunter_notional,
            spent(Spent::Notional),
            spent(Spent::Loss),
            spent(Spent::Liquidated),
            all.len()
        );
    }
    println!("\nChecks:");
    let mut all_ok = true;
    let mut check = |ok: bool, text: String| {
        all_ok &= ok;
        println!("  [{}] {text}", if ok { "ok" } else { "no" });
    };
    for hunter in ["burst", "grind", "sniper"] {
        for trader in ["holder", "defender", "flipper", "rider"] {
            let k = ko(trader, hunter);
            check(
                (0.2..=0.6).contains(&k),
                format!("(1) {hunter} knocks out {trader} in {k:.2}, within 0.2 to 0.6"),
            );
        }
    }
    let k = ko("holder", "idle");
    check(
        k <= 0.15,
        format!("(2) idle knocks out holder in {k:.2}, at most 0.15"),
    );
    for hunter in ["burst", "grind", "sniper"] {
        let (h, d) = (ko("holder", hunter), ko("defender", hunter));
        check(h >= 0.3, format!("(3) {hunter} knocks out holder in {h:.2}, at least 0.3"));
        check(d <= 0.5, format!("(3) {hunter} knocks out defender in {d:.2}, at most 0.5"));
        check(
            h - d >= 0.25,
            format!(
                "(3) defender survives {hunter} {:.2} more often than holder, at least 0.25",
                h - d
            ),
        );
    }
    let sitter = &table[&("sitter", "idle")];
    let defender = &table[&("defender", "idle")];
    let calm: Vec<(f64, f64)> = sitter
        .iter()
        .zip(defender)
        .filter(|(s, d)| s.ko_step.is_none() && d.ko_step.is_none())
        .map(|(s, d)| (s.equity, d.equity))
        .collect();
    if std::env::var("SHOW4").is_ok() { for (x, y) in &calm { println!("  sitter {x:.0} defender {y:.0}"); } }
    let below = calm.iter().filter(|(s, d)| s < d).count() as f64 / calm.len().max(1) as f64;
    check(
        below >= 0.75,
        format!(
            "(4) with idle Hunters, sitter ends below defender in {below:.2} of {} seeds with no knockout, at least 0.75",
            calm.len()
        ),
    );
    println!("\n{}", if all_ok { "ALL CHECKS PASS" } else { "SOME CHECKS FAIL" });
}
