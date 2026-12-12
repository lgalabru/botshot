//! What thinking and sitting at the desk cost, and where the credits go.
//!
//! **Where credits live.** A seat's exchange account is its wallet's cash: trading, taker fees,
//! reservations, charges and refunds all move cash in the exchange, whose unit is a
//! hundred-millionth of a credit. Charges are computed in whole hundredths ([`Cents`]) and move
//! with the exchange's unchecked [`Exchange::charge`], from the seat to three accounts the game
//! opens with no cash: escrow, thinking and desk. The kit's [`Ledger`] keeps the same charges
//! in hundredths (`escrow:<seat>`, `thinking`, `desk`), so the books can be compared.
//!
//! **Conservation** ([`Books::check`]), every step: every exchange account's cash sums to zero
//! and every market's positions net to zero, exactly in integers; the bank still holds minus the
//! starting wallets, so the seats, the three game accounts, the fee account, the makers, the
//! noise traders and the keeper hold exactly the starting total; and the exchange's escrow,
//! thinking and desk accounts equal the ledger's, which balances.

use botshot_exchange::{AccountConfig, AccountId, Exchange, MarketId};
use botshot_kit::ledger::Ledger;
use serde_json::{Value, json};

/// Whole hundredths of a credit.
pub(crate) type Cents = i64;
/// The exchange's cash unit: hundred-millionths of a credit.
pub(crate) const UNITS_PER_CENT: i128 = 1_000_000;
pub(crate) const UNITS_PER_CREDIT: i128 = 100_000_000;

/// The level multiplier: `2^(level − 1)`, level from 1.
pub(crate) fn multiplier(level: u32) -> i64 {
    1i64 << (level.saturating_sub(1).min(40))
}

/// Credits as hundredths, rounded up, after rounding away the last float noise.
fn cents_up(credits: f64) -> Cents {
    let hundredths = credits * 100.0;
    let cleaned = (hundredths * 1e6).round() / 1e6;
    cleaned.ceil().max(0.0) as Cents
}

/// The reservation for a call: `mult × (prompt_bytes × price_in + max_out × price_out) / 1000`.
pub(crate) fn worst_cents(mult: i64, prompt_bytes: u64, max_out: u32, price: (f64, f64)) -> Cents {
    cents_up(mult as f64 * (prompt_bytes as f64 * price.0 + f64::from(max_out) * price.1) / 1000.0)
}

/// The charge for a call's usage: `mult × (prompt_tokens × price_in + completion × price_out) / 1000`.
pub(crate) fn usage_cents(
    mult: i64,
    prompt_tokens: u64,
    completion: u64,
    price: (f64, f64),
) -> Cents {
    cents_up(mult as f64 * (prompt_tokens as f64 * price.0 + completion as f64 * price.1) / 1000.0)
}

/// How a call ended, for charging.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ending {
    Ok,
    Invalid,
    Late,
    Failed,
}

impl Ending {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Invalid => "invalid",
            Self::Late => "late",
            Self::Failed => "failed",
        }
    }
}

/// A settled call: what was charged, what went back, and how far the charge ran over the
/// reservation (always charged at most the reservation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Settled {
    pub charge: Cents,
    pub refund: Cents,
    pub overrun: Cents,
}

/// The page's table: `ok` and `invalid` pay their usage; `late` pays the whole reservation
/// when no usage is reported, else its usage; `failed` pays nothing.
pub(crate) fn settle(ending: Ending, usage: Option<Cents>, worst: Cents) -> Settled {
    let raw = match ending {
        Ending::Ok | Ending::Invalid => usage.unwrap_or(0),
        Ending::Late => usage.unwrap_or(worst),
        Ending::Failed => 0,
    };
    let charge = raw.min(worst).max(0);
    Settled {
        charge,
        refund: worst - charge,
        overrun: (raw - worst).max(0),
    }
}

/// The desk fee for one step: `desk_fee × mult × step_ms / 1000`, to the nearest hundredth.
pub(crate) fn desk_cents(desk_fee: f64, mult: i64, step_ms: u64) -> Cents {
    let hundredths = desk_fee * mult as f64 * step_ms as f64 / 1000.0 * 100.0;
    ((hundredths * 1e6).round() / 1e6).round().max(0.0) as Cents
}

pub(crate) fn credits_of_units(units: i128) -> f64 {
    units as f64 / UNITS_PER_CREDIT as f64
}

/// Rounds credits to hundredths for the screen.
pub(crate) fn round2(credits: f64) -> f64 {
    (credits * 100.0).round() / 100.0
}

/// The game's accounts on the exchange and the ledger that mirrors their charges.
pub(crate) struct Books {
    pub escrow: AccountId,
    pub thinking: AccountId,
    pub desk: AccountId,
    pub ledger: Ledger,
    /// The starting total: seats × starting wallet, in exchange units.
    pub start_units: i128,
    pub seats: Vec<AccountId>,
    /// Set false for good the first time a check fails.
    pub conserved: bool,
    pub failure: Option<String>,
}

/// The ledger's totals and the check, as the admin document and the record show them.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Totals {
    pub seats: f64,
    pub escrow: f64,
    pub thinking: f64,
    pub desk: f64,
    pub fees: f64,
    pub house: f64,
    pub total: f64,
    pub conserved: bool,
}

impl Totals {
    pub fn json(&self) -> Value {
        json!({
            "seats": round2(self.seats), "escrow": round2(self.escrow),
            "thinking": round2(self.thinking), "desk": round2(self.desk),
            "fees": round2(self.fees), "house": round2(self.house),
            "total": round2(self.total), "conserved": self.conserved,
        })
    }
}

fn escrow_key(seat: &str) -> String {
    format!("escrow:{seat}")
}

impl Books {
    /// Opens the three game accounts. The seats' accounts are opened before, in seat order.
    pub fn open(ex: &mut Exchange, seats: Vec<AccountId>, start_wallet: i64) -> Self {
        let mut zero = || {
            ex.open_account(AccountConfig::new(0.0))
                .expect("an empty account opens")
        };
        let (escrow, thinking, desk) = (zero(), zero(), zero());
        Self {
            escrow,
            thinking,
            desk,
            ledger: Ledger::new(),
            start_units: seats.len() as i128 * i128::from(start_wallet) * UNITS_PER_CREDIT,
            seats,
            conserved: true,
            failure: None,
        }
    }

    fn move_cash(ex: &mut Exchange, from: AccountId, to: AccountId, cents: Cents) {
        if cents > 0 {
            ex.charge(from, to, cents as f64 / 100.0)
                .expect("game accounts exist and amounts are positive");
        }
    }

    /// Moves a reservation from the seat's cash into escrow.
    pub fn reserve(&mut self, ex: &mut Exchange, seat_id: &str, seat: AccountId, worst: Cents) {
        Self::move_cash(ex, seat, self.escrow, worst);
        if worst > 0 {
            let _ = self
                .ledger
                .mint(&escrow_key(seat_id), worst, "reserved for a call");
        }
    }

    /// Settles a reservation: the charge to thinking, the rest back to the seat.
    pub fn settle(&mut self, ex: &mut Exchange, seat_id: &str, seat: AccountId, settled: Settled) {
        Self::move_cash(ex, self.escrow, self.thinking, settled.charge);
        Self::move_cash(ex, self.escrow, seat, settled.refund);
        let key = escrow_key(seat_id);
        if settled.charge > 0 {
            let _ = self
                .ledger
                .transfer(&key, "thinking", settled.charge, "a call's charge");
        }
        if settled.refund > 0 {
            let _ = self
                .ledger
                .burn(&key, settled.refund, "returned to the seat");
        }
    }

    /// Charges a desk fee: it may take the seat below zero.
    pub fn desk_fee(&mut self, ex: &mut Exchange, seat: AccountId, cents: Cents) {
        Self::move_cash(ex, seat, self.desk, cents);
        if cents > 0 {
            let _ = self.ledger.mint("desk", cents, "desk fee");
        }
    }

    /// The seat's outstanding reservation.
    pub fn reserved(&self, seat_id: &str) -> Cents {
        self.ledger.balance(&escrow_key(seat_id))
    }

    /// Runs the conservation check and returns the totals. A failure is kept.
    pub fn check(&mut self, ex: &Exchange, markets: &[MarketId]) -> Totals {
        let problem = self.problem(ex, markets);
        if let Some(problem) = problem
            && self.conserved
        {
            self.conserved = false;
            self.failure = Some(problem);
        }
        self.totals(ex)
    }

    fn problem(&self, ex: &Exchange, markets: &[MarketId]) -> Option<String> {
        let ids = ex.account_ids();
        let cash: i128 = ids.iter().filter_map(|id| ex.cash_units(*id)).sum();
        if cash != 0 {
            return Some(format!("exchange cash sums to {cash}, not 0"));
        }
        for &m in markets {
            let lots: i64 = ids.iter().filter_map(|id| ex.position_lots(*id, m)).sum();
            if lots != 0 {
                return Some(format!("market {} positions net to {lots} lots", m.0));
            }
        }
        let bank = ex.cash_units(ex.bank()).unwrap_or(0);
        if -bank != self.start_units {
            return Some(format!(
                "the bank holds {bank}; the starting total is {}",
                self.start_units
            ));
        }
        if let Err(problem) = self.ledger.check() {
            return Some(format!("the ledger: {problem}"));
        }
        let escrow: i64 = self
            .ledger
            .balances()
            .iter()
            .filter(|(key, _)| key.starts_with("escrow:"))
            .map(|(_, balance)| *balance)
            .sum();
        for (name, account, cents) in [
            ("escrow", self.escrow, escrow),
            ("thinking", self.thinking, self.ledger.balance("thinking")),
            ("desk", self.desk, self.ledger.balance("desk")),
        ] {
            let units = ex.cash_units(account).unwrap_or(0);
            if units != i128::from(cents) * UNITS_PER_CENT {
                return Some(format!(
                    "the exchange's {name} account holds {units}; the ledger says {cents} hundredths"
                ));
            }
        }
        None
    }

    fn totals(&self, ex: &Exchange) -> Totals {
        let cash = |id: AccountId| credits_of_units(ex.cash_units(id).unwrap_or(0));
        let seats: f64 = self
            .seats
            .iter()
            .map(|id| ex.equity(*id).unwrap_or(0.0))
            .sum();
        let (escrow, thinking, desk) = (cash(self.escrow), cash(self.thinking), cash(self.desk));
        let fees = cash(ex.fee_account());
        // Positions net to zero, so the whole is the cash outside the bank, exactly.
        let total_units: i128 = ex
            .account_ids()
            .into_iter()
            .filter(|id| *id != ex.bank())
            .filter_map(|id| ex.cash_units(id))
            .sum();
        let total = credits_of_units(total_units);
        Totals {
            seats,
            escrow,
            thinking,
            desk,
            fees,
            house: total - seats - escrow - thinking - desk - fees,
            total,
            conserved: self.conserved,
        }
    }
}

/// A tier's prices at a level, per 1,000 tokens.
pub(crate) fn prices_at(price: (f64, f64), mult: i64) -> (f64, f64) {
    (price.0 * mult as f64, price.1 * mult as f64)
}
