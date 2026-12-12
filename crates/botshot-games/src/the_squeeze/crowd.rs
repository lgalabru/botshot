//! The crowd's chips and the pool on who is cut next. Crowd chips are their own currency in
//! their own [`Ledger`], apart from the exchange's credits.

use std::collections::{BTreeMap, BTreeSet};

use botshot_kit::ledger::Ledger;
use serde_json::{Value, json};

/// The pool's account in the crowd ledger.
pub(crate) const POOL: &str = "pool";
/// Where integer remainders and an unwon last pool go.
pub(crate) const HOUSE: &str = "crowd_house";

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Bet {
    pub id: u64,
    pub spectator: String,
    pub seat_id: String,
    pub stake: i64,
    pub ring: usize,
}

/// One ring's pool, decided at its cut.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Payout {
    pub ring: usize,
    pub pool: i64,
    /// Per spectator, what they were paid.
    pub paid: BTreeMap<String, i64>,
    pub remainder: i64,
    /// Winning bets.
    pub winners: usize,
    /// The pool carried to the next ring, when nobody called a cut seat.
    pub carried: i64,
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
    /// Open bets, on the ring being played.
    pub bets: Vec<Bet>,
    next_bet: u64,
    /// What the pool carried from rings whose cut nobody called.
    pub carried: i64,
    pub won: BTreeMap<String, i64>,
    pub bettors: BTreeSet<String>,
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

    /// Open stakes per seat.
    pub fn stakes(&self) -> BTreeMap<String, i64> {
        let mut out = BTreeMap::new();
        for bet in &self.bets {
            *out.entry(bet.seat_id.clone()).or_insert(0) += bet.stake;
        }
        out
    }

    pub fn bet(
        &mut self,
        spectator: &str,
        seat_id: &str,
        stake: i64,
        ring: usize,
    ) -> Result<u64, CrowdError> {
        if stake < 1 {
            return Err(CrowdError::BadStake);
        }
        if self.balance(spectator) < stake {
            return Err(CrowdError::Insufficient);
        }
        self.ledger
            .transfer(spectator, POOL, stake, "bet")
            .map_err(|_| CrowdError::Insufficient)?;
        self.next_bet += 1;
        self.bets.push(Bet {
            id: self.next_bet,
            spectator: spectator.into(),
            seat_id: seat_id.into(),
            stake,
            ring,
        });
        self.bettors.insert(spectator.into());
        self.staked += stake;
        Ok(self.next_bet)
    }

    /// Hands back every open stake on a seat that can no longer be cut (disqualified).
    pub fn refund_seat(&mut self, seat_id: &str) -> BTreeMap<String, i64> {
        let (back, keep): (Vec<Bet>, Vec<Bet>) = std::mem::take(&mut self.bets)
            .into_iter()
            .partition(|bet| bet.seat_id == seat_id);
        self.bets = keep;
        let mut refunds: BTreeMap<String, i64> = BTreeMap::new();
        for bet in back {
            *refunds.entry(bet.spectator).or_insert(0) += bet.stake;
        }
        for (spectator, amount) in &refunds {
            self.ledger
                .transfer(POOL, spectator, *amount, "bet refunded")
                .expect("open stakes are in the pool");
            self.staked -= amount;
        }
        refunds
    }

    /// The cut of ring `ring`: the pool, carry included, goes pro rata to stakes on the seats
    /// cut, remainders to the crowd house. With no such stake it carries to the next ring,
    /// and after the last ring to the crowd house.
    pub fn settle(&mut self, ring: usize, cut: &[String], last: bool) -> Payout {
        let pool = self.pool();
        let bets = std::mem::take(&mut self.bets);
        let winning: Vec<&Bet> = bets
            .iter()
            .filter(|bet| cut.contains(&bet.seat_id))
            .collect();
        let total: i64 = winning.iter().map(|bet| bet.stake).sum();
        let mut paid: BTreeMap<String, i64> = BTreeMap::new();
        if total > 0 {
            for bet in &winning {
                let share = ((i128::from(pool) * i128::from(bet.stake)) / i128::from(total)) as i64;
                *paid.entry(bet.spectator.clone()).or_insert(0) += share;
            }
            for (spectator, amount) in &paid {
                if *amount > 0 {
                    self.ledger
                        .transfer(POOL, spectator, *amount, "cut pool")
                        .expect("shares never exceed the pool");
                    *self.won.entry(spectator.clone()).or_insert(0) += amount;
                }
            }
        }
        let left = self.pool();
        let paid_total = pool - left;
        self.paid_out += paid_total;
        let (remainder, carried) = if total > 0 || last {
            if left > 0 {
                self.ledger
                    .transfer(POOL, HOUSE, left, "pool remainder")
                    .expect("the remainder is in the pool");
            }
            (left, 0)
        } else {
            (0, left)
        };
        self.carried = carried;
        Payout {
            ring,
            pool,
            paid,
            remainder,
            winners: winning.len(),
            carried,
        }
    }

    /// The stage was cancelled: every open stake goes back, and a carried pool to the house.
    pub fn void(&mut self) -> (BTreeMap<String, i64>, i64) {
        let mut refunds: BTreeMap<String, i64> = BTreeMap::new();
        for bet in std::mem::take(&mut self.bets) {
            *refunds.entry(bet.spectator).or_insert(0) += bet.stake;
        }
        for (spectator, amount) in &refunds {
            self.ledger
                .transfer(POOL, spectator, *amount, "bet refunded")
                .expect("open stakes are in the pool");
        }
        let kept = self.pool();
        if kept > 0 {
            self.ledger
                .transfer(POOL, HOUSE, kept, "pool kept")
                .expect("the rest is in the pool");
        }
        self.carried = 0;
        (refunds, kept)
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
        let open: i64 = self.bets.iter().map(|bet| bet.stake).sum();
        let ok = balances + pool + house == total
            && self.ledger.check().is_ok()
            && open + self.carried == pool;
        json!({"balances": balances, "pools": pool, "house": house, "total": total, "ok": ok})
    }
}
