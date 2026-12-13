//! The crowd's chips and the one backing pool (section 6). Crowd chips are their own currency in
//! their own [`Ledger`], apart from the exchange's credits.

use std::collections::{BTreeMap, BTreeSet};

use botshot_kit::ledger::Ledger;
use serde_json::{Value, json};

/// The pool's account in the crowd ledger.
pub(crate) const POOL: &str = "pool";
/// Where integer remainders, and the whole pool when nobody backed the winner, go.
pub(crate) const HOUSE: &str = "crowd_house";

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Backing {
    pub id: u64,
    pub spectator: String,
    pub seat_id: String,
    pub stake: i64,
}

/// The pool, settled at the end.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Payout {
    pub pool: i64,
    /// Per spectator, what they were paid.
    pub paid: BTreeMap<String, i64>,
    pub remainder: i64,
    /// Backings on the winner.
    pub winners: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CrowdError {
    BadStake,
    Insufficient,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Crowd {
    pub ledger: Ledger,
    pub start: i64,
    pub funded: BTreeSet<String>,
    pub backings: Vec<Backing>,
    next: u64,
    pub won: BTreeMap<String, i64>,
    pub backers: BTreeSet<String>,
    pub staked: i64,
    pub paid_out: i64,
}

impl Crowd {
    pub fn new(start: i64) -> Self {
        Self {
            start,
            ..Self::default()
        }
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

    pub fn pool(&self) -> i64 {
        self.ledger.balance(POOL)
    }

    /// Stakes per seat.
    pub fn stakes(&self) -> BTreeMap<String, i64> {
        let mut out = BTreeMap::new();
        for b in &self.backings {
            *out.entry(b.seat_id.clone()).or_insert(0) += b.stake;
        }
        out
    }

    pub fn back(&mut self, spectator: &str, seat_id: &str, stake: i64) -> Result<u64, CrowdError> {
        if stake < 1 {
            return Err(CrowdError::BadStake);
        }
        if self.balance(spectator) < stake {
            return Err(CrowdError::Insufficient);
        }
        self.ledger
            .transfer(spectator, POOL, stake, "backing")
            .map_err(|_| CrowdError::Insufficient)?;
        self.next += 1;
        self.backings.push(Backing {
            id: self.next,
            spectator: spectator.into(),
            seat_id: seat_id.into(),
            stake,
        });
        self.backers.insert(spectator.into());
        self.staked += stake;
        Ok(self.next)
    }

    /// Hands back every stake on a seat that can no longer win (disqualified).
    pub fn refund_seat(&mut self, seat_id: &str) -> BTreeMap<String, i64> {
        let (back, keep): (Vec<Backing>, Vec<Backing>) = std::mem::take(&mut self.backings)
            .into_iter()
            .partition(|b| b.seat_id == seat_id);
        self.backings = keep;
        self.refund(back)
    }

    fn refund(&mut self, back: Vec<Backing>) -> BTreeMap<String, i64> {
        let mut refunds: BTreeMap<String, i64> = BTreeMap::new();
        for b in back {
            *refunds.entry(b.spectator).or_insert(0) += b.stake;
        }
        for (spectator, amount) in &refunds {
            self.ledger
                .transfer(POOL, spectator, *amount, "backing refunded")
                .expect("stakes are in the pool");
            self.staked -= amount;
        }
        refunds
    }

    /// The end: stakes on `winner` share the pool pro rata, by integer division; the remainder,
    /// or the whole pool when nobody backed the winner, goes to the crowd house.
    pub fn settle(&mut self, winner: Option<&str>) -> Payout {
        let pool = self.pool();
        let backings = std::mem::take(&mut self.backings);
        let winning: Vec<&Backing> = backings
            .iter()
            .filter(|b| Some(b.seat_id.as_str()) == winner)
            .collect();
        let total: i64 = winning.iter().map(|b| b.stake).sum();
        let mut paid: BTreeMap<String, i64> = BTreeMap::new();
        if total > 0 {
            for b in &winning {
                let share = (i128::from(pool) * i128::from(b.stake) / i128::from(total)) as i64;
                *paid.entry(b.spectator.clone()).or_insert(0) += share;
            }
            for (spectator, amount) in &paid {
                if *amount > 0 {
                    self.ledger
                        .transfer(POOL, spectator, *amount, "backing paid")
                        .expect("shares never exceed the pool");
                    *self.won.entry(spectator.clone()).or_insert(0) += amount;
                }
            }
        }
        let left = self.pool();
        self.paid_out += pool - left;
        if left > 0 {
            self.ledger
                .transfer(POOL, HOUSE, left, "pool remainder")
                .expect("the remainder is in the pool");
        }
        Payout {
            pool,
            paid,
            remainder: left,
            winners: winning.len(),
        }
    }

    /// The stage was cancelled: every stake goes back.
    pub fn void(&mut self) -> BTreeMap<String, i64> {
        let back = std::mem::take(&mut self.backings);
        self.refund(back)
    }

    /// Balances plus the pool plus the crowd house, against everything handed out.
    pub fn check(&self) -> Value {
        let pool = self.pool();
        let house = self.ledger.balance(HOUSE);
        let balances: i64 = self
            .ledger
            .balances()
            .iter()
            .filter(|(id, _)| id.as_str() != POOL && id.as_str() != HOUSE)
            .map(|(_, b)| *b)
            .sum();
        let total = self.ledger.minted();
        let open: i64 = self.backings.iter().map(|b| b.stake).sum();
        let ok = balances + pool + house == total && self.ledger.check().is_ok() && open == pool;
        json!({"balances": balances, "pool": pool, "house": house, "total": total, "ok": ok})
    }
}
