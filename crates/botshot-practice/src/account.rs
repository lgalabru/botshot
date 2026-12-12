//! The trading account, kept in two ledgers that must agree.
//!
//! The cash ledger is what equity is computed from: cash plus position at the mark. The profit
//! ledger is kept separately, with an average entry price, realized profit and the costs paid.
//! Equity must equal starting equity plus realized and unrealized profit, less fees and
//! liquidation penalties, plus any loss written off. The arena checks that identity every step
//! and reports a break in its audit.

pub(crate) struct Account {
    start_equity: f64,
    /// Signed, in base units.
    position: f64,
    cash: f64,
    /// Average price of the open position. 0 when flat.
    entry: f64,
    realized: f64,
    fees: f64,
    penalties: f64,
    /// Losses beyond the account's equity, absorbed by the venue when a liquidation closes an
    /// account that is already below zero.
    written_off: f64,
    /// Total dollars traded, for scaling the identity check's tolerance.
    traded: f64,
}

impl Account {
    pub(crate) fn new(start_equity: f64) -> Self {
        Self {
            start_equity,
            position: 0.0,
            cash: start_equity,
            entry: 0.0,
            realized: 0.0,
            fees: 0.0,
            penalties: 0.0,
            written_off: 0.0,
            traded: 0.0,
        }
    }

    pub(crate) fn position(&self) -> f64 {
        self.position
    }

    pub(crate) fn equity(&self, mark: f64) -> f64 {
        self.cash + self.position * mark
    }

    pub(crate) fn unrealized(&self, mark: f64) -> f64 {
        self.position * (mark - self.entry)
    }

    /// Buys (`quantity > 0`) or sells at `price`, paying `fee` dollars.
    pub(crate) fn trade(&mut self, quantity: f64, price: f64, fee: f64) {
        let held = self.position;
        let after = held + quantity;
        if held == 0.0 || held.signum() == quantity.signum() {
            self.entry = (self.entry * held.abs() + price * quantity.abs()) / after.abs();
        } else {
            let closed = quantity.abs().min(held.abs());
            self.realized += closed * (price - self.entry) * held.signum();
            if after == 0.0 {
                self.entry = 0.0;
            } else if after.signum() != held.signum() {
                self.entry = price;
            }
        }
        self.position = after;
        self.cash -= quantity * price + fee;
        self.fees += fee;
        self.traded += quantity.abs() * price;
    }

    pub(crate) fn charge_penalty(&mut self, penalty: f64) {
        self.cash -= penalty;
        self.penalties += penalty;
    }

    /// Brings a negative balance back to zero.
    pub(crate) fn write_off(&mut self, loss: f64) {
        self.cash += loss;
        self.written_off += loss;
    }

    /// Moves cash without touching the profit ledger, to prove the identity check notices.
    #[cfg(test)]
    pub(crate) fn skew_cash(&mut self, dollars: f64) {
        self.cash += dollars;
    }

    /// How far the two ledgers disagree at `mark`, in dollars, and the tolerance floating-point
    /// rounding allows for the amounts traded so far.
    pub(crate) fn identity_gap(&self, mark: f64) -> (f64, f64) {
        let from_profit =
            self.start_equity + self.realized + self.unrealized(mark) - self.fees - self.penalties
                + self.written_off;
        let gap = (self.equity(mark) - from_profit).abs();
        let tolerance = 1e-9 * (self.start_equity + self.traded + self.position.abs() * mark);
        (gap, tolerance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agrees(account: &Account, mark: f64) {
        let (gap, tolerance) = account.identity_gap(mark);
        assert!(gap <= tolerance, "ledgers disagree by {gap}");
    }

    #[test]
    fn adding_reducing_and_flipping_keep_the_ledgers_in_step() {
        let mut account = Account::new(10_000.0);
        account.trade(10.0, 100.0, 1.0);
        account.trade(10.0, 110.0, 1.0);
        assert_eq!(account.position(), 20.0);
        assert!((account.unrealized(105.0) - 0.0).abs() < 1e-9);
        agrees(&account, 105.0);

        account.trade(-5.0, 120.0, 0.5);
        assert!((account.realized - 75.0).abs() < 1e-9);
        agrees(&account, 90.0);

        // Through zero: the 15 long close at 100 and 5 open short at 100.
        account.trade(-20.0, 100.0, 2.0);
        assert_eq!(account.position(), -5.0);
        assert_eq!(account.entry, 100.0);
        assert!((account.realized - 0.0).abs() < 1e-9);
        assert!((account.unrealized(90.0) - 50.0).abs() < 1e-9);
        agrees(&account, 90.0);

        account.trade(5.0, 90.0, 0.0);
        assert_eq!(account.position(), 0.0);
        assert_eq!(account.entry, 0.0);
        assert!((account.equity(1.0) - (10_000.0 + 50.0 - 4.5)).abs() < 1e-9);
        agrees(&account, 1.0);
    }

    #[test]
    fn penalties_and_write_offs_are_in_the_identity() {
        let mut account = Account::new(1_000.0);
        account.trade(100.0, 100.0, 0.0);
        account.trade(-100.0, 80.0, 0.0);
        account.charge_penalty(50.0);
        let left = account.equity(80.0);
        assert!((left - -1_050.0).abs() < 1e-9);
        account.write_off(-left);
        assert!(account.equity(80.0).abs() < 1e-9);
        agrees(&account, 80.0);
    }
}
