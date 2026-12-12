//! The situation bank: reading and checking it, drawing an entry for a call and filling it in,
//! and the commitment the call opens at its reveal.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use botshot_kit::Rng;
use botshot_kit::commit::{Commitment, Opening};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{KINDS, Kind};

const BANK_TEXT: &str = include_str!("situations.toml");
const NAMES_TEXT: &str = include_str!("names.toml");

/// The opening price is drawn from this range, in whole credits.
pub(crate) const OPEN_RANGE: (f64, f64) = (20.0, 200.0);

/// One entry of the bank, as written.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Template {
    pub id: String,
    pub kind: Kind,
    pub sector: String,
    pub v: f64,
    pub vars: BTreeMap<String, (i64, i64)>,
    pub profile: String,
    pub public: Vec<String>,
    pub hidden: String,
    pub facts: Vec<String>,
    pub hints: Vec<String>,
    pub house: Vec<String>,
}

/// A call's situation, filled in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Situation {
    pub id: String,
    pub kind: String,
    pub sector: String,
    pub company: String,
    pub ticker: String,
    pub vars: BTreeMap<String, i64>,
    pub profile: String,
    pub public: Vec<String>,
    pub hidden: String,
    pub facts: Vec<String>,
    pub hints: Vec<String>,
    pub house: Vec<String>,
}

impl Situation {
    pub fn kind(&self) -> Kind {
        Kind::parse(&self.kind).unwrap_or(Kind::Quiet)
    }
}

/// What the call commits to before its briefing and opens at its reveal.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Drawn {
    pub situation: Situation,
    pub open: f64,
    pub multiplier: f64,
    /// The true value: `open × multiplier`, rounded to the tick.
    pub v: f64,
}

impl Drawn {
    pub fn body(&self) -> Value {
        json!({"situation": self.situation, "open": self.open,
               "multiplier": self.multiplier, "v": self.v})
    }
}

fn table_str(table: &toml::Table, key: &str, id: &str) -> Result<String, String> {
    table
        .get(key)
        .and_then(toml::Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("[{id}] needs {key} as text"))
}

fn table_list(
    table: &toml::Table,
    key: &str,
    id: &str,
    required: bool,
) -> Result<Vec<String>, String> {
    match table.get(key) {
        None if !required => Ok(Vec::new()),
        None => Err(format!("[{id}] needs {key}")),
        Some(value) => value
            .as_array()
            .ok_or_else(|| format!("[{id}] {key} must be a list"))?
            .iter()
            .map(|item| {
                item.as_str()
                    .map(str::to_string)
                    .ok_or_else(|| format!("[{id}] {key} must hold only text"))
            })
            .collect(),
    }
}

/// The placeholders in `text`: every `{name}`.
fn placeholders(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        match after.find('}') {
            Some(end) => {
                out.push(after[..end].to_string());
                rest = &after[end + 1..];
            }
            None => break,
        }
    }
    out
}

/// Reads and checks the bank against the names: ids, kinds, bands, placeholders, sectors, and
/// at least two entries of every kind. Errors name the entry.
pub(crate) fn parse_bank(
    text: &str,
    names: &BTreeMap<String, Vec<String>>,
) -> Result<Vec<Template>, String> {
    let root: toml::Table =
        toml::from_str(text).map_err(|e| format!("the bank is not TOML: {e}"))?;
    let mut out = Vec::new();
    for (id, entry) in &root {
        let table = entry
            .as_table()
            .ok_or_else(|| format!("[{id}] must be a table"))?;
        if id.is_empty()
            || !id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            return Err(format!("[{id}] ids are lowercase words joined by hyphens"));
        }
        let meta = table
            .get("meta")
            .and_then(toml::Value::as_table)
            .ok_or_else(|| format!("[{id}] needs meta"))?;
        let kind_text = table_str(meta, "kind", id)?;
        let kind =
            Kind::parse(&kind_text).ok_or_else(|| format!("[{id}] unknown kind {kind_text:?}"))?;
        let sector = table_str(meta, "sector", id)?;
        if !names.get(&sector).is_some_and(|pool| !pool.is_empty()) {
            return Err(format!(
                "[{id}] names.toml has no names for sector {sector:?}"
            ));
        }
        let v = meta
            .get("v")
            .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
            .ok_or_else(|| format!("[{id}] needs meta.v as a number"))?;
        let (lo, hi) = kind.band();
        if !(lo..=hi).contains(&v) {
            return Err(format!(
                "[{id}] v {v} is outside the {} band {lo}–{hi}",
                kind.as_str()
            ));
        }
        let mut vars = BTreeMap::new();
        if let Some(table_vars) = table.get("vars") {
            let table_vars = table_vars
                .as_table()
                .ok_or_else(|| format!("[{id}] vars must be a table"))?;
            for (name, range) in table_vars {
                let pair = range
                    .as_array()
                    .filter(|items| items.len() == 2)
                    .and_then(|items| Some((items[0].as_integer()?, items[1].as_integer()?)))
                    .ok_or_else(|| {
                        format!("[{id}] vars.{name} must be [low, high] whole numbers")
                    })?;
                if pair.0 > pair.1 {
                    return Err(format!("[{id}] vars.{name} has low above high"));
                }
                if name == "co" || name == "tk" {
                    return Err(format!("[{id}] vars may not be called {name}"));
                }
                vars.insert(name.clone(), pair);
            }
        }
        let template = Template {
            id: id.clone(),
            kind,
            sector,
            v,
            profile: table_str(table, "profile", id)?,
            public: table_list(table, "public", id, true)?,
            hidden: table_str(table, "hidden", id)?,
            facts: table_list(table, "facts", id, true)?,
            hints: table_list(table, "hints", id, true)?,
            house: table_list(table, "house", id, false)?,
            vars,
        };
        if template.public.is_empty() || template.facts.is_empty() || template.hints.is_empty() {
            return Err(format!(
                "[{id}] public, facts and hints need at least one line each"
            ));
        }
        for key in table.keys() {
            if ![
                "meta", "vars", "profile", "public", "hidden", "facts", "hints", "house",
            ]
            .contains(&key.as_str())
            {
                return Err(format!("[{id}] unknown key {key:?}"));
            }
        }
        let texts = std::iter::once(&template.profile)
            .chain(&template.public)
            .chain(std::iter::once(&template.hidden))
            .chain(&template.facts)
            .chain(&template.hints)
            .chain(&template.house);
        for text in texts {
            for name in placeholders(text) {
                if name != "co" && name != "tk" && !template.vars.contains_key(&name) {
                    return Err(format!("[{id}] uses {{{name}}}, which is not a var"));
                }
            }
        }
        out.push(template);
    }
    for kind in KINDS {
        let n = out.iter().filter(|t| t.kind == kind).count();
        if n < 2 {
            return Err(format!(
                "the bank has {n} {} entries; it needs two",
                kind.as_str()
            ));
        }
    }
    if out.len() < 24 {
        return Err(format!("the bank has {} entries; it needs 24", out.len()));
    }
    Ok(out)
}

pub(crate) fn parse_names(text: &str) -> Result<BTreeMap<String, Vec<String>>, String> {
    let root: toml::Table =
        toml::from_str(text).map_err(|e| format!("names.toml is not TOML: {e}"))?;
    let mut out = BTreeMap::new();
    for (sector, list) in root {
        let names = list
            .as_array()
            .ok_or_else(|| format!("names.{sector} must be a list"))?
            .iter()
            .map(|name| {
                name.as_str()
                    .map(str::to_string)
                    .ok_or_else(|| format!("names.{sector} must hold only text"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        out.insert(sector, names);
    }
    Ok(out)
}

pub(crate) fn names() -> &'static BTreeMap<String, Vec<String>> {
    static NAMES: OnceLock<BTreeMap<String, Vec<String>>> = OnceLock::new();
    NAMES.get_or_init(|| parse_names(NAMES_TEXT).expect("names.toml is checked by its test"))
}

pub(crate) fn bank() -> &'static [Template] {
    static BANK: OnceLock<Vec<Template>> = OnceLock::new();
    BANK.get_or_init(|| {
        parse_bank(BANK_TEXT, names()).expect("situations.toml is checked by its test")
    })
}

/// A ticker from a name's initials: `Larkspur Freight` → `LRF`, `Kestrelmotive` → `KST`. Short
/// of three initials, the first word's next consonants fill in after its own.
pub(crate) fn ticker(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let initials: Vec<char> = words
        .iter()
        .filter_map(|word| word.chars().find(char::is_ascii_alphabetic))
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if initials.len() >= 3 {
        return initials[..3].iter().collect();
    }
    let need = 3 - initials.len();
    let first = words.first().copied().unwrap_or("");
    let fill: Vec<char> = first
        .chars()
        .skip(1)
        .filter(|c| c.is_ascii_alphabetic() && !"aeiouyAEIOUY".contains(*c))
        .map(|c| c.to_ascii_uppercase())
        .take(need)
        .collect();
    let mut out = String::new();
    if let Some(c) = initials.first() {
        out.push(*c);
    }
    out.extend(fill);
    out.extend(initials.iter().skip(1));
    out
}

fn fill(text: &str, company: &str, ticker: &str, vars: &BTreeMap<String, i64>) -> String {
    let mut out = text.replace("{co}", company).replace("{tk}", ticker);
    for (name, value) in vars {
        out = out.replace(&format!("{{{name}}}"), &value.to_string());
    }
    out
}

/// Rounds to the 0.01 tick.
pub(crate) fn tick(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// Draws call `call`'s situation: an entry not yet used in the match (of `kind`, if set), a
/// company of its sector not yet used, the vars, the opening price and the multiplier.
pub(crate) fn draw(
    bank: &[Template],
    names: &BTreeMap<String, Vec<String>>,
    kind: Option<Kind>,
    used: &BTreeSet<String>,
    used_names: &BTreeSet<String>,
    rng: &mut Rng,
) -> Drawn {
    let of_kind: Vec<&Template> = bank
        .iter()
        .filter(|t| kind.is_none_or(|k| t.kind == k))
        .collect();
    let fresh: Vec<&Template> = of_kind
        .iter()
        .copied()
        .filter(|t| !used.contains(&t.id))
        .collect();
    // A match longer than the bank reuses entries rather than stopping.
    let pool = if fresh.is_empty() { of_kind } else { fresh };
    let template = *rng.pick(&pool).expect("the bank has every kind");
    let sector_names = &names[&template.sector];
    let fresh_names: Vec<&String> = sector_names
        .iter()
        .filter(|name| !used_names.contains(*name))
        .collect();
    let company = if fresh_names.is_empty() {
        rng.pick(sector_names).expect("a sector has names").clone()
    } else {
        (*rng.pick(&fresh_names).expect("a fresh name")).clone()
    };
    let ticker = ticker(&company);
    let vars: BTreeMap<String, i64> = template
        .vars
        .iter()
        .map(|(name, (lo, hi))| (name.clone(), lo + rng.below((hi - lo + 1) as u64) as i64))
        .collect();
    let situation = Situation {
        id: template.id.clone(),
        kind: template.kind.as_str().into(),
        sector: template.sector.clone(),
        company: company.clone(),
        ticker: ticker.clone(),
        profile: fill(&template.profile, &company, &ticker, &vars),
        public: template
            .public
            .iter()
            .map(|t| fill(t, &company, &ticker, &vars))
            .collect(),
        hidden: fill(&template.hidden, &company, &ticker, &vars),
        facts: template
            .facts
            .iter()
            .map(|t| fill(t, &company, &ticker, &vars))
            .collect(),
        hints: template
            .hints
            .iter()
            .map(|t| fill(t, &company, &ticker, &vars))
            .collect(),
        house: template
            .house
            .iter()
            .map(|t| fill(t, &company, &ticker, &vars))
            .collect(),
        vars,
    };
    let open = rng.range(OPEN_RANGE.0, OPEN_RANGE.1).round();
    let (lo, hi) = template.kind.band();
    let multiplier =
        ((template.v * rng.range(0.95, 1.05)).clamp(lo, hi) * 10_000.0).round() / 10_000.0;
    let v = tick(open * multiplier);
    Drawn {
        situation,
        open,
        multiplier,
        v,
    }
}

/// The commitment over the filled-in situation, the multiplier and V.
pub(crate) fn commit(drawn: &Drawn, seed: u64, call: u32) -> (Commitment, Opening) {
    Commitment::commit(&drawn.body(), seed, &format!("situation/{call}"))
}
