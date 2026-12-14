//! One stage of Last Call: the deck drawn and committed, then hand after hand dealt, staked,
//! closed, played back and paid, on the show clock, until the deck is spent or fewer than two
//! players are in.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::time::Duration;

use botshot_kit::chat::clean;
use botshot_kit::commit::{Commitment, Opening};
use botshot_kit::ledger::Ledger;
use botshot_kit::models::{CallResult, CallSpec, CallStatus, CallTag, Message, Pending, Role};
use botshot_kit::{DocEventDraft, Flow, Rng, StageCtx, StageEnd, Visibility};
use serde_json::{Value, json};

use super::agent::{self, HandObs, HistoryObs, Obs, RecordObs, StakeAnswer, TableObs, YouObs};
use super::bank::{self, ANSWERS, Answer, Bank, Split};
use super::deck::{self, Blind};
use super::entry::{self, Knobs, thousands};
use super::house::Character;
use super::pool::{self, Settled};
use super::settings::Rules;

/// The ledger account stakes and dead money go into at the close.
pub(crate) const POOL: &str = "pool";
/// A pool nobody called waits here for the next hand.
pub(crate) const CARRY: &str = "carry";
/// How often the loop wakes to collect answers and refresh the document.
const TICK_MS: u64 = 100;
/// Hands of history an agent is told.
const HISTORY_TOLD: usize = 5;
/// Hands of history the public document carries.
pub(crate) const HISTORY_SHOWN: usize = 10;
/// A seat is asked again after a pause only with at least this long left to answer.
const RECALL_MIN_MS: u64 = 5000;
/// The break before hand 1, so the crowd can sit down.
const OPENING_MS: u64 = 3000;
/// In the opening hands no agent stakes more than this share of its stack, whatever its risk:
/// a seat gone in the first hand is a seat wasted for the rest of the show, and the rehearsals
/// saw models stake their whole limit on hand 1 whatever their brief said.
pub(crate) const OPENING_PERCENT: i64 = 25;

/// The opening: the first third of the hands, rounded up.
pub(crate) fn opening_hands(hands: usize) -> u32 {
    hands.div_ceil(3) as u32
}

/// A losing stake this big a share of the stack before it is "confidently wrong".
const WRONG_SHARE: f64 = 0.25;
pub(crate) const WRONG_SHOWN: usize = 3;
pub(crate) const TOP_SHOWN: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    Deal,
    Betting,
    Closed,
    Playback,
    Payout,
    Break,
    Over,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Deal => "deal",
            Self::Betting => "betting",
            Self::Closed => "closed",
            Self::Playback => "playback",
            Self::Payout => "payout",
            Self::Break => "break",
            Self::Over => "over",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Next {
    Go,
    Void,
    Stop,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Who {
    /// An index into `Stage::agents`.
    Agent(usize),
    Human(String),
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Stats {
    pub played: u32,
    pub right: u32,
    pub wrong: u32,
    pub dead: u32,
    pub staked: i64,
    pub won: i64,
    pub best_hand: Option<(u32, i64)>,
    pub confidently_wrong: u32,
}

#[derive(Debug, Clone)]
pub(crate) struct Out {
    pub hand: u32,
    pub stack_before: i64,
    /// Disqualified or removed, not busted.
    pub removed: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct Last {
    pub hand: u32,
    pub staked: i64,
    pub won: i64,
}

#[derive(Debug, Clone)]
pub(crate) struct Player {
    pub pid: String,
    pub name: String,
    pub who: Who,
    /// The first hand it plays.
    pub from_hand: u32,
    pub out: Option<Out>,
    /// Disqualified or removed by the organizer, with the reason: out after the hand.
    pub removed: Option<String>,
    pub stats: Stats,
    /// This hand's stake: a person's last accepted one, an agent's valid answer.
    pub stake: Option<Split>,
    /// Stakes accepted this hand.
    pub changes: u32,
    /// Its stack when the hand was dealt.
    pub before: i64,
    pub peak: i64,
    pub last: Option<Last>,
    pub draw: u64,
}

impl Player {
    pub fn is_agent(&self) -> bool {
        matches!(self.who, Who::Agent(_))
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Usage {
    pub calls: u32,
    pub tokens: u64,
    pub cost_usd: Option<f64>,
    pub late: u32,
    pub invalid: u32,
    pub failed: u32,
}

pub(crate) struct Agent {
    pub player: usize,
    pub seat_id: String,
    pub name: String,
    pub summary: String,
    pub system: String,
    pub knobs: Knobs,
    pub character: Character,
    pub frac: Option<f64>,
    pub house_id: Option<&'static str>,
    pub entry_digest: String,
    pub usage: Usage,
    pub last_call: Option<Value>,
    call: Option<Pending>,
    /// This hand's answer, held until the close.
    answer: Option<StakeAnswer>,
    /// Shown from the close.
    pub reason: Option<String>,
    pub say: Option<String>,
    pub dead: bool,
}

/// One hand being played.
pub(crate) struct Hand {
    pub number: u32,
    pub index: u64,
    pub bank_index: usize,
    pub level: u32,
    pub blind: i64,
    pub commitment: Commitment,
    opening: Opening,
    /// The players dealt in.
    pub players: Vec<usize>,
    pub voided: bool,
    /// Set at the close: per player dealt in, its stake (or none) and dead money.
    pub taken: Vec<(usize, Option<Split>, i64)>,
    pub carry_in: i64,
    pub closed: bool,
    pub revealed: bool,
    pub reveal_sent: usize,
    pub settled: Option<Settled>,
    pub wrong: Vec<Value>,
    pub top: Vec<Value>,
}

impl Hand {
    pub fn pool(&self) -> i64 {
        self.carry_in
            + self
                .taken
                .iter()
                .map(|(_, s, d)| s.map_or(0, |s| s.total()) + d)
                .sum::<i64>()
    }
}

/// A hand that was paid, for history.
#[derive(Debug, Clone)]
pub(crate) struct Past {
    pub hand: u32,
    pub answer: Answer,
    pub ratio: f64,
    pub pool: i64,
    pub multiple: Option<f64>,
    pub split_agents: Split,
    pub split_crowd: Split,
    pub split_all: Split,
    /// Per player: its stake parts and its net on the hand.
    pub mine: HashMap<usize, (Split, i64)>,
}

pub(crate) struct Stage {
    pub rules: Rules,
    pub bank: Bank,
    pub deck: Vec<usize>,
    deck_commitment: Commitment,
    deck_opening: Opening,
    pub players: Vec<Player>,
    pub by_pid: HashMap<String, usize>,
    pub agents: Vec<Agent>,
    pub ledger: Ledger,
    pub blind: Blind,
    /// The level the last hand was dealt at, from 0.
    pub level: u32,
    organizer_set: bool,
    pub hand: Option<Hand>,
    pub dealt: u32,
    pub phase: Phase,
    pub phase_ends: Option<u64>,
    pub now_ms: u64,
    pub history: VecDeque<Past>,
    /// Stake totals of the hand that last rolled a pool over: where a carry goes back.
    last_roll: Vec<(String, i64)>,
    seeds: Rng,
    pauses: u64,
    pub ended: Option<&'static str>,
    pub prior: Split,
    pub house_rules: String,
    /// The public document needs rebuilding.
    pub dirty: bool,
    /// Spectators whose `mine` needs rebuilding; `all_mine` rebuilds everyone's.
    pub mine_dirty: BTreeSet<String>,
    pub all_mine: bool,
    known_spectators: usize,
    /// Spectators who have been sent a `mine`.
    pub known: HashSet<String>,
    pub last_public_ms: u64,
    /// Rebuild the public part now, not at the next tick.
    pub force: bool,
    /// Crowd and field ranks by player, as of the last phase change.
    pub ranks: (HashMap<usize, usize>, HashMap<usize, usize>),
    // Summary.
    pub counted: u32,
    pub voided: u32,
    pub rollovers: u32,
    pub returns: u32,
    pub biggest: Option<(u32, i64, Option<f64>)>,
    pub outcomes: Split,
    pub hands_verified: u32,
    pub deck_verified: bool,
    pub right_agents: (u32, u32),
    pub right_crowd: (u32, u32),
    pub ledger_ok: bool,
}

pub(crate) fn run(ctx: &mut StageCtx, data_dir: Option<PathBuf>) -> StageEnd {
    let mut stage = match Stage::new(ctx, data_dir) {
        Ok(stage) => stage,
        Err(problem) => return no_bank(ctx, &problem),
    };
    stage.start(ctx);
    let until = ctx.clock_ms() + stage.rules.break_ms.max(OPENING_MS);
    stage.set_phase(ctx, Phase::Break, Some(until));
    if stage.wait(ctx, until) == Next::Stop {
        stage.cancel(ctx);
        return StageEnd::stopped();
    }
    loop {
        if stage.dealt as usize >= stage.deck.len() {
            stage.ended = Some("hands");
            break;
        }
        if stage.players_in() < 2 {
            stage.ended = Some("field");
            break;
        }
        if stage.play_hand(ctx) == Flow::Stop {
            stage.cancel(ctx);
            return StageEnd::stopped();
        }
    }
    stage.finish(ctx)
}

/// The bank could not be read when the stage started (a blocker should have said so): the
/// stage ends at once with no hands.
fn no_bank(ctx: &mut StageCtx, problem: &str) -> StageEnd {
    let text = format!("No hands can be dealt: {problem}.");
    ctx.doc()
        .event(DocEventDraft::new("ruling", text.clone()).data(json!({"text": text})));
    ctx.publish();
    let rows = ctx
        .seats()
        .iter()
        .filter(|s| !s.eliminated)
        .map(|s| botshot_kit::ResultRow {
            seat_id: s.id.clone(),
            rank: None,
            score: 0.0,
            headline: "No hands dealt".into(),
            eliminated: false,
            detail: json!({}),
        })
        .collect();
    StageEnd {
        label: Some("Pool".into()),
        rows,
        summary: json!({"hands": 0, "problem": problem}),
        ..StageEnd::default()
    }
}

impl Stage {
    fn new(ctx: &mut StageCtx, data_dir: Option<PathBuf>) -> Result<Self, String> {
        let rules = Rules::read(ctx.settings());
        let bank = bank::load(&rules.bank, data_dir.as_deref())?;
        let deck = deck::draw(
            &bank,
            rules.hands,
            rules.mix_graduated,
            &mut ctx.rng("deck"),
        );
        let ids: Vec<String> = deck.iter().map(|&i| bank.hands[i].id.clone()).collect();
        let salt = ctx.rng("deck salt").next_u64();
        let (deck_commitment, deck_opening) = deck::commit_deck(&bank.digest, &ids, salt);
        let house_rules = agent::house_rules(
            rules.say_max_bytes,
            rules.call_deadline_ms() as f64 / 1000.0,
            opening_hands(deck.len()),
        );
        let mut ledger = Ledger::new();
        let mut players = Vec::new();
        let mut by_pid = HashMap::new();
        let mut agents = Vec::new();
        let mut draws = ctx.rng("tiebreak");
        for seat in ctx.seats().iter().filter(|s| !s.eliminated) {
            let Some(entry) = seat.entry.as_ref() else {
                continue;
            };
            let Some(resolved) = entry::resolve(entry) else {
                continue;
            };
            let pid = format!("seat:{}", seat.id);
            ledger
                .mint(&pid, rules.start_stack, "starting stack")
                .map_err(|e| e.to_string())?;
            let system = agent::system_prompt(&house_rules, &resolved.brief, &resolved.knobs);
            by_pid.insert(pid.clone(), players.len());
            agents.push(Agent {
                player: players.len(),
                seat_id: seat.id.clone(),
                name: seat.name.clone(),
                summary: entry::summary(entry),
                system,
                knobs: resolved.knobs,
                character: resolved.character,
                frac: resolved.frac,
                house_id: resolved.house.map(|h| h.id),
                entry_digest: entry.digest(),
                usage: Usage::default(),
                last_call: None,
                call: None,
                answer: None,
                reason: None,
                say: None,
                dead: false,
            });
            players.push(Player {
                pid,
                name: seat.name.clone(),
                who: Who::Agent(agents.len() - 1),
                from_hand: 1,
                out: None,
                removed: None,
                stats: Stats::default(),
                stake: None,
                changes: 0,
                before: rules.start_stack,
                peak: rules.start_stack,
                last: None,
                draw: draws.next_u64(),
            });
        }
        let prior = bank.header.counts.prior(rules.mix_graduated);
        let blind = Blind::new(
            rules.blind_start,
            rules.hands_per_level,
            rules.blind_max_level,
        );
        Ok(Self {
            bank,
            deck,
            deck_commitment,
            deck_opening,
            players,
            by_pid,
            agents,
            ledger,
            blind,
            level: 0,
            organizer_set: false,
            hand: None,
            dealt: 0,
            phase: Phase::Break,
            phase_ends: None,
            now_ms: 0,
            history: VecDeque::new(),
            last_roll: Vec::new(),
            seeds: ctx.rng("calls"),
            pauses: ctx.pauses(),
            ended: None,
            prior,
            house_rules,
            dirty: true,
            mine_dirty: BTreeSet::new(),
            all_mine: true,
            known_spectators: 0,
            known: HashSet::new(),
            last_public_ms: 0,
            force: true,
            ranks: (HashMap::new(), HashMap::new()),
            counted: 0,
            voided: 0,
            rollovers: 0,
            returns: 0,
            biggest: None,
            outcomes: Split::default(),
            hands_verified: 0,
            deck_verified: false,
            right_agents: (0, 0),
            right_crowd: (0, 0),
            ledger_ok: true,
            rules,
        })
    }

    pub fn stack(&self, player: usize) -> i64 {
        self.ledger.balance(&self.players[player].pid)
    }

    /// Still in: not out and not removed, with chips, or with chips in a pool not yet settled
    /// (all in from the close to the payout). A person seated for a later hand is in.
    pub fn is_in(&self, player: usize) -> bool {
        let p = &self.players[player];
        p.out.is_none() && (self.stack(player) > 0 || self.at_stake(player))
    }

    /// Chips of the player's in a closed hand's pool that has not been paid out yet.
    fn at_stake(&self, player: usize) -> bool {
        self.hand.as_ref().is_some_and(|h| {
            h.closed
                && h.settled.is_none()
                && h.taken
                    .iter()
                    .any(|&(p, stake, dead)| p == player && stake.map_or(dead, |s| s.total()) > 0)
        })
    }

    pub fn players_in(&self) -> usize {
        (0..self.players.len()).filter(|&p| self.is_in(p)).count()
    }

    pub fn agents_in(&self) -> usize {
        self.agents.iter().filter(|a| self.is_in(a.player)).count()
    }

    pub fn humans_in(&self) -> usize {
        (0..self.players.len())
            .filter(|&p| !self.players[p].is_agent() && self.is_in(p))
            .count()
    }

    pub fn humans_seated(&self) -> usize {
        self.players.iter().filter(|p| !p.is_agent()).count()
    }

    pub fn late_join_open(&self) -> bool {
        self.dealt < self.rules.late_join_hands && self.phase != Phase::Over
    }

    /// The least and most a player may stake on the hand being played.
    pub fn limits(&self, player: usize) -> (i64, i64) {
        let stack = self.stack(player);
        let blind = self.hand.as_ref().map_or_else(
            || self.blind.value(self.blind.level(u64::from(self.dealt))),
            |h| h.blind,
        );
        let min = blind.min(stack);
        let max = match self.players[player].who {
            Who::Agent(a) => {
                let mut percent = self.agents[a].knobs.risk.percent();
                let number = self.hand.as_ref().map_or(self.dealt + 1, |h| h.number);
                if number <= opening_hands(self.deck.len()) {
                    percent = percent.min(OPENING_PERCENT);
                }
                let cap = stack * percent / 100;
                cap.max(min).min(stack)
            }
            Who::Human(_) => stack,
        };
        (min, max)
    }

    /// Whether the player was dealt into the hand being played.
    pub fn in_hand(&self, player: usize) -> bool {
        self.hand
            .as_ref()
            .is_some_and(|h| h.players.contains(&player))
    }

    fn start(&mut self, ctx: &mut StageCtx) {
        let briefs: Vec<Value> = self
            .agents
            .iter()
            .map(|a| {
                json!({
                    "seat_id": a.seat_id, "entry_digest": a.entry_digest, "house_id": a.house_id,
                    "risk": a.knobs.risk.as_str(), "temperature": a.knobs.temperature,
                    "prompt_digest": bank::sha256_hex(a.system.as_bytes()),
                })
            })
            .collect();
        ctx.record(
            "lc.briefs",
            json!({"seats": briefs, "rules_digest": bank::sha256_hex(self.house_rules.as_bytes())}),
            Visibility::Public,
        );
        ctx.record(
            "lc.bank",
            json!({"name": self.bank.name, "digest": self.bank.digest, "header": self.bank.header}),
            Visibility::Public,
        );
        ctx.record(
            "lc.deck_commit",
            json!({"commitment": self.deck_commitment.digest}),
            Visibility::Public,
        );
        for p in &self.players {
            ctx.record(
                "lc.seat",
                json!({"pid": p.pid, "name": p.name, "stack": self.rules.start_stack, "from_hand": 1}),
                Visibility::Public,
            );
        }
        let n = self.agents.len();
        let blind = self.blind.value(0);
        let hands = self.deck.len();
        ctx.doc().event(
            DocEventDraft::new(
                "stage_started",
                format!(
                    "{} agents, {} chips each. {hands} hands. Blind {}.",
                    count_word(n),
                    thousands(self.rules.start_stack),
                    thousands(blind)
                ),
            )
            .data(
                json!({"seats": n, "start_stack": self.rules.start_stack, "blind": blind,
                         "bank": self.bank.name, "hands": hands}),
            ),
        );
        ctx.doc().append("blind", json!([0, 1, blind]));
        ctx.record(
            "lc.level",
            json!({"hand": 0, "level": 1, "blind": blind, "cause": "start"}),
            Visibility::Public,
        );
        if !self.late_join_open() {
            ctx.doc().event(
                DocEventDraft::new("late_join_closed", "Seating is closed.")
                    .data(json!({"hand": 0})),
            );
        }
        self.append_stacks(ctx);
        self.refresh(ctx);
        ctx.publish();
    }

    // ---- Waiting ---------------------------------------------------------------------------

    /// Waits until the show clock reaches `until`, answering actions, collecting answers and
    /// keeping the document fresh.
    fn wait(&mut self, ctx: &mut StageCtx, until: u64) -> Next {
        loop {
            self.collect(ctx);
            if self.hand.as_ref().is_some_and(|h| h.voided) {
                return Next::Void;
            }
            self.now_ms = ctx.clock_ms();
            if ctx.pauses() != self.pauses {
                self.pauses = ctx.pauses();
                self.resumed(ctx);
            }
            self.stream_reveal(ctx);
            self.refresh(ctx);
            ctx.publish();
            if self.now_ms >= until {
                return Next::Go;
            }
            let wake = until.min(self.now_ms + TICK_MS);
            if ctx.wait_until(wake) == Flow::Stop {
                return Next::Stop;
            }
            self.now_ms = ctx.clock_ms();
            for action in ctx.actions() {
                self.act(ctx, action);
            }
        }
    }

    pub(super) fn set_phase(&mut self, ctx: &mut StageCtx, phase: Phase, ends: Option<u64>) {
        self.now_ms = ctx.clock_ms();
        self.phase = phase;
        self.phase_ends = ends;
        self.dirty = true;
        self.force = true;
        self.all_mine = true;
        self.refresh(ctx);
        ctx.publish();
    }

    // ---- A hand ----------------------------------------------------------------------------

    fn play_hand(&mut self, ctx: &mut StageCtx) -> Flow {
        self.deal(ctx);
        let until = ctx.clock_ms() + self.rules.deal_ms;
        let mut next = self.wait(ctx, until);
        if next == Next::Go {
            next = self.betting(ctx);
        }
        if next == Next::Go {
            self.close(ctx);
            let until = ctx.clock_ms() + self.rules.closed_ms;
            self.set_phase(ctx, Phase::Closed, Some(until));
            next = self.wait(ctx, until);
        }
        if next == Next::Go {
            // The answer is opened when the hour has played out, at the payout: a feed reader
            // must not learn it before the screen shows it.
            let until = ctx.clock_ms() + self.rules.playback_ms;
            self.set_phase(ctx, Phase::Playback, Some(until));
            next = self.wait(ctx, until);
        }
        match next {
            Next::Stop => return Flow::Stop,
            Next::Void => self.void(ctx),
            Next::Go => {
                self.stream_all(ctx);
                self.open_hand(ctx);
                self.payout(ctx);
                let until = ctx.clock_ms() + self.rules.payout_ms;
                self.set_phase(ctx, Phase::Payout, Some(until));
                if self.wait(ctx, until) == Next::Stop {
                    return Flow::Stop;
                }
            }
        }
        self.hand = None;
        for agent in &mut self.agents {
            agent.reason = None;
            agent.say = None;
            agent.dead = false;
        }
        let more = (self.dealt as usize) < self.deck.len() && self.players_in() >= 2;
        if more && self.rules.break_ms > 0 {
            let until = ctx.clock_ms() + self.rules.break_ms;
            self.set_phase(ctx, Phase::Break, Some(until));
            if self.wait(ctx, until) == Next::Stop {
                return Flow::Stop;
            }
        }
        Flow::Go
    }

    fn deal(&mut self, ctx: &mut StageCtx) {
        self.now_ms = ctx.clock_ms();
        let index = u64::from(self.dealt);
        self.dealt += 1;
        let number = self.dealt;
        let level = self.blind.level(index);
        if level != self.level {
            let cause = if self.organizer_set {
                "organizer"
            } else {
                "clock"
            };
            self.level_changed(ctx, number, level, cause);
        }
        self.organizer_set = false;
        self.level = level;
        let blind = self.blind.value(level);
        let bank_index = self.deck[index as usize];
        let salt = ctx.rng(&format!("hand salt/{number}")).next_u64();
        let (commitment, opening) = deck::commit_hand(number, &self.bank.hands[bank_index], salt);
        ctx.record(
            "lc.hand_commit",
            json!({"hand": number, "commitment": commitment.digest, "blind": blind,
                   "level": level + 1}),
            Visibility::Public,
        );
        let players: Vec<usize> = (0..self.players.len())
            .filter(|&p| self.is_in(p) && self.players[p].from_hand <= number)
            .collect();
        for &p in &players {
            let stack = self.stack(p);
            let player = &mut self.players[p];
            player.before = stack;
            player.stake = None;
            player.changes = 0;
        }
        for agent in &mut self.agents {
            agent.answer = None;
            agent.call = None;
            agent.reason = None;
            agent.say = None;
            agent.dead = false;
        }
        let shown = self.bank.hands[bank_index].shown_min;
        ctx.doc().event(
            DocEventDraft::new(
                "hand_dealt",
                format!(
                    "Hand {number}: a launch, {} minutes in. Blind {}.",
                    minutes_word(shown),
                    thousands(blind)
                ),
            )
            .data(
                json!({"hand": number, "blind": blind, "commitment": commitment.digest,
                         "shown_min": shown}),
            ),
        );
        self.hand = Some(Hand {
            number,
            index,
            bank_index,
            level,
            blind,
            commitment,
            opening,
            players,
            voided: false,
            taken: Vec::new(),
            carry_in: 0,
            closed: false,
            revealed: false,
            reveal_sent: 0,
            settled: None,
            wrong: Vec::new(),
            top: Vec::new(),
        });
        if number == self.rules.late_join_hands {
            ctx.doc().event(
                DocEventDraft::new("late_join_closed", "Seating is closed.")
                    .data(json!({"hand": number})),
            );
        }
        let until = self.now_ms + self.rules.deal_ms;
        self.set_phase(ctx, Phase::Deal, Some(until));
    }

    fn level_changed(&mut self, ctx: &mut StageCtx, hand: u32, level: u32, cause: &'static str) {
        let blind = self.blind.value(level);
        ctx.doc().append("blind", json!([hand, level + 1, blind]));
        ctx.record(
            "lc.level",
            json!({"hand": hand, "level": level + 1, "blind": blind, "cause": cause}),
            Visibility::Public,
        );
        if level > self.level {
            let text = match cause {
                "organizer" => format!("Blind up: {}, set by the organizer.", thousands(blind)),
                _ => format!("Blind up: {}.", thousands(blind)),
            };
            ctx.doc().event(
                DocEventDraft::new("blind_up", text)
                    .data(json!({"level": level + 1, "blind": blind, "cause": cause})),
            );
        }
    }

    fn betting(&mut self, ctx: &mut StageCtx) -> Next {
        let end = ctx.clock_ms() + self.rules.betting_ms;
        self.set_phase(ctx, Phase::Betting, Some(end));
        let deadline = self.rules.call_deadline_ms();
        let seats: Vec<usize> = (0..self.agents.len())
            .filter(|&a| self.in_hand(self.agents[a].player))
            .collect();
        for a in seats {
            self.ask(ctx, a, deadline);
        }
        self.wait(ctx, end)
    }

    /// A pause ended. Answers that arrived are kept; a seat in betting with no answer is asked
    /// again when at least five seconds remain, since its call ran out of wall time.
    fn resumed(&mut self, ctx: &mut StageCtx) {
        if self.phase != Phase::Betting {
            return;
        }
        let Some(end) = self.phase_ends else {
            return;
        };
        let left = end.saturating_sub(self.now_ms);
        let waiting: Vec<usize> = (0..self.agents.len())
            .filter(|&a| self.in_hand(self.agents[a].player) && self.agents[a].answer.is_none())
            .collect();
        if waiting.is_empty() {
            return;
        }
        if left < RECALL_MIN_MS {
            return;
        }
        let hand = self.hand.as_ref().map_or(0, |h| h.number);
        for &a in &waiting {
            if self.agents[a].call.take().is_some() {
                self.agents[a].usage.late += 1;
            }
            self.ask(ctx, a, left.saturating_sub(1500).max(1000));
        }
        let names: Vec<String> = waiting
            .iter()
            .map(|&a| self.agents[a].name.clone())
            .collect();
        let text = format!(
            "Play resumed after a pause: {} asked again.",
            names.join(", ")
        );
        ctx.doc().event(
            DocEventDraft::new("ruling", text.clone())
                .data(json!({"hand": hand, "text": text, "cause": "pause"})),
        );
    }

    // ---- Calls -----------------------------------------------------------------------------

    fn observe(&self, a: usize) -> Option<Obs> {
        let hand = self.hand.as_ref()?;
        let bank_hand = &self.bank.hands[hand.bank_index];
        let agent = &self.agents[a];
        let p = agent.player;
        let (min_stake, max_stake) = self.limits(p);
        let ranking = self.agent_ranking();
        let rank = ranking.iter().position(|&x| x == a).unwrap_or(0) + 1;
        let stats = &self.players[p].stats;
        let history = self
            .history
            .iter()
            .rev()
            .take(HISTORY_TOLD)
            .rev()
            .map(|past| {
                let (mine, net) = past.mine.get(&p).copied().unwrap_or_default();
                HistoryObs {
                    hand: past.hand,
                    answer: past.answer,
                    ratio: past.ratio,
                    pool: past.pool,
                    multiple: past.multiple.map(round2),
                    split_pct: past.split_all.percent(),
                    your_stakes: mine.as_array(),
                    your_net: net,
                }
            })
            .collect();
        let next_level = (hand.level + 1).min(self.blind.top());
        Some(Obs {
            hand: HandObs::new(
                hand.number,
                self.deck.len() as u32,
                bank_hand.shown_min,
                bank_hand.candles.clone(),
                bank_hand.flow.clone(),
            ),
            you: YouObs {
                stack: self.stack(p),
                max_stake,
                min_stake,
                rank,
                of: self.agents.len(),
                record: RecordObs {
                    played: stats.played,
                    right: stats.right,
                    dead: stats.dead,
                    net: self.stack(p) - self.rules.start_stack,
                },
            },
            table: TableObs {
                blind: hand.blind,
                level: hand.level + 1,
                next_blind: self.blind.value(next_level),
                hands_to_next_level: self.blind.hands_to_next(hand.index),
                carry: self.ledger.balance(CARRY),
                agents_in: self.agents_in(),
                humans_in: self.humans_in(),
                prior: self.prior,
            },
            history,
        })
    }

    fn ask(&mut self, ctx: &mut StageCtx, a: usize, deadline_ms: u64) {
        let Some(obs) = self.observe(a) else {
            return;
        };
        let agent = &self.agents[a];
        let spec = CallSpec {
            model: self.rules.model.clone(),
            system: agent.system.clone(),
            messages: vec![Message {
                role: Role::User,
                content: obs.render(),
            }],
            schema: Some(agent::schema(self.rules.say_max_bytes)),
            schema_name: agent::SCHEMA_NAME.into(),
            max_tokens: agent::MAX_TOKENS,
            temperature: agent.knobs.temperature,
            seed: self.seeds.next_u64(),
            deadline: Duration::from_millis(deadline_ms),
            offline: Some(agent::offline(
                obs,
                agent.character,
                agent.frac,
                self.rules.say_max_bytes,
            )),
            tag: CallTag {
                seat_id: Some(agent.seat_id.clone()),
                purpose: "stake".into(),
            },
        };
        let pending = ctx.models().start(spec);
        let agent = &mut self.agents[a];
        agent.usage.calls += 1;
        agent.call = Some(pending);
        self.dirty = true;
    }

    /// Takes every answer that has arrived. Nothing of it is shown before the close.
    fn collect(&mut self, ctx: &mut StageCtx) {
        let _ = ctx;
        for a in 0..self.agents.len() {
            let Some(result) = self.agents[a].call.as_mut().and_then(Pending::try_take) else {
                continue;
            };
            self.agents[a].call = None;
            self.arrive(a, result);
        }
    }

    fn arrive(&mut self, a: usize, result: CallResult) {
        let parsed = match (&result.status, &result.json) {
            (CallStatus::Ok, Some(json)) => agent::read(json),
            _ => None,
        };
        let p = self.agents[a].player;
        let (min, max) = self.limits(p);
        let in_limits = parsed
            .as_ref()
            .is_some_and(|ans| (min..=max).contains(&ans.stake.total()));
        let status = match (result.status, parsed.is_some(), in_limits) {
            (CallStatus::Ok, true, true) => "ok",
            (CallStatus::Ok, _, _) | (CallStatus::Invalid, _, _) => "invalid",
            (CallStatus::Late, _, _) => "late",
            (CallStatus::Failed, _, _) => "failed",
        };
        let error = match (status, &parsed) {
            ("invalid", Some(ans)) => Some(format!(
                "staked {} outside {min} to {max}",
                ans.stake.total()
            )),
            _ => result.error.clone(),
        };
        let agent = &mut self.agents[a];
        agent.usage.tokens += result.usage.prompt_tokens + result.usage.completion_tokens;
        if let Some(cost) = result.usage.cost_usd {
            *agent.usage.cost_usd.get_or_insert(0.0) += cost;
        }
        match status {
            "late" => agent.usage.late += 1,
            "failed" => agent.usage.failed += 1,
            "invalid" => agent.usage.invalid += 1,
            _ => {}
        }
        agent.last_call = Some(json!({
            "status": status, "latency_ms": result.latency_ms, "error": error,
        }));
        if status == "ok" {
            agent.answer = parsed;
        }
        self.dirty = true;
    }

    /// Calls still out at the close are late; their answers, if they come, are dropped.
    fn late_calls(&mut self) {
        let deadline = self.rules.call_deadline_ms();
        for agent in &mut self.agents {
            if agent.call.take().is_some() {
                agent.usage.late += 1;
                agent.last_call = Some(json!({
                    "status": "late", "latency_ms": deadline, "error": "no answer by the close",
                }));
            }
        }
    }

    // ---- The close -------------------------------------------------------------------------

    fn close(&mut self, ctx: &mut StageCtx) {
        self.now_ms = ctx.clock_ms();
        self.collect(ctx);
        self.late_calls();
        let Some(hand) = self.hand.as_ref() else {
            return;
        };
        let number = hand.number;
        let dealt_in = hand.players.clone();
        let mut taken = Vec::new();
        let mut rows = Vec::new();
        let (mut agents, mut humans, mut dead_n) = (0, 0, 0);
        let (mut split_agents, mut split_crowd, mut dead_total) =
            (Split::default(), Split::default(), 0);
        for &p in &dealt_in {
            let stack = self.stack(p);
            let (min, max) = self.limits(p);
            let stake = match self.players[p].who {
                Who::Agent(a) => self.agents[a].answer.as_ref().map(|ans| ans.stake),
                Who::Human(_) => self.players[p].stake,
            }
            .filter(|s| (min..=max).contains(&s.total()) && s.total() > 0);
            let pid = self.players[p].pid.clone();
            let dead = if stake.is_none() { min } else { 0 };
            let amount = stake.map_or(dead, |s| s.total());
            if amount > 0 {
                let reason = if stake.is_some() { "stake" } else { "dead" };
                self.ledger
                    .transfer(&pid, POOL, amount, reason)
                    .expect("a stake is within the stack");
            }
            let is_agent = self.players[p].is_agent();
            if let Some(s) = stake {
                if is_agent {
                    agents += 1;
                    split_agents = split_agents.plus(&s);
                } else {
                    humans += 1;
                    split_crowd = split_crowd.plus(&s);
                }
            } else {
                dead_n += 1;
                dead_total += dead;
            }
            self.players[p].stake = stake;
            if let Who::Agent(a) = self.players[p].who {
                self.agents[a].dead = stake.is_none();
            }
            rows.push(json!({"pid": pid, "stakes": stake, "dead": dead, "stack_before": stack}));
            taken.push((p, stake, dead));
        }
        let carry = self.ledger.balance(CARRY);
        if carry > 0 {
            self.ledger
                .transfer(CARRY, POOL, carry, "carry")
                .expect("the carry moves");
        }
        // Reasons and lines are public from the close, cleaned for the screen.
        for agent in &mut self.agents {
            if let Some(answer) = &agent.answer {
                let reason = clean(&answer.reason, agent::REASON_MAX);
                agent.reason = (!reason.is_empty()).then_some(reason);
                // A line that calls an answer the seat put no chips on would tell the audience
                // the opposite of its stake: it is not shown.
                agent.say = answer
                    .say
                    .as_deref()
                    .map(|s| clean(s, self.rules.say_max_bytes))
                    .filter(|s| !s.is_empty() && !agent::says_other(s, &answer.stake));
            }
        }
        let hand = self.hand.as_mut().expect("a hand");
        hand.taken = taken;
        hand.carry_in = carry;
        hand.closed = true;
        let pool = hand.pool();
        ctx.record(
            "lc.stakes",
            json!({"hand": number, "closed_at_ms": self.now_ms, "rows": rows}),
            Visibility::Public,
        );
        ctx.doc().event(
            DocEventDraft::new(
                "betting_closed",
                format!(
                    "Betting closed: {} and {} in.",
                    plural(agents, "agent", "agents"),
                    plural(humans, "person", "people")
                ),
            )
            .data(json!({"hand": number, "agents": agents, "humans": humans, "dead": dead_n})),
        );
        let crowd_text = if split_crowd.total() > 0 {
            format!(" The crowd loves {}.", split_crowd.top().as_str())
        } else if split_agents.total() > 0 {
            format!(" The agents lean {}.", split_agents.top().as_str())
        } else {
            String::new()
        };
        ctx.doc().event(
            DocEventDraft::new(
                "stakes_revealed",
                format!("{} in the pool.{crowd_text}", thousands(pool)),
            )
            .data(json!({"hand": number, "pool": pool, "agents": split_agents,
                         "crowd": split_crowd, "dead": dead_total, "carry": carry})),
        );
        self.dirty = true;
        self.all_mine = true;
    }

    // ---- Playback --------------------------------------------------------------------------

    /// Opens the hand's commitment when playback has run to the end, just before the payout.
    fn open_hand(&mut self, ctx: &mut StageCtx) {
        let Some(hand) = self.hand.as_mut() else {
            return;
        };
        hand.revealed = true;
        let bank_hand = &self.bank.hands[hand.bank_index];
        let outcome = &bank_hand.outcome;
        if hand.commitment.verify(&hand.opening) {
            self.hands_verified += 1;
        }
        let number = hand.number;
        ctx.record(
            "lc.hand_open",
            json!({"hand": number, "id": bank_hand.id, "answer": outcome.answer,
                   "ratio": outcome.ratio, "drained_at_min": outcome.drained_at_min,
                   "salt": hand.opening.salt}),
            Visibility::Public,
        );
        let text = match outcome.drained_at_min {
            Some(minute) => format!("Pool drained at +{minute} min: down."),
            None => format!(
                "An hour later: ×{}. {}.",
                ratio_text(outcome.ratio),
                capital(outcome.answer.as_str())
            ),
        };
        ctx.doc()
            .event(DocEventDraft::new("revealed", text).data(json!({
                "hand": number, "id": bank_hand.id, "answer": outcome.answer,
                "ratio": outcome.ratio, "drained_at_min": outcome.drained_at_min,
            })));
        self.dirty = true;
    }

    /// Appends the reveal's minutes to the `reveal` series, spread over playback.
    fn stream_reveal(&mut self, ctx: &mut StageCtx) {
        if self.phase != Phase::Playback {
            return;
        }
        let Some(hand) = self.hand.as_ref() else {
            return;
        };
        let rows = &self.bank.hands[hand.bank_index].reveal;
        let started = self.phase_ends.map_or(self.now_ms, |end| {
            end.saturating_sub(self.rules.playback_ms)
        });
        let elapsed = self.now_ms.saturating_sub(started);
        let due = (rows.len() as u64 * (elapsed + TICK_MS))
            .checked_div(self.rules.playback_ms)
            .map_or(rows.len(), |n| n.min(rows.len() as u64) as usize);
        self.send_reveal(ctx, due);
    }

    fn stream_all(&mut self, ctx: &mut StageCtx) {
        let Some(hand) = self.hand.as_ref() else {
            return;
        };
        let n = self.bank.hands[hand.bank_index].reveal.len();
        self.send_reveal(ctx, n);
    }

    fn send_reveal(&mut self, ctx: &mut StageCtx, due: usize) {
        let Some(hand) = self.hand.as_mut() else {
            return;
        };
        let rows = &self.bank.hands[hand.bank_index].reveal;
        while hand.reveal_sent < due {
            let row = &rows[hand.reveal_sent];
            let mut point = vec![json!(hand.number)];
            point.extend(row.iter().map(|x| json!(x)));
            ctx.doc().append("reveal", Value::Array(point));
            hand.reveal_sent += 1;
        }
    }

    // ---- Payout ----------------------------------------------------------------------------

    fn payout(&mut self, ctx: &mut StageCtx) {
        self.now_ms = ctx.clock_ms();
        let Some(hand) = self.hand.as_ref() else {
            return;
        };
        let number = hand.number;
        let answer = self.bank.hands[hand.bank_index].outcome.answer;
        let ratio = self.bank.hands[hand.bank_index].outcome.ratio;
        let taken = hand.taken.clone();
        let carry_in = hand.carry_in;
        let stakes: Vec<(String, Split)> = taken
            .iter()
            .filter_map(|(p, s, _)| s.map(|s| (self.players[*p].pid.clone(), s)))
            .collect();
        let dead: i64 = taken.iter().map(|(_, _, d)| d).sum();
        let last = number as usize >= self.deck.len();
        // A rollover that would leave fewer than two players in ends the stage: it goes back too.
        let would_end = {
            let winning: i64 = stakes.iter().map(|(_, s)| s.get(answer)).sum();
            winning == 0
                && (0..self.players.len())
                    .filter(|&p| {
                        self.players[p].out.is_none()
                            && self.players[p].removed.is_none()
                            && self.stack(p) > 0
                    })
                    .count()
                    < 2
        };
        let settled = pool::settle(carry_in, &stakes, dead, answer, last || would_end);
        for (pid, amount) in &settled.paid {
            if *amount > 0 {
                self.ledger
                    .transfer(
                        POOL,
                        pid,
                        *amount,
                        if settled.returned { "return" } else { "won" },
                    )
                    .expect("the pool pays what it holds");
            }
        }
        if settled.carry_out > 0 {
            self.ledger
                .transfer(POOL, CARRY, settled.carry_out, "rollover")
                .expect("the pool rolls over");
        }
        if settled.rolled {
            self.rollovers += 1;
            self.last_roll = stakes
                .iter()
                .map(|(pid, s)| (pid.clone(), s.total()))
                .collect();
        } else {
            self.last_roll.clear();
        }
        if settled.returned {
            self.returns += 1;
        }
        self.outcomes.add(answer, 1);
        self.counted += 1;
        if self.biggest.is_none_or(|(_, pool, _)| settled.pool > pool) {
            self.biggest = Some((number, settled.pool, settled.multiple()));
        }
        // Per player: stats, the hand's net, confidently wrong.
        let mut mine = HashMap::new();
        let (mut split_agents, mut split_crowd) = (Split::default(), Split::default());
        let mut wrong: Vec<(usize, i64, f64, Answer)> = Vec::new();
        let mut winners = 0;
        for &(p, stake, dead) in &taken {
            let won = settled.paid_to(&self.players[p].pid);
            let put = stake.map_or(dead, |s| s.total());
            let before = self.players[p].before;
            let is_agent = self.players[p].is_agent();
            let stats = &mut self.players[p].stats;
            stats.played += 1;
            stats.staked += put;
            stats.won += won;
            if won > put && stats.best_hand.is_none_or(|(_, b)| won - put > b) {
                stats.best_hand = Some((number, won - put));
            }
            match stake {
                None => stats.dead += 1,
                Some(s) => {
                    let right = right(&s, answer);
                    if right {
                        stats.right += 1;
                    } else {
                        stats.wrong += 1;
                    }
                    if is_agent {
                        split_agents = split_agents.plus(&s);
                        self.right_agents.1 += 1;
                        self.right_agents.0 += u32::from(right);
                    } else {
                        split_crowd = split_crowd.plus(&s);
                        self.right_crowd.1 += 1;
                        self.right_crowd.0 += u32::from(right);
                    }
                    if s.get(answer) > 0 && !settled.returned {
                        winners += 1;
                    }
                    let lost = if settled.returned {
                        0
                    } else {
                        s.total() - s.get(answer)
                    };
                    if before > 0 && lost as f64 >= WRONG_SHARE * before as f64 {
                        let mut on = Split::default();
                        for a in ANSWERS {
                            if a != answer {
                                on.add(a, s.get(a));
                            }
                        }
                        wrong.push((p, lost, lost as f64 / before as f64, on.top()));
                    }
                }
            }
            mine.insert(p, (stake.unwrap_or_default(), won - put));
            self.players[p].last = Some(Last {
                hand: number,
                staked: put,
                won,
            });
        }
        wrong.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        wrong.truncate(WRONG_SHOWN);
        for &(p, _, _, _) in &wrong {
            self.players[p].stats.confidently_wrong += 1;
        }
        let mut top: Vec<(usize, i64)> = taken
            .iter()
            .map(|&(p, _, _)| (p, settled.paid_to(&self.players[p].pid)))
            .filter(|&(_, won)| won > 0 && !settled.returned)
            .collect();
        top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        top.truncate(TOP_SHOWN);
        let top_json: Vec<Value> = top
            .iter()
            .map(|&(p, won)| json!({"pid": self.players[p].pid, "name": self.players[p].name, "won": won}))
            .collect();
        let wrong_json: Vec<Value> = wrong
            .iter()
            .map(|&(p, lost, share, on)| {
                json!({"pid": self.players[p].pid, "name": self.players[p].name, "lost": lost,
                       "share": round2(share), "on": on})
            })
            .collect();
        ctx.record(
            "lc.payout",
            json!({
                "hand": number, "pool": settled.pool, "carry_in": carry_in,
                "winning": settled.winning,
                "paid": settled.paid.iter().map(|(pid, amount)| json!({"pid": pid, "amount": amount})).collect::<Vec<_>>(),
                "remainder_to": settled.remainder_to, "carry_out": settled.carry_out,
                "returned": settled.returned,
            }),
            Visibility::Public,
        );
        if settled.rolled {
            ctx.doc().event(
                DocEventDraft::new(
                    "rollover",
                    format!(
                        "Nobody called it: {} rolls over.",
                        thousands(settled.carry_out)
                    ),
                )
                .data(json!({"hand": number, "carry": settled.carry_out})),
            );
        } else if settled.returned {
            ctx.doc().event(
                DocEventDraft::new(
                    "paid",
                    format!(
                        "Nobody called it: {} goes back to the stakes.",
                        thousands(settled.pool)
                    ),
                )
                .data(json!({"hand": number, "pool": settled.pool, "winners": 0,
                             "multiple": null, "top": [], "returned": true})),
            );
        } else {
            let multiple = settled.multiple().unwrap_or(1.0);
            ctx.doc().event(
                DocEventDraft::new(
                    "paid",
                    format!(
                        "{} split {} at {}×.",
                        plural(winners, "winner", "winners"),
                        thousands(settled.pool),
                        multiple_text(multiple)
                    ),
                )
                .data(
                    json!({"hand": number, "pool": settled.pool, "winners": winners,
                             "multiple": round2(multiple), "top": top_json}),
                ),
            );
        }
        for w in &wrong_json {
            let share = w["share"].as_f64().unwrap_or(0.0);
            let text = format!(
                "{} put {:.0} % of {} stack on {}.",
                w["name"].as_str().unwrap_or(""),
                share * 100.0,
                if w["pid"].as_str().unwrap_or("").starts_with("seat:") {
                    "its"
                } else {
                    "their"
                },
                w["on"].as_str().unwrap_or("")
            );
            let mut data = w.clone();
            data["hand"] = json!(number);
            ctx.doc()
                .event(DocEventDraft::new("confidently_wrong", text).data(data));
        }
        let split_all = split_agents.plus(&split_crowd);
        self.history.push_back(Past {
            hand: number,
            answer,
            ratio,
            pool: settled.pool,
            multiple: settled.multiple(),
            split_agents,
            split_crowd,
            split_all,
            mine,
        });
        while self.history.len() > HISTORY_SHOWN {
            self.history.pop_front();
        }
        ctx.doc().append(
            "pool",
            json!([
                number,
                settled.pool,
                answer.index(),
                settled.multiple().map(round2)
            ]),
        );
        let hand = self.hand.as_mut().expect("a hand");
        hand.settled = Some(settled);
        hand.top = top_json;
        hand.wrong = wrong_json;
        self.busts(ctx, number, &taken);
        for p in 0..self.players.len() {
            let stack = self.stack(p);
            let player = &mut self.players[p];
            player.peak = player.peak.max(stack);
        }
        self.append_stacks(ctx);
        let (agents_in, humans_in) = (self.agents_in(), self.humans_in());
        ctx.doc()
            .append("counts", json!([number, agents_in, humans_in]));
        self.check(ctx, number);
        self.dirty = true;
        self.all_mine = true;
    }

    /// Players at zero after the payout are out; so are players the organizer removed during
    /// the hand, whatever their stack.
    fn busts(&mut self, ctx: &mut StageCtx, number: u32, taken: &[(usize, Option<Split>, i64)]) {
        let dealt: Vec<usize> = taken.iter().map(|t| t.0).collect();
        let mut gone: Vec<usize> = (0..self.players.len())
            .filter(|&p| {
                self.players[p].out.is_none()
                    && (self.players[p].removed.is_some()
                        || (dealt.contains(&p) && self.stack(p) == 0))
            })
            .collect();
        // Larger stacks before the hand rank above in one hand's busts.
        gone.sort_by(|&a, &b| {
            self.players[b]
                .before
                .cmp(&self.players[a].before)
                .then(a.cmp(&b))
        });
        let mut people = 0;
        for &p in &gone {
            let removed = self.players[p].removed.is_some();
            let before = self.players[p].before;
            self.players[p].out = Some(Out {
                hand: number,
                stack_before: before,
                removed,
            });
            if !removed {
                self.players[p].stake = None;
            }
            if !self.players[p].is_agent() && !removed {
                people += 1;
            }
        }
        for &p in &gone {
            let rank = self.rank_of(p);
            let player = &self.players[p];
            ctx.record(
                "lc.out",
                json!({"pid": player.pid, "hand": number, "stack_before": player.before,
                       "rank": rank, "removed": player.removed}),
                Visibility::Public,
            );
            if let Who::Agent(a) = player.who {
                let seat_id = self.agents[a].seat_id.clone();
                let text = format!(
                    "{} is out in hand {number}, {}.",
                    player.name,
                    ordinal(rank)
                );
                ctx.doc().event(
                    DocEventDraft::new("eliminated", text)
                        .seat(&seat_id)
                        .data(json!({"seat_id": seat_id, "hand": number, "rank": rank})),
                );
            }
        }
        if people > 0 {
            let humans_in = self.humans_in();
            ctx.doc().event(
                DocEventDraft::new(
                    "crowd_out",
                    format!(
                        "{} out. {} left.",
                        plural(people, "person", "people"),
                        thousands(humans_in as i64)
                    ),
                )
                .data(json!({"hand": number, "count": people, "humans_in": humans_in})),
            );
        }
    }

    /// Conservation after every hand: stacks, pool and carry add up to what was minted.
    fn check(&mut self, ctx: &mut StageCtx, hand: u32) {
        let stacks: i64 = self
            .players
            .iter()
            .map(|p| self.ledger.balance(&p.pid))
            .sum();
        let pool = self.ledger.balance(POOL);
        let carry = self.ledger.balance(CARRY);
        let minted = self.ledger.minted();
        let min = self
            .players
            .iter()
            .map(|p| self.ledger.balance(&p.pid))
            .min()
            .unwrap_or(0);
        let ok =
            stacks + pool + carry == minted && self.ledger.check().is_ok() && min >= 0 && pool == 0;
        self.ledger_ok &= ok;
        ctx.record(
            "lc.ledger",
            json!({"hand": hand, "stacks": stacks, "pool": pool, "carry": carry,
                   "minted": minted, "ok": ok}),
            Visibility::Admin,
        );
    }

    // ---- Voids and the end -----------------------------------------------------------------

    /// Gives back everything taken at the close of the open hand, the carry included.
    fn refund_hand(&mut self) -> Vec<Value> {
        let Some(hand) = self.hand.as_ref() else {
            return Vec::new();
        };
        if !hand.closed || hand.settled.is_some() {
            return Vec::new();
        }
        let mut refunds = Vec::new();
        let taken = hand.taken.clone();
        let carry_in = hand.carry_in;
        for (p, stake, dead) in taken {
            let amount = stake.map_or(dead, |s| s.total());
            if amount > 0 {
                let pid = self.players[p].pid.clone();
                self.ledger
                    .transfer(POOL, &pid, amount, "void")
                    .expect("the pool holds the stakes");
                refunds.push(json!({"pid": pid, "amount": amount}));
            }
        }
        if carry_in > 0 {
            self.ledger
                .transfer(POOL, CARRY, carry_in, "void")
                .expect("the pool holds the carry");
        }
        if let Some(hand) = self.hand.as_mut() {
            hand.closed = false;
            hand.taken.clear();
            hand.carry_in = 0;
        }
        refunds
    }

    /// The organizer voided the hand: stakes and dead money back, the carry kept, the hand
    /// opened for the record, nothing counted.
    fn void(&mut self, ctx: &mut StageCtx) {
        self.now_ms = ctx.clock_ms();
        for agent in &mut self.agents {
            agent.call = None;
            agent.answer = None;
            agent.reason = None;
            agent.say = None;
            agent.dead = false;
        }
        let refunds = self.refund_hand();
        let Some(hand) = self.hand.as_ref() else {
            return;
        };
        let number = hand.number;
        if !hand.revealed {
            self.open_hand(ctx);
        }
        for p in 0..self.players.len() {
            self.players[p].stake = None;
        }
        self.voided += 1;
        ctx.record(
            "lc.void",
            json!({"hand": number, "reason": "organizer", "refunds": refunds}),
            Visibility::Public,
        );
        let text = format!("Hand {number} voided: every stake goes back.");
        ctx.doc().event(
            DocEventDraft::new("ruling", text.clone())
                .data(json!({"hand": number, "text": text, "cause": "void"})),
        );
        let taken: Vec<(usize, Option<Split>, i64)> = self
            .hand
            .as_ref()
            .map(|h| h.players.iter().map(|&p| (p, None, 0)).collect())
            .unwrap_or_default();
        // A player removed during the hand still goes out; nobody busts.
        let removed: Vec<(usize, Option<Split>, i64)> = taken
            .into_iter()
            .filter(|(p, _, _)| self.players[*p].removed.is_some())
            .collect();
        if !removed.is_empty() {
            self.busts(ctx, number, &removed);
        }
        self.append_stacks(ctx);
        self.check(ctx, number);
        self.dirty = true;
        self.all_mine = true;
    }

    /// The stage was cancelled: the open hand is voided, a carry goes back to the hand that
    /// rolled it, and the deck is opened.
    fn cancel(&mut self, ctx: &mut StageCtx) {
        let mut refunds = self.refund_hand();
        let number = self.hand.as_ref().map(|h| h.number);
        if let Some(hand) = self.hand.as_ref()
            && !hand.revealed
        {
            let bank_hand = &self.bank.hands[hand.bank_index];
            ctx.record(
                "lc.hand_open",
                json!({"hand": hand.number, "id": bank_hand.id,
                       "answer": bank_hand.outcome.answer, "ratio": bank_hand.outcome.ratio,
                       "drained_at_min": bank_hand.outcome.drained_at_min,
                       "salt": hand.opening.salt}),
                Visibility::Public,
            );
        }
        refunds.extend(self.return_carry());
        ctx.record(
            "lc.void",
            json!({"hand": number, "reason": "cancelled", "refunds": refunds}),
            Visibility::Public,
        );
        self.open_deck(ctx);
    }

    /// A carry left over goes back pro rata to the stakes of the hand that rolled it.
    fn return_carry(&mut self) -> Vec<Value> {
        let carry = self.ledger.balance(CARRY);
        if carry <= 0 {
            return Vec::new();
        }
        let (paid, _) = pool::pro_rata(carry, &self.last_roll);
        let mut out = Vec::new();
        for (pid, amount) in paid {
            if amount > 0 {
                self.ledger
                    .transfer(CARRY, &pid, amount, "carry returned")
                    .expect("the carry holds it");
                out.push(json!({"pid": pid, "amount": amount}));
            }
        }
        out
    }

    fn open_deck(&mut self, ctx: &mut StageCtx) {
        self.deck_verified = self.deck_commitment.verify(&self.deck_opening);
        ctx.record(
            "lc.deck_open",
            json!({"ids": self.deck_opening.value["ids"],
                   "bank_digest": self.deck_opening.value["bank_digest"],
                   "salt": self.deck_opening.salt}),
            Visibility::Public,
        );
    }

    fn finish(&mut self, ctx: &mut StageCtx) -> StageEnd {
        self.now_ms = ctx.clock_ms();
        // The stage never ends with chips waiting in the carry.
        let returned = self.return_carry();
        if !returned.is_empty() {
            ctx.record(
                "lc.payout",
                json!({"hand": self.dealt, "pool": 0, "carry_in": 0, "winning": 0,
                       "paid": returned, "remainder_to": [], "carry_out": 0,
                       "returned": true}),
                Visibility::Public,
            );
            self.check(ctx, self.dealt);
        }
        self.open_deck(ctx);
        self.phase = Phase::Over;
        self.phase_ends = None;
        let by = self.ended.unwrap_or("hands");
        let ranking = self.agent_ranking();
        if ranking.len() >= 2 {
            let (a, b) = (
                self.agents[ranking[0]].player,
                self.agents[ranking[1]].player,
            );
            let (pa, pb) = (&self.players[a], &self.players[b]);
            if pa.out.is_none()
                && pb.out.is_none()
                && self.stack(a) == self.stack(b)
                && pa.stats.right == pb.stats.right
            {
                let text = format!("Tie for first: {} wins the draw.", pa.name);
                let seat = self.agents[ranking[0]].seat_id.clone();
                ctx.doc().event(
                    DocEventDraft::new("ruling", text.clone())
                        .seat(&seat)
                        .data(json!({"seat_id": seat, "text": text})),
                );
            }
        }
        let winner = ranking.first().map(|&a| &self.agents[a]);
        let best_human = self.crowd_ranking().first().copied();
        let winner_text = match winner {
            Some(w) => format!("{} wins with {}", w.name, thousands(self.stack(w.player))),
            None => "No agent played".into(),
        };
        let crowd_text = match best_human {
            Some(p) => format!("; {} tops the crowd.", self.players[p].name),
            None => ".".into(),
        };
        let winner_id = winner.map(|w| w.seat_id.clone());
        let best_pid = best_human.map(|p| self.players[p].pid.clone());
        ctx.doc().event(
            DocEventDraft::new("stage_ended", format!("{winner_text}{crowd_text}")).data(
                json!({"winner": winner_id, "best_human": best_pid, "by": by,
                       "hands": self.dealt}),
            ),
        );
        self.force = true;
        self.all_mine = true;
        self.refresh(ctx);
        ctx.publish();
        super::results::end(self, by)
    }

    // ---- Ranking ---------------------------------------------------------------------------

    fn rank_key(&self, p: usize) -> (u8, i64, i64, i64, u64) {
        let player = &self.players[p];
        let right = i64::from(player.stats.right);
        match &player.out {
            None => (0, -self.stack(p), 0, -right, player.draw),
            Some(out) if !out.removed => (
                1,
                -i64::from(out.hand),
                -out.stack_before,
                -right,
                player.draw,
            ),
            Some(out) => (2, -i64::from(out.hand), -self.stack(p), -right, player.draw),
        }
    }

    /// Agents best first: stack, then out seats (later bust first, then the larger stack before
    /// it), then removed seats; ties by more right hands, then the seeded draw.
    pub fn agent_ranking(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.agents.len()).collect();
        order.sort_by_key(|&a| self.rank_key(self.agents[a].player));
        order
    }

    /// Seated people best first, ranked the same way among themselves.
    pub fn crowd_ranking(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.players.len())
            .filter(|&p| !self.players[p].is_agent())
            .collect();
        order.sort_by_key(|&p| self.rank_key(p));
        order
    }

    /// Everyone, agents and people, by stack.
    pub fn field_ranking(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.players.len()).collect();
        order.sort_by_key(|&p| self.rank_key(p));
        order
    }

    fn rank_of(&self, p: usize) -> u32 {
        let list = if self.players[p].is_agent() {
            self.agent_ranking()
                .into_iter()
                .map(|a| self.agents[a].player)
                .collect::<Vec<_>>()
        } else {
            self.crowd_ranking()
        };
        list.iter().position(|&x| x == p).unwrap_or(0) as u32 + 1
    }

    // ---- Helpers used by actions -----------------------------------------------------------

    pub(super) fn append_stacks(&mut self, ctx: &mut StageCtx) {
        let mut point = vec![json!(self.dealt)];
        point.extend(self.agents.iter().map(|a| json!(self.stack(a.player))));
        ctx.doc().append("stacks", Value::Array(point));
    }

    pub(super) fn mark_void(&mut self) -> Option<u32> {
        if matches!(self.phase, Phase::Payout | Phase::Break | Phase::Over) {
            return None;
        }
        let hand = self.hand.as_mut()?;
        hand.voided = true;
        Some(hand.number)
    }

    pub(super) fn set_level(&mut self, level: u32) {
        let next = u64::from(self.dealt);
        self.blind.set(next, level);
        self.organizer_set = true;
    }

    pub(super) fn agent_has_answer(&self, a: usize) -> bool {
        self.agents[a].answer.is_some()
    }

    pub(super) fn agent_stake(&self, a: usize) -> Option<Split> {
        self.agents[a].answer.as_ref().map(|ans| ans.stake)
    }

    pub(super) fn seen_spectators(&mut self, n: usize) -> bool {
        let changed = n != self.known_spectators;
        self.known_spectators = n;
        changed
    }

    pub(super) fn add_player(
        &mut self,
        pid: String,
        name: String,
        who: Who,
        from_hand: u32,
        draw: u64,
    ) -> usize {
        let index = self.players.len();
        self.by_pid.insert(pid.clone(), index);
        self.players.push(Player {
            pid,
            name,
            who,
            from_hand,
            out: None,
            removed: None,
            stats: Stats::default(),
            stake: None,
            changes: 0,
            before: 0,
            peak: 0,
            last: None,
            draw,
        });
        index
    }
}

/// A stake is right when its largest part (ties included) is on the answer.
pub(crate) fn right(stake: &Split, answer: Answer) -> bool {
    let on = stake.get(answer);
    on > 0 && ANSWERS.iter().all(|&a| stake.get(a) <= on)
}

pub(crate) fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

fn ratio_text(r: f64) -> String {
    if r >= 10.0 {
        format!("{r:.0}")
    } else {
        format!("{r:.2}")
    }
}

pub(crate) fn multiple_text(m: f64) -> String {
    if m >= 10.0 {
        format!("{m:.0}")
    } else {
        format!("{m:.1}")
    }
}

fn capital(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{} {many}", thousands(n as i64))
    }
}

fn minutes_word(n: u32) -> String {
    match n {
        8 => "eight".into(),
        9 => "nine".into(),
        10 => "ten".into(),
        11 => "eleven".into(),
        12 => "twelve".into(),
        other => other.to_string(),
    }
}

fn count_word(n: usize) -> String {
    match n {
        2 => "Two".into(),
        3 => "Three".into(),
        4 => "Four".into(),
        5 => "Five".into(),
        6 => "Six".into(),
        7 => "Seven".into(),
        8 => "Eight".into(),
        9 => "Nine".into(),
        10 => "Ten".into(),
        11 => "Eleven".into(),
        12 => "Twelve".into(),
        other => other.to_string(),
    }
}

pub(crate) fn ordinal(n: u32) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}
