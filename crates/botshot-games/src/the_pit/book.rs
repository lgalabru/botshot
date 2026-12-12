//! The round's tokens and offers, with no clock and no document: bags in one [`Ledger`]
//! (accounts `<seat_id>:<kind>`), offers and their whole life, and settlement as one
//! [`Ledger::batch`], so that a deal moves both sides or nothing.

use botshot_kit::ledger::{Ledger, Transfer};

use super::deal::{self, Bag, add, count, covers, excess, total};

/// Why an offer closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Close {
    Accepted,
    Withdrawn,
    Expired,
    Replaced,
    Void,
}

impl Close {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::Withdrawn => "withdrawn",
            Self::Expired => "expired",
            Self::Replaced => "replaced",
            Self::Void => "void",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Offer {
    pub id: u64,
    pub beat: u32,
    pub from: usize,
    /// `None`: the room.
    pub to: Option<usize>,
    pub give: Bag,
    pub get: Bag,
    pub reply_to: Option<u64>,
    pub expires_beat: u32,
    pub closed: Option<Close>,
    /// Who took it, once accepted.
    pub taker: Option<usize>,
}

impl Offer {
    pub fn is_open(&self) -> bool {
        self.closed.is_none()
    }
}

/// An offer as an answer makes it, before it is checked.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct OfferIn {
    /// A seat id, or `room`.
    pub to: String,
    pub give: Bag,
    pub get: Bag,
    pub reply_to: Option<u64>,
}

/// A deal that settled.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Settled {
    pub id: u64,
    pub offer_id: u64,
    pub beat: u32,
    pub maker: usize,
    pub taker: usize,
    /// Maker to taker.
    pub gave: Bag,
    /// Taker to maker.
    pub got: Bag,
    /// Units each side delivered that the other was missing: `[maker, taker]`.
    pub supplied: [i64; 2],
    /// Seats this deal completed.
    pub done: Vec<usize>,
}

/// Limits an offer is checked against.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct OfferLimits {
    pub max_units: i64,
    pub ttl_beats: u32,
    pub max_open: usize,
}

pub(crate) struct Book {
    pub ids: Vec<String>,
    pub ledger: Ledger,
    pub targets: Vec<Bag>,
    pub kinds: Vec<String>,
    /// The beat a seat became done in.
    pub done_beat: Vec<Option<u32>>,
    /// Disqualified seats: their bags are frozen.
    pub frozen: Vec<bool>,
    pub offers: Vec<Offer>,
    pub deals: Vec<Settled>,
    /// Units of every kind at the deal.
    pub supply: Bag,
}

impl Book {
    /// Mints every bag. `next_offer` and `next_deal` continue the match's numbering.
    pub fn new(ids: Vec<String>, kinds: Vec<String>, bags: &[Bag], targets: Vec<Bag>) -> Self {
        let mut ledger = Ledger::new();
        for (id, bag) in ids.iter().zip(bags) {
            for (kind, &n) in bag {
                if n > 0 {
                    ledger
                        .mint(&account(id, kind), n, "deal")
                        .expect("a dealt count is positive");
                }
            }
        }
        let n = ids.len();
        let mut book = Self {
            ids,
            ledger,
            targets,
            kinds,
            done_beat: vec![None; n],
            frozen: vec![false; n],
            offers: Vec::new(),
            deals: Vec::new(),
            supply: deal::supply(bags),
        };
        // A seat dealt complete would be a dealer bug; mark it so the round still ends.
        for seat in 0..n {
            if book.missing(seat).is_empty() {
                book.done_beat[seat] = Some(0);
            }
        }
        book
    }

    pub fn seat(&self, id: &str) -> Option<usize> {
        self.ids.iter().position(|s| s == id)
    }

    pub fn bag(&self, seat: usize) -> Bag {
        self.kinds
            .iter()
            .filter_map(|k| {
                let n = self.ledger.balance(&account(&self.ids[seat], k));
                (n > 0).then(|| (k.clone(), n))
            })
            .collect()
    }

    pub fn missing(&self, seat: usize) -> Bag {
        deal::missing(&self.bag(seat), &self.targets[seat])
    }

    /// Units beyond the target.
    pub fn spares(&self, seat: usize) -> Bag {
        excess(&self.bag(seat), &self.targets[seat])
    }

    pub fn filled(&self, seat: usize) -> i64 {
        deal::filled(&self.bag(seat), &self.targets[seat])
    }

    pub fn is_done(&self, seat: usize) -> bool {
        self.done_beat[seat].is_some()
    }

    /// What a seat may give: everything, or once done only what lies beyond its banked target.
    /// A frozen seat gives nothing.
    pub fn tradeable(&self, seat: usize) -> Bag {
        if self.frozen[seat] {
            Bag::new()
        } else if self.is_done(seat) {
            self.spares(seat)
        } else {
            self.bag(seat)
        }
    }

    /// Done with nothing left to give.
    pub fn is_idle(&self, seat: usize) -> bool {
        self.is_done(seat) && self.tradeable(seat).is_empty()
    }

    pub fn offer(&self, id: u64) -> Option<&Offer> {
        self.offers.iter().find(|o| o.id == id)
    }

    pub fn open_offers(&self) -> impl Iterator<Item = &Offer> {
        self.offers.iter().filter(|o| o.is_open())
    }

    /// Checks and opens a new offer made at the mark of `beat`. On success, the offer and the
    /// one it replaced, if the seat was at its limit.
    pub fn make(
        &mut self,
        seat: usize,
        input: &OfferIn,
        beat: u32,
        id: u64,
        limits: OfferLimits,
    ) -> Result<(u64, Option<u64>), &'static str> {
        let to = if input.to == "room" {
            None
        } else {
            match self.seat(&input.to) {
                Some(to) if to != seat && !self.frozen[to] => Some(to),
                _ => return Err("bad_to"),
            }
        };
        if total(&input.give) < 1 || total(&input.get) < 1 {
            return Err("empty_side");
        }
        if input.give.keys().any(|k| input.get.contains_key(k)) {
            return Err("same_kind");
        }
        if total(&input.give) > limits.max_units || total(&input.get) > limits.max_units {
            return Err("too_big");
        }
        if let Some(reply) = input.reply_to
            && self.offer(reply).is_none()
        {
            return Err("bad_reply");
        }
        if !covers(&self.tradeable(seat), &input.give) {
            return Err("uncovered");
        }
        let open: Vec<u64> = self
            .open_offers()
            .filter(|o| o.from == seat)
            .map(|o| o.id)
            .collect();
        let replaced = (open.len() >= limits.max_open).then(|| open[0]);
        if let Some(old) = replaced {
            self.close(old, Close::Replaced);
        }
        self.offers.push(Offer {
            id,
            beat,
            from: seat,
            to,
            give: input.give.clone(),
            get: input.get.clone(),
            reply_to: input.reply_to,
            expires_beat: beat + limits.ttl_beats,
            closed: None,
            taker: None,
        });
        Ok((id, replaced))
    }

    fn close(&mut self, id: u64, why: Close) {
        if let Some(offer) = self.offers.iter_mut().find(|o| o.id == id && o.is_open()) {
            offer.closed = Some(why);
        }
    }

    /// Withdraws the seat's own open offer; any other id is ignored.
    pub fn withdraw(&mut self, seat: usize, id: u64) -> bool {
        let own = self
            .offers
            .iter()
            .any(|o| o.id == id && o.from == seat && o.is_open());
        if own {
            self.close(id, Close::Withdrawn);
        }
        own
    }

    /// Closes every open offer whose last beat is `beat`.
    pub fn expire(&mut self, beat: u32) -> Vec<u64> {
        let ids: Vec<u64> = self
            .open_offers()
            .filter(|o| o.expires_beat <= beat)
            .map(|o| o.id)
            .collect();
        for &id in &ids {
            self.close(id, Close::Expired);
        }
        ids
    }

    /// Freezes a disqualified seat: its offers close `withdrawn`, offers to it `void`.
    pub fn freeze(&mut self, seat: usize) -> Vec<(u64, Close)> {
        self.frozen[seat] = true;
        let mut closed = Vec::new();
        for offer in self.offers.iter_mut().filter(|o| o.is_open()) {
            let why = if offer.from == seat {
                Close::Withdrawn
            } else if offer.to == Some(seat) {
                Close::Void
            } else {
                continue;
            };
            offer.closed = Some(why);
            closed.push((offer.id, why));
        }
        closed
    }

    /// Every open offer closes at the end of trading.
    pub fn close_all(&mut self) -> Vec<u64> {
        let ids: Vec<u64> = self.open_offers().map(|o| o.id).collect();
        for &id in &ids {
            self.close(id, Close::Expired);
        }
        ids
    }

    /// Seat `taker` accepts offer `id` at the mark of `beat`. The checks run in the page's
    /// order; the first that fails is the refusal. `maker_short` voids the offer; every other
    /// refusal leaves it as it was.
    pub fn accept(
        &mut self,
        taker: usize,
        id: u64,
        beat: u32,
        deal_id: u64,
    ) -> Result<Settled, &'static str> {
        let Some(offer) = self.offer(id).cloned() else {
            return Err("unknown_offer");
        };
        if offer.from == taker {
            return Err("own_offer");
        }
        if offer.to.is_some_and(|to| to != taker) {
            return Err("not_for_you");
        }
        match offer.closed {
            Some(Close::Accepted) => return Err("taken"),
            Some(Close::Expired) => return Err("expired"),
            // A replaced or voided offer is off the table, as a withdrawn one is.
            Some(_) => return Err("withdrawn"),
            None => {}
        }
        if offer.beat >= beat {
            // Not open yet: offers open from the beat after they are made.
            return Err("unknown_offer");
        }
        if !covers(&self.tradeable(taker), &offer.get) {
            return Err("you_short");
        }
        let maker = offer.from;
        if !covers(&self.tradeable(maker), &offer.give) {
            self.close(id, Close::Void);
            return Err("maker_short");
        }
        let maker_missing = self.missing(maker);
        let taker_missing = self.missing(taker);
        let reason = format!("deal {deal_id}");
        let mut transfers = Vec::new();
        for (kind, &n) in &offer.give {
            transfers.push(Transfer::new(
                &account(&self.ids[maker], kind),
                &account(&self.ids[taker], kind),
                n,
                &reason,
            ));
        }
        for (kind, &n) in &offer.get {
            transfers.push(Transfer::new(
                &account(&self.ids[taker], kind),
                &account(&self.ids[maker], kind),
                n,
                &reason,
            ));
        }
        if self.ledger.batch(&transfers).is_err() {
            // Coverage was checked above, so this cannot happen; nothing moved if it does.
            self.close(id, Close::Void);
            return Err("maker_short");
        }
        if let Some(o) = self.offers.iter_mut().find(|o| o.id == id) {
            o.closed = Some(Close::Accepted);
            o.taker = Some(taker);
        }
        let supplied = |given: &Bag, missing: &Bag| -> i64 {
            given.iter().map(|(k, &n)| n.min(count(missing, k))).sum()
        };
        let mut done = Vec::new();
        for seat in [maker, taker] {
            if !self.is_done(seat) && self.missing(seat).is_empty() {
                self.done_beat[seat] = Some(beat);
                done.push(seat);
            }
        }
        let settled = Settled {
            id: deal_id,
            offer_id: id,
            beat,
            maker,
            taker,
            gave: offer.give.clone(),
            got: offer.get.clone(),
            supplied: [
                supplied(&offer.give, &taker_missing),
                supplied(&offer.get, &maker_missing),
            ],
            done,
        };
        self.deals.push(settled.clone());
        Ok(settled)
    }

    /// Units of every kind over all bags: the conservation check.
    pub fn totals(&self) -> Bag {
        let mut out = Bag::new();
        for seat in 0..self.ids.len() {
            for (k, n) in self.bag(seat) {
                add(&mut out, &k, n);
            }
        }
        out
    }

    pub fn conserved(&self) -> bool {
        self.totals() == self.supply && self.ledger.check().is_ok()
    }
}

pub(crate) fn account(seat_id: &str, kind: &str) -> String {
    format!("{seat_id}:{kind}")
}
