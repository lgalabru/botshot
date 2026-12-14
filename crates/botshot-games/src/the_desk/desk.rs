//! The desks' economics, apart from any host: treasuries, agents and their accounts, the five
//! orders with their fees, limits and errors, wages, arrears, blow-outs, closing and the sweep,
//! worth, and the books that must balance.
//!
//! **Where money lives.** Every treasury, agent, the `wages` account and the `order_fees`
//! account is an exchange account, so the exchange's own invariant (all cash sums to zero, every
//! market's positions net to zero) covers everything. The kit's [`Ledger`] mirrors what the game
//! moves on purpose, in hundredths: `treasury:<desk>`, `agents:<desk>` (net cash put into its
//! agents), `wages` and `order_fees`. Treasuries, wages and fees equal their exchange cash
//! exactly; agents' cash moves with trading, which the exchange books.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use botshot_exchange::{AccountConfig, AccountId, MarketStatus, Side};
use botshot_kit::ErrorCode;
use botshot_kit::ledger::Ledger;
use serde_json::{Value, json};

use super::bots::{self, ArbState, Bot, Duty, Place, Role, Tune};
use super::money::{Cents, UNITS_PER_CENT, credits, split_units, to_cents};
use super::settings::Rules;
use super::world::{PAIRS, SECTORS, World, pair_legs};

pub(crate) const LETTERS: [&str; 4] = ["A", "B", "C", "D"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Status {
    Working,
    Moving,
    Closing,
    Gone,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Working => "working",
            Self::Moving => "moving",
            Self::Closing => "closing",
            Self::Gone => "gone",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GoneWhy {
    Recall,
    BlownOut,
    Walkout,
    Disqualified,
}

impl GoneWhy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Recall => "recall",
            Self::BlownOut => "blown_out",
            Self::Walkout => "walkout",
            Self::Disqualified => "disqualified",
        }
    }
}

/// Who gave an order. Fees and checks never look at it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum By {
    House,
    Console,
}

impl By {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::House => "house",
            Self::Console => "console",
        }
    }
}

/// One stock agent.
#[derive(Debug, Clone)]
pub(crate) struct Agent {
    /// The desk letter and a count: `B3`.
    pub id: String,
    pub desk: usize,
    pub role: Role,
    pub target: String,
    pub bot: Bot,
    pub status: Status,
    /// Net cash its desk has put in.
    pub capital: Cents,
    pub hired_ms: u64,
    /// When its pay started and, once it has, stopped.
    pub pay_from_ms: u64,
    pub pay_to_ms: Option<u64>,
    pub wages_paid: Cents,
    pub gone_ms: Option<u64>,
    pub gone_why: Option<GoneWhy>,
    pub move_to: Option<(String, Place)>,
    /// What the sweep returned to the treasury, once gone.
    pub swept: Cents,
    /// Trading result when it went: equity less capital.
    pub final_pnl: Cents,
    /// `(clock, pnl)` over the last minute, for `pnl_60s`.
    pub pnl_trail: VecDeque<(u64, Cents)>,
}

impl Agent {
    pub fn wage(&self, rules: &Rules) -> i64 {
        rules.wages[self.role.index()]
    }

    pub fn active(&self) -> bool {
        self.status != Status::Gone
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct DeskStats {
    pub hires: u32,
    pub funds: u32,
    pub withdraws: u32,
    pub moves: u32,
    pub recalls: u32,
    pub blown_out: u32,
    pub walkouts: u32,
    pub orders: u32,
    pub rejected: u32,
}

/// One desk at the table.
#[derive(Debug, Clone)]
pub(crate) struct Desk {
    pub letter: &'static str,
    pub treasury: AccountId,
    pub fees_paid: Cents,
    pub wages_paid: Cents,
    pub arrears_since: Option<u64>,
    pub disqualified: bool,
    pub next_agent: u32,
    pub stats: DeskStats,
}

/// Why an order was refused: the page's error name, the host's code, a sentence, and for
/// `insufficient_free` the most that could be withdrawn.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Refusal {
    pub name: &'static str,
    pub code: ErrorCode,
    pub text: String,
    pub max: Option<Cents>,
}

pub(crate) fn refusal(name: &'static str, text: impl Into<String>) -> Refusal {
    let code = match name {
        "unknown_agent" | "unknown_seat" => ErrorCode::NotFound,
        "bad_role" | "bad_target" | "bad_capital" | "bad_amount" | "bad_note" | "bad_text"
        | "unknown_action" => ErrorCode::BadRequest,
        "forbidden" => ErrorCode::Forbidden,
        _ => ErrorCode::Conflict,
    };
    Refusal {
        name,
        code,
        text: text.into(),
        max: None,
    }
}

/// An order to the swarm.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Op {
    Hire {
        role: String,
        target: String,
        capital: Cents,
    },
    Fund {
        agent_id: String,
        amount: Cents,
    },
    Withdraw {
        agent_id: String,
        amount: Cents,
    },
    Move {
        agent_id: String,
        target: String,
    },
    Recall {
        agent_id: String,
    },
}

impl Op {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Hire { .. } => "hire",
            Self::Fund { .. } => "fund",
            Self::Withdraw { .. } => "withdraw",
            Self::Move { .. } => "move",
            Self::Recall { .. } => "recall",
        }
    }

    /// The order's fields as the record and the radio show them, money in credits.
    pub fn fields(&self) -> Value {
        match self {
            Self::Hire {
                role,
                target,
                capital,
            } => json!({"role": role, "target": target, "capital": credits(*capital)}),
            Self::Fund { agent_id, amount } | Self::Withdraw { agent_id, amount } => {
                json!({"agent_id": agent_id, "amount": credits(*amount)})
            }
            Self::Move { agent_id, target } => json!({"agent_id": agent_id, "target": target}),
            Self::Recall { agent_id } => json!({"agent_id": agent_id}),
        }
    }

    /// `hire trend NET 25,000`, for the radio.
    pub fn short(&self) -> String {
        use super::money::whole;
        match self {
            Self::Hire {
                role,
                target,
                capital,
            } => {
                if *capital > 0 {
                    format!("hire {role} {target} {}", whole(*capital))
                } else {
                    format!("hire {role} {target}")
                }
            }
            Self::Fund { agent_id, amount } => format!("fund {agent_id} {}", whole(*amount)),
            Self::Withdraw { agent_id, amount } => {
                format!("withdraw {agent_id} {}", whole(*amount))
            }
            Self::Move { agent_id, target } => format!("move {agent_id} {target}"),
            Self::Recall { agent_id } => format!("recall {agent_id}"),
        }
    }
}

/// What an accepted order did, for the answer, the record and the document.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Applied {
    pub fee: Cents,
    pub agent: usize,
    pub result: Value,
}

/// Something the step did that the document and the record should show.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Happening {
    /// A move finished: the agent works its new target.
    Moved {
        agent: usize,
    },
    Gone {
        agent: usize,
    },
    BlownOut {
        agent: usize,
        equity: Cents,
    },
    Walkout {
        agent: usize,
    },
    Arrears {
        desk: usize,
    },
}

/// The game's own accounts.
#[derive(Debug, Clone)]
pub(crate) struct Books {
    pub ledger: Ledger,
    pub wages: AccountId,
    pub fees: AccountId,
    /// Everything put in: the treasuries at the start.
    pub total: Cents,
}

/// A move the game makes on purpose. Amounts are always positive and accounts distinct.
fn book(ledger: &mut Ledger, from: &str, to: &str, amount: Cents, why: &str) {
    ledger
        .charge(from, to, amount, why)
        .expect("a positive amount between two accounts");
}

/// The ledger's account names.
pub(crate) fn treasury_key(letter: &str) -> String {
    format!("treasury:{letter}")
}

pub(crate) fn agents_key(letter: &str) -> String {
    format!("agents:{letter}")
}

pub(crate) const WAGES: &str = "wages";
pub(crate) const ORDER_FEES: &str = "order_fees";

/// The table's economics: the exchange, four desks and every agent.
#[derive(Debug, Clone)]
pub(crate) struct Office {
    pub rules: Rules,
    pub tune: Tune,
    pub world: World,
    pub books: Books,
    pub desks: Vec<Desk>,
    pub agents: Vec<Agent>,
    pub now_ms: u64,
    pub trading_from_ms: u64,
    /// Hires applied this step, per desk and target: one each.
    hired_now: BTreeSet<(usize, String)>,
    /// The order agents act in, rotated each step.
    rotation: usize,
}

impl Office {
    pub fn new(rules: Rules, world: World, desks: usize) -> Self {
        let mut world = world;
        let tune = Tune::read(&rules);
        let mut ledger = Ledger::new();
        let wages = world
            .ex
            .open_account(AccountConfig::new(0.0))
            .expect("an account opens");
        let fees = world
            .ex
            .open_account(AccountConfig::new(0.0))
            .expect("an account opens");
        let mut out = Vec::new();
        for letter in LETTERS.iter().take(desks) {
            let treasury = world
                .ex
                .open_account(AccountConfig::new(credits(rules.start_treasury)))
                .expect("an account opens");
            if rules.start_treasury > 0 {
                ledger
                    .mint(&treasury_key(letter), rules.start_treasury, "treasury")
                    .expect("a positive treasury");
            }
            out.push(Desk {
                letter,
                treasury,
                fees_paid: 0,
                wages_paid: 0,
                arrears_since: None,
                disqualified: false,
                next_agent: 0,
                stats: DeskStats::default(),
            });
        }
        let total = rules.start_treasury * desks as Cents;
        let trading_from_ms = rules.setup_ms;
        Self {
            rules,
            tune,
            world,
            books: Books {
                ledger,
                wages,
                fees,
                total,
            },
            desks: out,
            agents: Vec::new(),
            now_ms: 0,
            trading_from_ms,
            hired_now: BTreeSet::new(),
            rotation: 0,
        }
    }

    // ---- Reading ------------------------------------------------------------------------------

    pub fn treasury(&self, desk: usize) -> Cents {
        let units = self
            .world
            .ex
            .cash_units(self.desks[desk].treasury)
            .unwrap_or(0);
        (units / UNITS_PER_CENT) as Cents
    }

    pub fn equity(&self, agent: usize) -> Cents {
        to_cents(
            self.world
                .ex
                .equity(self.agents[agent].bot.account)
                .unwrap_or(0.0),
        )
    }

    pub fn pnl(&self, agent: usize) -> Cents {
        let a = &self.agents[agent];
        if a.status == Status::Gone {
            a.final_pnl
        } else {
            self.equity(agent) - a.capital
        }
    }

    /// Treasury plus the equity of every agent not gone.
    pub fn worth(&self, desk: usize) -> Cents {
        self.treasury(desk)
            + self
                .agents
                .iter()
                .enumerate()
                .filter(|(_, a)| a.desk == desk && a.active())
                .map(|(i, _)| self.equity(i))
                .sum::<Cents>()
    }

    pub fn find(&self, desk: usize, agent_id: &str) -> Option<usize> {
        self.agents
            .iter()
            .position(|a| a.desk == desk && a.id == agent_id)
    }

    pub fn desk_agents(&self, desk: usize) -> impl Iterator<Item = (usize, &Agent)> {
        self.agents
            .iter()
            .enumerate()
            .filter(move |(_, a)| a.desk == desk)
    }

    /// Agents not gone, per role.
    pub fn counts(&self, desk: usize) -> [usize; 4] {
        let mut out = [0; 4];
        for (_, a) in self.desk_agents(desk).filter(|(_, a)| a.active()) {
            out[a.role.index()] += 1;
        }
        out
    }

    /// Free slots per role and in all.
    pub fn slots(&self, desk: usize) -> Value {
        let c = self.counts(desk);
        let all = self.rules.max_agents.saturating_sub(c.iter().sum());
        let role = |r: Role| {
            let cap = if r == Role::Scout {
                self.rules.max_scouts
            } else {
                self.rules.max_per_role
            };
            cap.saturating_sub(c[r.index()]).min(all)
        };
        json!({"maker": role(Role::Maker), "trend": role(Role::Trend), "arb": role(Role::Arb),
               "scout": role(Role::Scout), "all": all})
    }

    pub fn wages_per_min(&self, desk: usize) -> i64 {
        self.desk_agents(desk)
            .filter(|(_, a)| a.active() && a.pay_to_ms.is_none())
            .map(|(_, a)| a.wage(&self.rules))
            .sum()
    }

    /// What the agent could withdraw now, in whole hundredths: its cash, less what its
    /// positions and resting orders need as margin.
    pub fn free(&self, agent: usize) -> Cents {
        let a = &self.agents[agent];
        let ex = &self.world.ex;
        let account = a.bot.account;
        let cash = ex.cash(account).unwrap_or(0.0);
        let equity = ex.equity(account).unwrap_or(0.0);
        let mut need = 0.0;
        let orders = ex.orders(account);
        for m in &self.world.mkts {
            let pos = ex.position(account, m.id).unwrap_or(0.0);
            let buys: f64 = orders
                .iter()
                .filter(|o| o.market == m.id && o.side == Side::Buy)
                .map(|o| o.size)
                .sum();
            let sells: f64 = orders
                .iter()
                .filter(|o| o.market == m.id && o.side == Side::Sell)
                .map(|o| o.size)
                .sum();
            let long = (pos + buys).max(0.0);
            let short = (sells - pos).max(0.0);
            let mark = ex.mark(m.id).unwrap_or(0.0);
            need += long.max(short) * mark / self.rules.leverage.max(1.0);
        }
        let free = cash.min(equity - need);
        ((free * 100.0).floor() as Cents - 1).max(0)
    }

    // ---- Orders -------------------------------------------------------------------------------

    /// What kind of target a role takes, checked: a market for a maker or trend agent, a pair
    /// for an arb, a sector for a scout.
    pub fn place_for(&self, role: Role, target: &str) -> Result<Place, Refusal> {
        let wrong = || {
            let want = match role {
                Role::Maker | Role::Trend => "a market",
                Role::Arb => "a pair, OIL/GAS or CUP/TIN",
                Role::Scout => "a sector",
            };
            refusal(
                "bad_target",
                format!("A {} works {want}, not {target:?}", role.as_str()),
            )
        };
        match role {
            Role::Maker | Role::Trend => {
                let m = self.world.index(target).ok_or_else(wrong)?;
                if self.world.status(m) == MarketStatus::NotListed {
                    return Err(refusal("not_listed", format!("{target} is not listed yet")));
                }
                Ok(Place::Market(m))
            }
            Role::Arb => {
                if pair_legs(target).is_none() || !PAIRS.contains(&target) {
                    return Err(wrong());
                }
                let p = self.world.pair_index(target).ok_or_else(wrong)?;
                Ok(Place::Pair(p))
            }
            Role::Scout => SECTORS
                .iter()
                .find(|s| **s == target)
                .map(|s| Place::Sector(s))
                .ok_or_else(wrong),
        }
    }

    fn agent_for(&self, desk: usize, agent_id: &str) -> Result<usize, Refusal> {
        let i = self.find(desk, agent_id).ok_or_else(|| {
            refusal(
                "unknown_agent",
                format!("Your desk has no agent {agent_id:?}"),
            )
        })?;
        if self.agents[i].status == Status::Gone {
            return Err(refusal("agent_gone", format!("{agent_id} is off the desk")));
        }
        Ok(i)
    }

    fn not_busy(&self, agent: usize) -> Result<(), Refusal> {
        let a = &self.agents[agent];
        match a.status {
            Status::Moving | Status::Closing => Err(refusal(
                "agent_busy",
                format!("{} is {}", a.id, a.status.as_str()),
            )),
            _ => Ok(()),
        }
    }

    fn not_in_arrears(&self, desk: usize) -> Result<(), Refusal> {
        let t = self.treasury(desk);
        if t < 0 {
            return Err(refusal(
                "arrears",
                format!(
                    "The desk is in arrears ({}): only withdraw and recall until the treasury is back above zero",
                    super::money::whole(t)
                ),
            ));
        }
        Ok(())
    }

    fn afford(&self, desk: usize, amount: Cents) -> Result<(), Refusal> {
        let t = self.treasury(desk);
        if t < amount {
            return Err(refusal(
                "treasury_short",
                format!("Treasury short by {}", super::money::whole(amount - t)),
            ));
        }
        Ok(())
    }

    fn charge_fee(&mut self, desk: usize, fee: Cents, why: &str) {
        if fee <= 0 {
            return;
        }
        let d = &mut self.desks[desk];
        let _ = self
            .world
            .ex
            .charge(d.treasury, self.books.fees, credits(fee));
        book(
            &mut self.books.ledger,
            &treasury_key(d.letter),
            ORDER_FEES,
            fee,
            why,
        );
        d.fees_paid += fee;
    }

    /// Step (2) for one order. A refused order changes nothing and charges nothing.
    pub fn apply(&mut self, desk: usize, op: &Op) -> Result<Applied, Refusal> {
        if self.desks[desk].disqualified {
            return Err(refusal("no_desk", "The desk was disqualified"));
        }
        let r = self.rules.clone();
        let applied = match op {
            Op::Hire {
                role,
                target,
                capital,
            } => {
                let role = Role::parse(role).ok_or_else(|| {
                    refusal(
                        "bad_role",
                        format!("There is no role {role:?}: maker, trend, arb or scout"),
                    )
                })?;
                let place = self.place_for(role, target)?;
                let capital = if role == Role::Scout { 0 } else { *capital };
                if role != Role::Scout && !(r.min_capital..=r.max_capital).contains(&capital) {
                    return Err(refusal(
                        "bad_capital",
                        format!(
                            "Capital must be {} to {}",
                            super::money::whole(r.min_capital),
                            super::money::whole(r.max_capital)
                        ),
                    ));
                }
                let counts = self.counts(desk);
                if counts.iter().sum::<usize>() >= r.max_agents {
                    return Err(refusal(
                        "too_many_agents",
                        format!("A desk may have {} agents at once", r.max_agents),
                    ));
                }
                let cap = if role == Role::Scout {
                    r.max_scouts
                } else {
                    r.max_per_role
                };
                if counts[role.index()] >= cap {
                    return Err(refusal(
                        "role_full",
                        format!("A desk may have {cap} {} agents at once", role.as_str()),
                    ));
                }
                if self.hired_now.contains(&(desk, target.clone())) {
                    return Err(refusal(
                        "same_step",
                        format!("One hire per target per step: {target} already has one"),
                    ));
                }
                self.not_in_arrears(desk)?;
                self.afford(desk, capital + r.fee_hire)?;
                let account = self
                    .world
                    .ex
                    .open_account(AccountConfig::new(0.0))
                    .expect("an account opens");
                let d = &mut self.desks[desk];
                if capital > 0 {
                    self.world
                        .ex
                        .transfer(d.treasury, account, credits(capital))
                        .expect("the treasury was checked");
                    book(
                        &mut self.books.ledger,
                        &treasury_key(d.letter),
                        &agents_key(d.letter),
                        capital,
                        "hire",
                    );
                }
                d.next_agent += 1;
                let id = format!("{}{}", d.letter, d.next_agent);
                let now = self.now_ms;
                self.agents.push(Agent {
                    id,
                    desk,
                    role,
                    target: target.clone(),
                    bot: Bot {
                        account,
                        role,
                        place,
                        arb: ArbState::Flat,
                    },
                    status: Status::Working,
                    capital,
                    hired_ms: now,
                    pay_from_ms: now.max(self.trading_from_ms),
                    pay_to_ms: None,
                    wages_paid: 0,
                    gone_ms: None,
                    gone_why: None,
                    move_to: None,
                    swept: 0,
                    final_pnl: 0,
                    pnl_trail: VecDeque::new(),
                });
                self.hired_now.insert((desk, target.clone()));
                self.charge_fee(desk, r.fee_hire, "hire");
                self.desks[desk].stats.hires += 1;
                let agent = self.agents.len() - 1;
                Applied {
                    fee: r.fee_hire,
                    agent,
                    result: json!({"agent_id": self.agents[agent].id, "fee": credits(r.fee_hire),
                                   "treasury": credits(self.treasury(desk))}),
                }
            }
            Op::Fund { agent_id, amount } => {
                let i = self.agent_for(desk, agent_id)?;
                self.not_busy(i)?;
                if self.agents[i].role == Role::Scout {
                    return Err(refusal("scout", "A scout holds no capital"));
                }
                if *amount <= 0 {
                    return Err(refusal("bad_amount", "The amount must be positive"));
                }
                if self.agents[i].capital + amount > r.max_capital {
                    return Err(refusal(
                        "over_max_capital",
                        format!(
                            "{} would hold more than {}",
                            agent_id,
                            super::money::whole(r.max_capital)
                        ),
                    ));
                }
                self.not_in_arrears(desk)?;
                self.afford(desk, amount + r.fee_fund)?;
                let d = &self.desks[desk];
                self.world
                    .ex
                    .transfer(d.treasury, self.agents[i].bot.account, credits(*amount))
                    .expect("the treasury was checked");
                book(
                    &mut self.books.ledger,
                    &treasury_key(d.letter),
                    &agents_key(d.letter),
                    *amount,
                    "fund",
                );
                self.agents[i].capital += amount;
                self.charge_fee(desk, r.fee_fund, "fund");
                self.desks[desk].stats.funds += 1;
                Applied {
                    fee: r.fee_fund,
                    agent: i,
                    result: json!({"capital": credits(self.agents[i].capital),
                                   "fee": credits(r.fee_fund), "treasury": credits(self.treasury(desk))}),
                }
            }
            Op::Withdraw { agent_id, amount } => {
                let i = self.agent_for(desk, agent_id)?;
                self.not_busy(i)?;
                if self.agents[i].role == Role::Scout {
                    return Err(refusal("scout", "A scout holds no capital"));
                }
                if *amount <= r.fee_withdraw {
                    return Err(refusal(
                        "bad_amount",
                        format!(
                            "A withdrawal must be more than its fee, {}",
                            super::money::whole(r.fee_withdraw)
                        ),
                    ));
                }
                let free = self.free(i);
                let refuse_free = |free: Cents| Refusal {
                    max: Some(free),
                    ..refusal(
                        "insufficient_free",
                        format!(
                            "{agent_id} can free at most {} now",
                            super::money::whole(free)
                        ),
                    )
                };
                if *amount > free {
                    return Err(refuse_free(free));
                }
                let d = &self.desks[desk];
                if self
                    .world
                    .ex
                    .transfer(self.agents[i].bot.account, d.treasury, credits(*amount))
                    .is_err()
                {
                    return Err(refuse_free(free));
                }
                book(
                    &mut self.books.ledger,
                    &agents_key(d.letter),
                    &treasury_key(d.letter),
                    *amount,
                    "withdraw",
                );
                self.agents[i].capital -= amount;
                self.charge_fee(desk, r.fee_withdraw, "withdraw");
                self.desks[desk].stats.withdraws += 1;
                Applied {
                    fee: r.fee_withdraw,
                    agent: i,
                    result: json!({"capital": credits(self.agents[i].capital),
                                   "fee": credits(r.fee_withdraw), "treasury": credits(self.treasury(desk))}),
                }
            }
            Op::Move { agent_id, target } => {
                let i = self.agent_for(desk, agent_id)?;
                self.not_busy(i)?;
                let role = self.agents[i].role;
                let place = self.place_for(role, target)?;
                if &self.agents[i].target == target {
                    return Err(refusal(
                        "same_target",
                        format!("{agent_id} already works {target}"),
                    ));
                }
                self.not_in_arrears(desk)?;
                self.afford(desk, r.fee_move)?;
                self.charge_fee(desk, r.fee_move, "move");
                self.desks[desk].stats.moves += 1;
                let a = &mut self.agents[i];
                if role == Role::Scout {
                    a.target = target.clone();
                    a.bot.place = place;
                } else {
                    a.status = Status::Moving;
                    a.move_to = Some((target.clone(), place));
                }
                Applied {
                    fee: r.fee_move,
                    agent: i,
                    result: json!({"status": a.status.as_str(), "fee": credits(r.fee_move)}),
                }
            }
            Op::Recall { agent_id } => {
                let i = self.agent_for(desk, agent_id)?;
                if self.agents[i].status == Status::Closing {
                    return Err(refusal(
                        "agent_busy",
                        format!("{agent_id} is already closing"),
                    ));
                }
                // Charged even into arrears.
                self.charge_fee(desk, r.fee_recall, "recall");
                self.desks[desk].stats.recalls += 1;
                self.start_closing(i, GoneWhy::Recall);
                Applied {
                    fee: r.fee_recall,
                    agent: i,
                    result: json!({"status": "closing", "fee": credits(r.fee_recall)}),
                }
            }
        };
        self.desks[desk].stats.orders += 1;
        Ok(applied)
    }

    /// The agent stops being paid and starts closing.
    pub fn start_closing(&mut self, agent: usize, why: GoneWhy) {
        self.pay(agent);
        let now = self.now_ms;
        let a = &mut self.agents[agent];
        a.status = Status::Closing;
        a.move_to = None;
        a.gone_why = Some(why);
        a.pay_to_ms = Some(now.max(a.pay_from_ms));
        let desk = a.desk;
        match why {
            GoneWhy::BlownOut => self.desks[desk].stats.blown_out += 1,
            GoneWhy::Walkout => self.desks[desk].stats.walkouts += 1,
            _ => {}
        }
    }

    // ---- The step -----------------------------------------------------------------------------

    /// Called at the start of every step: one hire per target per desk per step.
    pub fn begin_step(&mut self, now_ms: u64) {
        self.now_ms = now_ms;
        self.hired_now.clear();
    }

    /// Step (5): agents act in an order that rotates each step, closing ones first.
    pub fn act(&mut self) {
        // Scouts trade nothing and stay out of the rotation, so hiring one does not reshuffle
        // who meets the book first.
        let traders: Vec<usize> = (0..self.agents.len())
            .filter(|i| self.agents[*i].role != Role::Scout)
            .collect();
        let n = traders.len();
        if n == 0 {
            return;
        }
        self.rotation = (self.rotation + 1) % n;
        let order: Vec<usize> = (0..n).map(|k| traders[(k + self.rotation) % n]).collect();
        let tune = self.tune;
        for closing_pass in [true, false] {
            for &i in &order {
                let a = &mut self.agents[i];
                let duty = match a.status {
                    Status::Gone => continue,
                    Status::Closing | Status::Moving => Duty::Close,
                    Status::Working => Duty::Work,
                };
                if (duty == Duty::Close) != closing_pass {
                    continue;
                }
                bots::act(&mut self.world, &mut a.bot, duty, &tune);
            }
        }
    }

    /// Charges what an agent's wage has run to by now.
    fn pay(&mut self, agent: usize) -> Cents {
        let a = &self.agents[agent];
        if a.status == Status::Gone || self.now_ms < self.trading_from_ms {
            return 0;
        }
        let until = a.pay_to_ms.unwrap_or(self.now_ms).min(self.now_ms);
        let active = until.saturating_sub(a.pay_from_ms);
        let due = (a.wage(&self.rules) as f64 * self.rules.tempo * 100.0 * active as f64 / 60_000.0)
            .floor() as Cents;
        let owed = due - a.wages_paid;
        if owed <= 0 {
            return 0;
        }
        let desk = a.desk;
        let d = &mut self.desks[desk];
        let _ = self
            .world
            .ex
            .charge(d.treasury, self.books.wages, credits(owed));
        book(
            &mut self.books.ledger,
            &treasury_key(d.letter),
            WAGES,
            owed,
            "wage",
        );
        d.wages_paid += owed;
        self.agents[agent].wages_paid += owed;
        owed
    }

    /// Wages up to now for everyone, as at the bell.
    pub fn pay_all(&mut self) {
        for i in 0..self.agents.len() {
            self.pay(i);
        }
    }

    /// Step (7): wages, arrears and walkouts, blow-outs, finished moves and sweeps.
    pub fn settle(&mut self) -> Vec<Happening> {
        let mut out = Vec::new();
        for i in 0..self.agents.len() {
            self.pay(i);
        }
        // Blow-outs: equity under the share of capital.
        for i in 0..self.agents.len() {
            let a = &self.agents[i];
            if !matches!(a.status, Status::Working | Status::Moving) || a.capital <= 0 {
                continue;
            }
            let equity = self.equity(i);
            if (equity as f64) < self.rules.blowout_frac * a.capital as f64 {
                self.start_closing(i, GoneWhy::BlownOut);
                out.push(Happening::BlownOut { agent: i, equity });
            }
        }
        // Arrears: after the grace, one walkout per step, highest wage then newest.
        for desk in 0..self.desks.len() {
            if self.treasury(desk) >= 0 {
                self.desks[desk].arrears_since = None;
                continue;
            }
            let since = match self.desks[desk].arrears_since {
                Some(since) => since,
                None => {
                    self.desks[desk].arrears_since = Some(self.now_ms);
                    out.push(Happening::Arrears { desk });
                    self.now_ms
                }
            };
            if self.now_ms.saturating_sub(since) < self.rules.arrears_grace_ms {
                continue;
            }
            let pick = self
                .desk_agents(desk)
                .filter(|(_, a)| matches!(a.status, Status::Working | Status::Moving))
                .max_by_key(|(i, a)| (a.wage(&self.rules), *i))
                .map(|(i, _)| i);
            if let Some(i) = pick {
                self.start_closing(i, GoneWhy::Walkout);
                out.push(Happening::Walkout { agent: i });
            }
        }
        // Moves and closings that are flat.
        for i in 0..self.agents.len() {
            match self.agents[i].status {
                Status::Moving if bots::is_flat(&self.world, &self.agents[i].bot) => {
                    let a = &mut self.agents[i];
                    if let Some((target, place)) = a.move_to.take() {
                        a.target = target;
                        a.bot.place = place;
                    }
                    a.bot.arb = ArbState::Flat;
                    a.status = Status::Working;
                    out.push(Happening::Moved { agent: i });
                }
                Status::Closing if bots::is_flat(&self.world, &self.agents[i].bot) => {
                    self.sweep(i);
                    out.push(Happening::Gone { agent: i });
                }
                _ => {}
            }
        }
        out
    }

    /// The agent is flat: its cash goes back to the treasury (or a negative balance is made
    /// good from it), the part below a hundredth goes to the exchange's fee account, and it
    /// ends at exactly zero.
    fn sweep(&mut self, agent: usize) {
        let a = &self.agents[agent];
        let desk = a.desk;
        let account = a.bot.account;
        let letter = self.desks[desk].letter;
        let treasury = self.desks[desk].treasury;
        let units = self.world.ex.cash_units(account).unwrap_or(0);
        let final_pnl = to_cents(units as f64 / 1e8) - a.capital;
        let (cents, rest) = split_units(units);
        if cents > 0 {
            let _ = self.world.ex.charge(account, treasury, credits(cents));
            book(
                &mut self.books.ledger,
                &agents_key(letter),
                &treasury_key(letter),
                cents,
                "sweep",
            );
        } else if cents < 0 {
            let _ = self.world.ex.charge(treasury, account, credits(-cents));
            book(
                &mut self.books.ledger,
                &treasury_key(letter),
                &agents_key(letter),
                -cents,
                "sweep",
            );
        }
        if rest > 0 {
            let fee_account = self.world.ex.fee_account();
            let _ = self
                .world
                .ex
                .charge(account, fee_account, rest as f64 / 1e8);
        }
        let now = self.now_ms;
        let a = &mut self.agents[agent];
        a.swept = cents;
        a.final_pnl = final_pnl;
        a.status = Status::Gone;
        a.gone_ms = Some(now);
    }

    /// Every agent of a disqualified desk is recalled without fee.
    pub fn disqualify(&mut self, desk: usize) -> Vec<usize> {
        self.desks[desk].disqualified = true;
        let ids: Vec<usize> = self
            .desk_agents(desk)
            .filter(|(_, a)| matches!(a.status, Status::Working | Status::Moving))
            .map(|(i, _)| i)
            .collect();
        for &i in &ids {
            self.start_closing(i, GoneWhy::Disqualified);
        }
        ids
    }

    /// Keeps each agent's last minute of P&L, for `pnl_60s`.
    pub fn trail(&mut self) {
        let now = self.now_ms;
        let horizon = 60_000;
        for i in 0..self.agents.len() {
            if self.agents[i].status == Status::Gone {
                continue;
            }
            let pnl = self.pnl(i);
            let trail = &mut self.agents[i].pnl_trail;
            trail.push_back((now, pnl));
            while trail.len() > 2 && trail[1].0 + horizon <= now {
                trail.pop_front();
            }
        }
    }

    pub fn pnl_60s(&self, agent: usize) -> Cents {
        let a = &self.agents[agent];
        let now = self.pnl(agent);
        a.pnl_trail.front().map_or(0, |(_, p)| now - p)
    }

    /// Exposure as a share of cap: position notional over leverage × equity.
    pub fn exposure(&self, agent: usize) -> f64 {
        let a = &self.agents[agent];
        let ex = &self.world.ex;
        let equity = ex.equity(a.bot.account).unwrap_or(0.0);
        if equity <= 0.0 {
            return 0.0;
        }
        let notional: f64 = self
            .world
            .mkts
            .iter()
            .map(|m| {
                ex.position(a.bot.account, m.id).unwrap_or(0.0).abs() * ex.mark(m.id).unwrap_or(0.0)
            })
            .sum();
        notional / (self.rules.leverage * equity)
    }

    // ---- The books ----------------------------------------------------------------------------

    /// Whether money is where it should be. See the module's documentation.
    pub fn check(&self) -> Value {
        let ex = &self.world.ex;
        let ids = ex.account_ids();
        let cash: i128 = ids.iter().filter_map(|id| ex.cash_units(*id)).sum();
        let exchange_cash_zero = cash == 0;
        let positions_net_zero = self.world.mkts.iter().all(|m| {
            ids.iter()
                .filter_map(|id| ex.position_lots(*id, m.id))
                .sum::<i64>()
                == 0
        });
        let l = &self.books.ledger;
        let mut mirrors = true;
        let mut treasuries = 0;
        let mut agents = 0;
        for d in &self.desks {
            let units = ex.cash_units(d.treasury).unwrap_or(0);
            mirrors &= units == i128::from(l.balance(&treasury_key(d.letter))) * UNITS_PER_CENT;
            treasuries += l.balance(&treasury_key(d.letter));
            agents += l.balance(&agents_key(d.letter));
        }
        for (account, key) in [(self.books.wages, WAGES), (self.books.fees, ORDER_FEES)] {
            mirrors &=
                ex.cash_units(account).unwrap_or(0) == i128::from(l.balance(key)) * UNITS_PER_CENT;
        }
        let wages = l.balance(WAGES);
        let fees = l.balance(ORDER_FEES);
        let total = treasuries + agents + wages + fees;
        let ok = exchange_cash_zero
            && positions_net_zero
            && mirrors
            && total == self.books.total
            && l.check_conserved().is_ok();
        json!({"treasuries": credits(treasuries), "agents": credits(agents),
               "wages": credits(wages), "order_fees": credits(fees), "total": credits(total),
               "exchange_cash_zero": exchange_cash_zero, "positions_net_zero": positions_net_zero,
               "mirrors": mirrors, "ok": ok})
    }

    /// Agent trades on the tape after `seq`, as `desk.fills` rows.
    pub fn fills_since(&self, seq: u64) -> Vec<Value> {
        let by_account: BTreeMap<AccountId, usize> = self
            .agents
            .iter()
            .enumerate()
            .map(|(i, a)| (a.bot.account, i))
            .collect();
        let mut rows = Vec::new();
        for t in self.world.ex.trades_since(seq) {
            for (account, side, taker) in [
                (t.taker, t.taker_side, true),
                (t.maker, t.taker_side.opposite(), false),
            ] {
                let Some(&i) = by_account.get(&account) else {
                    continue;
                };
                let a = &self.agents[i];
                let m = self
                    .world
                    .mkts
                    .iter()
                    .find(|m| m.id == t.market)
                    .map_or("?", |m| m.spec.sym);
                let fee = if taker {
                    t.price * t.size * self.rules.taker_fee_bps as f64 / 10_000.0
                } else {
                    0.0
                };
                let side = if side == Side::Buy { "buy" } else { "sell" };
                let closing = matches!(a.status, Status::Closing | Status::Moving | Status::Gone);
                rows.push(json!([
                    a.id,
                    m,
                    side,
                    t.price,
                    t.size,
                    super::money::round_to(fee, 4),
                    closing
                ]));
            }
        }
        rows
    }
}
