//! Integer balances with named transfers and a conservation check (`docs/platform.md`, section 9).
//!
//! Chips and cents are whole numbers, so balances are `i64` and nothing is ever rounded. Value
//! enters only by [`Ledger::mint`] and leaves only by [`Ledger::burn`], so at every moment the sum
//! of balances equals mints minus burns; [`Ledger::check`] says whether that still holds.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// What happened, in the journal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EntryKind {
    Mint { to: String },
    Burn { from: String },
    Transfer { from: String, to: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Position in the journal, from 0.
    pub seq: u64,
    #[serde(flatten)]
    pub kind: EntryKind,
    pub amount: i64,
    /// Why, in the game's words: "blind", "pot", "fee".
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerError {
    /// Amounts are positive; a zero or negative amount is a bug in the game.
    NotPositive(i64),
    Overdraft {
        account: String,
        balance: i64,
        amount: i64,
    },
    SameAccount(String),
    /// The totals would leave the range of an `i64`.
    Overflow,
}

impl std::fmt::Display for LedgerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotPositive(amount) => write!(f, "amount {amount} is not positive"),
            Self::Overdraft {
                account,
                balance,
                amount,
            } => write!(f, "{account} has {balance}, cannot pay {amount}"),
            Self::SameAccount(account) => write!(f, "a transfer from {account} to itself"),
            Self::Overflow => write!(f, "the amount is too large"),
        }
    }
}

impl std::error::Error for LedgerError {}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ledger {
    balances: BTreeMap<String, i64>,
    journal: Vec<Entry>,
    minted: i64,
    burned: i64,
}

impl Ledger {
    pub fn new() -> Self {
        Self::default()
    }

    /// An account's balance; 0 for an account never seen.
    pub fn balance(&self, account: &str) -> i64 {
        self.balances.get(account).copied().unwrap_or(0)
    }

    /// Every account that has ever held a balance, in id order.
    pub fn balances(&self) -> &BTreeMap<String, i64> {
        &self.balances
    }

    pub fn journal(&self) -> &[Entry] {
        &self.journal
    }

    /// The sum of every balance.
    pub fn total(&self) -> i64 {
        self.balances.values().sum()
    }

    pub fn minted(&self) -> i64 {
        self.minted
    }

    pub fn burned(&self) -> i64 {
        self.burned
    }

    /// Creates value in an account: a buy-in, a starting stack, a prize from the house.
    pub fn mint(&mut self, to: &str, amount: i64, reason: &str) -> Result<(), LedgerError> {
        positive(amount)?;
        let minted = self
            .minted
            .checked_add(amount)
            .ok_or(LedgerError::Overflow)?;
        let balance = self
            .balance(to)
            .checked_add(amount)
            .ok_or(LedgerError::Overflow)?;
        self.minted = minted;
        self.balances.insert(to.to_string(), balance);
        self.push(EntryKind::Mint { to: to.into() }, amount, reason);
        Ok(())
    }

    /// Destroys value: a rake, a fee, chips leaving the game.
    pub fn burn(&mut self, from: &str, amount: i64, reason: &str) -> Result<(), LedgerError> {
        positive(amount)?;
        let balance = self.debit(from, amount)?;
        self.burned = self
            .burned
            .checked_add(amount)
            .ok_or(LedgerError::Overflow)?;
        self.balances.insert(from.to_string(), balance);
        self.push(EntryKind::Burn { from: from.into() }, amount, reason);
        Ok(())
    }

    /// Moves value between accounts, refusing to overdraw.
    pub fn transfer(
        &mut self,
        from: &str,
        to: &str,
        amount: i64,
        reason: &str,
    ) -> Result<(), LedgerError> {
        positive(amount)?;
        if from == to {
            return Err(LedgerError::SameAccount(from.into()));
        }
        let paid = self.debit(from, amount)?;
        let received = self
            .balance(to)
            .checked_add(amount)
            .ok_or(LedgerError::Overflow)?;
        self.balances.insert(from.to_string(), paid);
        self.balances.insert(to.to_string(), received);
        self.push(
            EntryKind::Transfer {
                from: from.into(),
                to: to.into(),
            },
            amount,
            reason,
        );
        Ok(())
    }

    /// Moves value between accounts even if it takes `from` below zero, for games where an
    /// account may owe (a treasury paying wages it cannot cover). Check such a ledger with
    /// [`Ledger::check_conserved`].
    pub fn charge(
        &mut self,
        from: &str,
        to: &str,
        amount: i64,
        reason: &str,
    ) -> Result<(), LedgerError> {
        positive(amount)?;
        if from == to {
            return Err(LedgerError::SameAccount(from.into()));
        }
        let paid = self
            .balance(from)
            .checked_sub(amount)
            .ok_or(LedgerError::Overflow)?;
        let received = self
            .balance(to)
            .checked_add(amount)
            .ok_or(LedgerError::Overflow)?;
        self.balances.insert(from.to_string(), paid);
        self.balances.insert(to.to_string(), received);
        self.push(
            EntryKind::Transfer {
                from: from.into(),
                to: to.into(),
            },
            amount,
            reason,
        );
        Ok(())
    }

    /// Whether the sum of balances still equals mints minus burns, allowing negative balances.
    pub fn check_conserved(&self) -> Result<(), String> {
        let total: i128 = self.balances.values().map(|&b| b as i128).sum();
        let expected = self.minted as i128 - self.burned as i128;
        if total != expected {
            return Err(format!(
                "balances sum to {total} but mints minus burns is {expected}"
            ));
        }
        Ok(())
    }

    /// Whether the sum of balances still equals mints minus burns, and no balance is negative.
    pub fn check(&self) -> Result<(), String> {
        let total: i128 = self.balances.values().map(|&b| b as i128).sum();
        let expected = self.minted as i128 - self.burned as i128;
        if total != expected {
            return Err(format!(
                "balances sum to {total} but mints minus burns is {expected}"
            ));
        }
        if let Some((account, balance)) = self.balances.iter().find(|(_, b)| **b < 0) {
            return Err(format!("{account} is negative: {balance}"));
        }
        Ok(())
    }

    fn debit(&self, from: &str, amount: i64) -> Result<i64, LedgerError> {
        let balance = self.balance(from);
        if balance < amount {
            return Err(LedgerError::Overdraft {
                account: from.into(),
                balance,
                amount,
            });
        }
        Ok(balance - amount)
    }

    fn push(&mut self, kind: EntryKind, amount: i64, reason: &str) {
        self.journal.push(Entry {
            seq: self.journal.len() as u64,
            kind,
            amount,
            reason: reason.into(),
        });
    }
}

fn positive(amount: i64) -> Result<(), LedgerError> {
    if amount > 0 {
        Ok(())
    } else {
        Err(LedgerError::NotPositive(amount))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_is_conserved_through_transfers() {
        let mut ledger = Ledger::new();
        ledger.mint("a", 1000, "stack").unwrap();
        ledger.mint("b", 1000, "stack").unwrap();
        ledger.transfer("a", "pot", 50, "blind").unwrap();
        ledger.transfer("b", "pot", 100, "blind").unwrap();
        ledger.transfer("pot", "b", 150, "won").unwrap();
        ledger.burn("b", 10, "rake").unwrap();
        assert_eq!(ledger.balance("a"), 950);
        assert_eq!(ledger.balance("b"), 1040);
        assert_eq!(ledger.balance("pot"), 0);
        assert_eq!(ledger.total(), 1990);
        assert_eq!(ledger.minted() - ledger.burned(), ledger.total());
        ledger.check().unwrap();
        assert_eq!(ledger.journal().len(), 6);
        assert_eq!(ledger.journal()[2].reason, "blind");
        assert_eq!(ledger.journal()[5].seq, 5);
    }

    #[test]
    fn a_charge_may_go_below_zero_and_still_conserves() {
        let mut ledger = Ledger::new();
        ledger.mint("treasury", 100, "start").unwrap();
        ledger.charge("treasury", "wages", 150, "wage").unwrap();
        assert_eq!(ledger.balance("treasury"), -50);
        assert!(ledger.check().is_err());
        ledger.check_conserved().unwrap();
        assert!(ledger.charge("treasury", "treasury", 1, "x").is_err());
        assert!(ledger.charge("treasury", "wages", 0, "x").is_err());
    }

    #[test]
    fn mistakes_are_refused_and_change_nothing() {
        let mut ledger = Ledger::new();
        ledger.mint("a", 100, "stack").unwrap();
        let before = ledger.clone();
        assert_eq!(
            ledger.transfer("a", "b", 101, "bet"),
            Err(LedgerError::Overdraft {
                account: "a".into(),
                balance: 100,
                amount: 101
            })
        );
        assert!(ledger.burn("b", 1, "fee").is_err());
        assert!(ledger.transfer("a", "b", 0, "bet").is_err());
        assert!(ledger.transfer("a", "b", -5, "bet").is_err());
        assert!(ledger.transfer("a", "a", 5, "bet").is_err());
        assert!(ledger.mint("a", i64::MAX, "oops").is_err());
        assert_eq!(ledger, before);
    }

    #[test]
    fn a_ledger_round_trips_through_json_and_detects_tampering() {
        let mut ledger = Ledger::new();
        ledger.mint("a", 500, "buy-in").unwrap();
        ledger.transfer("a", "b", 200, "trade").unwrap();
        let text = serde_json::to_string(&ledger).unwrap();
        assert!(text.contains("\"kind\":\"transfer\""));
        let back: Ledger = serde_json::from_str(&text).unwrap();
        assert_eq!(back, ledger);
        back.check().unwrap();

        let tampered = text.replace("\"b\":200", "\"b\":201");
        let tampered: Ledger = serde_json::from_str(&tampered).unwrap();
        assert!(tampered.check().is_err());
    }
}
