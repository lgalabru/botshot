//! One stage of Burn Rate: the market, the wire, the agents' calls and the step loop.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::Duration;

use botshot_exchange::{
    AccountConfig, AccountId, Event, Exchange, FairRegime, Fees, MakerConfig, MarketConfig,
    MarketId, MarketKind, Order, OrderReport, Side,
};
use botshot_kit::blinds::BlindClock;
use botshot_kit::chat::clean;
use botshot_kit::models::{CallResult, CallSpec, CallStatus, CallTag, Message, Pending, Role};
use botshot_kit::{
    Actor, DocEventDraft, ErrorCode, Flow, Incoming, Rng, StageCtx, StageEnd, Visibility,
};
use serde_json::{Value, json};

use super::agent::{self, AgentObs, NewsCue, NewsObs, Obs, TokenObs, TriggerState};
use super::charging::{
    self, Books, Cents, Ending, Settled, desk_cents, multiplier, round2, usage_cents, worst_cents,
};
use super::entry::{self, Policy, thousands};
use super::news::{self, Scheduled};
use super::settings::Rules;
use super::{SYMS, TIERS, Tier, Trigger, is_hard};

/// How often the loop wakes while calls drain after the bell.
const DRAIN_POLL_MS: u64 = 100;
/// Extra time a call is waited for after its deadline before it is taken as late.
const DRAIN_GRACE_MS: u64 = 1_000;
/// How far orders may reach from the mark: 0.5%.
const ORDER_REACH: f64 = 0.005;
/// Marks kept per token, by show time.
const MARKS_KEPT_MS: u64 = 310_000;
const TICKS_PER_CREDIT: f64 = 100.0;
const LOTS_PER_UNIT: f64 = 10.0;
/// The house's notional at the level nearest the mid; each level further out adds half again.
const MAKER_DEPTH: f64 = 16_000.0;

/// Why a seat is out.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Out {
    pub at_ms: u64,
    pub step: u64,
    pub level: u32,
    pub before: f64,
    pub after: f64,
}

/// A call in flight.
pub(super) struct InFlight {
    pub call_id: String,
    pub tier: Tier,
    pub trigger: Trigger,
    pub model: String,
    pub pending: Pending,
    pub started_ms: u64,
    pub worst: Cents,
    pub mult: i64,
    pub prompt_bytes: u64,
    pub news: Option<usize>,
    pub big: bool,
    pub deadline_ms: u64,
}

pub(super) struct SeatState {
    pub id: String,
    pub name: String,
    pub account: AccountId,
    pub brief: String,
    pub policy: Policy,
    pub summary: String,
    pub out: Option<Out>,
    /// Out, with a position the close could not fill yet.
    pub closing: bool,
    pub targets: [f64; 3],
    /// The standing quantity per token, in lots.
    pub q: [i64; 3],
    /// The `ok` call whose answer set the standing targets.
    pub target_call: Option<String>,
    pub call: Option<InFlight>,
    pub last_start_ms: Option<u64>,
    pub last_end_ms: Option<u64>,
    /// The newest item published since the seat's last call started.
    pub news_waiting: Option<usize>,
    pub calls: [u32; 3],
    pub wasted: u32,
    pub refused: u32,
    pub big_thinks: u32,
    pub paid_off: u32,
    pub spent_thinking: Cents,
    pub spent_desk: Cents,
    pub last_say: Option<String>,
    pub decisions: VecDeque<String>,
    pub cannot_afford: BTreeSet<(Trigger, u32)>,
    pub wallet_hist: VecDeque<(u64, f64)>,
    pub spend_hist: VecDeque<(u64, Cents)>,
    pub last_call: Option<Value>,
    pub last_prompt: String,
    pub fills_since: Vec<String>,
    pub desk_level: Cents,
}

impl SeatState {
    pub fn live(&self) -> bool {
        self.out.is_none()
    }
}

/// An item that has been published, as the document shows it.
pub(super) struct Published {
    pub index: usize,
    /// Landing parts applied so far.
    pub parts_done: u32,
    pub landed: bool,
    /// Per seat, the trading result on the item's token when it was published.
    pub pnl_at: Vec<f64>,
    pub best_seat: Option<String>,
}

/// A big think waiting for its verdict.
pub(super) struct BigWatch {
    pub call_id: String,
    pub seat: usize,
    pub charge: Cents,
    pub pnl_at: f64,
    pub due_ms: u64,
}

pub(super) struct Stage {
    pub rules: Rules,
    pub house_rules: String,
    pub ex: Exchange,
    pub markets: [MarketId; 3],
    pub books: Books,
    pub seats: Vec<SeatState>,
    pub clock: BlindClock,
    pub level: u32,
    pub step: u64,
    pub now_ms: u64,
    pub schedule: Vec<Scheduled>,
    pub published: Vec<Published>,
    pub marks: [VecDeque<(u64, f64)>; 3],
    pub call_seq: u64,
    pub seeds: Rng,
    pub order_to_call: BTreeMap<u64, String>,
    pub big: Option<Value>,
    pub watches: Vec<BigWatch>,
    /// `(class, tier)` → (right, total).
    pub reads: BTreeMap<(String, Tier), (u32, u32)>,
    pub calls_total: u32,
    pub rotate: usize,
    pub last_series_ms: Option<u64>,
    pub ended: Option<&'static str>,
    pub totals: charging::Totals,
}

fn ms_text(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}", s / 60, s % 60)
}

fn pct_text(fraction: f64) -> String {
    let sign = if fraction >= 0.0 { "+" } else { "−" };
    format!("{sign}{:.1}%", fraction.abs() * 100.0)
}

pub(crate) fn run(ctx: &mut StageCtx) -> StageEnd {
    let rules = Rules::read(ctx.settings());
    let mut stage = Stage::new(ctx, rules);
    stage.start(ctx);
    let mut next = stage.rules.step_ms;
    loop {
        if ctx.wait_until(next) == Flow::Stop {
            stage.cancel(ctx);
            return StageEnd::stopped();
        }
        for action in ctx.actions() {
            stage.act(ctx, action);
        }
        if ctx.clock_ms() < next {
            continue;
        }
        stage.step(ctx);
        next += stage.rules.step_ms;
        ctx.publish();
        if stage.ended.is_some() {
            break;
        }
    }
    if stage.drain(ctx) == Flow::Stop {
        stage.cancel(ctx);
        return StageEnd::stopped();
    }
    stage.finish(ctx)
}

impl Stage {
    fn new(ctx: &mut StageCtx, rules: Rules) -> Self {
        let mut ex = Exchange::new(ctx.rng("exchange").next_u64());
        let step_s = rules.step_ms as f64 / 1000.0;
        let markets = SYMS.map(|sym| {
            let mut cfg = MarketConfig::perpetual(sym.as_str(), 100.0);
            // No margin and no keeper: the game sizes positions and eliminates on its own rule.
            cfg.kind = MarketKind::Perpetual {
                initial_margin: 0.0,
                maintenance_margin: 0.0,
                liquidation_penalty: 0.0,
            };
            cfg.tick_size = 0.01;
            cfg.lot_size = 0.1;
            cfg.regime = FairRegime {
                volatility: rules.noise_bps / 10_000.0 * step_s.sqrt(),
                ..FairRegime::still()
            };
            cfg.fees = Fees {
                maker: 0.0,
                taker: rules.taker_fee_bps as f64 / 10_000.0,
            };
            // A book deep enough that an agent's full-size order costs about the spread, so a
            // good read pays and churn costs only a little: eight times the default ladder. At
            // four times, seven agents trading the same headline at twice their wallet paid so
            // much in impact that a right read barely broke even and the Miser always won.
            cfg.makers = MakerConfig {
                depth: (0..10)
                    .map(|i| MAKER_DEPTH * (1.0 + 0.5 * f64::from(i)))
                    .collect(),
                ..MakerConfig::default()
            };
            ex.add_market(cfg)
                .expect("the market configuration is valid")
        });
        let players: Vec<_> = ctx
            .seats()
            .iter()
            .filter(|seat| !seat.eliminated && seat.entry.is_some())
            .cloned()
            .collect();
        let mut seats = Vec::new();
        let mut accounts = Vec::new();
        for seat in players {
            let Some((brief, policy, _)) = seat.entry.as_ref().and_then(entry::resolve) else {
                continue;
            };
            let account = ex
                .open_account(AccountConfig::new(rules.start_wallet as f64))
                .expect("a seat's account opens");
            accounts.push(account);
            let summary = seat.entry.as_ref().map(entry::summary).unwrap_or_default();
            seats.push(SeatState {
                id: seat.id.clone(),
                name: seat.name.clone(),
                account,
                brief,
                policy,
                summary,
                out: None,
                closing: false,
                targets: [0.0; 3],
                q: [0; 3],
                target_call: None,
                call: None,
                last_start_ms: None,
                last_end_ms: None,
                news_waiting: None,
                calls: [0; 3],
                wasted: 0,
                refused: 0,
                big_thinks: 0,
                paid_off: 0,
                spent_thinking: 0,
                spent_desk: 0,
                last_say: None,
                decisions: VecDeque::new(),
                cannot_afford: BTreeSet::new(),
                wallet_hist: VecDeque::from([(0, rules.start_wallet as f64)]),
                spend_hist: VecDeque::from([(0, 0)]),
                last_call: None,
                last_prompt: String::new(),
                fills_since: Vec::new(),
                desk_level: 0,
            });
        }
        let books = Books::open(&mut ex, accounts, rules.start_wallet);
        let land_by = rules.news_delay_ms + rules.news_land_ms;
        let schedule = news::draw(
            news::bank(),
            &rules.news_classes,
            rules.duration_ms,
            rules.news_min_ms,
            rules.news_max_ms,
            land_by,
            &mut ctx.rng("news"),
        );
        let house_rules = agent::house_rules(&rules);
        let clock = BlindClock::new(1, 2.0, rules.level_ms, None);
        let start_marks = std::array::from_fn(|_| VecDeque::from([(0u64, 100.0)]));
        let mut stage = Self {
            seeds: ctx.rng("call"),
            house_rules,
            ex,
            markets,
            books,
            seats,
            clock,
            level: 1,
            step: 0,
            now_ms: 0,
            schedule,
            published: Vec::new(),
            marks: start_marks,
            call_seq: 0,
            order_to_call: BTreeMap::new(),
            big: None,
            watches: Vec::new(),
            reads: BTreeMap::new(),
            calls_total: 0,
            rotate: 0,
            last_series_ms: None,
            ended: None,
            totals: charging::Totals {
                seats: 0.0,
                escrow: 0.0,
                thinking: 0.0,
                desk: 0.0,
                fees: 0.0,
                house: 0.0,
                total: 0.0,
                conserved: true,
            },
            rules,
        };
        stage.totals = stage.books.check(&stage.ex, &stage.markets);
        stage
    }

    pub(super) fn wallet(&self, seat: usize) -> f64 {
        let s = &self.seats[seat];
        self.ex.equity(s.account).unwrap_or(0.0) + self.books.reserved(&s.id) as f64 / 100.0
    }

    pub(super) fn trading_pnl(&self, seat: usize) -> f64 {
        let s = &self.seats[seat];
        self.wallet(seat) - self.rules.start_wallet as f64
            + (s.spent_thinking + s.spent_desk) as f64 / 100.0
    }

    pub(super) fn mark(&self, token: usize) -> f64 {
        self.ex.mark(self.markets[token]).unwrap_or(100.0)
    }

    pub(super) fn position(&self, seat: usize, token: usize) -> f64 {
        self.ex
            .position(self.seats[seat].account, self.markets[token])
            .unwrap_or(0.0)
    }

    fn token_pnl(&self, seat: usize, token: usize) -> f64 {
        self.ex
            .account(self.seats[seat].account)
            .and_then(|view| {
                view.positions
                    .iter()
                    .find(|p| p.market == self.markets[token])
                    .map(|p| p.realized_pnl + p.unrealized_pnl - p.fees_paid)
            })
            .unwrap_or(0.0)
    }

    pub(super) fn fees_paid(&self, seat: usize) -> f64 {
        self.ex
            .account(self.seats[seat].account)
            .map(|view| view.positions.iter().map(|p| p.fees_paid).sum())
            .unwrap_or(0.0)
    }

    /// The mark `back_ms` ago (the oldest kept when the stage is younger).
    pub(super) fn mark_ago(&self, token: usize, back_ms: u64) -> f64 {
        let at = self.now_ms.saturating_sub(back_ms);
        let marks = &self.marks[token];
        marks
            .iter()
            .rev()
            .find(|(t, _)| *t <= at)
            .or(marks.front())
            .map_or(100.0, |(_, m)| *m)
    }

    pub(super) fn ret(&self, token: usize, back_ms: u64) -> f64 {
        let then = self.mark_ago(token, back_ms);
        if then > 0.0 {
            self.mark(token) / then - 1.0
        } else {
            0.0
        }
    }

    pub(super) fn mult(&self) -> i64 {
        multiplier(self.level)
    }

    fn name(&self, seat: usize) -> String {
        self.seats[seat].name.clone()
    }

    fn start(&mut self, ctx: &mut StageCtx) {
        let (commitment, _) = news::commit(&self.schedule, ctx.rng("news commit").next_u64());
        ctx.record(
            "burn_rate.news_commit",
            json!({"commitment": commitment.digest, "bank_digest": news::bank_digest(),
                   "items": self.schedule.len()}),
            Visibility::Public,
        );
        let n = self.seats.len();
        ctx.doc().event(
            DocEventDraft::new(
                "stage_started",
                format!(
                    "Burn Rate begins: {n} agents, {} credits each.",
                    thousands(self.rules.start_wallet)
                ),
            )
            .data(json!({"seats": n, "duration_ms": self.rules.duration_ms})),
        );
        ctx.doc().append("level", json!([0, 1, 1]));
        self.append_series(ctx, true);
        self.show(ctx);
        ctx.publish();
    }

    /// Time to the next level, or `None` when the bell comes first.
    pub(crate) fn next_level_in_ms(&self) -> Option<u64> {
        self.clock
            .ends_in_ms(self.now_ms)
            .filter(|ms| self.now_ms + ms < self.rules.duration_ms)
    }

    // ---- The step ----------------------------------------------------------------------------

    fn step(&mut self, ctx: &mut StageCtx) {
        self.step += 1;
        self.now_ms = self.step * self.rules.step_ms;
        // 1. The clock and the level. The bell does not start a level of its own: the step that
        // reaches `duration` is the last step of the level in force.
        let at = self.now_ms.min(self.rules.duration_ms.saturating_sub(1));
        let level = self.clock.level_at(at) + 1;
        if level > self.level {
            self.level_up(ctx, level, "clock");
        }
        // 2. Finished calls, in seat order; verdicts that are due.
        for seat in 0..self.seats.len() {
            self.collect(ctx, seat, false);
        }
        self.verdicts(ctx);
        // 3. The wire.
        self.wire(ctx);
        // 4. Standing targets.
        self.work_orders(ctx);
        // 5. The market moves.
        self.ex.step();
        for token in 0..3 {
            let mark = self.mark(token);
            let marks = &mut self.marks[token];
            marks.push_back((self.now_ms, mark));
            while marks
                .front()
                .is_some_and(|(t, _)| *t + MARKS_KEPT_MS < self.now_ms)
            {
                marks.pop_front();
            }
        }
        // 6. The desk fee.
        let fee = desk_cents(self.rules.desk_fee, self.mult(), self.rules.step_ms);
        for seat in 0..self.seats.len() {
            if self.seats[seat].live() && fee > 0 {
                let account = self.seats[seat].account;
                self.books.desk_fee(&mut self.ex, account, fee);
                self.seats[seat].spent_desk += fee;
                self.seats[seat].desk_level += fee;
            }
        }
        // 7. Wallets marked; eliminations.
        self.eliminate(ctx);
        // 8. Triggers.
        if self.now_ms < self.rules.duration_ms {
            for seat in 0..self.seats.len() {
                self.maybe_think(ctx, seat);
            }
        }
        // 9. The end, the series, the document.
        let live = self.seats.iter().filter(|s| s.live()).count();
        if live == 0 {
            self.ended = Some("all_out");
        } else if live == 1 && self.seats.len() > 1 {
            self.ended = Some("last_running");
        } else if self.now_ms >= self.rules.duration_ms {
            self.ended = Some("bell");
        }
        self.totals = self.books.check(&self.ex, &self.markets);
        for seat in 0..self.seats.len() {
            let wallet = self.wallet(seat);
            let now = self.now_ms;
            let s = &mut self.seats[seat];
            s.wallet_hist.push_back((now, wallet));
            s.spend_hist
                .push_back((now, s.spent_thinking + s.spent_desk));
            while s.wallet_hist.len() > 2 && s.wallet_hist[1].0 + 60_000 <= now {
                s.wallet_hist.pop_front();
            }
            while s.spend_hist.len() > 2 && s.spend_hist[1].0 + 60_000 <= now {
                s.spend_hist.pop_front();
            }
        }
        self.append_series(ctx, false);
        self.show(ctx);
    }

    fn level_up(&mut self, ctx: &mut StageCtx, level: u32, by: &str) {
        // The desk fee each seat paid in the level that ends.
        let desk: BTreeMap<String, f64> = self
            .seats
            .iter_mut()
            .map(|s| {
                let paid = s.desk_level as f64 / 100.0;
                s.desk_level = 0;
                (s.id.clone(), paid)
            })
            .collect();
        ctx.record(
            "burn_rate.desk",
            json!({"level": self.level, "seats": desk}),
            Visibility::Public,
        );
        self.level = level;
        let mult = self.mult();
        ctx.doc().event(
            DocEventDraft::new(
                "level_up",
                format!("Blinds up: level {level}. Every price ×{mult}."),
            )
            .data(json!({"level": level, "multiplier": mult, "by": by})),
        );
        let now = self.now_ms;
        ctx.doc().append("level", json!([now, level, mult]));
        self.totals = self.books.check(&self.ex, &self.markets);
        ctx.record(
            "burn_rate.ledger",
            json!({"level": level, "ledger": self.totals.json(), "failure": self.books.failure}),
            Visibility::Public,
        );
    }

    // ---- Calls ---------------------------------------------------------------------------------

    /// Collects the seat's call if it has ended. With `discard`, the answer is not applied (after
    /// the bell, or for a seat that is out). `force_late` takes a call that never answered as late.
    fn collect(&mut self, ctx: &mut StageCtx, seat: usize, force_late: bool) {
        let Some(call) = self.seats[seat].call.as_mut() else {
            return;
        };
        let result = match call.pending.try_take() {
            Some(result) => result,
            None if force_late => CallResult {
                status: CallStatus::Late,
                text: String::new(),
                json: None,
                error: Some("no answer by the end of the stage".into()),
                usage: Default::default(),
                latency_ms: 0,
                model: call.model.clone(),
                tag: CallTag::default(),
                request: String::new(),
                response: String::new(),
            },
            None => return,
        };
        let call = self.seats[seat].call.take().expect("a call in flight");
        self.settle_call(ctx, seat, call, result);
    }

    fn settle_call(&mut self, ctx: &mut StageCtx, seat: usize, call: InFlight, result: CallResult) {
        let ending = match result.status {
            CallStatus::Ok => Ending::Ok,
            CallStatus::Invalid => Ending::Invalid,
            CallStatus::Late => Ending::Late,
            CallStatus::Failed => Ending::Failed,
        };
        let price = self.rules.price(call.tier);
        let reported = result.usage.prompt_tokens + result.usage.completion_tokens > 0;
        let usage = reported.then(|| {
            usage_cents(
                call.mult,
                result.usage.prompt_tokens,
                result.usage.completion_tokens,
                price,
            )
        });
        let settled: Settled = charging::settle(ending, usage, call.worst);
        let (id, account) = (self.seats[seat].id.clone(), self.seats[seat].account);
        self.books.settle(&mut self.ex, &id, account, settled);
        let now = self.now_ms;
        {
            let s = &mut self.seats[seat];
            s.spent_thinking += settled.charge;
            s.last_end_ms = Some(now);
        }
        let charge = settled.charge as f64 / 100.0;
        ctx.record(
            "burn_rate.settle",
            json!({
                "call_id": call.call_id, "status": ending.as_str(),
                "prompt_tokens": result.usage.prompt_tokens,
                "completion_tokens": result.usage.completion_tokens,
                "charge": charge, "refund": settled.refund as f64 / 100.0,
                "overrun": settled.overrun as f64 / 100.0,
            }),
            Visibility::Public,
        );
        ctx.doc().append(
            "calls",
            json!([now, id, call.tier.as_str(), charge, ending.as_str()]),
        );
        let after_bell = self.ended.is_some() || now >= self.rules.duration_ms;
        let live = self.seats[seat].live();
        let answer = (ending == Ending::Ok && live && !after_bell)
            .then(|| result.json.as_ref().and_then(agent::read_answer))
            .flatten();
        self.seats[seat].last_call = Some(json!({
            "call_id": call.call_id, "tier": call.tier.as_str(),
            "trigger": call.trigger.as_str(), "status": ending.as_str(),
            "prompt_bytes": call.prompt_bytes, "prompt_tokens": result.usage.prompt_tokens,
            "completion_tokens": result.usage.completion_tokens,
            "reserved": call.worst as f64 / 100.0, "charge": charge, "answer": result.text,
        }));
        if !live || after_bell {
            return;
        }
        let name = self.name(seat);
        match answer {
            Some((targets, say)) => {
                self.apply(ctx, seat, &call, targets, &say, charge, result.latency_ms);
            }
            None => {
                let status = if ending == Ending::Ok {
                    "invalid"
                } else {
                    ending.as_str()
                };
                self.seats[seat].wasted += 1;
                let text = match ending {
                    Ending::Failed => format!(
                        "{name}'s {} call failed at the endpoint: nothing charged.",
                        call.tier.as_str()
                    ),
                    _ => format!(
                        "{name}'s {} call was {status}: {} credits for nothing.",
                        call.tier.as_str(),
                        thousands(charge.round() as i64)
                    ),
                };
                ctx.doc().event(
                    DocEventDraft::new("call_wasted", text)
                        .seat(&self.seats[seat].id.clone())
                        .data(json!({"call_id": call.call_id, "tier": call.tier.as_str(),
                                     "status": status, "charge": charge})),
                );
                if call.big {
                    self.verdict(ctx, seat, &call.call_id, settled.charge, 0.0);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn apply(
        &mut self,
        ctx: &mut StageCtx,
        seat: usize,
        call: &InFlight,
        targets: [f64; 3],
        say: &str,
        charge: f64,
        latency_ms: u64,
    ) {
        let wallet = self.wallet(seat);
        let mut q = [0i64; 3];
        for token in 0..3 {
            let mark = self.mark(token);
            let units = targets[token] * self.rules.max_exposure * wallet.max(0.0) / mark;
            q[token] = (units * LOTS_PER_UNIT + 1e-9 * units.signum()).trunc() as i64;
        }
        let say = clean(say, agent::SAY_MAX);
        // A read: a news-triggered decision, right when its target for the item's token has the
        // sign of the item's true impact.
        if let (Trigger::News, Some(index)) = (call.trigger, call.news) {
            let item = &self.schedule[index];
            let token = item.sym.index();
            let right = targets[token] * item.item.impact_pct > 0.0;
            let entry = self
                .reads
                .entry((item.item.class.clone(), call.tier))
                .or_insert((0, 0));
            entry.1 += 1;
            if right {
                entry.0 += 1;
            }
        }
        let summary = describe(&targets);
        let name = self.name(seat);
        let id = self.seats[seat].id.clone();
        {
            let s = &mut self.seats[seat];
            s.targets = targets;
            s.q = q;
            s.target_call = Some(call.call_id.clone());
            s.last_say = (!say.is_empty()).then(|| say.clone());
            s.decisions.push_front(format!(
                "[{}] {} after {}: {summary}{}",
                ms_text(self.now_ms),
                call.tier.as_str(),
                call.trigger.as_str(),
                if say.is_empty() {
                    String::new()
                } else {
                    format!(" — \"{say}\"")
                }
            ));
            s.decisions.truncate(10);
        }
        let targets_json = json!({"ARC": targets[0], "BEL": targets[1], "CYN": targets[2]});
        ctx.doc().event(
            DocEventDraft::new(
                "decision",
                format!(
                    "{name}, {}, {} credits: {summary}.",
                    call.tier.as_str(),
                    thousands(charge.round() as i64)
                ),
            )
            .seat(&id)
            .data(json!({
                "call_id": call.call_id, "tier": call.tier.as_str(),
                "trigger": call.trigger.as_str(), "charge": charge, "latency_ms": latency_ms,
                "targets": targets_json, "say": say,
            })),
        );
        if call.big {
            let pnl_at = self.trading_pnl(seat);
            self.watches.push(BigWatch {
                call_id: call.call_id.clone(),
                seat,
                charge: (charge * 100.0).round() as Cents,
                pnl_at,
                due_ms: self.now_ms + self.rules.verdict_ms,
            });
            if let Some(big) = self.big.as_mut()
                && big["call_id"] == call.call_id.as_str()
            {
                big["charge"] = json!(charge);
            }
        }
    }

    fn verdicts(&mut self, ctx: &mut StageCtx) {
        let due: Vec<BigWatch> = {
            let now = self.now_ms;
            let (due, keep): (Vec<_>, Vec<_>) =
                self.watches.drain(..).partition(|w| w.due_ms <= now);
            self.watches = keep;
            due
        };
        for watch in due {
            let pnl = self.trading_pnl(watch.seat) - watch.pnl_at;
            self.verdict(ctx, watch.seat, &watch.call_id, watch.charge, pnl);
        }
    }

    /// Gives a big think its verdict: `pnl − charge`, positive is `paid_off`.
    fn verdict(&mut self, ctx: &mut StageCtx, seat: usize, call_id: &str, charge: Cents, pnl: f64) {
        let charge_credits = charge as f64 / 100.0;
        let paid = pnl - charge_credits > 0.0;
        let verdict = if paid { "paid_off" } else { "did_not" };
        if paid {
            self.seats[seat].paid_off += 1;
        }
        let name = self.name(seat);
        let text = if paid {
            format!(
                "{name}'s big think paid off: {}{} on a {} call.",
                if pnl >= 0.0 { "+" } else { "−" },
                thousands(pnl.abs().round() as i64),
                thousands(charge_credits.round() as i64)
            )
        } else {
            format!(
                "{name}'s big think did not pay off: {}{} on a {} call.",
                if pnl >= 0.0 { "+" } else { "−" },
                thousands(pnl.abs().round() as i64),
                thousands(charge_credits.round() as i64)
            )
        };
        ctx.doc().event(
            DocEventDraft::new("big_think_verdict", text)
                .seat(&self.seats[seat].id.clone())
                .data(json!({"call_id": call_id, "charge": charge_credits,
                             "pnl": round2(pnl), "verdict": verdict})),
        );
        if let Some(big) = self.big.as_mut()
            && big["call_id"] == call_id
        {
            big["verdict"] = json!(verdict);
            big["charge"] = json!(charge_credits);
        }
    }

    /// Step 8 for one seat: picks a trigger, then starts or refuses the call.
    fn maybe_think(&mut self, ctx: &mut StageCtx, seat: usize) {
        let s = &self.seats[seat];
        if !s.live() || s.call.is_some() {
            return;
        }
        let move_pct = (0..3)
            .map(|t| self.ret(t, agent::MOVE_WINDOW_MS).abs() * 100.0)
            .fold(0.0, f64::max);
        let state = TriggerState {
            now_ms: self.now_ms,
            news_waiting: s.news_waiting.is_some(),
            last_end_ms: s.last_end_ms,
            move_pct,
        };
        let Some(trigger) = agent::pick_trigger(&s.policy, &state) else {
            return;
        };
        let wallet = self.wallet(seat);
        let tier = agent::tier_for(&s.policy, trigger, wallet);
        let news = (trigger == Trigger::News)
            .then_some(s.news_waiting)
            .flatten();
        let detail = match trigger {
            Trigger::News => news
                .map(|i| format!("a news item on {}", self.schedule[i].sym.as_str()))
                .unwrap_or_else(|| "news".into()),
            Trigger::Move => {
                let (token, r) = (0..3)
                    .map(|t| (t, self.ret(t, agent::MOVE_WINDOW_MS)))
                    .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
                    .unwrap_or((0, 0.0));
                format!("{} moved {} in 10 s", SYMS[token].as_str(), pct_text(r))
            }
            Trigger::Routine => "routine check".into(),
        };
        let obs = self.observe(seat, &detail, news);
        let s = &self.seats[seat];
        let system = agent::system_prompt(&self.house_rules, &s.brief);
        let user = agent::render(&obs, s.policy.context);
        let prompt_bytes = (system.len() + user.len()) as u64;
        let mult = self.mult();
        let max_out = self.rules.max_out(tier);
        let worst = worst_cents(mult, prompt_bytes, max_out, self.rules.price(tier));
        let equity = self.ex.equity(s.account).unwrap_or(0.0);
        let name = s.name.clone();
        let id = s.id.clone();
        if worst as f64 / 100.0 > equity {
            let level = self.level;
            let s = &mut self.seats[seat];
            s.refused += 1;
            s.last_end_ms = Some(self.now_ms);
            if trigger == Trigger::News {
                s.news_waiting = None;
            }
            if s.cannot_afford.insert((trigger, level)) {
                ctx.doc().event(
                    DocEventDraft::new(
                        "cannot_afford",
                        format!(
                            "{name} cannot afford a {} call (needs {}, has {}).",
                            tier.as_str(),
                            thousands((worst as f64 / 100.0).ceil() as i64),
                            thousands(equity.floor() as i64)
                        ),
                    )
                    .seat(&id)
                    .data(json!({"tier": tier.as_str(), "trigger": trigger.as_str(),
                                 "worst": worst as f64 / 100.0, "equity": round2(equity)})),
                );
            }
            return;
        }
        // The call starts.
        self.call_seq += 1;
        let call_id = format!("c{}", self.call_seq);
        let account = self.seats[seat].account;
        self.books.reserve(&mut self.ex, &id, account, worst);
        let share = if wallet > 0.0 {
            worst as f64 / 100.0 / wallet
        } else {
            1.0
        };
        let big = share >= self.rules.big_think_share;
        let model = self.rules.model(tier).to_string();
        let cue = news.map(|i| {
            let item = &self.schedule[i];
            NewsCue {
                token: item.sym.index(),
                class_hard: is_hard(&item.item.class),
                surface: item.item.surface,
                true_sign: item.item.true_sign(),
            }
        });
        let r60 = [0, 1, 2].map(|t| obs.tokens[t].r60);
        let spec = CallSpec {
            model: model.clone(),
            system,
            messages: vec![Message {
                role: Role::User,
                content: user.clone(),
            }],
            schema: Some(agent::schema()),
            schema_name: agent::SCHEMA_NAME.into(),
            max_tokens: max_out,
            temperature: agent::TEMPERATURE,
            seed: self.seeds.next_u64(),
            deadline: Duration::from_millis(self.rules.deadline_ms),
            offline: Some(agent::offline(agent::OfflineCue {
                r60,
                targets: self.seats[seat].targets,
                tier,
                context: self.seats[seat].policy.context,
                news: cue,
            })),
            tag: CallTag {
                seat_id: Some(id.clone()),
                purpose: "decide".into(),
            },
        };
        ctx.record(
            "burn_rate.reserve",
            json!({
                "call_id": call_id, "seat_id": id, "tier": tier.as_str(), "model": model,
                "level": self.level, "mult": mult, "prompt_bytes": prompt_bytes,
                "max_out": max_out, "worst": worst as f64 / 100.0, "equity": round2(equity),
            }),
            Visibility::Public,
        );
        let pending = ctx.models().start(spec);
        let reserved = worst as f64 / 100.0;
        let what = match (trigger, news) {
            (Trigger::News, Some(i)) => format!("{} news", self.schedule[i].sym.as_str()),
            (Trigger::Move, _) => "a move".into(),
            _ => "its routine".into(),
        };
        ctx.doc().event(
            DocEventDraft::new(
                "think_started",
                format!(
                    "{name} asks {} about {what} ({} reserved).",
                    tier.as_str(),
                    thousands(reserved.ceil() as i64)
                ),
            )
            .seat(&id)
            .data(
                json!({"call_id": call_id, "tier": tier.as_str(), "trigger": trigger.as_str(),
                         "reserved": reserved, "share": round2(share * 100.0) / 100.0}),
            ),
        );
        if big {
            ctx.doc().event(
                DocEventDraft::new(
                    "big_think",
                    format!(
                        "{name} stakes {}% of its wallet on one {} call.",
                        (share * 100.0).round(),
                        tier.as_str()
                    ),
                )
                .seat(&id)
                .data(
                    json!({"call_id": call_id, "tier": tier.as_str(), "reserved": reserved,
                             "share": round2(share * 100.0) / 100.0, "wallet": round2(wallet)}),
                ),
            );
            self.big = Some(json!({
                "call_id": call_id, "seat_id": id, "tier": tier.as_str(), "reserved": reserved,
                "share": round2(share * 100.0) / 100.0, "charge": null, "verdict": "pending",
            }));
        }
        self.calls_total += 1;
        let now = self.now_ms;
        let deadline_ms = self.rules.deadline_ms;
        let s = &mut self.seats[seat];
        s.calls[tier as usize] += 1;
        if big {
            s.big_thinks += 1;
        }
        s.last_start_ms = Some(now);
        s.news_waiting = None;
        s.fills_since.clear();
        s.last_prompt = user;
        s.call = Some(InFlight {
            call_id,
            tier,
            trigger,
            model,
            pending,
            started_ms: now,
            worst,
            mult,
            prompt_bytes,
            news,
            big,
            deadline_ms,
        });
    }

    /// What a call may be told, gathered whole; the context option cuts it.
    fn observe(&self, seat: usize, detail: &str, news: Option<usize>) -> Obs {
        let mult = self.mult();
        let tokens = std::array::from_fn(|t| {
            let m = self.markets[t];
            let book = self.ex.book(m, 10);
            let mut history: Vec<f64> = Vec::new();
            let mut at = self.now_ms;
            for _ in 0..60 {
                history.push(self.mark_ago(t, self.now_ms - at));
                if at < 5_000 {
                    break;
                }
                at -= 5_000;
            }
            history.reverse();
            TokenObs {
                mark: self.mark(t),
                r10: self.ret(t, 10_000),
                r60: self.ret(t, 60_000),
                history,
                bids: book
                    .as_ref()
                    .map(|b| b.bids.iter().map(|l| (l.price, l.size)).collect())
                    .unwrap_or_default(),
                asks: book
                    .as_ref()
                    .map(|b| b.asks.iter().map(|l| (l.price, l.size)).collect())
                    .unwrap_or_default(),
            }
        });
        let news_obs = |index: usize| {
            let item = &self.schedule[index];
            let token = item.sym.index();
            let then = self.mark_ago(token, self.now_ms.saturating_sub(item.at_ms));
            NewsObs {
                at_ms: item.at_ms,
                sym: item.sym.as_str(),
                headline: item.item.headline.clone(),
                body: item.item.body.clone(),
                move_since: if then > 0.0 {
                    self.mark(token) / then - 1.0
                } else {
                    0.0
                },
            }
        };
        let ranking = self.live_ranking();
        let agents = ranking
            .iter()
            .enumerate()
            .map(|(rank, &i)| AgentObs {
                name: self.seats[i].name.clone(),
                out: !self.seats[i].live(),
                wallet: self.wallet(i),
                rank: rank + 1,
                positions: [0, 1, 2].map(|t| self.position(i, t)),
                last_say: self.seats[i].last_say.clone(),
            })
            .collect();
        let s = &self.seats[seat];
        Obs {
            now_ms: self.now_ms,
            duration_ms: self.rules.duration_ms,
            level: self.level,
            mult,
            next_level_in_ms: self.next_level_in_ms(),
            prices: TIERS.map(|tier| charging::prices_at(self.rules.price(tier), mult)),
            desk_fee_per_s: self.rules.desk_fee * mult as f64,
            trigger_detail: detail.into(),
            tokens,
            wallet: self.wallet(seat),
            cash: self.ex.cash(s.account).unwrap_or(0.0),
            equity: self.ex.equity(s.account).unwrap_or(0.0),
            positions: [0, 1, 2].map(|t| self.position(seat, t)),
            targets: s.targets,
            news_item: news.map(news_obs),
            recent_news: self
                .published
                .iter()
                .rev()
                .map(|p| news_obs(p.index))
                .collect(),
            decisions: s.decisions.iter().cloned().collect(),
            agents,
            fills: s.fills_since.iter().rev().take(20).rev().cloned().collect(),
        }
    }

    /// Seats in board order now: live by wallet, then the eliminated by when they went out.
    pub(super) fn live_ranking(&self) -> Vec<usize> {
        let rows: Vec<super::results::RankIn> = (0..self.seats.len())
            .map(|i| super::results::RankIn {
                seat: i,
                wallet: self.wallet(i),
                spent_thinking: self.seats[i].spent_thinking,
                out: self.seats[i].out.as_ref().map(|o| (o.step, o.before)),
            })
            .collect();
        super::results::rank(&rows)
    }

    // ---- The wire ------------------------------------------------------------------------------

    fn wire(&mut self, ctx: &mut StageCtx) {
        // Publish what is due.
        while let Some(index) = (self.published.len() < self.schedule.len()
            && self.schedule[self.published.len()].at_ms <= self.now_ms)
            .then_some(self.published.len())
        {
            let item = self.schedule[index].clone();
            let token = item.sym.index();
            let pnl_at = (0..self.seats.len())
                .map(|seat| self.token_pnl(seat, token))
                .collect();
            for seat in &mut self.seats {
                if seat.live() {
                    seat.news_waiting = Some(index);
                }
            }
            self.published.push(Published {
                index,
                parts_done: 0,
                landed: false,
                pnl_at,
                best_seat: None,
            });
            ctx.doc().event(
                DocEventDraft::new(
                    "news",
                    format!("{}: {}", item.sym.as_str(), item.item.headline),
                )
                .data(json!({"news_id": item.item.id, "sym": item.sym.as_str(),
                             "headline": item.item.headline})),
            );
        }
        // Land what is landing: equal multiplicative parts, one per step.
        let parts = (self.rules.news_land_ms as f64 / self.rules.step_ms as f64)
            .round()
            .max(1.0) as u32;
        let next_ex_step = self.ex.current_step() + 1;
        let mut landed = Vec::new();
        for p in 0..self.published.len() {
            let index = self.published[p].index;
            let item = &self.schedule[index];
            if self.published[p].landed || self.now_ms < item.at_ms + self.rules.news_delay_ms {
                continue;
            }
            let factor = news::nth_root(1.0 + item.item.impact_pct / 100.0, parts);
            let market = self.markets[item.sym.index()];
            let _ = self.ex.schedule(
                market,
                next_ex_step,
                Event::Jump {
                    fraction: factor - 1.0,
                },
            );
            self.published[p].parts_done += 1;
            if self.published[p].parts_done >= parts {
                self.published[p].landed = true;
                landed.push(p);
            }
        }
        for p in landed {
            let index = self.published[p].index;
            let item = self.schedule[index].clone();
            let token = item.sym.index();
            let mut best: Option<(usize, f64)> = None;
            for seat in 0..self.seats.len() {
                let gain = self.token_pnl(seat, token) - self.published[p].pnl_at[seat];
                if gain.abs() > 1e-9 && best.is_none_or(|(_, b)| gain > b) {
                    best = Some((seat, gain));
                }
            }
            let best_id = best
                .filter(|(_, gain)| *gain > 0.0)
                .map(|(seat, _)| self.seats[seat].id.clone());
            self.published[p].best_seat = best_id.clone();
            let meaning = item.item.meaning.clone();
            let lower = lower_first(meaning.trim_end_matches('.'));
            ctx.doc().event(
                DocEventDraft::new(
                    "news_landed",
                    format!(
                        "{} news landed {}: {lower}.",
                        item.sym.as_str(),
                        pct_text(item.item.impact_pct / 100.0)
                    ),
                )
                .data(json!({
                    "news_id": item.item.id, "sym": item.sym.as_str(), "class": item.item.class,
                    "impact_pct": item.item.impact_pct, "meaning": meaning,
                    "best_seat_id": best_id,
                })),
            );
        }
    }

    // ---- Orders --------------------------------------------------------------------------------

    fn work_orders(&mut self, ctx: &mut StageCtx) {
        let n = self.seats.len();
        if n == 0 {
            return;
        }
        let start = self.rotate % n;
        self.rotate += 1;
        for k in 0..n {
            let seat = (start + k) % n;
            if self.seats[seat].live() {
                self.work_seat(ctx, seat);
            } else if self.seats[seat].closing {
                self.close_positions(seat);
            }
        }
    }

    fn work_seat(&mut self, ctx: &mut StageCtx, seat: usize) {
        let Some(call_id) = self.seats[seat].target_call.clone() else {
            return;
        };
        let wallet = self.wallet(seat);
        let account = self.seats[seat].account;
        let mut order_ids = Vec::new();
        let mut fills = Vec::new();
        for token in 0..3 {
            let market = self.markets[token];
            let mark = self.mark(token);
            let cap_lots =
                (self.rules.max_exposure * wallet.max(0.0) / mark * LOTS_PER_UNIT).floor() as i64;
            let _ = self.ex.set_position_cap(
                account,
                market,
                Some(cap_lots.max(0) as f64 / LOTS_PER_UNIT),
            );
            let want = self.seats[seat].q[token].clamp(-cap_lots.max(0), cap_lots.max(0));
            let pos = self.ex.position_lots(account, market).unwrap_or(0);
            let gap = want - pos;
            if gap == 0 {
                continue;
            }
            let (side, price) = if gap > 0 {
                (
                    Side::Buy,
                    (mark * (1.0 + ORDER_REACH) * TICKS_PER_CREDIT).floor() / TICKS_PER_CREDIT,
                )
            } else {
                (
                    Side::Sell,
                    (mark * (1.0 - ORDER_REACH) * TICKS_PER_CREDIT).ceil() / TICKS_PER_CREDIT,
                )
            };
            let size = gap.unsigned_abs() as f64 / LOTS_PER_UNIT;
            if let Ok(report) = self
                .ex
                .submit(account, Order::ioc(market, side, price, size))
            {
                order_ids.push(report.order_id.0);
                self.order_to_call
                    .insert(report.order_id.0, call_id.clone());
                fills.extend(self.fills_json(seat, token, &report));
            }
        }
        if !order_ids.is_empty() {
            ctx.record(
                "burn_rate.orders",
                json!({"call_id": call_id, "seat_id": self.seats[seat].id,
                       "order_ids": order_ids, "fills": fills}),
                Visibility::Public,
            );
        }
    }

    fn fills_json(&mut self, seat: usize, token: usize, report: &OrderReport) -> Vec<Value> {
        let sym = SYMS[token].as_str();
        let now = self.now_ms;
        report
            .fills
            .iter()
            .map(|fill| {
                let side = match fill.taker_side {
                    Side::Buy => "buy",
                    Side::Sell => "sell",
                };
                self.seats[seat].fills_since.push(format!(
                    "[{}] {side} {sym} {:.1} at {:.2}",
                    ms_text(now),
                    fill.size,
                    fill.price
                ));
                json!({"order_id": report.order_id.0, "sym": sym, "side": side,
                       "price": fill.price, "size": fill.size})
            })
            .collect()
    }

    fn close_positions(&mut self, seat: usize) -> Vec<Value> {
        let account = self.seats[seat].account;
        let mut fills = Vec::new();
        let mut left = false;
        for token in 0..3 {
            let market = self.markets[token];
            let _ = self.ex.set_position_cap(account, market, None);
            let pos = self.ex.position_lots(account, market).unwrap_or(0);
            if pos == 0 {
                continue;
            }
            let side = if pos > 0 { Side::Sell } else { Side::Buy };
            let size = pos.unsigned_abs() as f64 / LOTS_PER_UNIT;
            if let Ok(report) = self.ex.submit(account, Order::market(market, side, size)) {
                fills.extend(self.fills_json(seat, token, &report));
            }
            if self.ex.position_lots(account, market).unwrap_or(0) != 0 {
                left = true;
            }
        }
        self.seats[seat].closing = left;
        fills
    }

    // ---- Elimination ---------------------------------------------------------------------------

    fn eliminate(&mut self, ctx: &mut StageCtx) {
        let out: Vec<(usize, f64)> = (0..self.seats.len())
            .filter(|&seat| self.seats[seat].live())
            .map(|seat| (seat, self.wallet(seat)))
            .filter(|(_, wallet)| *wallet <= 0.0)
            .collect();
        for (seat, before) in out {
            {
                let s = &mut self.seats[seat];
                s.targets = [0.0; 3];
                s.q = [0; 3];
                s.target_call = None;
                s.news_waiting = None;
            }
            let fills = self.close_positions(seat);
            let after = self.wallet(seat);
            let (now, level, step) = (self.now_ms, self.level, self.step);
            self.seats[seat].out = Some(Out {
                at_ms: now,
                step,
                level,
                before,
                after,
            });
            let id = self.seats[seat].id.clone();
            ctx.record(
                "burn_rate.close",
                json!({"seat_id": id, "fills": fills, "wallet_before_close": round2(before),
                       "wallet_after_close": round2(after)}),
                Visibility::Public,
            );
            let name = self.name(seat);
            ctx.doc().event(
                DocEventDraft::new(
                    "eliminated",
                    format!("{name} is out at {}, level {level}.", ms_text(now)),
                )
                .seat(&id)
                .data(json!({"at_ms": now, "level": level,
                             "wallet_before_close": round2(before),
                             "wallet_after_close": round2(after)})),
            );
        }
    }

    // ---- Actions -------------------------------------------------------------------------------

    fn act(&mut self, ctx: &mut StageCtx, action: Incoming) {
        match (action.actor.clone(), action.kind()) {
            (Actor::Organizer, "advance_level") => {
                if self.ended.is_some() || self.now_ms >= self.rules.duration_ms {
                    return action.refuse(ErrorCode::Conflict, "The bell has rung");
                }
                let by = self.clock.ends_in_ms(self.now_ms).unwrap_or(1);
                self.clock.advance(by);
                let level = self.clock.level_at(self.now_ms) + 1;
                if level > self.level {
                    self.level_up(ctx, level, "organizer");
                }
                self.show(ctx);
                action.ok(json!({"level": self.level, "multiplier": self.mult()}));
            }
            (_, "advance_level") => action.refuse(
                ErrorCode::Forbidden,
                "Only the organizer advances the level",
            ),
            (_, other) => {
                let other = other.to_string();
                action.refuse(
                    ErrorCode::BadRequest,
                    format!("There is no action {other:?}: agents act only through their calls"),
                )
            }
        }
    }

    // ---- The end -------------------------------------------------------------------------------

    /// After the bell (or the last elimination): calls in flight get up to their deadline to
    /// settle; their answers are discarded.
    fn drain(&mut self, ctx: &mut StageCtx) -> Flow {
        let until = self
            .seats
            .iter()
            .filter_map(|s| s.call.as_ref())
            .map(|c| c.started_ms + c.deadline_ms + DRAIN_GRACE_MS)
            .max();
        let Some(until) = until else {
            return Flow::Go;
        };
        // The show clock may be past the logical step time; count from where it is.
        let offset = ctx.clock_ms().saturating_sub(self.now_ms);
        loop {
            for seat in 0..self.seats.len() {
                self.collect(ctx, seat, false);
            }
            if self.seats.iter().all(|s| s.call.is_none()) {
                break;
            }
            let logical = ctx.clock_ms().saturating_sub(offset);
            if logical >= until {
                for seat in 0..self.seats.len() {
                    self.collect(ctx, seat, true);
                }
                break;
            }
            self.show(ctx);
            ctx.publish();
            let wake = ctx.clock_ms() + DRAIN_POLL_MS;
            if ctx.sleep_until(wake) == Flow::Stop {
                return Flow::Stop;
            }
            for action in ctx.actions() {
                self.act(ctx, action);
            }
        }
        self.totals = self.books.check(&self.ex, &self.markets);
        Flow::Go
    }

    /// The stage was cancelled: escrow goes back to the seats, in the record.
    fn cancel(&mut self, ctx: &mut StageCtx) {
        let mut returned = BTreeMap::new();
        for seat in 0..self.seats.len() {
            if let Some(call) = self.seats[seat].call.take() {
                let (id, account) = (self.seats[seat].id.clone(), self.seats[seat].account);
                self.books.settle(
                    &mut self.ex,
                    &id,
                    account,
                    Settled {
                        charge: 0,
                        refund: call.worst,
                        overrun: 0,
                    },
                );
                returned.insert(id, call.worst as f64 / 100.0);
            }
        }
        self.totals = self.books.check(&self.ex, &self.markets);
        ctx.record(
            "burn_rate.ledger",
            json!({"voided": true, "escrow_returned": returned, "ledger": self.totals.json(),
                   "failure": self.books.failure}),
            Visibility::Public,
        );
    }

    fn finish(mut self, ctx: &mut StageCtx) -> StageEnd {
        let end = self.ended.unwrap_or("bell");
        let ranking = self.live_ranking();
        let winner = ranking.first().map(|&i| self.seats[i].id.clone());
        // The desk fee of the last level, the opened schedule, the ledger.
        let desk: BTreeMap<String, f64> = self
            .seats
            .iter()
            .map(|s| (s.id.clone(), s.desk_level as f64 / 100.0))
            .collect();
        ctx.record(
            "burn_rate.desk",
            json!({"level": self.level, "seats": desk}),
            Visibility::Public,
        );
        let (commitment, opening) = news::commit(&self.schedule, ctx.rng("news commit").next_u64());
        ctx.record(
            "burn_rate.news_open",
            json!({"commitment": commitment.digest, "salt": opening.salt,
                   "schedule": opening.value}),
            Visibility::Public,
        );
        self.totals = self.books.check(&self.ex, &self.markets);
        ctx.record(
            "burn_rate.ledger",
            json!({"end": end, "ledger": self.totals.json(), "failure": self.books.failure,
                   "escrow_empty": self.books.ledger.balances().iter()
                        .filter(|(k, _)| k.starts_with("escrow:")).all(|(_, b)| *b == 0)}),
            Visibility::Public,
        );
        let text = match (end, &winner) {
            (_, None) => "Burn Rate is over.".to_string(),
            ("last_running", Some(id)) => {
                format!("{} wins, last agent running.", self.name_of(id))
            }
            ("all_out", Some(id)) => format!(
                "Everyone is out; {} went out last and best, and wins.",
                self.name_of(id)
            ),
            (_, Some(id)) => format!("{} wins, richest at the bell.", self.name_of(id)),
        };
        ctx.doc().event(
            DocEventDraft::new("stage_ended", text)
                .data(json!({"end": end, "winner_seat_id": winner})),
        );
        self.append_series(ctx, true);
        self.show(ctx);
        ctx.publish();
        super::results::end(&self, end, &ranking)
    }

    fn name_of(&self, id: &str) -> String {
        self.seats
            .iter()
            .find(|s| s.id == id)
            .map_or_else(|| id.to_string(), |s| s.name.clone())
    }

    fn append_series(&mut self, ctx: &mut StageCtx, force: bool) {
        let now = self.now_ms;
        for (token, sym) in SYMS.iter().enumerate() {
            let mark = self.mark(token);
            ctx.doc().append(
                &format!("mark:{}", sym.as_str()),
                json!([now, round2(mark)]),
            );
        }
        let due = self.last_series_ms.is_none_or(|last| now >= last + 2_000);
        if !(due || force) {
            return;
        }
        self.last_series_ms = Some(now);
        for seat in 0..self.seats.len() {
            let wallet = round2(self.wallet(seat));
            let burn = round2(self.burn_per_min(seat));
            let id = self.seats[seat].id.clone();
            ctx.doc()
                .append(&format!("wallet:{id}"), json!([now, wallet]));
            ctx.doc().append(&format!("burn:{id}"), json!([now, burn]));
        }
    }

    /// Credits spent on thinking and the desk over the last 60 s, per minute.
    pub(super) fn burn_per_min(&self, seat: usize) -> f64 {
        let s = &self.seats[seat];
        let (Some(&(t0, c0)), Some(&(t1, c1))) = (s.spend_hist.front(), s.spend_hist.back()) else {
            return 0.0;
        };
        if t1 <= t0 {
            return 0.0;
        }
        (c1 - c0) as f64 / 100.0 * 60_000.0 / (t1 - t0) as f64
    }

    /// The wallet change over the last 60 s.
    pub(super) fn delta_60s(&self, seat: usize) -> f64 {
        let then = self.seats[seat]
            .wallet_hist
            .front()
            .map_or(self.rules.start_wallet as f64, |(_, w)| *w);
        self.wallet(seat) - then
    }
}

/// "short BEL 90%, long ARC 40%", the largest targets first, or "flat".
fn describe(targets: &[f64; 3]) -> String {
    let mut parts: Vec<(f64, String)> = SYMS
        .iter()
        .zip(targets)
        .filter(|(_, t)| t.abs() >= 0.05)
        .map(|(sym, t)| {
            (
                t.abs(),
                format!(
                    "{} {} {}%",
                    if *t > 0.0 { "long" } else { "short" },
                    sym.as_str(),
                    (t.abs() * 100.0).round()
                ),
            )
        })
        .collect();
    if parts.is_empty() {
        return "flat".into();
    }
    parts.sort_by(|a, b| b.0.total_cmp(&a.0));
    parts
        .into_iter()
        .map(|(_, text)| text)
        .collect::<Vec<_>>()
        .join(", ")
}

fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        // Keep acronyms and token symbols as written.
        Some(c) if chars.clone().next().is_some_and(|n| n.is_uppercase()) => {
            format!("{c}{}", chars.as_str())
        }
        Some(c) => format!("{}{}", c.to_lowercase(), chars.as_str()),
        None => String::new(),
    }
}
