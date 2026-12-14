//! The hand bank: its JSON-lines format (`BankHeader`, then `BankHand`s), reading and checking
//! a bank, the sample the repository ships, and the event banks in the server's data directory.
//!
//! The bank tool (`src/bin/last_call_bank.rs`) writes these types; the game reads them.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The sample bank: every eligible collected hand, answers public. For `demo`, `quick_test` and
/// tests only.
pub const SAMPLE_TEXT: &str = include_str!("../../data/last_call/sample.jsonl");
/// The `bank` setting's value for [`SAMPLE_TEXT`].
pub const SAMPLE: &str = "sample";
/// Event banks live in `<data_dir>/last_call/<name>.jsonl`.
pub const DIR: &str = "last_call";
pub const VERSION: u32 = 1;
pub const HORIZON_MIN: u32 = 60;
pub const BAND_DOWN: f64 = 0.5;
pub const BAND_UP: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Down,
    Between,
    Up,
}

pub const ANSWERS: [Answer; 3] = [Answer::Down, Answer::Between, Answer::Up];

impl Answer {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Down => "down",
            Self::Between => "between",
            Self::Up => "up",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Down => 0,
            Self::Between => 1,
            Self::Up => 2,
        }
    }

    /// The answer a ratio falls in: `down` below the lower band, `up` above the upper.
    pub fn of_ratio(ratio: f64, bands: &Bands) -> Self {
        if ratio < bands.down {
            Self::Down
        } else if ratio > bands.up {
            Self::Up
        } else {
            Self::Between
        }
    }
}

/// A number per answer: chips staked, hands counted, or shares in percent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Split {
    pub down: i64,
    pub between: i64,
    pub up: i64,
}

impl Split {
    pub fn new(down: i64, between: i64, up: i64) -> Self {
        Self { down, between, up }
    }

    pub fn get(&self, answer: Answer) -> i64 {
        match answer {
            Answer::Down => self.down,
            Answer::Between => self.between,
            Answer::Up => self.up,
        }
    }

    pub fn add(&mut self, answer: Answer, n: i64) {
        match answer {
            Answer::Down => self.down += n,
            Answer::Between => self.between += n,
            Answer::Up => self.up += n,
        }
    }

    pub fn plus(&self, other: &Split) -> Split {
        Split::new(
            self.down + other.down,
            self.between + other.between,
            self.up + other.up,
        )
    }

    pub fn total(&self) -> i64 {
        self.down + self.between + self.up
    }

    pub fn as_array(&self) -> [i64; 3] {
        [self.down, self.between, self.up]
    }

    /// Whole percentages that add up to 100 (largest remainder), or all zero for an empty split.
    pub fn percent(&self) -> Split {
        let total = self.total();
        if total <= 0 {
            return Split::default();
        }
        let parts = self.as_array();
        let mut out = [0i64; 3];
        let mut rest: Vec<(i64, usize)> = Vec::new();
        for (i, &p) in parts.iter().enumerate() {
            out[i] = p * 100 / total;
            rest.push((p * 100 % total, i));
        }
        let left = 100 - out.iter().sum::<i64>();
        rest.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        for &(_, i) in rest.iter().take(left.max(0) as usize) {
            out[i] += 1;
        }
        Split::new(out[0], out[1], out[2])
    }

    /// The answer with the largest part; ties go to the earlier answer.
    pub fn top(&self) -> Answer {
        let mut best = Answer::Down;
        for answer in ANSWERS {
            if self.get(answer) > self.get(best) {
                best = answer;
            }
        }
        best
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PoolKind {
    /// Left a launch platform's bonding curve for an open pool.
    Graduated,
    /// Still on the bonding curve.
    Curve,
}

impl PoolKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Graduated => "graduated",
            Self::Curve => "curve",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bands {
    pub down: f64,
    pub up: f64,
}

impl Default for Bands {
    fn default() -> Self {
        Self {
            down: BAND_DOWN,
            up: BAND_UP,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    pub graduated: Split,
    pub curve: Split,
}

impl Counts {
    pub fn of(&self, kind: PoolKind) -> &Split {
        match kind {
            PoolKind::Graduated => &self.graduated,
            PoolKind::Curve => &self.curve,
        }
    }

    pub fn of_mut(&mut self, kind: PoolKind) -> &mut Split {
        match kind {
            PoolKind::Graduated => &mut self.graduated,
            PoolKind::Curve => &mut self.curve,
        }
    }

    /// The share of each answer expected when `mix_graduated` % of hands are graduated pools,
    /// in percent. A kind with no hands gives its share to the other.
    pub fn expected(&self, mix_graduated: i64) -> [f64; 3] {
        let (g, c) = (self.graduated.total(), self.curve.total());
        let mut w = (mix_graduated.clamp(0, 100) as f64) / 100.0;
        if g == 0 {
            w = 0.0;
        }
        if c == 0 {
            w = 1.0;
        }
        let mut out = [0.0; 3];
        for answer in ANSWERS {
            let gs = if g > 0 {
                self.graduated.get(answer) as f64 / g as f64
            } else {
                0.0
            };
            let cs = if c > 0 {
                self.curve.get(answer) as f64 / c as f64
            } else {
                0.0
            };
            out[answer.index()] = 100.0 * (w * gs + (1.0 - w) * cs);
        }
        out
    }

    /// [`Counts::expected`] as whole percentages that add up to 100: the prior players see.
    pub fn prior(&self, mix_graduated: i64) -> Split {
        let shares = self.expected(mix_graduated);
        // Hundredths of a percent, then the largest-remainder rounding of `Split::percent`.
        let scaled: Vec<i64> = shares.iter().map(|s| (s * 100.0).round() as i64).collect();
        Split::new(scaled[0], scaled[1], scaled[2]).percent()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BankHeader {
    pub kind: String,
    pub version: u32,
    pub name: String,
    pub built_at: String,
    /// The first and last hour of collection, ISO 8601 in UTC.
    pub collected: [String; 2],
    pub horizon_min: u32,
    pub bands: Bands,
    pub min_reserve_usd: f64,
    pub counts: Counts,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wallet {
    pub w: String,
    pub buys: u32,
    pub sells: u32,
    pub buy_usd: i64,
    pub sell_usd: i64,
    pub first_s: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Trade {
    pub t_s: i64,
    pub side: String,
    pub usd: i64,
    pub w: String,
}

/// The trades before the cut, summarized, with wallets relabelled `W1`…`W6` per hand.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Flow {
    pub window_s: i64,
    pub trades: u32,
    pub dust: u32,
    pub buys: u32,
    pub sells: u32,
    pub buy_usd: i64,
    pub sell_usd: i64,
    pub traders: u32,
    pub buyers: u32,
    pub sellers: u32,
    pub top3_buy_share: f64,
    pub wallets: Vec<Wallet>,
    pub largest: Vec<Trade>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Outcome {
    pub ratio: f64,
    pub drained_at_min: Option<u32>,
    pub answer: Answer,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BankHand {
    pub kind: String,
    pub id: String,
    pub pool_kind: PoolKind,
    pub shown_min: u32,
    /// `[min, o, h, l, c, vol_usd]` per minute from the launch minute, prices over the first open.
    pub candles: Vec<Vec<f64>>,
    pub flow: Flow,
    /// `[min, o, h, l, c, vol_usd]` per minute after the cut, prices over the price at the cut.
    pub reveal: Vec<Vec<f64>>,
    pub outcome: Outcome,
}

/// A bank, read and checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Bank {
    pub name: String,
    pub header: BankHeader,
    pub hands: Vec<BankHand>,
    /// Lowercase hex SHA-256 of the file's bytes.
    pub digest: String,
}

impl Bank {
    pub fn hand(&self, id: &str) -> Option<&BankHand> {
        self.hands.iter().find(|hand| hand.id == id)
    }

    pub fn count(&self, kind: PoolKind) -> usize {
        self.hands.iter().filter(|h| h.pool_kind == kind).count()
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Reads and checks a bank. Errors name the line.
pub fn parse(name: &str, text: &str) -> Result<Bank, String> {
    let mut lines = text
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty());
    let Some((n, first)) = lines.next() else {
        return Err("the bank is empty".into());
    };
    let header: BankHeader =
        serde_json::from_str(first).map_err(|e| format!("line {}: {e}", n + 1))?;
    if header.kind != "header" {
        return Err(format!("line {}: the first line is not the header", n + 1));
    }
    if header.version != VERSION {
        return Err(format!(
            "line {}: version {} (this server reads {VERSION})",
            n + 1,
            header.version
        ));
    }
    if !(header.bands.down > 0.0 && header.bands.down < 1.0 && header.bands.up > 1.0) {
        return Err(format!(
            "line {}: the bands must be below and above 1",
            n + 1
        ));
    }
    let mut hands = Vec::new();
    let mut ids = BTreeSet::new();
    let mut counts = Counts::default();
    for (n, line) in lines {
        let hand: BankHand =
            serde_json::from_str(line).map_err(|e| format!("line {}: {e}", n + 1))?;
        if let Some(problem) = check_hand(&hand, &header.bands) {
            return Err(format!("line {} ({}): {problem}", n + 1, hand.id));
        }
        if !ids.insert(hand.id.clone()) {
            return Err(format!("line {}: duplicate id {}", n + 1, hand.id));
        }
        counts.of_mut(hand.pool_kind).add(hand.outcome.answer, 1);
        hands.push(hand);
    }
    if counts != header.counts {
        return Err("the header's counts do not match the hands".into());
    }
    Ok(Bank {
        name: name.into(),
        header,
        hands,
        digest: sha256_hex(text.as_bytes()),
    })
}

fn check_hand(hand: &BankHand, bands: &Bands) -> Option<String> {
    let row_ok = |row: &Vec<f64>| row.len() == 6 && row.iter().all(|x| x.is_finite());
    if hand.kind != "hand" {
        return Some("not a hand".into());
    }
    if hand.id.is_empty() || hand.id.len() > 16 {
        return Some("a bad id".into());
    }
    if hand.candles.len() != hand.shown_min as usize || hand.candles.len() < 3 {
        return Some(format!(
            "{} candles for {} minutes shown",
            hand.candles.len(),
            hand.shown_min
        ));
    }
    if !hand.candles.iter().all(row_ok) || !hand.reveal.iter().all(row_ok) {
        return Some("a candle is not six numbers".into());
    }
    if hand.reveal.len() > HORIZON_MIN as usize {
        return Some("the reveal runs past the horizon".into());
    }
    let outcome = &hand.outcome;
    if !(outcome.ratio.is_finite() && outcome.ratio >= 0.0) {
        return Some("a bad ratio".into());
    }
    if outcome.drained_at_min.is_some() && outcome.ratio != 0.0 {
        return Some("a drained hand's ratio is 0".into());
    }
    if Answer::of_ratio(outcome.ratio, bands) != outcome.answer {
        return Some("the answer does not match the ratio".into());
    }
    if hand.flow.wallets.len() > 6 || hand.flow.largest.len() > 6 {
        return Some("the flow lists more than six".into());
    }
    None
}

/// The sample bank, read once. A broken sample is caught by the tests.
pub fn sample() -> Result<&'static Bank, String> {
    static BANK: OnceLock<Result<Bank, String>> = OnceLock::new();
    BANK.get_or_init(|| parse(SAMPLE, SAMPLE_TEXT))
        .as_ref()
        .map_err(Clone::clone)
}

/// Whether `name` may name an event bank: lowercase letters, digits, `-` and `_`.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

fn bank_path(data_dir: &Path, name: &str) -> PathBuf {
    data_dir.join(DIR).join(format!("{name}.jsonl"))
}

/// The event banks in the data directory, by name, sorted. `sample` is not among them.
pub fn event_banks(data_dir: Option<&Path>) -> Vec<String> {
    let Some(dir) = data_dir else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir.join(DIR)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            let stem = name.strip_suffix(".jsonl")?;
            (valid_name(stem) && stem != SAMPLE).then(|| stem.to_string())
        })
        .collect();
    names.sort();
    names
}

/// Loads the bank a match names.
pub fn load(name: &str, data_dir: Option<&Path>) -> Result<Bank, String> {
    if name == SAMPLE {
        return sample().cloned();
    }
    if !valid_name(name) {
        return Err(format!("{name:?} is not a bank name"));
    }
    let Some(dir) = data_dir else {
        return Err(format!(
            "the bank {name:?} is missing: this server has no data directory"
        ));
    };
    let path = bank_path(dir, name);
    let text = std::fs::read_to_string(&path)
        .map_err(|_| format!("the bank {name:?} is missing from the data directory"))?;
    parse(name, &text).map_err(|problem| format!("the bank {name:?} is invalid: {problem}"))
}

// ---- Time, without a calendar library ------------------------------------------------------

/// Days since 1970-01-01 of a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Seconds since the epoch of `YYYY-MM-DDTHH:MM[:SS]Z` (fractions ignored).
pub fn iso_to_unix(text: &str) -> Option<i64> {
    let text = text.trim().strip_suffix('Z')?;
    let (date, time) = text.split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.split(':');
    let hh: i64 = t.next()?.parse().ok()?;
    let mm: i64 = t.next()?.parse().ok()?;
    let ss: i64 = match t.next() {
        Some(s) => s.split('.').next()?.parse().ok()?,
        None => 0,
    };
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) || hh > 23 || mm > 59 || ss > 60 {
        return None;
    }
    Some(days_from_civil(y, m, day) * 86_400 + hh * 3600 + mm * 60 + ss)
}

/// `YYYY-MM-DDTHH:MM:SSZ` of seconds since the epoch.
pub fn unix_to_iso(t: i64) -> String {
    let (y, m, d) = civil_from_days(t.div_euclid(86_400));
    let s = t.rem_euclid(86_400);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        s / 3600,
        s / 60 % 60,
        s % 60
    )
}

/// Hours from the bank's last hour of collection to `now`.
pub fn age_hours(header: &BankHeader, now_unix: i64) -> Option<f64> {
    let last = iso_to_unix(&header.collected[1])?;
    Some((now_unix - last) as f64 / 3600.0)
}

pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_round_trip() {
        for t in [0, 951_782_400, 1_797_096_621, 4_102_444_799] {
            assert_eq!(iso_to_unix(&unix_to_iso(t)), Some(t));
        }
        assert_eq!(unix_to_iso(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(
            iso_to_unix("2026-12-12T17:00Z"),
            iso_to_unix("2026-12-12T17:00:00Z")
        );
        assert_eq!(iso_to_unix("2026-12-12 17:00:00"), None);
    }

    #[test]
    fn percentages_add_up_to_a_hundred() {
        assert_eq!(Split::new(1, 1, 1).percent(), Split::new(34, 33, 33));
        assert_eq!(Split::new(0, 0, 0).percent(), Split::default());
        assert_eq!(Split::new(10, 30, 0).percent(), Split::new(25, 75, 0));
    }

    #[test]
    fn the_prior_mixes_the_kinds() {
        let counts = Counts {
            graduated: Split::new(10, 1, 1),
            curve: Split::new(0, 11, 0),
        };
        // 0.6 × 10/12 = 50 %, 0.6 × 1/12 + 0.4 = 45 %, 0.6 × 1/12 = 5 %.
        assert_eq!(counts.prior(60), Split::new(50, 45, 5));
        assert_eq!(counts.prior(100), Split::new(84, 8, 8));
        assert_eq!(counts.prior(0), Split::new(0, 100, 0));
    }

    #[test]
    fn the_sample_bank_reads_and_passes_its_checks() {
        let bank = sample().expect("the sample bank is valid");
        assert!(bank.hands.len() >= 12, "{} hands", bank.hands.len());
        assert!(SAMPLE_TEXT.len() < 400 * 1024);
        for hand in &bank.hands {
            assert!((8..=12).contains(&hand.shown_min) || hand.shown_min >= 3);
            assert!(hand.flow.trades > 0);
        }
    }

    #[test]
    fn a_broken_bank_names_its_line() {
        let text = SAMPLE_TEXT.lines().take(2).collect::<Vec<_>>().join("\n");
        let error = parse("x", &text).unwrap_err();
        assert!(error.contains("counts"), "{error}");
        let mut lines: Vec<String> = SAMPLE_TEXT.lines().map(str::to_string).collect();
        lines[1] = lines[1].replacen("\"kind\":\"hand\"", "\"kind\":\"hint\"", 1);
        let error = parse("x", &lines.join("\n")).unwrap_err();
        assert!(error.starts_with("line 2"), "{error}");
        assert!(parse("x", "").is_err());
    }
}
