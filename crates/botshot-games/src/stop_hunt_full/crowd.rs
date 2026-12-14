//! The crowd's chips: balances, each match's parimutuel pool and the bracket pool, in a kit
//! [`Ledger`] the match carries from round to round.

use std::collections::{BTreeMap, BTreeSet};

use botshot_kit::ledger::Ledger;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The bracket pool's account.
pub(crate) const BRACKET_POOL: &str = "bracket_pool";
/// Where integer remainders go.
pub(crate) const HOUSE: &str = "crowd_house";

/// A match's pool account.
pub(crate) fn pool_account(round: usize, match_no: usize) -> String {
    format!("pool:{round}:{match_no}")
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Pick {
    pub id: u64,
    pub spectator: String,
    pub round: usize,
    pub match_no: usize,
    pub seat_id: String,
    pub stake: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub id: u64,
    pub picks: Vec<String>,
    pub paid: i64,
}

/// One match's pool, settled.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Payout {
    pub pool: i64,
    pub paid: BTreeMap<String, i64>,
    pub refunded: BTreeMap<String, i64>,
    pub remainder: i64,
    /// Picks on the winner.
    pub winners: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CrowdError {
    BadStake,
    Insufficient,
}

/// What the match carries from round to round.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Crowd {
    pub ledger: Ledger,
    pub start: i64,
    pub fee: i64,
    pub funded: BTreeSet<String>,
    /// Open match picks, this round's.
    pub picks: Vec<Pick>,
    /// Bracket entries by spectator.
    pub entries: BTreeMap<String, Entry>,
    pub next_pick: u64,
    pub next_entry: u64,
    pub won: BTreeMap<String, i64>,
    /// Every pick this round, settled ones included, for the spectator's own view.
    pub history: Vec<Pick>,
    pub bracket_paid: bool,
    /// This round's totals, for the results.
    pub pickers: BTreeSet<String>,
    pub staked: i64,
    pub paid_out: i64,
    pub refunded: i64,
}

impl Crowd {
    #[cfg(test)]
    pub fn new(start: i64, fee: i64) -> Self {
        Self {
            start,
            fee,
            ..Self::default()
        }
    }

    /// The crowd as the last round left it, or a new one. A round's own totals start at zero.
    pub fn from_carry(carry: &Value, start: i64, fee: i64) -> Self {
        let mut crowd: Crowd = serde_json::from_value(carry.clone()).unwrap_or_default();
        crowd.start = start;
        crowd.fee = fee;
        crowd.picks.clear();
        crowd.history.clear();
        crowd.pickers.clear();
        crowd.staked = 0;
        crowd.paid_out = 0;
        crowd.refunded = 0;
        crowd
    }

    pub fn carry(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }

    /// Gives a spectator their starting chips the first time they are seen.
    pub fn fund(&mut self, spectator: &str) -> bool {
        if !self.funded.insert(spectator.to_string()) {
            return false;
        }
        if self.start > 0 {
            self.ledger
                .mint(spectator, self.start, "joined the crowd")
                .expect("a starting balance is positive");
        }
        true
    }

    pub fn balance(&self, spectator: &str) -> i64 {
        self.ledger.balance(spectator)
    }

    pub fn pool(&self, round: usize, match_no: usize) -> i64 {
        self.ledger.balance(&pool_account(round, match_no))
    }

    pub fn bracket_pool(&self) -> i64 {
        self.ledger.balance(BRACKET_POOL)
    }

    /// Open stakes per seat on one match.
    pub fn stakes(&self, round: usize, match_no: usize) -> BTreeMap<String, i64> {
        let mut out = BTreeMap::new();
        for pick in self
            .picks
            .iter()
            .filter(|p| p.round == round && p.match_no == match_no)
        {
            *out.entry(pick.seat_id.clone()).or_insert(0) += pick.stake;
        }
        out
    }

    pub fn pick(
        &mut self,
        spectator: &str,
        round: usize,
        match_no: usize,
        seat_id: &str,
        stake: i64,
    ) -> Result<Pick, CrowdError> {
        if stake < 1 {
            return Err(CrowdError::BadStake);
        }
        if self.balance(spectator) < stake {
            return Err(CrowdError::Insufficient);
        }
        self.ledger
            .transfer(spectator, &pool_account(round, match_no), stake, "pick")
            .map_err(|_| CrowdError::Insufficient)?;
        self.next_pick += 1;
        let pick = Pick {
            id: self.next_pick,
            spectator: spectator.into(),
            round,
            match_no,
            seat_id: seat_id.into(),
            stake,
        };
        self.picks.push(pick.clone());
        self.history.push(pick.clone());
        self.pickers.insert(spectator.into());
        self.staked += stake;
        Ok(pick)
    }

    /// Settles one match's pool: pro rata among the stakes on the winner, the integer
    /// remainder to the crowd house; every stake back when none is on the winner or `refund`.
    pub fn settle(
        &mut self,
        round: usize,
        match_no: usize,
        winner: Option<&str>,
        refund: bool,
    ) -> Payout {
        let account = pool_account(round, match_no);
        let pool = self.ledger.balance(&account);
        let (mine, rest): (Vec<Pick>, Vec<Pick>) = std::mem::take(&mut self.picks)
            .into_iter()
            .partition(|p| p.round == round && p.match_no == match_no);
        self.picks = rest;
        let mut payout = Payout {
            pool,
            ..Payout::default()
        };
        let on_winner: i64 = mine
            .iter()
            .filter(|p| Some(p.seat_id.as_str()) == winner)
            .map(|p| p.stake)
            .sum();
        if refund || on_winner == 0 {
            for pick in &mine {
                *payout.refunded.entry(pick.spectator.clone()).or_insert(0) += pick.stake;
            }
            for (spectator, amount) in &payout.refunded {
                self.ledger
                    .transfer(&account, spectator, *amount, "refund")
                    .expect("the pool holds every stake");
                self.refunded += amount;
            }
            return payout;
        }
        for pick in mine.iter().filter(|p| Some(p.seat_id.as_str()) == winner) {
            let share = (i128::from(pool) * i128::from(pick.stake) / i128::from(on_winner)) as i64;
            *payout.paid.entry(pick.spectator.clone()).or_insert(0) += share;
            payout.winners += 1;
        }
        for (spectator, amount) in &payout.paid {
            if *amount > 0 {
                self.ledger
                    .transfer(&account, spectator, *amount, "pick won")
                    .expect("the shares sum to at most the pool");
                *self.won.entry(spectator.clone()).or_insert(0) += amount;
                self.paid_out += amount;
            }
        }
        payout.remainder = self.ledger.balance(&account);
        if payout.remainder > 0 {
            self.ledger
                .transfer(&account, HOUSE, payout.remainder, "remainder")
                .expect("the remainder is in the pool");
        }
        payout
    }

    /// Enters or replaces a spectator's bracket. The first entry pays the fee; a resend is
    /// free. Returns the entry and what was paid now.
    pub fn enter(
        &mut self,
        spectator: &str,
        picks: Vec<String>,
    ) -> Result<(Entry, i64), CrowdError> {
        if let Some(entry) = self.entries.get_mut(spectator) {
            entry.picks = picks;
            return Ok((entry.clone(), 0));
        }
        if self.balance(spectator) < self.fee {
            return Err(CrowdError::Insufficient);
        }
        if self.fee > 0 {
            self.ledger
                .transfer(spectator, BRACKET_POOL, self.fee, "bracket")
                .map_err(|_| CrowdError::Insufficient)?;
        }
        self.next_entry += 1;
        let entry = Entry {
            id: self.next_entry,
            picks,
            paid: self.fee,
        };
        self.entries.insert(spectator.into(), entry.clone());
        Ok((entry, self.fee))
    }

    /// Pays the bracket pool to the top score, ties split, the remainder to the crowd house.
    pub fn pay_bracket(&mut self, scores: &BTreeMap<String, i64>) -> Payout {
        let pool = self.bracket_pool();
        let mut payout = Payout {
            pool,
            ..Payout::default()
        };
        if self.bracket_paid {
            return payout;
        }
        self.bracket_paid = true;
        let Some(top) = scores.values().copied().max() else {
            return payout;
        };
        let winners: Vec<&String> = scores
            .iter()
            .filter(|(_, points)| **points == top)
            .map(|(id, _)| id)
            .collect();
        payout.winners = winners.len();
        if pool > 0 && !winners.is_empty() {
            let share = pool / winners.len() as i64;
            for id in winners {
                if share > 0 {
                    self.ledger
                        .transfer(BRACKET_POOL, id, share, "bracket won")
                        .expect("the shares sum to at most the pool");
                    *self.won.entry(id.clone()).or_insert(0) += share;
                    self.paid_out += share;
                }
                payout.paid.insert(id.clone(), share);
            }
        }
        payout.remainder = self.bracket_pool();
        if payout.remainder > 0 {
            self.ledger
                .transfer(BRACKET_POOL, HOUSE, payout.remainder, "remainder")
                .expect("the remainder is in the pool");
        }
        payout
    }

    /// The conservation check: balances, pools and the house sum to what was minted.
    pub fn check(&self) -> Value {
        let mut balances = 0;
        let mut pools = 0;
        for (id, b) in self.ledger.balances() {
            if id.starts_with("pool:") {
                pools += b;
            } else if id != BRACKET_POOL && id != HOUSE {
                balances += b;
            }
        }
        let bracket = self.bracket_pool();
        let house = self.ledger.balance(HOUSE);
        let total = self.ledger.minted() - self.ledger.burned();
        let open: i64 = self.picks.iter().map(|p| p.stake).sum();
        let ok = balances + pools + bracket + house == total
            && self.ledger.check().is_ok()
            && open == pools;
        json!({"balances": balances, "pools": pools, "bracket_pool": bracket, "house": house,
               "total": total, "ok": ok})
    }
}
