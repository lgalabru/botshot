//! The crowd's chips: balances, the bust pool, bets on who busts next and payments to hurry the
//! blind. Crowd chips are their own currency in their own [`Ledger`], so table chips stay among
//! the agents.

use std::collections::{BTreeMap, BTreeSet};

use botshot_kit::ledger::Ledger;
use serde_json::{Value, json};

/// The pool's account in the crowd ledger.
pub(crate) const POOL: &str = "pool";
/// Where integer remainders and unclaimed clock money go.
pub(crate) const HOUSE: &str = "crowd_house";

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Bet {
    pub id: u64,
    pub spectator: String,
    pub seat_id: String,
    pub stake: i64,
    pub hand: u32,
}

/// One pool paid out at a settlement with a bust.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Payout {
    pub pool: i64,
    /// Per spectator, what they were paid.
    pub paid: BTreeMap<String, i64>,
    /// The integer remainder, to the crowd house.
    pub remainder: i64,
    /// The bets that won.
    pub winners: usize,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Crowd {
    pub ledger: Ledger,
    pub start: i64,
    /// Spectators given their starting chips.
    pub funded: BTreeSet<String>,
    pub bets: Vec<Bet>,
    next_bet: u64,
    /// What the pool carried over from a bust nobody called.
    pub carried: i64,
    /// Show time of each spectator's last clock payment.
    pub last_advance: BTreeMap<String, u64>,
    pub won: BTreeMap<String, i64>,
    pub paid_for_clock: BTreeMap<String, i64>,
    pub bettors: BTreeSet<String>,
    pub pools_paid: u32,
    pub paid_out: i64,
    pub clock_seconds: i64,
    pub clock_paid: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CrowdError {
    BadStake,
    Insufficient,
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
        hand: u32,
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
            hand,
        });
        self.bettors.insert(spectator.into());
        Ok(self.next_bet)
    }

    /// Pays `amount` into the pool for `seconds` of clock.
    pub fn pay_clock(
        &mut self,
        spectator: &str,
        seconds: i64,
        amount: i64,
        at_ms: u64,
    ) -> Result<(), CrowdError> {
        if amount > 0 {
            self.ledger
                .transfer(spectator, POOL, amount, "clock")
                .map_err(|_| CrowdError::Insufficient)?;
        }
        self.last_advance.insert(spectator.into(), at_ms);
        *self.paid_for_clock.entry(spectator.into()).or_insert(0) += amount;
        self.clock_seconds += seconds;
        self.clock_paid += amount;
        Ok(())
    }

    /// A settlement at which `busted` seats went out. With none, nothing happens and open bets
    /// stay open. Otherwise every open bet is decided: the pool goes pro rata to stakes on any
    /// seat that bust, remainders to the crowd house; with no such stake it carries.
    pub fn settle_busts(&mut self, busted: &[String]) -> Option<Payout> {
        if busted.is_empty() {
            return None;
        }
        let pool = self.pool();
        let bets = std::mem::take(&mut self.bets);
        let winning: Vec<&Bet> = bets
            .iter()
            .filter(|bet| busted.contains(&bet.seat_id))
            .collect();
        let total: i64 = winning.iter().map(|bet| bet.stake).sum();
        if total == 0 {
            self.carried = pool;
            return Some(Payout {
                pool,
                paid: BTreeMap::new(),
                remainder: 0,
                winners: 0,
            });
        }
        let mut paid: BTreeMap<String, i64> = BTreeMap::new();
        for bet in &winning {
            let share = ((pool as i128 * bet.stake as i128) / total as i128) as i64;
            *paid.entry(bet.spectator.clone()).or_insert(0) += share;
        }
        for (spectator, amount) in &paid {
            if *amount > 0 {
                self.ledger
                    .transfer(POOL, spectator, *amount, "bust pool")
                    .expect("shares never exceed the pool");
                *self.won.entry(spectator.clone()).or_insert(0) += amount;
            }
        }
        let remainder = self.pool();
        if remainder > 0 {
            self.ledger
                .transfer(POOL, HOUSE, remainder, "pool remainder")
                .expect("the remainder is in the pool");
        }
        self.carried = 0;
        self.pools_paid += 1;
        self.paid_out += pool - remainder;
        Some(Payout {
            pool,
            paid,
            remainder,
            winners: winning.len(),
        })
    }

    /// The stage ends: open stakes go back, and what is left in the pool (clock money and any
    /// carried pool) goes to the crowd house. Returns the refunds and the amount kept.
    pub fn close(&mut self) -> (BTreeMap<String, i64>, i64) {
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

    /// Balances plus the pool plus the crowd house, against everything ever handed out.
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
        let ok = balances + pool + house == total && self.ledger.check().is_ok() && open <= pool;
        json!({"balances": balances, "pool": pool, "house": house, "total": total, "ok": ok})
    }

    /// What the next stage would need; Table Stakes has one, so this is for the record.
    pub fn carry(&self) -> Value {
        json!({"balances": self.ledger.balances(), "won": self.won})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crowd() -> Crowd {
        let mut crowd = Crowd::new(100);
        for id in ["c1", "c2", "c3"] {
            assert!(crowd.fund(id));
        }
        assert!(!crowd.fund("c1"), "funded once");
        crowd
    }

    fn ok(crowd: &Crowd) {
        assert_eq!(crowd.check()["ok"], true, "{}", crowd.check());
        assert_eq!(crowd.check()["total"], 300);
    }

    #[test]
    fn the_pool_splits_pro_rata_and_the_remainder_goes_to_the_house() {
        let mut crowd = crowd();
        crowd.bet("c1", "s1", 10, 1).unwrap();
        crowd.bet("c2", "s1", 20, 1).unwrap();
        crowd.bet("c3", "s2", 40, 1).unwrap();
        crowd.pay_clock("c3", 7, 7, 0).unwrap();
        ok(&crowd);
        assert_eq!(crowd.pool(), 77);
        assert_eq!(crowd.stakes()["s1"], 30);
        // A settlement with no bust decides nothing.
        assert!(crowd.settle_busts(&[]).is_none());
        assert_eq!(crowd.bets.len(), 3);
        let payout = crowd.settle_busts(&["s1".into()]).unwrap();
        // 77 × 10 / 30 = 25.67 → 25; 77 × 20 / 30 = 51.33 → 51; 1 left over.
        assert_eq!(payout.paid["c1"], 25);
        assert_eq!(payout.paid["c2"], 51);
        assert_eq!(payout.remainder, 1);
        assert_eq!(payout.winners, 2);
        assert_eq!(crowd.balance("c1"), 115);
        assert_eq!(crowd.balance("c2"), 131);
        assert_eq!(crowd.balance("c3"), 53);
        assert_eq!(crowd.ledger.balance(HOUSE), 1);
        assert_eq!(crowd.pool(), 0);
        assert!(crowd.bets.is_empty());
        ok(&crowd);
    }

    #[test]
    fn a_bust_nobody_called_carries_the_pool_and_a_stake_on_two_busts_wins() {
        let mut crowd = crowd();
        crowd.bet("c1", "s3", 30, 1).unwrap();
        let payout = crowd.settle_busts(&["s4".into()]).unwrap();
        assert_eq!(payout.winners, 0);
        assert_eq!(crowd.carried, 30);
        assert_eq!(crowd.pool(), 30);
        crowd.bet("c2", "s5", 10, 2).unwrap();
        crowd.bet("c3", "s6", 10, 2).unwrap();
        // Two seats bust in one settlement: stakes on either win.
        let payout = crowd.settle_busts(&["s5".into(), "s6".into()]).unwrap();
        assert_eq!(payout.pool, 50);
        assert_eq!(payout.paid["c2"], 25);
        assert_eq!(payout.paid["c3"], 25);
        assert_eq!(crowd.carried, 0);
        assert_eq!(crowd.pools_paid, 1);
        ok(&crowd);
    }

    #[test]
    fn bad_stakes_and_overspends_change_nothing_and_the_end_refunds_open_stakes() {
        let mut crowd = crowd();
        assert_eq!(crowd.bet("c1", "s1", 0, 1), Err(CrowdError::BadStake));
        assert_eq!(crowd.bet("c1", "s1", 101, 1), Err(CrowdError::Insufficient));
        assert_eq!(
            crowd.pay_clock("c1", 30, 150, 0),
            Err(CrowdError::Insufficient)
        );
        assert_eq!(crowd.balance("c1"), 100);
        crowd.bet("c1", "s1", 40, 1).unwrap();
        crowd.pay_clock("c2", 10, 30, 5_000).unwrap();
        assert_eq!(crowd.last_advance["c2"], 5_000);
        let (refunds, kept) = crowd.close();
        assert_eq!(refunds["c1"], 40);
        assert_eq!(kept, 30, "clock money stays with the crowd house");
        assert_eq!(crowd.balance("c1"), 100);
        assert_eq!(crowd.balance("c2"), 70);
        assert_eq!(crowd.ledger.balance(HOUSE), 30);
        ok(&crowd);
    }
}
