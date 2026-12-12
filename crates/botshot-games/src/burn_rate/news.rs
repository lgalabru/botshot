//! The news bank and the wire: which items run, on which token, when, and how they move fair
//! value. The schedule is committed at stage start and opened at the end.

use std::sync::OnceLock;

use botshot_kit::Rng;
use botshot_kit::commit::{Commitment, Opening};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{SYMS, Sym};

/// The bank, one JSON item per line.
pub(crate) const BANK_TEXT: &str = include_str!("../../data/burn_rate/news.jsonl");

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct NewsItem {
    pub id: String,
    pub class: String,
    pub headline: String,
    pub body: String,
    pub meaning: String,
    /// How it reads: −1, 0 or 1.
    pub surface: i8,
    /// The true move of fair value, in percent.
    pub impact_pct: f64,
}

impl NewsItem {
    /// The item with `{T}` and `{N}` filled in for a token.
    pub fn for_token(&self, sym: Sym) -> Self {
        let fill = |text: &str| text.replace("{T}", sym.as_str()).replace("{N}", sym.name());
        Self {
            headline: fill(&self.headline),
            body: fill(&self.body),
            meaning: fill(&self.meaning),
            ..self.clone()
        }
    }

    pub fn true_sign(&self) -> i8 {
        if self.impact_pct > 0.0 {
            1
        } else if self.impact_pct < 0.0 {
            -1
        } else {
            0
        }
    }
}

/// Reads and checks the bank. Errors name the line.
pub(crate) fn parse_bank(text: &str) -> Result<Vec<NewsItem>, String> {
    let mut items: Vec<NewsItem> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let item: NewsItem =
            serde_json::from_str(line).map_err(|e| format!("line {}: {e}", n + 1))?;
        let problem = if !super::CLASSES.contains(&item.class.as_str()) {
            Some(format!("unknown class {:?}", item.class))
        } else if item.headline.len() > 100 {
            Some(format!("headline is {} bytes", item.headline.len()))
        } else if item.body.len() > 400 {
            Some(format!("body is {} bytes", item.body.len()))
        } else if item.meaning.len() > 160 {
            Some(format!("meaning is {} bytes", item.meaning.len()))
        } else if !(-1..=1).contains(&item.surface) {
            Some("surface must be -1, 0 or 1".into())
        } else if !(-10.0..=10.0).contains(&item.impact_pct) || item.impact_pct == 0.0 {
            Some("impact_pct must be non-zero, within ±10".into())
        } else if items.iter().any(|other| other.id == item.id) {
            Some(format!("duplicate id {}", item.id))
        } else {
            None
        };
        if let Some(problem) = problem {
            return Err(format!("line {} ({}): {problem}", n + 1, item.id));
        }
        items.push(item);
    }
    Ok(items)
}

/// The bank, parsed once. A broken bank is a build error caught by the tests.
pub(crate) fn bank() -> &'static [NewsItem] {
    static BANK: OnceLock<Vec<NewsItem>> = OnceLock::new();
    BANK.get_or_init(|| parse_bank(BANK_TEXT).unwrap_or_default())
}

/// Lowercase hex SHA-256 of the bank's text.
pub(crate) fn bank_digest() -> String {
    Sha256::digest(BANK_TEXT.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// One item on the schedule.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Scheduled {
    /// The item with its token filled in.
    pub item: NewsItem,
    pub sym: Sym,
    pub at_ms: u64,
}

impl Scheduled {
    pub fn json(&self) -> Value {
        json!({
            "id": self.item.id, "sym": self.sym.as_str(), "at_ms": self.at_ms,
            "class": self.item.class, "impact_pct": self.item.impact_pct,
        })
    }
}

/// Draws the schedule: items from the allowed classes without repeats, at seeded gaps between
/// `min_ms` and `max_ms`, each bound to a token by seeded draw, until the stage ends. An item is
/// not published so late that it cannot land before the bell.
pub(crate) fn draw(
    bank: &[NewsItem],
    classes: &[String],
    duration_ms: u64,
    min_ms: u64,
    max_ms: u64,
    land_by_ms: u64,
    rng: &mut Rng,
) -> Vec<Scheduled> {
    let mut pool: Vec<&NewsItem> = bank
        .iter()
        .filter(|item| classes.contains(&item.class))
        .collect();
    rng.shuffle(&mut pool);
    let mut out = Vec::new();
    let mut at = 0u64;
    for item in pool {
        let gap = min_ms + rng.below(max_ms.saturating_sub(min_ms) + 1);
        at += gap.max(1);
        if at + land_by_ms >= duration_ms {
            break;
        }
        let sym = SYMS[rng.below(SYMS.len() as u64) as usize];
        out.push(Scheduled {
            item: item.for_token(sym),
            sym,
            at_ms: at,
        });
    }
    out
}

/// The schedule as committed: ids, tokens, times and the hidden impacts.
pub(crate) fn schedule_value(schedule: &[Scheduled]) -> Value {
    Value::Array(schedule.iter().map(Scheduled::json).collect())
}

pub(crate) fn commit(schedule: &[Scheduled], seed: u64) -> (Commitment, Opening) {
    Commitment::commit(&schedule_value(schedule), seed, "burn_rate.news")
}

/// `x^(1/n)` for `x > 0`, by Newton's method on plain arithmetic, so it is the same everywhere.
pub(crate) fn nth_root(x: f64, n: u32) -> f64 {
    if n <= 1 || x <= 0.0 {
        return x;
    }
    let pow = |base: f64, k: u32| (0..k).fold(1.0, |acc, _| acc * base);
    let mut r = 1.0 + (x - 1.0) / f64::from(n);
    for _ in 0..60 {
        let next = (f64::from(n - 1) * r + x / pow(r, n - 1)) / f64::from(n);
        if (next - r).abs() < 1e-15 {
            r = next;
            break;
        }
        r = next;
    }
    r
}
