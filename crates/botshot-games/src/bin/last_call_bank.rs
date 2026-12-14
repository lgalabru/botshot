//! `last_call_bank`: builds a Last Call hand bank from collected launch data
//! (`docs/games/last-call.md`, section 2).
//!
//! ```text
//! last_call_bank --in <dir>... --out <file> --name <name> [--min-reserve 2500] [--seed N] [--mix 60]
//!                [--allow-thin]
//! ```
//!
//! `--allow-thin` writes a bank that fails the show checks (one answer over 60 %, a kind under
//! ten hands). Only the repository's sample is built with it; the eligibility rules still apply.
//!
//! Each input file is one launch pool as `tools/last_call_collect.py` writes it. A file whose
//! candles have not been fetched yet is skipped as unfinished. Eligibility reads only what was
//! fetched before the cut; the outcome is never a reason to leave a hand out. What reaches the
//! bank is exactly `BankHeader` and `BankHand`: no address, name, wallet, hash or clock time.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use botshot_games::last_call::bank::{
    self, ANSWERS, Answer, Bands, BankHand, BankHeader, Counts, Flow, Outcome, PoolKind, Trade,
    Wallet,
};
use botshot_kit::Rng;
use serde_json::Value;

/// A candle with a high this many times its low is a drain.
const SPIKE: f64 = 20.0;
/// A close outside this factor of the reference price, either way, is a drain.
const FAR: f64 = 1000.0;
const MAX_CUT_MIN: i64 = 12;
const MIN_TRADES_M5: i64 = 15;
const MIN_CANDLES: usize = 3;
const MIN_WINDOW_S: i64 = 120;
/// The candles must have been fetched this long after the cut, so the hour is complete.
const CANDLES_AFTER_CUT_S: f64 = 61.0 * 60.0;
const DUST_USD: f64 = 1.0;
/// The trade list a collector fetches stops at this many: a full list may not reach back to
/// the launch.
const TRADE_LIST_CAP: usize = 300;
const LISTED: usize = 6;
const MAX_SHARE_PCT: f64 = 60.0;
const MIN_PER_KIND: usize = 10;

/// Why a pool is not in the bank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Refusal {
    /// Rule 1: neither a graduated nor a curve pool.
    Kind,
    /// Rule 2: the cut falls more than 12 minutes after the launch minute, or a fetch time is
    /// missing.
    LateCut,
    /// Rule 3: under 15 trades in the five minutes before the screen.
    Quiet,
    /// Rule 3: reserve under the floor.
    Reserve,
    /// Rule 4: under three candles before the cut.
    FewCandles,
    /// Rule 4: a drain signature before the cut.
    DrainedBeforeCut,
    /// Rule 5: the trades cover under 120 s before the cut, or none is above dust.
    FewTrades,
    /// Rule 6: the candles were fetched under 61 minutes after the cut.
    EarlyCandles,
}

impl Refusal {
    fn as_str(self) -> &'static str {
        match self {
            Self::Kind => "other platform",
            Self::LateCut => "cut after minute 12",
            Self::Quiet => "under 15 trades in 5 minutes",
            Self::Reserve => "reserve under the floor",
            Self::FewCandles => "under 3 candles before the cut",
            Self::DrainedBeforeCut => "drained before the cut",
            Self::FewTrades => "trades cover under 120 s",
            Self::EarlyCandles => "candles fetched too early",
        }
    }
}

/// One collected pool, as much of it as the bank reads.
#[derive(Debug, Clone)]
struct Raw {
    address: String,
    created_ts: f64,
    dex: String,
    trades_m5: i64,
    reserve_usd: f64,
    screen_at: Option<f64>,
    trades_at: Option<f64>,
    trades: Vec<RawTrade>,
    /// `[ts, o, h, l, c, vol_usd]`, sorted by time; `None` until fetched.
    candles: Option<Vec<[f64; 6]>>,
    candles_at: Option<f64>,
}

#[derive(Debug, Clone)]
struct RawTrade {
    ts: i64,
    buy: bool,
    usd: f64,
    wallet: String,
}

fn num(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

fn read_raw(value: &Value) -> Result<Raw, String> {
    let screen = &value["screen"];
    let m5 = &screen["transactions"]["m5"];
    let trades_m5 = m5["buys"].as_i64().unwrap_or(0) + m5["sells"].as_i64().unwrap_or(0);
    let trades = value["trades"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|t| {
                    Some(RawTrade {
                        ts: bank::iso_to_unix(t["block_timestamp"].as_str()?)?,
                        buy: t["kind"].as_str()? == "buy",
                        usd: num(&t["volume_in_usd"])?,
                        wallet: t["tx_from_address"].as_str()?.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let candles = match &value["candles"] {
        Value::Null => None,
        Value::Array(rows) => {
            let mut out: Vec<[f64; 6]> = rows
                .iter()
                .filter_map(|row| {
                    let row = row.as_array()?;
                    if row.len() < 6 {
                        return None;
                    }
                    let mut c = [0.0; 6];
                    for (i, x) in row.iter().take(6).enumerate() {
                        c[i] = num(x)?;
                    }
                    c.iter().all(|x| x.is_finite()).then_some(c)
                })
                .collect();
            out.sort_by(|a, b| a[0].total_cmp(&b[0]));
            out.dedup_by(|a, b| a[0] == b[0]);
            Some(out)
        }
        _ => return Err("candles is neither a list nor null".into()),
    };
    Ok(Raw {
        address: value["address"].as_str().unwrap_or("").to_string(),
        created_ts: num(&value["created_ts"]).ok_or("no created_ts")?,
        dex: value["dex"].as_str().unwrap_or("").to_string(),
        trades_m5,
        reserve_usd: num(&screen["reserve_in_usd"]).unwrap_or(0.0),
        screen_at: num(&value["screen_at"]),
        trades_at: num(&value["trades_at"]),
        trades,
        candles,
        candles_at: num(&value["candles_at"]),
    })
}

/// Rounds to four significant figures.
fn sig4(x: f64) -> f64 {
    if x == 0.0 || !x.is_finite() {
        return 0.0;
    }
    let digits = 3 - x.abs().log10().floor() as i32;
    let scale = 10f64.powi(digits);
    let rounded = (x * scale).round() / scale;
    // Parse back through text so the stored number is the short decimal, not its binary noise.
    format!("{rounded:.*}", digits.max(0) as usize)
        .parse()
        .unwrap_or(rounded)
}

fn drain_signature(candle: &[f64; 6], reference: f64) -> bool {
    let (high, low, close) = (candle[2], candle[3], candle[4]);
    let spike = low <= 0.0 || high > SPIKE * low;
    let ratio = close / reference;
    spike || !(ratio > 1.0 / FAR && ratio < FAR)
}

/// What an eligible pool's hand is cut from.
#[derive(Debug, Clone)]
struct Cut {
    kind: PoolKind,
    launch_min: i64,
    cut: i64,
}

/// The six rules, on data fetched before the cut only (rule 6 asks only whether the hour after
/// the cut is complete, not what happened in it).
fn eligible(raw: &Raw, min_reserve: f64) -> Result<Cut, Refusal> {
    let kind = match raw.dex.as_str() {
        "pumpswap" => PoolKind::Graduated,
        "pump-fun" => PoolKind::Curve,
        _ => return Err(Refusal::Kind),
    };
    let launch_min = (raw.created_ts / 60.0).floor() as i64 * 60;
    let (Some(screen_at), Some(trades_at)) = (raw.screen_at, raw.trades_at) else {
        return Err(Refusal::LateCut);
    };
    let cut = (screen_at.max(trades_at) / 60.0).ceil() as i64 * 60;
    if cut > launch_min + MAX_CUT_MIN * 60 {
        return Err(Refusal::LateCut);
    }
    if raw.trades_m5 < MIN_TRADES_M5 {
        return Err(Refusal::Quiet);
    }
    if raw.reserve_usd < min_reserve {
        return Err(Refusal::Reserve);
    }
    let candles = raw.candles.as_deref().unwrap_or_default();
    let before: Vec<&[f64; 6]> = candles.iter().filter(|c| (c[0] as i64) < cut).collect();
    if before.len() < MIN_CANDLES {
        return Err(Refusal::FewCandles);
    }
    let first_open = before[0][1];
    if first_open <= 0.0 || before.iter().any(|c| drain_signature(c, first_open)) {
        return Err(Refusal::DrainedBeforeCut);
    }
    let flow = flow(raw, launch_min, cut);
    if flow.window_s < MIN_WINDOW_S || flow.trades == 0 {
        return Err(Refusal::FewTrades);
    }
    if raw.candles_at.unwrap_or(0.0) < cut as f64 + CANDLES_AFTER_CUT_S {
        return Err(Refusal::EarlyCandles);
    }
    Ok(Cut {
        kind,
        launch_min,
        cut,
    })
}

/// Per wallet: buys, sells, buy USD, sell USD, first trade (unix seconds).
type Tally = (u32, u32, f64, f64, i64);

/// The trades before the cut, summarized; wallets become `W1`…`W6` by size, the rest `other`.
fn flow(raw: &Raw, launch_min: i64, cut: i64) -> Flow {
    let before: Vec<&RawTrade> = raw.trades.iter().filter(|t| t.ts < cut).collect();
    let oldest = before.iter().map(|t| t.ts).min();
    let start = match oldest {
        Some(oldest) if raw.trades.len() >= TRADE_LIST_CAP => oldest.max(launch_min),
        _ => launch_min,
    };
    let mut flow = Flow {
        window_s: cut - start,
        ..Flow::default()
    };
    // Per wallet: buys, sells, buy USD, sell USD, first trade.
    let mut wallets: BTreeMap<&str, Tally> = BTreeMap::new();
    let (mut buy_usd, mut sell_usd) = (0.0, 0.0);
    let mut real: Vec<&RawTrade> = Vec::new();
    for t in &before {
        if t.usd < DUST_USD {
            flow.dust += 1;
            continue;
        }
        real.push(t);
        let w = wallets
            .entry(t.wallet.as_str())
            .or_insert((0, 0, 0.0, 0.0, t.ts));
        w.4 = w.4.min(t.ts);
        if t.buy {
            flow.buys += 1;
            buy_usd += t.usd;
            w.0 += 1;
            w.2 += t.usd;
        } else {
            flow.sells += 1;
            sell_usd += t.usd;
            w.1 += 1;
            w.3 += t.usd;
        }
    }
    flow.trades = flow.buys + flow.sells;
    flow.buy_usd = buy_usd.round() as i64;
    flow.sell_usd = sell_usd.round() as i64;
    flow.traders = wallets.len() as u32;
    flow.buyers = wallets.values().filter(|w| w.0 > 0).count() as u32;
    flow.sellers = wallets.values().filter(|w| w.1 > 0).count() as u32;
    let mut by_buy: Vec<f64> = wallets.values().map(|w| w.2).collect();
    by_buy.sort_by(|a, b| b.total_cmp(a));
    if buy_usd > 0.0 {
        let top: f64 = by_buy.iter().take(3).sum();
        flow.top3_buy_share = (top / buy_usd * 100.0).round() / 100.0;
    }
    let mut ranked: Vec<(&str, Tally)> = wallets.iter().map(|(k, v)| (*k, *v)).collect();
    ranked.sort_by(|a, b| {
        (b.1.2 + b.1.3)
            .total_cmp(&(a.1.2 + a.1.3))
            .then(a.1.4.cmp(&b.1.4))
            .then(a.0.cmp(b.0))
    });
    let mut labels: BTreeMap<&str, String> = BTreeMap::new();
    for (i, (wallet, w)) in ranked.iter().take(LISTED).enumerate() {
        let label = format!("W{}", i + 1);
        labels.insert(wallet, label.clone());
        flow.wallets.push(Wallet {
            w: label,
            buys: w.0,
            sells: w.1,
            buy_usd: w.2.round() as i64,
            sell_usd: w.3.round() as i64,
            first_s: w.4 - launch_min,
        });
    }
    real.sort_by(|a, b| b.usd.total_cmp(&a.usd).then(a.ts.cmp(&b.ts)));
    flow.largest = real
        .iter()
        .take(LISTED)
        .map(|t| Trade {
            t_s: t.ts - launch_min,
            side: if t.buy { "buy" } else { "sell" }.into(),
            usd: t.usd.round() as i64,
            w: labels
                .get(t.wallet.as_str())
                .cloned()
                .unwrap_or_else(|| "other".into()),
        })
        .collect();
    flow
}

/// Minute candles from `from` for `minutes`, prices over `reference`; a quiet minute is flat at
/// the last close with no volume.
fn minutes(candles: &[[f64; 6]], from: i64, minutes: i64, reference: f64) -> Vec<Vec<f64>> {
    let by_ts: BTreeMap<i64, &[f64; 6]> = candles.iter().map(|c| (c[0] as i64, c)).collect();
    let mut last = by_ts
        .range(..from)
        .next_back()
        .map(|(_, c)| c[4])
        .or_else(|| by_ts.range(from..).next().map(|(_, c)| c[1]))
        .unwrap_or(reference);
    let mut out = Vec::new();
    for k in 0..minutes {
        let row = match by_ts.get(&(from + k * 60)) {
            Some(c) => {
                last = c[4];
                [c[1], c[2], c[3], c[4]].map(|p| sig4(p / reference))
            }
            None => [last / reference; 4].map(sig4),
        };
        let vol = by_ts.get(&(from + k * 60)).map_or(0.0, |c| sig4(c[5]));
        out.push(vec![k as f64, row[0], row[1], row[2], row[3], vol]);
    }
    out
}

/// The hand, with a placeholder id: the bank numbers hands after it shuffles them.
fn hand(raw: &Raw, cut: &Cut) -> BankHand {
    let candles = raw.candles.as_deref().unwrap_or_default();
    let before: Vec<&[f64; 6]> = candles.iter().filter(|c| (c[0] as i64) < cut.cut).collect();
    let first_open = before[0][1];
    let p_cut = before[before.len() - 1][4];
    let shown_min = (cut.cut - cut.launch_min) / 60;
    let horizon = cut.cut + i64::from(bank::HORIZON_MIN) * 60;
    let after: Vec<&[f64; 6]> = candles
        .iter()
        .filter(|c| (c[0] as i64) >= cut.cut && (c[0] as i64) < horizon)
        .collect();
    let drained_at = after
        .iter()
        .find(|c| drain_signature(c, p_cut))
        .map(|c| ((c[0] as i64 - cut.cut) / 60) as u32);
    let bands = Bands::default();
    let (ratio, reveal) = match drained_at {
        Some(minute) => {
            let mut reveal = minutes(candles, cut.cut, i64::from(minute), p_cut);
            let last = reveal.last().map_or(1.0, |row| row[4]);
            // Prints from the drain on are never stored: the chart drops to the floor.
            reveal.push(vec![f64::from(minute), last, last, 0.0, 0.0, 0.0]);
            (0.0, reveal)
        }
        None => {
            let last = after.last().map_or(p_cut, |c| c[4]);
            (
                sig4(last / p_cut),
                minutes(candles, cut.cut, i64::from(bank::HORIZON_MIN), p_cut),
            )
        }
    };
    BankHand {
        kind: "hand".into(),
        id: String::new(),
        pool_kind: cut.kind,
        shown_min: shown_min as u32,
        candles: minutes(candles, cut.launch_min, shown_min, first_open),
        flow: flow(raw, cut.launch_min, cut.cut),
        reveal,
        outcome: Outcome {
            ratio,
            drained_at_min: drained_at,
            answer: Answer::of_ratio(ratio, &bands),
        },
    }
}

/// What a build found.
#[derive(Debug, Default)]
struct Built {
    hands: Vec<BankHand>,
    counts: Counts,
    refused: BTreeMap<Refusal, usize>,
    unfinished: usize,
    unreadable: usize,
    /// Launch times of the hands kept, for the header.
    first: Option<f64>,
    last: Option<f64>,
}

fn build(raws: &[Raw], min_reserve: f64, seed: u64) -> Built {
    let mut built = Built::default();
    let mut seen = std::collections::BTreeSet::new();
    for raw in raws {
        if !seen.insert(raw.address.clone()) && !raw.address.is_empty() {
            continue;
        }
        if raw.candles.is_none() {
            built.unfinished += 1;
            continue;
        }
        match eligible(raw, min_reserve) {
            Err(why) => *built.refused.entry(why).or_default() += 1,
            Ok(cut) => {
                let hand = hand(raw, &cut);
                built
                    .counts
                    .of_mut(hand.pool_kind)
                    .add(hand.outcome.answer, 1);
                built.first = Some(
                    built
                        .first
                        .map_or(raw.created_ts, |f| f.min(raw.created_ts)),
                );
                built.last = Some(built.last.map_or(raw.created_ts, |l| l.max(raw.created_ts)));
                built.hands.push(hand);
            }
        }
    }
    // The bank's order says nothing about when a launch happened.
    let mut rng = Rng::new(seed, "last_call_bank");
    rng.shuffle(&mut built.hands);
    for (i, hand) in built.hands.iter_mut().enumerate() {
        hand.id = format!("h{:03}", i + 1);
    }
    built
}

/// Why a bank would make a poor game: one answer expected over 60 % of hands, or a kind with
/// under ten hands.
fn problems(counts: &Counts, mix: i64) -> Vec<String> {
    let mut out = Vec::new();
    for (kind, split) in [
        (PoolKind::Graduated, &counts.graduated),
        (PoolKind::Curve, &counts.curve),
    ] {
        if (split.total() as usize) < MIN_PER_KIND {
            out.push(format!(
                "{} has {} hands; a bank needs at least {MIN_PER_KIND}",
                kind.as_str(),
                split.total()
            ));
        }
    }
    let shares = counts.expected(mix);
    for answer in ANSWERS {
        let share = shares[answer.index()];
        if share > MAX_SHARE_PCT {
            out.push(format!(
                "{} would come up {share:.0} % of hands at {mix} % graduated; the most allowed is {MAX_SHARE_PCT:.0} %",
                answer.as_str()
            ));
        }
    }
    out
}

fn hour_floor(t: f64) -> i64 {
    (t / 3600.0).floor() as i64 * 3600
}

fn hour_ceil(t: f64) -> i64 {
    (t / 3600.0).ceil() as i64 * 3600
}

fn header(built: &Built, name: &str, min_reserve: f64, now: i64) -> BankHeader {
    let iso_hour = |t: i64| bank::unix_to_iso(t).replace(":00:00Z", ":00Z");
    BankHeader {
        kind: "header".into(),
        version: bank::VERSION,
        name: name.into(),
        built_at: iso_hour(hour_floor(now as f64)),
        collected: [
            iso_hour(hour_floor(built.first.unwrap_or(now as f64))),
            iso_hour(hour_ceil(built.last.unwrap_or(now as f64))),
        ],
        horizon_min: bank::HORIZON_MIN,
        bands: Bands::default(),
        min_reserve_usd: min_reserve,
        counts: built.counts,
    }
}

fn render(header: &BankHeader, hands: &[BankHand]) -> String {
    let mut out = serde_json::to_string(header).expect("a header serializes");
    out.push('\n');
    for hand in hands {
        out.push_str(&serde_json::to_string(hand).expect("a hand serializes"));
        out.push('\n');
    }
    out
}

struct Args {
    inputs: Vec<PathBuf>,
    out: PathBuf,
    name: String,
    min_reserve: f64,
    seed: u64,
    mix: i64,
    allow_thin: bool,
}

const USAGE: &str = "usage: last_call_bank --in <dir>... --out <file> --name <name> [--min-reserve 2500] [--seed N] [--mix 60] [--allow-thin]";

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut inputs = Vec::new();
    let (mut out, mut name) = (None, None);
    let (mut min_reserve, mut seed, mut mix) = (2500.0, 1u64, 60i64);
    let mut allow_thin = false;
    let mut i = 0;
    let value = |i: usize| args.get(i + 1).cloned().ok_or_else(|| USAGE.to_string());
    while i < args.len() {
        match args[i].as_str() {
            "--in" => {
                i += 1;
                while i < args.len() && !args[i].starts_with("--") {
                    inputs.push(PathBuf::from(&args[i]));
                    i += 1;
                }
                continue;
            }
            "--out" => out = Some(PathBuf::from(value(i)?)),
            "--name" => name = Some(value(i)?),
            "--min-reserve" => min_reserve = value(i)?.parse().map_err(|_| USAGE.to_string())?,
            "--seed" => seed = value(i)?.parse().map_err(|_| USAGE.to_string())?,
            "--mix" => mix = value(i)?.parse().map_err(|_| USAGE.to_string())?,
            "--allow-thin" => {
                allow_thin = true;
                i += 1;
                continue;
            }
            _ => return Err(USAGE.into()),
        }
        i += 2;
    }
    let name = name.ok_or(USAGE)?;
    if !bank::valid_name(&name) {
        return Err(format!(
            "{name:?} is not a bank name: lowercase letters, digits, - and _"
        ));
    }
    if inputs.is_empty() || !(0..=100).contains(&mix) {
        return Err(USAGE.into());
    }
    Ok(Args {
        inputs,
        out: out.ok_or(USAGE)?,
        name,
        min_reserve,
        seed,
        mix,
        allow_thin,
    })
}

fn read_dir(dir: &Path, raws: &mut Vec<Raw>, unreadable: &mut usize) -> Result<(), String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();
    for path in files {
        let parsed = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .and_then(|value| read_raw(&value).ok());
        match parsed {
            Some(raw) => raws.push(raw),
            None => *unreadable += 1,
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args = match parse_args(&args) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    let mut raws = Vec::new();
    let mut unreadable = 0;
    for dir in &args.inputs {
        if let Err(message) = read_dir(dir, &mut raws, &mut unreadable) {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    }
    let mut built = build(&raws, args.min_reserve, args.seed);
    built.unreadable = unreadable;
    println!(
        "{} pools read: {} hands, {} unfinished, {} unreadable",
        raws.len(),
        built.hands.len(),
        built.unfinished,
        built.unreadable
    );
    for (why, n) in &built.refused {
        println!("  refused {n:>4}: {}", why.as_str());
    }
    for (kind, split) in [
        ("graduated", &built.counts.graduated),
        ("curve", &built.counts.curve),
    ] {
        println!(
            "  {kind:<9} {:>3} hands: down {}, between {}, up {}",
            split.total(),
            split.down,
            split.between,
            split.up
        );
    }
    let shares = built.counts.expected(args.mix);
    println!(
        "  expected at {} % graduated: down {:.0} %, between {:.0} %, up {:.0} %",
        args.mix, shares[0], shares[1], shares[2]
    );
    let problems = problems(&built.counts, args.mix);
    if !problems.is_empty() {
        let word = if args.allow_thin {
            "warning"
        } else {
            "refused"
        };
        for problem in &problems {
            eprintln!("{word}: {problem}");
        }
        if !args.allow_thin {
            return ExitCode::from(1);
        }
    }
    let header = header(&built, &args.name, args.min_reserve, bank::now_unix());
    let text = render(&header, &built.hands);
    if let Err(problem) = bank::parse(&args.name, &text) {
        eprintln!("the bank does not pass its own check: {problem}");
        return ExitCode::from(1);
    }
    let tmp = args.out.with_extension("jsonl.tmp");
    if let Err(e) = std::fs::write(&tmp, &text).and_then(|_| std::fs::rename(&tmp, &args.out)) {
        eprintln!("{}: {e}", args.out.display());
        return ExitCode::from(2);
    }
    println!(
        "wrote {} ({} bytes, {} hands)",
        args.out.display(),
        text.len(),
        built.hands.len()
    );
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A launch minute well away from the epoch; every time below is relative to it.
    const T0: i64 = 2_000_000_040;

    /// A made-up pool: launched at `T0 + 10 s`, screened and traded at 8:20, candles from a
    /// price path, fetched 75 minutes in.
    fn pool(path: &[(i64, f64)]) -> Value {
        let candles: Vec<Value> = path
            .iter()
            .map(|&(min, p)| json!([T0 + min * 60, p, p * 1.05, p * 0.95, p, 1234.5]))
            .collect();
        let trades: Vec<Value> = (0..40)
            .map(|i| {
                json!({
                    "block_timestamp": bank::unix_to_iso(T0 + 30 + i * 10),
                    "tx_from_address": format!("made-up-wallet-{}", i % 9),
                    "kind": if i % 3 == 0 { "sell" } else { "buy" },
                    "volume_in_usd": if i % 10 == 9 { "0.2".to_string() } else { format!("{}", 10 + i * 5) },
                    "tx_hash": "made-up-hash",
                })
            })
            .collect();
        json!({
            "address": "made-up-pool",
            "created_ts": (T0 + 10) as f64,
            "dex": "pumpswap",
            "listing": {"name": "Made Up Coin", "address": "made-up-pool"},
            "screen": {"transactions": {"m5": {"buys": 20, "sells": 9}}, "reserve_in_usd": "4000.5",
                       "name": "Made Up Coin"},
            "screen_at": (T0 + 470) as f64,
            "trades": trades,
            "trades_at": (T0 + 500) as f64,
            "candles": candles,
            "candles_at": (T0 + 75 * 60) as f64,
        })
    }

    /// A gentle path to minute 8, then `after` from the cut (minute 9) on.
    fn path(after: &[(i64, f64)]) -> Vec<(i64, f64)> {
        let mut out: Vec<(i64, f64)> = (0..9).map(|m| (m, 1.0 + m as f64 * 0.01)).collect();
        out.extend_from_slice(after);
        out
    }

    fn raw(value: &Value) -> Raw {
        read_raw(value).unwrap()
    }

    fn refusal(value: Value) -> Refusal {
        eligible(&raw(&value), 2500.0).unwrap_err()
    }

    #[test]
    fn the_cut_is_the_first_whole_minute_after_both_fetches() {
        let p = pool(&path(&[(9, 1.1)]));
        let cut = eligible(&raw(&p), 2500.0).unwrap();
        assert_eq!(cut.launch_min, T0);
        // Trades at 8:20 after launch minute: the cut is minute 9.
        assert_eq!(cut.cut, T0 + 540);
        assert_eq!(cut.kind, PoolKind::Graduated);
        let h = hand(&raw(&p), &cut);
        assert_eq!(h.shown_min, 9);
        assert_eq!(h.candles.len(), 9);
        assert_eq!(h.candles[0][0], 0.0);
        assert_eq!(h.candles[0][1], 1.0, "prices over the first open");
    }

    #[test]
    fn rule_1_takes_two_kinds_only() {
        let mut p = pool(&path(&[]));
        p["dex"] = json!("pump-fun");
        assert_eq!(eligible(&raw(&p), 2500.0).unwrap().kind, PoolKind::Curve);
        p["dex"] = json!("another-platform");
        assert_eq!(refusal(p), Refusal::Kind);
    }

    #[test]
    fn rule_2_refuses_a_cut_after_minute_12() {
        let mut p = pool(&path(&[]));
        p["trades_at"] = json!((T0 + 12 * 60) as f64);
        assert!(eligible(&raw(&p), 2500.0).is_ok());
        p["trades_at"] = json!((T0 + 12 * 60 + 1) as f64);
        assert_eq!(refusal(p.clone()), Refusal::LateCut);
        p["trades_at"] = Value::Null;
        assert_eq!(refusal(p), Refusal::LateCut);
    }

    #[test]
    fn rule_3_reads_the_screen() {
        let mut p = pool(&path(&[]));
        p["screen"]["transactions"]["m5"] = json!({"buys": 10, "sells": 4});
        assert_eq!(refusal(p), Refusal::Quiet);
        let mut p = pool(&path(&[]));
        p["screen"]["reserve_in_usd"] = json!("2499.99");
        assert_eq!(refusal(p.clone()), Refusal::Reserve);
        assert!(eligible(&raw(&p), 1000.0).is_ok(), "the floor is a setting");
    }

    #[test]
    fn rule_4_needs_three_clean_candles_before_the_cut() {
        let p = pool(&[(7, 1.0), (8, 1.0), (9, 1.0), (30, 1.0)]);
        assert_eq!(refusal(p), Refusal::FewCandles);
        // A spike: high over 20 × low.
        let mut p = pool(&path(&[]));
        p["candles"][4] = json!([T0 + 240, 1.0, 30.0, 1.0, 1.0, 5.0]);
        assert_eq!(refusal(p), Refusal::DrainedBeforeCut);
        // A close a thousand times off the launch price.
        let mut p = pool(&path(&[]));
        p["candles"][6] = json!([T0 + 360, 0.0009, 0.0009, 0.0009, 0.0009, 5.0]);
        assert_eq!(refusal(p), Refusal::DrainedBeforeCut);
    }

    #[test]
    fn rule_5_needs_trades_that_cover_two_minutes() {
        let mut p = pool(&path(&[]));
        p["trades"] = json!([]);
        assert_eq!(refusal(p), Refusal::FewTrades);
        // A full list of 300 that reaches back only 100 s before the cut.
        let mut p = pool(&path(&[]));
        let trades: Vec<Value> = (0..300)
            .map(|i| {
                json!({"block_timestamp": bank::unix_to_iso(T0 + 440 + i / 3),
                       "tx_from_address": "made-up", "kind": "buy", "volume_in_usd": "5"})
            })
            .collect();
        p["trades"] = json!(trades);
        assert_eq!(refusal(p), Refusal::FewTrades);
        // Only dust.
        let mut p = pool(&path(&[]));
        for t in p["trades"].as_array_mut().unwrap() {
            t["volume_in_usd"] = json!("0.5");
        }
        assert_eq!(refusal(p), Refusal::FewTrades);
    }

    #[test]
    fn rule_6_needs_the_whole_hour_after_the_cut() {
        let mut p = pool(&path(&[]));
        p["candles_at"] = json!((T0 + 540 + 61 * 60 - 1) as f64);
        assert_eq!(refusal(p.clone()), Refusal::EarlyCandles);
        p["candles_at"] = json!((T0 + 540 + 61 * 60) as f64);
        assert!(eligible(&raw(&p), 2500.0).is_ok());
    }

    #[test]
    fn a_drain_in_the_hour_is_down_and_the_reveal_stops_at_it() {
        // At minute 9 + 33 the pool prints a candle 1,000 times off: drained.
        let mut after = vec![(9, 1.2), (20, 1.5)];
        after.push((42, 1e-6));
        after.push((50, 900.0));
        let p = pool(&path(&after));
        let h = hand(&raw(&p), &eligible(&raw(&p), 2500.0).unwrap());
        assert_eq!(h.outcome.drained_at_min, Some(33));
        assert_eq!(h.outcome.ratio, 0.0);
        assert_eq!(h.outcome.answer, Answer::Down);
        assert_eq!(h.reveal.len(), 34);
        let last = h.reveal.last().unwrap();
        assert_eq!(
            last[..5],
            [33.0, 1.5 / 1.08, 1.5 / 1.08, 0.0, 0.0].map(sig4)
        );
        assert!(
            h.reveal.iter().all(|row| row[2] < 10.0),
            "nothing after the drain is stored"
        );
    }

    #[test]
    fn the_ratio_is_the_last_close_of_the_hour_and_a_dead_pool_keeps_its_price() {
        let p = pool(&path(&[(9, 1.08), (15, 3.0), (68, 3.0), (69, 9.0)]));
        let h = hand(&raw(&p), &eligible(&raw(&p), 2500.0).unwrap());
        // p_cut = 1.08 (minute 8); the last close before minute 69 is 3.0.
        assert_eq!(h.outcome.ratio, sig4(3.0 / 1.08));
        assert_eq!(h.outcome.answer, Answer::Up);
        assert_eq!(h.reveal.len(), 60);
        assert_eq!(h.reveal[58][4], sig4(3.0 / 1.08), "quiet minutes are flat");
        assert_eq!(h.reveal[58][5], 0.0);
        assert_eq!(h.reveal[59][5], sig4(1234.5));
        let p = pool(&path(&[]));
        let h = hand(&raw(&p), &eligible(&raw(&p), 2500.0).unwrap());
        assert_eq!(h.outcome.ratio, 1.0);
        assert_eq!(h.outcome.answer, Answer::Between);
        let p = pool(&path(&[(30, 0.5)]));
        let h = hand(&raw(&p), &eligible(&raw(&p), 2500.0).unwrap());
        assert_eq!(h.outcome.answer, Answer::Down, "{}", h.outcome.ratio);
    }

    #[test]
    fn the_flow_relabels_wallets_and_counts_dust_apart() {
        let p = pool(&path(&[]));
        let r = raw(&p);
        let f = flow(&r, T0, T0 + 540);
        assert_eq!(f.dust, 4, "trades under a dollar");
        assert_eq!(f.trades, 36);
        assert_eq!(f.buys + f.sells, f.trades);
        assert_eq!(f.traders, 9);
        assert_eq!(f.window_s, 540, "a short list reaches the launch");
        assert_eq!(f.wallets.len(), 6);
        assert_eq!(f.wallets[0].w, "W1");
        assert!(f.top3_buy_share > 0.0 && f.top3_buy_share <= 1.0);
        assert_eq!(f.largest.len(), 6);
        assert!(f.largest.windows(2).all(|w| w[0].usd >= w[1].usd));
        assert!(
            f.largest
                .iter()
                .all(|t| t.w == "other" || t.w.starts_with('W'))
        );
        let total: i64 = f.wallets.iter().map(|w| w.buy_usd + w.sell_usd).sum();
        assert!(total <= f.buy_usd + f.sell_usd + 6);
    }

    #[test]
    fn nothing_identifying_reaches_the_bank() {
        let raws: Vec<Raw> = (0..12)
            .flat_map(|i| {
                let mut g = pool(&path(&[(30, 0.2 + i as f64)]));
                g["address"] = json!(format!("made-up-pool-g{i}"));
                let mut c = pool(&path(&[]));
                c["dex"] = json!("pump-fun");
                c["address"] = json!(format!("made-up-pool-c{i}"));
                [raw(&g), raw(&c)]
            })
            .collect();
        let built = build(&raws, 2500.0, 7);
        let text = render(&header(&built, "test", 2500.0, T0 + 9000), &built.hands);
        for needle in ["made-up", "Made Up", "hash", "2033-"] {
            let lines: Vec<&str> = text.lines().skip(1).collect();
            assert!(
                !lines.iter().any(|l| l.contains(needle)),
                "{needle} in a hand"
            );
        }
        assert!(!text.contains("made-up"));
        let bank = bank::parse("test", &text).expect("the bank reads back");
        assert_eq!(bank.hands.len(), 24);
        assert_eq!(bank.header.collected[0], "2033-05-18T03:00Z");
    }

    #[test]
    fn every_eligible_hand_is_kept_whatever_its_outcome_and_the_order_is_shuffled() {
        let outcomes = [0.1, 1.0, 5.0, 1e-9, 0.6, 2.5];
        let raws: Vec<Raw> = outcomes
            .iter()
            .enumerate()
            .map(|(i, &r)| {
                let mut p = pool(&path(&[(20, r)]));
                p["address"] = json!(format!("made-up-{i}"));
                raw(&p)
            })
            .collect();
        let built = build(&raws, 2500.0, 3);
        assert_eq!(built.hands.len(), 6);
        assert_eq!(built.counts.graduated, bank::Split::new(2, 2, 2));
        let again = build(&raws, 2500.0, 3);
        let ids = |b: &Built| -> Vec<f64> { b.hands.iter().map(|h| h.outcome.ratio).collect() };
        assert_eq!(ids(&built), ids(&again), "the same seed, the same order");
        let other = build(&raws, 2500.0, 4);
        assert_ne!(ids(&built), ids(&other));
        assert_eq!(built.hands[0].id, "h001");
        // A pool seen twice counts once; an unfinished one is skipped, not refused.
        let mut more = raws.clone();
        more.push(raws[0].clone());
        let mut unfinished = raws[1].clone();
        unfinished.address = "made-up-late".into();
        unfinished.candles = None;
        more.push(unfinished);
        let built = build(&more, 2500.0, 3);
        assert_eq!((built.hands.len(), built.unfinished), (6, 1));
    }

    #[test]
    fn a_lopsided_or_thin_bank_is_refused() {
        let ok = Counts {
            graduated: bank::Split::new(9, 1, 1),
            curve: bank::Split::new(0, 10, 0),
        };
        assert!(problems(&ok, 60).is_empty(), "{:?}", problems(&ok, 60));
        let thin = Counts {
            graduated: bank::Split::new(9, 0, 0),
            curve: bank::Split::new(0, 10, 0),
        };
        assert!(problems(&thin, 60)[0].contains("graduated has 9 hands"));
        let lopsided = Counts {
            graduated: bank::Split::new(20, 0, 0),
            curve: bank::Split::new(0, 10, 0),
        };
        let found = problems(&lopsided, 80);
        assert!(
            found
                .iter()
                .any(|p| p.starts_with("down would come up 80 %"))
        );
    }

    #[test]
    fn arguments_are_read() {
        let args: Vec<String> = "--in a b --out o.jsonl --allow-thin --name ev-1 --seed 9"
            .split(' ')
            .map(str::to_string)
            .collect();
        let parsed = parse_args(&args).unwrap();
        assert_eq!(parsed.inputs.len(), 2);
        assert_eq!(
            (parsed.seed, parsed.min_reserve, parsed.mix),
            (9, 2500.0, 60)
        );
        assert!(parsed.allow_thin);
        let bad: Vec<String> = ["--in", "a", "--out", "o", "--name", "Bad Name"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert!(parse_args(&bad).is_err());
    }

    #[test]
    fn four_significant_figures() {
        assert_eq!(sig4(1.234_567), 1.235);
        assert_eq!(sig4(28_233.0), 28_230.0);
        assert_eq!(sig4(0.000_123_456), 0.000_123_5);
        assert_eq!(sig4(0.0), 0.0);
    }
}
