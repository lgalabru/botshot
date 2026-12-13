//! The lottery (`docs/games/paper-trail.md`, section 2): who is eligible, the draw from a
//! committed seed, the shortlists, a simulated insider's style and the automatic choice. The
//! draw is a function of the opened seed and the eligible list alone, so anyone can redraw it.

use botshot_kit::Rng;
use serde_json::{Value, json};

use super::{COMPANIES, OUTCOMES};

/// How a simulated insider trades.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Careful,
    Obvious,
}

impl Style {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Careful => "careful",
            Self::Obvious => "obvious",
        }
    }
}

/// Somebody who may be drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Candidate {
    pub code: u32,
    /// A spectator, not a simulated trader.
    pub person: bool,
}

/// One drawn slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Drawn {
    /// From 1.
    pub slot: usize,
    pub code: u32,
    pub person: bool,
    /// Two company indexes, distinct across slots.
    pub shortlist: [usize; 2],
    /// A simulated insider's; `None` for a person.
    pub style: Option<Style>,
}

/// What one trader's last round says about the next draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record {
    pub code: u32,
    pub person: bool,
    /// Fills as taker in the previous round (the warm-up, for round 1).
    pub taker_fills: usize,
    pub opted_out: bool,
    /// An insider in the previous round.
    pub insider_last: bool,
}

/// The eligible, sorted by code: enough fills as taker, not opted out, not an insider last
/// round.
pub fn eligible(records: &[Record], eligible_trades: usize) -> Vec<Candidate> {
    let mut out: Vec<Candidate> = records
        .iter()
        .filter(|r| r.taker_fills >= eligible_trades && !r.opted_out && !r.insider_last)
        .map(|r| Candidate {
            code: r.code,
            person: r.person,
        })
        .collect();
    out.sort_by_key(|c| c.code);
    out
}

/// The draw. Slot 1 from the eligible people when `real_first` and there are any; each later
/// slot from all eligible not yet drawn; then the companies shuffled and dealt in pairs; then
/// each simulated insider's style.
pub fn draw(seed: u64, eligible: &[Candidate], insiders: usize, real_first: bool) -> Vec<Drawn> {
    let mut rng = Rng::new(seed, "draw");
    let mut left: Vec<Candidate> = eligible.to_vec();
    let mut picked: Vec<Candidate> = Vec::new();
    let slots = insiders.min(eligible.len()).min(COMPANIES / 2);
    for slot in 1..=slots {
        let people: Vec<usize> = (0..left.len()).filter(|&i| left[i].person).collect();
        let index = if slot == 1 && real_first && !people.is_empty() {
            people[rng.below(people.len() as u64) as usize]
        } else {
            rng.below(left.len() as u64) as usize
        };
        picked.push(left.remove(index));
    }
    let mut companies: Vec<usize> = (0..COMPANIES).collect();
    rng.shuffle(&mut companies);
    let mut drawn: Vec<Drawn> = picked
        .iter()
        .enumerate()
        .map(|(i, c)| Drawn {
            slot: i + 1,
            code: c.code,
            person: c.person,
            shortlist: [companies[2 * i], companies[2 * i + 1]],
            style: None,
        })
        .collect();
    for d in &mut drawn {
        if !d.person {
            d.style = Some(if rng.chance(0.5) {
                Style::Careful
            } else {
                Style::Obvious
            });
        }
    }
    drawn
}

/// What `pt.lottery_commit` commits to.
pub fn commit_value(round: u32, seed: u64, eligible: &[Candidate], drawn: &[Drawn]) -> Value {
    json!({
        "round": round,
        "seed": seed.to_string(),
        "eligible": eligible.iter().map(|c| c.code).collect::<Vec<_>>(),
        "people": eligible.iter().filter(|c| c.person).map(|c| c.code).collect::<Vec<_>>(),
        "insiders": drawn.iter().map(|d| json!({
            "slot": d.slot,
            "trader": d.code,
            "kind": if d.person { "person" } else { "backfill" },
            "shortlist": d.shortlist,
            "style": d.style.map(Style::as_str),
        })).collect::<Vec<_>>(),
    })
}

/// Redraws from an opened commitment's value and says whether it gives the same slots.
pub fn redraw_matches(opened: &Value, insiders: usize, real_first: bool) -> bool {
    let Some(seed) = opened["seed"].as_str().and_then(|s| s.parse::<u64>().ok()) else {
        return false;
    };
    let people: Vec<u64> = opened["people"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_u64).collect())
        .unwrap_or_default();
    let eligible: Vec<Candidate> = opened["eligible"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_u64)
                .map(|code| Candidate {
                    code: code as u32,
                    person: people.contains(&code),
                })
                .collect()
        })
        .unwrap_or_default();
    let round = opened["round"].as_u64().unwrap_or(0) as u32;
    let again = commit_value(
        round,
        seed,
        &eligible,
        &draw(seed, &eligible, insiders, real_first),
    );
    again["insiders"] == opened["insiders"]
}

/// The choice made for a slot nobody chose in time: `(company, event)`, the company from the
/// shortlist.
pub fn auto_choice(rng: &mut Rng, shortlist: [usize; 2]) -> (usize, usize) {
    let company = shortlist[rng.below(2) as usize];
    let event = 1 + rng.below((OUTCOMES - 1) as u64) as usize;
    (company, event)
}
