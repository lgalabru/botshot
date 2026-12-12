//! The crowd's chips: balances, the pot, paid posts at a rising price and stakes on a seat to
//! win the round. Crowd chips live in their own [`Ledger`], carried from round to round.

use std::collections::{BTreeMap, BTreeSet};

use botshot_kit::ledger::Ledger;
use serde_json::{Value, json};

/// The pot's account in the crowd ledger: fees, stakes and anything carried.
pub(crate) const POT: &str = "pot";
/// Where remainders and a final unwon pot go.
pub(crate) const HOUSE: &str = "crowd_house";

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Back {
    pub id: u64,
    pub round: u32,
    pub spectator: String,
    pub seat_id: String,
    pub stake: i64,
}

/// What a spectator did over the match.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Fan {
    pub posts: u32,
    pub paid: i64,
    pub won: i64,
    pub last_post_ms: Option<u64>,
}

/// One round's pot, paid out.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Payout {
    pub pot: i64,
    pub paid: BTreeMap<String, i64>,
    pub to_house: i64,
    /// Stakes on the winner.
    pub winners: usize,
    /// What carries to the next round.
    pub carried: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CrowdError {
    BadStake,
    Insufficient { balance: i64, price: i64 },
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Crowd {
    pub ledger: Ledger,
    pub start: i64,
    pub funded: BTreeSet<String>,
    pub fans: BTreeMap<String, Fan>,
    /// Every back of the match; this round's are the open ones.
    pub backs: Vec<Back>,
    pub next_back: u64,
    /// What the pot carried into this round.
    pub carried_in: i64,
    /// Crowd posts this round, which set the price.
    pub posts_this_round: u32,
    pub paid_this_round: i64,
    pub round: u32,
}

impl Crowd {
    pub fn new(start: i64, round: u32) -> Self {
        Self {
            start,
            round,
            ..Self::default()
        }
    }

    /// The crowd as the last round left it (`match_carry.crowd`), or a fresh one.
    pub fn restore(carry: &Value, start: i64, round: u32) -> Self {
        let mut crowd = Self::new(start, round);
        let Some(c) = carry.as_object() else {
            return crowd;
        };
        for (id, balance) in c
            .get("balances")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            crowd.funded.insert(id.clone());
            if let Some(b) = balance.as_i64().filter(|b| *b > 0) {
                crowd.ledger.mint(id, b, "carried").expect("positive");
            }
        }
        for (account, key) in [(HOUSE, "house"), (POT, "pot")] {
            if let Some(n) = c.get(key).and_then(Value::as_i64).filter(|n| *n > 0) {
                crowd.ledger.mint(account, n, "carried").expect("positive");
            }
        }
        crowd.carried_in = crowd.pot();
        for (id, fan) in c
            .get("fans")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
        {
            crowd.fans.insert(
                id.clone(),
                Fan {
                    posts: fan["posts"].as_u64().unwrap_or(0) as u32,
                    paid: fan["paid"].as_i64().unwrap_or(0),
                    won: fan["won"].as_i64().unwrap_or(0),
                    last_post_ms: None,
                },
            );
        }
        for back in c
            .get("backs")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            crowd.backs.push(Back {
                id: back["back_id"].as_u64().unwrap_or(0),
                round: back["round"].as_u64().unwrap_or(0) as u32,
                spectator: back["spectator"].as_str().unwrap_or("").into(),
                seat_id: back["seat_id"].as_str().unwrap_or("").into(),
                stake: back["stake"].as_i64().unwrap_or(0),
            });
        }
        crowd.next_back = c.get("next_back").and_then(Value::as_u64).unwrap_or(0);
        crowd
    }

    /// What the next round starts from.
    pub fn carry(&self) -> Value {
        let balances: BTreeMap<&String, i64> = self
            .funded
            .iter()
            .map(|id| (id, self.balance(id)))
            .collect();
        let fans: BTreeMap<&String, Value> = self
            .fans
            .iter()
            .map(|(id, f)| (id, json!({"posts": f.posts, "paid": f.paid, "won": f.won})))
            .collect();
        let backs: Vec<Value> = self
            .backs
            .iter()
            .map(|b| {
                json!({"back_id": b.id, "round": b.round, "spectator": b.spectator,
                       "seat_id": b.seat_id, "stake": b.stake})
            })
            .collect();
        json!({"balances": balances, "house": self.ledger.balance(HOUSE), "pot": self.pot(),
               "fans": fans, "backs": backs, "next_back": self.next_back})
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

    pub fn pot(&self) -> i64 {
        self.ledger.balance(POT)
    }

    /// The next post's price: the base plus a step for every crowd post this round.
    pub fn price(&self, base: i64, step: i64) -> i64 {
        base + step * i64::from(self.posts_this_round)
    }

    /// Charges a post into the pot. The caller has made every other check.
    pub fn charge_post(
        &mut self,
        spectator: &str,
        price: i64,
        at_ms: u64,
    ) -> Result<(), CrowdError> {
        let balance = self.balance(spectator);
        if balance < price {
            return Err(CrowdError::Insufficient { balance, price });
        }
        self.ledger
            .transfer(spectator, POT, price, "crowd post")
            .map_err(|_| CrowdError::Insufficient { balance, price })?;
        self.posts_this_round += 1;
        self.paid_this_round += price;
        let fan = self.fans.entry(spectator.into()).or_default();
        fan.posts += 1;
        fan.paid += price;
        fan.last_post_ms = Some(at_ms);
        Ok(())
    }

    pub fn back(&mut self, spectator: &str, seat_id: &str, stake: i64) -> Result<u64, CrowdError> {
        if stake < 1 {
            return Err(CrowdError::BadStake);
        }
        let balance = self.balance(spectator);
        if balance < stake {
            return Err(CrowdError::Insufficient {
                balance,
                price: stake,
            });
        }
        self.ledger
            .transfer(spectator, POT, stake, "backing")
            .map_err(|_| CrowdError::Insufficient {
                balance,
                price: stake,
            })?;
        self.next_back += 1;
        self.backs.push(Back {
            id: self.next_back,
            round: self.round,
            spectator: spectator.into(),
            seat_id: seat_id.into(),
            stake,
        });
        Ok(self.next_back)
    }

    /// This round's stakes per seat.
    pub fn stakes(&self) -> BTreeMap<String, i64> {
        let mut out = BTreeMap::new();
        for back in self.backs.iter().filter(|b| b.round == self.round) {
            *out.entry(back.seat_id.clone()).or_insert(0) += back.stake;
        }
        out
    }

    pub fn backers(&self) -> usize {
        self.backs
            .iter()
            .filter(|b| b.round == self.round)
            .map(|b| &b.spectator)
            .collect::<BTreeSet<_>>()
            .len()
    }

    /// The round is over: the pot goes pro rata to this round's stakes on `winner`, remainders
    /// to the crowd house. Unwon, it carries; in the last round it goes to the crowd house.
    pub fn pay(&mut self, winner: Option<&str>, last_round: bool) -> Payout {
        let pot = self.pot();
        let winning: Vec<Back> = self
            .backs
            .iter()
            .filter(|b| b.round == self.round && Some(b.seat_id.as_str()) == winner)
            .cloned()
            .collect();
        let total: i64 = winning.iter().map(|b| b.stake).sum();
        let mut paid: BTreeMap<String, i64> = BTreeMap::new();
        if total > 0 {
            for back in &winning {
                let share = ((pot as i128 * back.stake as i128) / total as i128) as i64;
                *paid.entry(back.spectator.clone()).or_insert(0) += share;
            }
            for (spectator, &amount) in &paid {
                if amount > 0 {
                    self.ledger
                        .transfer(POT, spectator, amount, "pot")
                        .expect("shares never exceed the pot");
                    self.fans.entry(spectator.clone()).or_default().won += amount;
                }
            }
        }
        let left = self.pot();
        let to_house = if (total > 0 || last_round) && left > 0 {
            self.ledger
                .transfer(POT, HOUSE, left, "pot remainder")
                .expect("the remainder is in the pot");
            left
        } else {
            0
        };
        Payout {
            pot,
            paid,
            to_house,
            winners: winning.len(),
            carried: self.pot(),
        }
    }

    /// Balances plus the pot plus the crowd house, against what every funded spectator was
    /// handed.
    pub fn check(&self) -> Value {
        let pot = self.pot();
        let house = self.ledger.balance(HOUSE);
        let balances: i64 = self
            .ledger
            .balances()
            .iter()
            .filter(|(id, _)| id.as_str() != POT && id.as_str() != HOUSE)
            .map(|(_, b)| *b)
            .sum();
        let total = self.funded.len() as i64 * self.start;
        let ok = balances + pot + house == total && self.ledger.check().is_ok();
        json!({"balances": balances, "pot": pot, "house": house, "total": total, "ok": ok})
    }
}
