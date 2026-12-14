//! Paper Trail offline: the training dump the house readers are fitted to, the sweep that says
//! whether they read the room, and the check of a match record (`docs/games/paper-trail.md`,
//! sections 4 and 11).
//!
//! ```text
//! cargo run --release -p botshot-games --example paper_trail_sim -- dump --seeds 1-200 --crowd 30 --out <dir>
//! cargo run --release -p botshot-games --example paper_trail_sim -- sweep --seeds 1-50 [--readers <dir>] [--crowd 30] [--set key=value]
//! cargo run --release -p botshot-games --example paper_trail_sim -- verify --record <record.jsonl> [--readers <dir>] [--json]
//! ```
//!
//! Every mode plays on its own host with a virtual clock, so a round takes as long as its reader
//! calls; `--preset` picks the timings (`demo` by default). `dump` plays stages with no seats,
//! all traders simulated, every even seed with `--crowd n` simulated spectators, and writes `calls.bin` (per trading call, little-endian
//! float32: the round's sequence number, the 16 context values, then `rows` × 16 tape values)
//! and `rounds.json` (per sequence number the seed, round, insiders and the true outcome of each
//! company). `sweep` seats the five house readers (from `--readers <dir>`, `<id>.onnx`, in place
//! of the built-in files when given), adds `--crowd n` simulated spectators beside the
//! backfill, and prints a table per reader. `verify` checks a record's frames against each other
//! and reruns every reader call; `--readers` holds the uploaded files, found by digest.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use botshot_games::paper_trail::house::{self, HOUSES};
use botshot_games::paper_trail::lottery;
use botshot_games::paper_trail::score::{self, Hold};
use botshot_games::paper_trail::tape::{self, Replay};
use botshot_games::paper_trail::{
    CELLS, COMPANIES, OUTCOME_LIST, OUTCOMES, PaperTrail, code_text, outcome_index,
};
use botshot_kit::commit::{Commitment, Opening};
use botshot_kit::doc::{DocPatch, Viewer};
use botshot_kit::{
    ActResult, Actor, EntryDraft, Env, FileData, Flow, Game, Host, Incoming, Loader, Policy,
    PolicyError, READER_CONTEXT_LEN, READER_FILE_LEN, READER_ROW_LEN, READER_TAPE_LEN, Reader, Rng,
    SeatBrief, SeatKind, Settings, Spectator, StageCtx, StageEnd, StageSetup, Visibility,
};
use botshot_proto::policy::PolicyError as RunnerError;
use serde_json::{Value, json};

// ---- The runner, as the server gives it -----------------------------------------------------

/// `fixed` replaces every deadline, so a slow machine never turns a call into a fault and a run
/// depends only on its inputs. `measure` keeps the slowest call.
struct Runner {
    fixed: Option<Duration>,
    /// `--readers <dir>`: a house file's bytes, by digest, swapped for `<id>.onnx` from the
    /// directory, so the kit's output can be swept before it is checked in.
    swap: BTreeMap<String, Vec<u8>>,
}

impl Runner {
    fn bytes<'a>(&'a self, bytes: &'a [u8]) -> &'a [u8] {
        self.swap
            .get(&tape::sha256_hex(bytes))
            .map_or(bytes, Vec::as_slice)
    }
}

struct RunnerReader(botshot_runner::OnnxReader);

impl Reader for RunnerReader {
    fn read(
        &self,
        tape: &[f32; READER_TAPE_LEN],
        context: &[f32; READER_CONTEXT_LEN],
        file: &[f32; READER_FILE_LEN],
    ) -> Result<[f32; READER_FILE_LEN], PolicyError> {
        self.0
            .read(tape, context, file)
            .map_err(|error| match error {
                RunnerError::Late { limit_ms } => PolicyError::Late { limit_ms },
                RunnerError::Invalid(detail) => PolicyError::Invalid(detail),
                RunnerError::Failed(detail) => PolicyError::Failed(detail),
            })
    }
}

impl Loader for Runner {
    fn max_model_bytes(&self) -> u64 {
        botshot_runner::MAX_MODEL_BYTES as u64
    }

    fn load(&self, _bytes: &[u8], _deadline: Duration) -> Result<Box<dyn Policy>, String> {
        Err("readers only".into())
    }

    fn qualify(&self, _bytes: &[u8], _deadline: Duration) -> Result<String, String> {
        Err("readers only".into())
    }

    fn load_reader(&self, bytes: &[u8], deadline: Duration) -> Result<Box<dyn Reader>, String> {
        botshot_runner::load_reader(self.bytes(bytes), self.fixed.unwrap_or(deadline))
            .map(|reader| Box::new(RunnerReader(reader)) as Box<dyn Reader>)
            .map_err(|error| error.to_string())
    }

    fn qualify_reader(&self, bytes: &[u8], deadline: Duration) -> Result<String, String> {
        botshot_runner::qualify_reader(self.bytes(bytes), self.fixed.unwrap_or(deadline))
            .map(|q| format!("{} calls answered", q.calls))
            .map_err(|error| error.to_string())
    }
}

// ---- A simulated crowd ----------------------------------------------------------------------

/// How a simulated spectator trades when it is not an insider: the harness scenario's crowd
/// (`apps/harness/src/games/paper_trail.ts`) with the same rules, so a sweep measures the room
/// the harness plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Habit {
    /// A random company, side and size every 8–20 s; a quarter of its turns close a holding.
    Random,
    /// The room's hottest cell over the line, in its event's direction; with none, it closes
    /// a holding.
    Follow,
    /// The same cell, against it.
    Fade,
}

impl Habit {
    fn as_str(self) -> &'static str {
        match self {
            Self::Random => "random",
            Self::Follow => "follow",
            Self::Fade => "fade",
        }
    }

    /// Of every 30 spectators, 20 random, 6 followers and 4 faders.
    fn of(index: usize) -> Self {
        match index % 30 {
            0..20 => Self::Random,
            20..26 => Self::Follow,
            _ => Self::Fade,
        }
    }
}

/// How a drawn spectator trades its secret: sizes and the gap between orders.
#[derive(Debug, Clone, Copy)]
struct InsiderPace {
    careful_lots: f64,
    careful_gap_ms: u64,
    obvious_lots: f64,
    obvious_gap_ms: u64,
}

/// The scenario's drawn spectators: carefully 20 lots every 20 s, obviously 50 every 3 s.
const PACE: InsiderPace = InsiderPace {
    careful_lots: 20.0,
    careful_gap_ms: 20_000,
    obvious_lots: 50.0,
    obvious_gap_ms: 3_000,
};

/// What a drawn spectator does with its choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Normal,
    /// Off its shortlist, then an event not on the menu, then a choice, then the same again.
    Mistakes,
    /// Chooses a second after the time to choose has passed, and trades on the choice made for it.
    Late,
}

struct Person {
    id: String,
    /// The round its insider state below belongs to.
    round: u32,
    /// How far through its choices it is this round.
    script: u8,
    /// Its style is set for this round.
    styled: bool,
    habit: Habit,
    /// When it next looks at its screen: every 0.75–2.25 s, as the harness's crowd turns.
    turn_ms: u64,
    /// When its own timer lets it trade again.
    next_ms: u64,
    opts_out: bool,
    /// When it will choose this round.
    choose_at: Option<u64>,
    /// Trading on its choice: obvious or careful.
    obvious: bool,
}

/// One accepted trade or close, for the crowd's accounting.
#[derive(Debug, Clone)]
struct CrowdTrade {
    round: u32,
    person: String,
    habit: Habit,
    insider: bool,
    company: usize,
    /// Signed lots filled.
    lots: f64,
    price: f64,
    /// The cell a follower or fader acted on.
    cell: Option<(usize, usize)>,
}

/// What the crowd did and was told.
#[derive(Default)]
struct CrowdLog {
    sent: BTreeMap<String, usize>,
    refused: BTreeMap<String, usize>,
    chosen: usize,
    /// Per drawn spectator, by round and code (`#0412`): whether it traded obviously.
    styles: BTreeMap<(u64, String), bool>,
    trades: Vec<CrowdTrade>,
}

/// Spectators who act on what they see (see [`Habit`]); the first opts out in the warm-up. Each
/// looks at its screen every 0.75–2.25 s and trades on its own timer. One who is drawn chooses
/// after 3–15 s and trades its event, obviously or carefully ([`PACE`]), alternately, the first
/// drawn obviously.
struct Crowd {
    people: Vec<Person>,
    rng: Rng,
    public: Value,
    mine: BTreeMap<String, Value>,
    drawn: usize,
    pace: InsiderPace,
    log: Arc<Mutex<CrowdLog>>,
}

/// An action and what the log should note if it is accepted.
struct Planned {
    id: String,
    action: Value,
    note: Option<CrowdTrade>,
}

impl Crowd {
    fn new(n: usize, seed: u64, pace: InsiderPace) -> Self {
        let mut rng = Rng::new(seed, "sim/crowd");
        let people = (0..n)
            .map(|i| Person {
                id: format!("c{}", i + 1),
                habit: Habit::of(i),
                turn_ms: 750 + rng.below(1500),
                next_ms: 1000 + rng.below(8000),
                opts_out: i == 0,
                round: 0,
                script: 0,
                styled: false,
                choose_at: None,
                obvious: false,
            })
            .collect();
        Self {
            people,
            rng,
            public: Value::Null,
            mine: BTreeMap::new(),
            drawn: 0,
            pace,
            log: Arc::new(Mutex::new(CrowdLog::default())),
        }
    }

    fn next_due(&self) -> u64 {
        self.people
            .iter()
            .map(|p| p.turn_ms)
            .min()
            .unwrap_or(u64::MAX)
    }

    /// The room's hottest cell over the line: the highest `hot` entry, as the screen shows it.
    fn hottest(&self) -> Option<(usize, usize)> {
        let hot = self.public["hot"].as_array()?;
        hot.iter()
            .filter_map(|h| {
                Some((
                    h["company"].as_u64()? as usize,
                    h["outcome"].as_u64()? as usize,
                    h["pooled"].as_f64()?,
                ))
            })
            .max_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(c, o, _)| (c, o))
    }

    /// The largest size up to `wanted` that stays under the cap and inside the margin the
    /// account has free, as a person reads both off the screen; `None` if nothing fits.
    fn fits(public: &Value, mine: &Value, c: usize, buy: bool, wanted: f64) -> Option<f64> {
        let held = Self::held(mine, c) * if buy { 1.0 } else { -1.0 };
        let room = mine["max_lots"][c].as_f64().unwrap_or(0.0) - held;
        let price = |c: usize| public["companies"][c]["price"].as_f64().unwrap_or(0.0);
        let used: f64 = (0..COMPANIES)
            .map(|k| 0.5 * Self::held(mine, k).abs() * price(k))
            .sum();
        let free = mine["equity"].as_f64().unwrap_or(0.0) - used;
        // Half the notional as margin, plus room for the price walking up to 1 % and the fee.
        let need = |size: f64| 0.5 * size * price(c) * 1.02;
        [50.0, 20.0, 5.0]
            .into_iter()
            .find(|&s| s <= wanted && s <= room && (held < 0.0 && s <= -held || need(s) <= free))
    }

    fn held(mine: &Value, c: usize) -> f64 {
        mine["positions"]
            .as_array()
            .and_then(|ps| ps.iter().find(|p| p["company"] == c))
            .and_then(|p| p["size"].as_f64())
            .unwrap_or(0.0)
    }

    /// The actions due by `now`.
    fn due(&mut self, now: u64) -> Vec<Planned> {
        let mut out = Vec::new();
        let phase = self.public["clock"]["phase"]
            .as_str()
            .unwrap_or("")
            .to_string();
        let round = self.public["round"].as_u64().unwrap_or(0) as u32;
        let open = phase == "warmup" || phase == "trading";
        let ticker = |c: usize| botshot_games::paper_trail::COMPANY_LIST[c].ticker;
        for i in 0..self.people.len() {
            if self.people[i].turn_ms > now {
                continue;
            }
            self.people[i].turn_ms = now + 750 + self.rng.below(1500);
            let id = self.people[i].id.clone();
            let habit = self.people[i].habit;
            let mine = self.mine.get(&id).cloned().unwrap_or(Value::Null);
            let insider = &mine["insider"];
            // `sign` is the order's side; the answer fills in the lots and the price.
            let note = |company: usize, cell: Option<(usize, usize)>, insider: bool, sign: f64| {
                Some(CrowdTrade {
                    round,
                    person: id.clone(),
                    habit,
                    insider,
                    company,
                    lots: sign,
                    price: 0.0,
                    cell,
                })
            };
            let due = self.people[i].next_ms <= now;
            let mut wait = None;
            if self.people[i].opts_out && phase == "warmup" {
                self.people[i].opts_out = false;
                out.push(Planned {
                    id: id.clone(),
                    action: json!({"type": "opt_out", "out": true}),
                    note: None,
                });
            } else if phase == "trading"
                && insider.is_object()
                && !insider["busted"].as_bool().unwrap_or(false)
            {
                let round = insider["round"].as_u64().unwrap_or(0) as u32;
                let slot = insider["slot"].as_u64().unwrap_or(0);
                // Round 1's first insider makes every mistake a chooser can; round 2's chooses
                // too late. Everyone else picks a company of its two and an event at random.
                let role = match (round, slot) {
                    (1, 1) => Role::Mistakes,
                    (2, 1) => Role::Late,
                    _ => Role::Normal,
                };
                let shortlist: Vec<usize> = insider["shortlist"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|c| c.as_u64().map(|c| c as usize))
                            .collect()
                    })
                    .unwrap_or_default();
                let person = &mut self.people[i];
                if person.round != round {
                    person.round = round;
                    person.choose_at = None;
                    person.script = 0;
                    person.styled = false;
                }
                if insider["choice"].is_null() {
                    match person.choose_at {
                        None => {
                            let at = match role {
                                Role::Late => {
                                    now + insider["choose_ends_in_ms"].as_u64().unwrap_or(0) + 1000
                                }
                                _ => now + 3000 + self.rng.below(12_000),
                            };
                            self.people[i].choose_at = Some(at);
                        }
                        Some(at) if at <= now && role != Role::Late => {
                            let pick = shortlist[self.rng.below(2) as usize];
                            let event = OUTCOME_LIST[1 + self.rng.below(6) as usize].key;
                            let off = (0..COMPANIES).find(|c| !shortlist.contains(c)).unwrap_or(0);
                            let step = self.people[i].script;
                            let action = match (role, step) {
                                (Role::Mistakes, 0) => {
                                    json!({"type": "choose", "company": ticker(off), "event": event})
                                }
                                (Role::Mistakes, 1) => {
                                    json!({"type": "choose", "company": ticker(pick), "event": "rumor"})
                                }
                                _ => {
                                    json!({"type": "choose", "company": ticker(pick), "event": event})
                                }
                            };
                            self.people[i].script += 1;
                            out.push(Planned {
                                id: id.clone(),
                                action,
                                note: None,
                            });
                        }
                        Some(_) => {}
                    }
                    continue;
                }
                if !self.people[i].styled {
                    self.people[i].styled = true;
                    self.people[i].obvious = self.drawn.is_multiple_of(2);
                    self.drawn += 1;
                    let code = mine["trader"].as_str().unwrap_or("").to_string();
                    self.log
                        .lock()
                        .unwrap()
                        .styles
                        .insert((u64::from(round), code), self.people[i].obvious);
                }
                // The second choice of the first, and the late one's only.
                let again = match role {
                    Role::Mistakes => self.people[i].script == 3,
                    Role::Late => {
                        self.people[i].script == 0
                            && self.people[i].choose_at.is_some_and(|at| at <= now)
                    }
                    Role::Normal => false,
                };
                if again {
                    self.people[i].script = 4;
                    let c = insider["choice"]["company"].as_u64().unwrap_or(0) as usize;
                    let event = insider["choice"]["event"].as_str().unwrap_or("merger");
                    out.push(Planned {
                        id: id.clone(),
                        action: json!({"type": "choose", "company": ticker(c), "event": event}),
                        note: None,
                    });
                    continue;
                }
                if due {
                    let choice = &insider["choice"];
                    let c = choice["company"].as_u64().unwrap_or(0) as usize;
                    let event = choice["event"]
                        .as_str()
                        .and_then(outcome_index)
                        .unwrap_or(1);
                    let side = if OUTCOME_LIST[event].jump > 0.0 {
                        "buy"
                    } else {
                        "sell"
                    };
                    let obvious = self.people[i].obvious;
                    let size = if obvious {
                        self.pace.obvious_lots
                    } else {
                        self.pace.careful_lots
                    };
                    // The largest size that still fits under the cap, so an obvious insider
                    // fills its cap in a company of any price.
                    let room =
                        mine["max_lots"][c].as_f64().unwrap_or(0.0) - Self::held(&mine, c).abs();
                    let size = [50.0, 20.0, 5.0]
                        .into_iter()
                        .find(|&s| s <= size && s <= room)
                        .unwrap_or(0.0);
                    if size > 0.0 {
                        out.push(Planned {
                            id: id.clone(),
                            action: json!({"type": "trade", "company": ticker(c), "side": side, "size": size}),
                            note: note(c, None, true, if side == "buy" { 1.0 } else { -1.0 }),
                        });
                    }
                    wait = Some(if obvious {
                        self.pace.obvious_gap_ms
                    } else {
                        self.pace.careful_gap_ms
                    });
                }
            } else if open && due {
                wait = Some(8000 + self.rng.below(12_000));
                let holdings: Vec<usize> = (0..COMPANIES)
                    .filter(|&c| Self::held(&mine, c) != 0.0)
                    .collect();
                let hot = self.hottest();
                let close_one = |rng: &mut Rng| {
                    (!holdings.is_empty())
                        .then(|| holdings[rng.below(holdings.len() as u64) as usize])
                };
                let plan: Option<Plan> = match (habit, hot) {
                    (Habit::Follow, Some((c, o))) => {
                        Some((c, Some(OUTCOME_LIST[o].jump > 0.0), Some((c, o))))
                    }
                    (Habit::Fade, Some((c, o))) => {
                        Some((c, Some(OUTCOME_LIST[o].jump < 0.0), Some((c, o))))
                    }
                    (Habit::Follow | Habit::Fade, None) => {
                        close_one(&mut self.rng).map(|c| (c, None, None))
                    }
                    (Habit::Random, _) => {
                        if self.rng.chance(0.25)
                            && let Some(c) = close_one(&mut self.rng)
                        {
                            Some((c, None, None))
                        } else {
                            Some((
                                self.rng.below(COMPANIES as u64) as usize,
                                Some(self.rng.chance(0.5)),
                                None,
                            ))
                        }
                    }
                };
                match plan {
                    Some((c, Some(buy), cell)) => {
                        let wanted = [5.0, 20.0, 50.0][self.rng.below(3) as usize];
                        let Some(size) = Self::fits(&self.public, &mine, c, buy, wanted) else {
                            continue;
                        };
                        out.push(Planned {
                            id: id.clone(),
                            action: json!({"type": "trade", "company": ticker(c), "side": if buy { "buy" } else { "sell" }, "size": size}),
                            note: note(c, cell, false, if buy { 1.0 } else { -1.0 }),
                        });
                    }
                    Some((c, None, _)) => out.push(Planned {
                        id: id.clone(),
                        action: json!({"type": "close", "company": ticker(c)}),
                        note: note(c, None, false, -Self::held(&mine, c).signum()),
                    }),
                    None => {}
                }
            }
            if let Some(wait) = wait {
                self.people[i].next_ms = now + wait;
            }
        }
        out
    }
}

// ---- The host -------------------------------------------------------------------------------

struct Shared {
    records: Vec<(String, Value, Visibility)>,
    public_events: Vec<Value>,
    crowd: Option<Crowd>,
    /// Per publish with both parts: `(show time, mark / fair value − 1 per company)`.
    premiums: Vec<(u64, [f64; COMPANIES])>,
}

struct SimHost {
    clock: u64,
    shared: Arc<Mutex<Shared>>,
    inbox: Vec<Incoming>,
    spectators: Vec<Spectator>,
}

impl SimHost {
    fn crowd_actions(&mut self, now: u64) {
        let mut shared = self.shared.lock().unwrap();
        let Some(crowd) = shared.crowd.as_mut() else {
            return;
        };
        let log = crowd.log.clone();
        for Planned { id, action, note } in crowd.due(now) {
            let kind = action["type"].as_str().unwrap_or("").to_string();
            *log.lock().unwrap().sent.entry(kind.clone()).or_default() += 1;
            let log = log.clone();
            self.inbox.push(Incoming::new(
                Actor::Spectator(id),
                action,
                move |result: ActResult| {
                    let mut log = log.lock().unwrap();
                    match result {
                        Ok(_) if kind == "choose" => log.chosen += 1,
                        Ok(answer) => {
                            if let Some(mut trade) = note {
                                trade.lots *= answer["filled"].as_f64().unwrap_or(0.0);
                                trade.price = answer["avg_price"].as_f64().unwrap_or(0.0);
                                log.trades.push(trade);
                            }
                        }
                        Err((_, message)) => {
                            let name = message.split(':').next().unwrap_or("").to_string();
                            *log.refused.entry(name).or_default() += 1;
                        }
                    }
                },
            ));
        }
    }
}

impl Host for SimHost {
    fn clock_ms(&self) -> u64 {
        self.clock
    }

    fn wait(&mut self, until_ms: u64, wake_on_action: bool) -> Flow {
        if !self.inbox.is_empty() && wake_on_action {
            return Flow::Go;
        }
        let due = self
            .shared
            .lock()
            .unwrap()
            .crowd
            .as_ref()
            .map_or(u64::MAX, Crowd::next_due);
        if wake_on_action && due < until_ms {
            self.clock = self.clock.max(due);
            let now = self.clock;
            self.crowd_actions(now);
            return Flow::Go;
        }
        self.clock = self.clock.max(until_ms);
        Flow::Go
    }

    fn actions(&mut self) -> Vec<Incoming> {
        std::mem::take(&mut self.inbox)
    }

    fn spectators(&self) -> Vec<Spectator> {
        self.spectators.clone()
    }

    fn publish(&mut self, patch: DocPatch) {
        let mut shared = self.shared.lock().unwrap();
        if let (Some(public), Some(admin)) = (&patch.public, &patch.admin) {
            let premium: [f64; COMPANIES] = std::array::from_fn(|c| {
                let price = public["companies"][c]["price"].as_f64().unwrap_or(0.0);
                let fair = admin["fair"][c].as_f64().unwrap_or(0.0);
                if fair > 0.0 { price / fair - 1.0 } else { 0.0 }
            });
            shared.premiums.push((patch.clock_ms, premium));
        }
        for posted in &patch.events {
            if let Some(event) = posted.for_viewer(&Viewer::Public) {
                shared.public_events.push(json!({"kind": event.kind, "text": event.text, "data": event.data, "at_ms": event.at_ms}));
            }
        }
        if let Some(crowd) = shared.crowd.as_mut() {
            if let Some(public) = &patch.public {
                crowd.public = public.clone();
            }
            for (id, mine) in &patch.spectators {
                crowd.mine.insert(id.clone(), mine.clone());
            }
        }
    }

    fn record(&mut self, kind: &str, body: Value, visibility: Visibility) {
        self.shared
            .lock()
            .unwrap()
            .records
            .push((kind.to_string(), body, visibility));
    }
}

// ---- Playing --------------------------------------------------------------------------------

struct Played {
    records: Vec<(String, Value, Visibility)>,
    events: Vec<Value>,
    premiums: Vec<(u64, [f64; COMPANIES])>,
    end: StageEnd,
    crowd: Option<CrowdLog>,
    seats: Vec<(String, String)>,
}

fn settings_for(preset: &str, sets: &[(String, Value)]) -> Settings {
    let game = PaperTrail;
    let env = env();
    let info = game.info(&env);
    let mut raw = info
        .presets
        .iter()
        .find(|p| p.id == preset)
        .unwrap_or_else(|| panic!("no preset {preset:?}"))
        .settings
        .clone();
    for (key, value) in sets {
        raw.insert(key.clone(), value.clone());
    }
    game.settings(&raw, &env)
        .unwrap_or_else(|e| panic!("settings: {e}"))
}

fn env() -> Env {
    env_with(None)
}

/// The host's environment; with `readers`, each house file is read from `<id>.onnx` there.
fn env_with(readers: Option<&Path>) -> Env {
    let mut swap = BTreeMap::new();
    if let Some(dir) = readers {
        for h in &HOUSES {
            let path = dir.join(format!("{}.onnx", h.id));
            let bytes = std::fs::read(&path)
                .unwrap_or_else(|e| panic!("{} cannot be read: {e}", path.display()));
            let replaced = swap.insert(tape::sha256_hex(h.bytes), bytes);
            assert!(
                replaced.is_none(),
                "two built-in readers have the same bytes; build the kit into the house directory"
            );
        }
    }
    Env {
        models: Arc::new(botshot_kit::offline::OfflineModels::new()),
        loader: Some(Arc::new(Runner {
            fixed: Some(Duration::from_secs(10)),
            swap,
        })),
        data_dir: None,
    }
}

/// Who sits at the table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    /// Nobody, as the training dump plays, so the dump does not depend on the readers it trains.
    Empty,
    /// The five house readers.
    Houses,
    /// The harness scenario's six: the five house readers and `Fixer`, a team that uploaded Flow
    /// reader's file.
    Scenario,
    /// Eight: the scenario's six and two more teams that uploaded Whale watcher's and Skeptic's.
    Eight,
}

impl Field {
    fn parse(text: &str) -> Self {
        match text {
            "houses" => Self::Houses,
            "scenario" => Self::Scenario,
            "eight" => Self::Eight,
            _ => panic!("--field is houses, scenario or eight"),
        }
    }
}

fn seats_for(field: Field) -> Vec<SeatBrief> {
    let mut seats: Vec<SeatBrief> = match field {
        Field::Empty => Vec::new(),
        _ => HOUSES
            .iter()
            .map(|h| SeatBrief {
                id: String::new(),
                name: h.label.into(),
                kind: SeatKind::House,
                entry: Some(EntryDraft::house(h.id)),
                carry: Value::Null,
                eliminated: false,
            })
            .collect(),
    };
    let uploads: &[(&str, &str)] = match field {
        Field::Scenario => &[("Fixer", "flow_reader")],
        Field::Eight => &[
            ("Fixer", "flow_reader"),
            ("Copycat", "whale_watcher"),
            ("Doubter", "skeptic"),
        ],
        _ => &[],
    };
    for (name, id) in uploads {
        let bytes = house::house(id).expect("a house reader").bytes;
        seats.push(SeatBrief {
            id: String::new(),
            name: (*name).into(),
            kind: SeatKind::Player,
            entry: Some(EntryDraft::default().with_file(FileData::from_bytes(
                "reader",
                &format!("{id}.onnx"),
                bytes.to_vec(),
            ))),
            carry: Value::Null,
            eliminated: false,
        });
    }
    for (i, seat) in seats.iter_mut().enumerate() {
        seat.id = format!("s{}", i + 1);
    }
    seats
}

/// One stage: `field` seated, `crowd` simulated spectators drawn as insiders trading at `pace`.
fn play(
    settings: &Settings,
    seed: u64,
    crowd: usize,
    field: Field,
    pace: InsiderPace,
    env: &Env,
) -> Played {
    let seats = seats_for(field);
    let spectators: Vec<Spectator> = (0..crowd)
        .map(|i| Spectator {
            id: format!("c{}", i + 1),
            name: format!("trader{}", i + 1),
            origin: String::new(),
        })
        .collect();
    let shared = Arc::new(Mutex::new(Shared {
        records: Vec::new(),
        public_events: Vec::new(),
        crowd: (crowd > 0).then(|| Crowd::new(crowd, seed, pace)),
        premiums: Vec::new(),
    }));
    let host = SimHost {
        clock: 0,
        shared: shared.clone(),
        inbox: Vec::new(),
        spectators,
    };
    let setup = StageSetup {
        match_id: "sim".into(),
        stage: 0,
        stage_count: 1,
        seed: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5EED,
        settings: settings.clone(),
        seats: seats.clone(),
        match_carry: Value::Null,
        models: env.models.clone(),
        loader: env.loader.clone(),
    };
    let mut ctx = StageCtx::new(setup, Box::new(host));
    let end = PaperTrail.run_stage(&mut ctx);
    ctx.finish();
    drop(ctx);
    let mut shared = shared.lock().unwrap();
    let crowd = shared.crowd.take().map(|c| {
        let log = c.log.lock().unwrap();
        CrowdLog {
            sent: log.sent.clone(),
            refused: log.refused.clone(),
            chosen: log.chosen,
            styles: log.styles.clone(),
            trades: log.trades.clone(),
        }
    });
    Played {
        records: std::mem::take(&mut shared.records),
        events: std::mem::take(&mut shared.public_events),
        premiums: std::mem::take(&mut shared.premiums),
        end,
        crowd,
        seats: seats
            .iter()
            .map(|s| (s.id.clone(), s.name.clone()))
            .collect(),
    }
}

// ---- Arguments ------------------------------------------------------------------------------

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(mode) = args.first() else { usage() };
    let flag = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let sets: Vec<(String, Value)> = args
        .windows(2)
        .filter(|w| w[0] == "--set")
        .map(|w| {
            let (k, v) = w[1].split_once('=').expect("--set key=value");
            (
                k.to_string(),
                serde_json::from_str(v).unwrap_or(Value::String(v.into())),
            )
        })
        .collect();
    let preset = flag("--preset").unwrap_or_else(|| "demo".into());
    let seeds = parse_seeds(&flag("--seeds").unwrap_or_else(|| "1-8".into()));
    match mode.as_str() {
        "dump" => {
            let out = PathBuf::from(flag("--out").unwrap_or_else(|| usage()));
            let crowd: usize = flag("--crowd").map_or(0, |c| c.parse().expect("--crowd n"));
            dump(&settings_for(&preset, &sets), &seeds, crowd, &out);
        }
        "sweep" => {
            let crowd: usize = flag("--crowd").map_or(0, |c| c.parse().expect("--crowd n"));
            let env = env_with(flag("--readers").as_deref().map(Path::new));
            let field = flag("--field").map_or(Field::Scenario, |f| Field::parse(&f));
            // `--pace careful_lots,careful_gap_s,obvious_lots,obvious_gap_s` for drawn spectators.
            let pace = flag("--pace").map_or(PACE, |p| {
                let v: Vec<f64> = p
                    .split(',')
                    .map(|x| x.parse().expect("--pace numbers"))
                    .collect();
                InsiderPace {
                    careful_lots: v[0],
                    careful_gap_ms: (v[1] * 1000.0) as u64,
                    obvious_lots: v[2],
                    obvious_gap_ms: (v[3] * 1000.0) as u64,
                }
            });
            sweep(
                &preset,
                &settings_for(&preset, &sets),
                &seeds,
                crowd,
                field,
                pace,
                &env,
            );
        }
        "verify" => {
            let record = PathBuf::from(flag("--record").unwrap_or_else(|| usage()));
            let readers = flag("--readers").map(PathBuf::from);
            let ok = verify_file(
                &record,
                readers.as_deref(),
                args.iter().any(|a| a == "--json"),
            );
            std::process::exit(if ok { 0 } else { 1 });
        }
        _ => usage(),
    }
}

fn usage() -> ! {
    eprintln!(
        "usage: paper_trail_sim dump [--preset demo] --seeds 1-200 [--crowd 30] --out <dir> [--set key=value]\n       \
         paper_trail_sim sweep [--preset demo] --seeds 1-50 [--readers <dir>] [--crowd 30] [--set key=value]\n       \
         paper_trail_sim verify --record <record.jsonl> [--readers <dir>] [--json]"
    );
    std::process::exit(2);
}

fn parse_seeds(text: &str) -> Vec<u64> {
    let mut out = Vec::new();
    for part in text.split(',') {
        match part.split_once('-') {
            Some((a, b)) => out.extend(a.parse::<u64>().unwrap()..=b.parse::<u64>().unwrap()),
            None => out.push(part.parse().unwrap()),
        }
    }
    out
}

fn public_records(played: &Played) -> Vec<(String, Value)> {
    played
        .records
        .iter()
        .filter(|(_, _, v)| *v == Visibility::Public)
        .map(|(k, b, _)| (k.clone(), b.clone()))
        .collect()
}

// ---- Dump -----------------------------------------------------------------------------------

fn dump(settings: &Settings, seeds: &[u64], crowd: usize, out: &Path) {
    std::fs::create_dir_all(out).expect("the output directory can be made");
    let mut calls = std::io::BufWriter::new(
        std::fs::File::create(out.join("calls.bin")).expect("calls.bin can be written"),
    );
    let mut rounds = Vec::new();
    let mut n_calls = 0u64;
    for &seed in seeds {
        // Every other seed with the simulated crowd, so the readers learn both rooms.
        let crowd = if seed % 2 == 0 { crowd } else { 0 };
        let played = play(settings, seed, crowd, Field::Empty, PACE, &env());
        let records = public_records(&played);
        let rules = rules_of(&records);
        let mut replay = Replay::new(rules.rounds, rules.warmup_ms, rules.trading_ms);
        let mut seq_of_round: BTreeMap<u32, usize> = BTreeMap::new();
        let mut current = 0u32;
        for (kind, body) in &records {
            match kind.as_str() {
                "pt.round" => {
                    replay.round(body);
                    current = body["round"].as_u64().unwrap_or(0) as u32;
                    if current > 0 {
                        seq_of_round.insert(current, rounds.len());
                        rounds.push(json!({"seed": seed, "round": current, "k": body["k"]}));
                    }
                }
                "pt.tape" => {
                    let Some(tick) = replay.tape(body) else {
                        continue;
                    };
                    if current == 0 {
                        continue;
                    }
                    let seq = seq_of_round[&current] as f32;
                    for chunk in &tick.chunks {
                        let mut values = vec![seq];
                        values.extend_from_slice(&chunk.context);
                        values.extend_from_slice(&chunk.tape[..chunk.rows * READER_ROW_LEN]);
                        for v in values {
                            calls.write_all(&v.to_le_bytes()).unwrap();
                        }
                        n_calls += 1;
                    }
                }
                "pt.lottery_open" => {
                    let r = body["round"].as_u64().unwrap_or(0) as u32;
                    if let Some(&seq) = seq_of_round.get(&r) {
                        rounds[seq]["insiders"] = body["value"]["insiders"].clone();
                    }
                }
                "pt.reveal" => {
                    let r = body["round"].as_u64().unwrap_or(0) as u32;
                    if let Some(&seq) = seq_of_round.get(&r) {
                        let outcomes: Vec<usize> = body["outcomes"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|o| outcome_index(o.as_str().unwrap()).unwrap())
                            .collect();
                        rounds[seq]["outcomes"] = json!(outcomes);
                    }
                }
                _ => {}
            }
        }
        eprintln!(
            "seed {seed}: {} rounds so far, {n_calls} calls",
            rounds.len()
        );
    }
    calls.flush().unwrap();
    std::fs::write(
        out.join("rounds.json"),
        serde_json::to_vec_pretty(&rounds).unwrap(),
    )
    .unwrap();
    println!(
        "wrote {n_calls} calls over {} rounds to {}",
        rounds.len(),
        out.display()
    );
}

// ---- Sweep ----------------------------------------------------------------------------------

/// The window before and after a line is crossed over which the sweep compares fill prices.
const FOLLOW_WINDOW_MS: u64 = 15_000;

#[derive(Default)]
struct ReaderStats {
    round_scores: Vec<f64>,
    false_alarms: u64,
    busts_joined: u64,
    wins: u64,
}

fn mean_sd(xs: &[f64]) -> (f64, f64) {
    if xs.is_empty() {
        return (0.0, 0.0);
    }
    let m = xs.iter().sum::<f64>() / xs.len() as f64;
    let v = xs.iter().map(|x| (x - m).powi(2)).sum::<f64>() / xs.len() as f64;
    (m, v.sqrt())
}

/// What the crowd made, by habit and by insider style, over a sweep.
#[derive(Default)]
struct CrowdBook {
    /// Per habit: each spectator's profit over a whole match, its pot shares left out.
    match_profit: BTreeMap<&'static str, Vec<f64>>,
    /// Per habit and whether the cell it acted on came true: profit per company and round.
    on_cell: BTreeMap<(&'static str, &'static str), Vec<f64>>,
    /// Per insider kind and style: profit, and what it kept after any forfeit.
    insiders: BTreeMap<String, (Vec<f64>, Vec<f64>)>,
}

/// One spectator's turn as planned: the company, the side (`None` closes) and the cell acted on.
type Plan = (usize, Option<bool>, Option<(usize, usize)>);

/// A company and round of one spectator: cash flow, lots, the cell acted on, habit, insider.
type Book = (f64, f64, Option<(usize, usize)>, &'static str, bool);

/// Per spectator, round and company: profit, the cell acted on, habit, insider.
type Marked = BTreeMap<(String, u32, usize), (f64, Option<(usize, usize)>, &'static str, bool)>;

/// Profit of every spectator from its own trades, per company and round, marked at the close;
/// the cell it last acted on in that company; and per spectator the whole match.
fn crowd_profit(played: &Played, fee: f64, book: &mut CrowdBook) -> Marked {
    let Some(log) = &played.crowd else {
        return BTreeMap::new();
    };
    let records = public_records(played);
    let reveal: BTreeMap<u32, &Value> = records
        .iter()
        .filter(|(k, _)| k == "pt.reveal")
        .map(|(_, b)| (b["round"].as_u64().unwrap() as u32, b))
        .collect();
    // (person, round, company) → (cash flow, lots, cell, habit, insider)
    type Key = (String, u32, usize);
    let mut books: BTreeMap<Key, Book> = BTreeMap::new();
    for t in &log.trades {
        let e = books
            .entry((t.person.clone(), t.round, t.company))
            .or_insert((0.0, 0.0, None, t.habit.as_str(), false));
        e.0 -= t.lots * t.price + t.lots.abs() * t.price * fee;
        e.1 += t.lots;
        if t.cell.is_some() {
            e.2 = t.cell;
        }
        e.4 |= t.insider;
    }
    let mut out = BTreeMap::new();
    let mut per_person: BTreeMap<String, (&'static str, f64)> = BTreeMap::new();
    for ((person, round, company), (cash, lots, cell, habit, insider)) in books {
        // The warm-up settles at fair value: its close is round 1's open.
        let close = match reveal.get(&round) {
            Some(r) => r["closes"][company].as_f64().unwrap_or(0.0),
            None => records
                .iter()
                .find(|(k, b)| k == "pt.round" && b["round"] == 1)
                .map_or(0.0, |(_, b)| b["opens"][company].as_f64().unwrap_or(0.0)),
        };
        let pnl = cash + lots * close;
        if !insider {
            per_person.entry(person.clone()).or_insert((habit, 0.0)).1 += pnl;
            // What the company's news did against the cell acted on: the cell itself, another
            // event the same way, none (a false trail), or the other way.
            let kind = match cell {
                Some((c, o)) => {
                    let truth = reveal
                        .get(&round)
                        .and_then(|r| r["outcomes"][c].as_str())
                        .and_then(outcome_index)
                        .unwrap_or(0);
                    if truth == o {
                        "the true cell"
                    } else if truth == 0 {
                        "a false trail"
                    } else if OUTCOME_LIST[truth].jump.signum() == OUTCOME_LIST[o].jump.signum() {
                        "another event the same way"
                    } else {
                        "an event the other way"
                    }
                }
                None if habit == Habit::Random.as_str() && round > 0 => "any company",
                None => "",
            };
            if !kind.is_empty() {
                book.on_cell.entry((habit, kind)).or_default().push(pnl);
            }
        }
        out.insert((person, round, company), (pnl, cell, habit, insider));
    }
    for (_, (habit, profit)) in per_person {
        book.match_profit.entry(habit).or_default().push(profit);
    }
    out
}

fn sweep(
    preset: &str,
    settings: &Settings,
    seeds: &[u64],
    crowd: usize,
    field: Field,
    pace: InsiderPace,
    env: &Env,
) {
    let fee = settings["taker_fee_bps"].as_f64().unwrap_or(0.0) / 10_000.0;
    let mut book = CrowdBook::default();
    let mut both = 0u64;
    let mut stats: BTreeMap<String, ReaderStats> = BTreeMap::new();
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    let mut by_style: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    let mut winners: BTreeMap<String, u64> = BTreeMap::new();
    let mut follow_moves: Vec<f64> = Vec::new();
    let mut slowest = 0u64;
    let mut crowd_refused: BTreeMap<String, usize> = BTreeMap::new();
    let mut crowd_chosen = 0;
    let mut ledger_ok = true;
    let rounds_per = settings.get("rounds").and_then(Value::as_u64).unwrap_or(0);
    for &seed in seeds {
        let played = play(settings, seed, crowd, field, pace, env);
        for (id, name) in &played.seats {
            names.insert(id.clone(), name.clone());
        }
        for row in &played.end.rows {
            let s = stats.entry(row.seat_id.clone()).or_default();
            for r in row.detail["round_scores"].as_array().unwrap() {
                s.round_scores.push(r.as_f64().unwrap());
            }
            s.false_alarms += row.detail["false_alarms"].as_u64().unwrap_or(0);
            s.busts_joined += row.detail["busts_joined"].as_u64().unwrap_or(0);
            slowest = slowest.max(row.detail["max_micros"].as_u64().unwrap_or(0));
            if row.rank == Some(1) {
                s.wins += 1;
                *winners.entry(names[&row.seat_id].clone()).or_default() += 1;
            }
        }
        ledger_ok &= played.end.summary["ledger_ok"].as_bool().unwrap_or(false);
        for slot in played.end.summary["insider_list"].as_array().unwrap() {
            // A drawn spectator's style is the simulated crowd's; one it never chose for is
            // "auto".
            let person_style = played.crowd.as_ref().map(|log| {
                let key = (
                    slot["round"].as_u64().unwrap(),
                    slot["trader"].as_str().unwrap().to_string(),
                );
                match log.styles.get(&key) {
                    Some(true) => "obvious",
                    Some(false) => "careful",
                    None => "auto",
                }
            });
            let style = slot["style"]
                .as_str()
                .or(person_style.filter(|_| slot["kind"] == "person"))
                .unwrap_or("");
            let key = format!("{} {style}", slot["kind"].as_str().unwrap());
            let e = by_style.entry(key.trim().to_string()).or_default();
            e.0 += 1;
            e.1 += u64::from(slot["busted"].as_bool().unwrap());
        }
        crowd_profit(&played, fee, &mut book);
        let list = played.end.summary["insider_list"].as_array().unwrap();
        let busted = list.iter().filter(|s| s["busted"] == true).count();
        let away = list.len() - busted;
        both += u64::from(busted > 0 && away > 0);
        let winner = played
            .end
            .rows
            .iter()
            .find(|r| r.rank == Some(1))
            .map_or("?".to_string(), |r| names[&r.seat_id].clone());
        let records = public_records(&played);
        for (_, r) in records.iter().filter(|(k, _)| k == "pt.reveal") {
            for i in r["insiders"].as_array().unwrap() {
                let slot = list.iter().find(|s| {
                    s["round"] == r["round"]
                        && s["trader"].as_str()
                            == Some(&code_text(i["trader"].as_u64().unwrap_or(0) as u32))
                });
                let Some(slot) = slot else { continue };
                let person_style = played.crowd.as_ref().and_then(|log| {
                    log.styles
                        .get(&(
                            slot["round"].as_u64().unwrap(),
                            slot["trader"].as_str().unwrap().to_string(),
                        ))
                        .map(|&o| if o { "obvious" } else { "careful" })
                });
                let style = slot["style"].as_str().or(person_style).unwrap_or("auto");
                let key = format!("{} {style}", slot["kind"].as_str().unwrap());
                let profit = i["profit"].as_f64().unwrap_or(0.0);
                let kept = profit - i["forfeit"].as_f64().unwrap_or(0.0);
                let e = book.insiders.entry(key).or_default();
                e.0.push(profit);
                e.1.push(kept);
            }
        }
        eprintln!("seed {seed}: {busted} busted, {away} away, winner {winner}");
        eprintln!(
            "seed {seed} rounds: {}",
            round_line(&records, &played.events, list)
        );
        // Followers move prices: a company's premium over its fair value in the window after a
        // line is crossed against the window before, in the event's direction. Fair value
        // moves on its own; the premium is what trading adds.
        let mean_premium = |c: usize, from: u64, to: u64| {
            let values: Vec<f64> = played
                .premiums
                .iter()
                .filter(|(at, _)| *at > from && *at <= to)
                .map(|(_, p)| p[c])
                .collect();
            (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
        };
        // A crossing whose story broke within the window is left out: its jump is not the
        // followers' doing.
        let busts: Vec<(u64, u64)> = played
            .events
            .iter()
            .filter(|e| e["kind"] == "busted")
            .map(|e| {
                (
                    e["data"]["company"].as_u64().unwrap(),
                    e["at_ms"].as_u64().unwrap(),
                )
            })
            .collect();
        for crossing in played.events.iter().filter(|e| e["kind"] == "line_crossed") {
            let c = crossing["data"]["company"].as_u64().unwrap() as usize;
            let o = outcome_index(crossing["data"]["outcome"].as_str().unwrap()).unwrap();
            let at = crossing["at_ms"].as_u64().unwrap();
            if busts
                .iter()
                .any(|&(bc, bat)| bc == c as u64 && bat >= at && bat <= at + FOLLOW_WINDOW_MS)
            {
                continue;
            }
            if let (Some(a), Some(b)) = (
                mean_premium(c, at.saturating_sub(FOLLOW_WINDOW_MS), at),
                mean_premium(c, at, at + FOLLOW_WINDOW_MS),
            ) {
                follow_moves.push(100.0 * (b - a) * OUTCOME_LIST[o].jump.signum());
            }
        }
        if let Some(log) = &played.crowd {
            for (k, v) in &log.refused {
                *crowd_refused.entry(k.clone()).or_default() += v;
            }
            crowd_chosen += log.chosen;
        }
        for fault in played.events.iter().filter(|e| e["kind"] == "model_fault") {
            eprintln!("seed {seed}: {}", fault["data"]);
        }
        eprintln!("seed {seed} played");
    }
    println!(
        "Sweep: preset `{preset}`, {} seeds × {rounds_per} rounds, crowd {crowd}, threshold {}, hold {} s, backfill gap {} s",
        seeds.len(),
        settings["bust_threshold"],
        settings["bust_hold_s"],
        settings["backfill_gap_s"],
    );
    println!();
    println!("| Reader | Mean round score | Sd | False alarms per round | Busts joined | Wins |");
    println!("| --- | ---: | ---: | ---: | ---: | ---: |");
    for (id, s) in &stats {
        let (m, sd) = mean_sd(&s.round_scores);
        println!(
            "| {} | {:.1} | {:.1} | {:.2} | {} | {} |",
            names[id],
            m,
            sd,
            s.false_alarms as f64 / s.round_scores.len().max(1) as f64,
            s.busts_joined,
            s.wins
        );
    }
    println!();
    let total: (u64, u64) = by_style
        .values()
        .fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    println!(
        "Insiders: {} drawn, {} busted ({:.0} %).",
        total.0,
        total.1,
        100.0 * total.1 as f64 / total.0.max(1) as f64
    );
    for (style, (n, b)) in &by_style {
        println!(
            "- {style}: {n} drawn, {b} busted ({:.0} %)",
            100.0 * *b as f64 / (*n).max(1) as f64
        );
    }
    let (fm, fsd) = mean_sd(&follow_moves);
    println!(
        "After a line is crossed with no bust, the price's premium over fair value rises {fm:.3} % (sd {fsd:.3}) in its event's way, the 15 s after against the 15 s before, over {} crossings.",
        follow_moves.len()
    );
    println!("Winners: {winners:?}");
    println!(
        "Matches with a bust and an insider who got away: {both} of {}.",
        seeds.len()
    );
    if crowd > 0 {
        let line = |label: &str, xs: &[f64]| {
            let (m, sd) = mean_sd(xs);
            println!("- {label}: {m:+.1} (sd {sd:.1}, n {})", xs.len());
        };
        println!("Crowd profit over a match, pot shares left out:");
        for (habit, xs) in &book.match_profit {
            line(habit, xs);
        }
        println!("Profit per company and round on the cell acted on:");
        for ((habit, kind), xs) in &book.on_cell {
            line(&format!("{habit} on {kind}"), xs);
        }
        println!("Insiders' round profit, then what they kept:");
        for (style, (profit, kept)) in &book.insiders {
            let (p, _) = mean_sd(profit);
            let (k, _) = mean_sd(kept);
            println!("- {style}: {p:+.1} made, {k:+.1} kept (n {})", profit.len());
        }
    }
    println!("Slowest reader call: {slowest} µs. Ledger held: {ledger_ok}.");
    if crowd > 0 {
        println!("Crowd: {crowd_chosen} choices made; refusals {crowd_refused:?}");
    }
}

/// Per round: busted, got away and false alarms (a line crossed on a cell no insider chose),
/// then the leader's margin before the last round against the spread of last-round scores: the
/// board is open when the last round could still change the winner.
fn round_line(records: &[(String, Value)], events: &[Value], list: &[Value]) -> String {
    let at = |kind: &str, round: u64| {
        events
            .iter()
            .find(|e| e["kind"] == kind && e["data"]["round"].as_u64() == Some(round))
            .and_then(|e| e["at_ms"].as_u64())
            .unwrap_or(0)
    };
    let mut parts = Vec::new();
    let reveals: Vec<&Value> = records
        .iter()
        .filter(|(k, _)| k == "pt.reveal")
        .map(|(_, v)| v)
        .collect();
    for r in &reveals {
        let round = r["round"].as_u64().unwrap_or(0);
        let ins: Vec<&Value> = list.iter().filter(|s| s["round"] == round).collect();
        let busted = ins.iter().filter(|s| s["busted"] == true).count();
        let truth: BTreeSet<(u64, String)> = r["outcomes"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
            .filter(|(_, o)| o.as_str() != Some("none"))
            .map(|(c, o)| (c as u64, o.as_str().unwrap().to_string()))
            .collect();
        let (from, to) = (at("round_started", round), at("reveal", round));
        let false_alarms = events
            .iter()
            .filter(|e| {
                let t = e["at_ms"].as_u64().unwrap_or(0);
                e["kind"] == "line_crossed" && t >= from && t <= to
            })
            .filter(|e| {
                let d = &e["data"];
                !truth.contains(&(
                    d["company"].as_u64().unwrap_or(0),
                    d["outcome"].as_str().unwrap_or("").to_string(),
                ))
            })
            .count();
        parts.push(format!(
            "r{round} {busted}/{}/{false_alarms}",
            ins.len() - busted
        ));
    }
    let scores: Vec<BTreeMap<String, f64>> = records
        .iter()
        .filter(|(k, _)| k == "pt.score")
        .map(|(_, v)| {
            v["seats"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(s, x)| (s.clone(), x["score"].as_f64().unwrap_or(0.0)))
                .collect()
        })
        .collect();
    if scores.len() >= 2 {
        let mut before: BTreeMap<String, f64> = BTreeMap::new();
        for round in &scores[..scores.len() - 1] {
            for (s, x) in round {
                *before.entry(s.clone()).or_default() += x;
            }
        }
        // A copy of a house file scores exactly what the house does: it is not a rival.
        let mut sorted: Vec<f64> = before.values().copied().collect();
        sorted.sort_by(|a, b| b.total_cmp(a));
        sorted.dedup();
        let gap = sorted[0] - sorted.get(1).copied().unwrap_or(0.0);
        let last: Vec<f64> = scores.last().unwrap().values().copied().collect();
        let spread = last.iter().copied().fold(f64::MIN, f64::max)
            - last.iter().copied().fold(f64::MAX, f64::min);
        parts.push(format!(
            "gap before the last {gap:.0}, last-round spread {spread:.0}, {}",
            if gap < spread { "open" } else { "settled" }
        ));
    }
    parts.join(", ")
}

// ---- Verify ---------------------------------------------------------------------------------

/// Settings a record carries in `pt.entries`.
struct RecordRules {
    rounds: u32,
    warmup_ms: u64,
    trading_ms: u64,
    threshold: f64,
    hold_ms: u64,
    floor_mix: f64,
    insiders: usize,
    real_first: bool,
}

fn rules_of(records: &[(String, Value)]) -> RecordRules {
    let s = &records
        .iter()
        .find(|(k, _)| k == "pt.entries")
        .expect("a record has pt.entries")
        .1["settings"];
    let int = |k: &str| s[k].as_i64().unwrap_or(0);
    RecordRules {
        rounds: int("rounds") as u32,
        warmup_ms: int("warmup_s") as u64 * 1000,
        trading_ms: int("trading_s") as u64 * 1000,
        threshold: s["bust_threshold"].as_f64().unwrap_or(0.5),
        hold_ms: int("bust_hold_s") as u64 * 1000,
        floor_mix: s["floor_mix"].as_f64().unwrap_or(0.0),
        insiders: int("insiders") as usize,
        real_first: s["real_first"].as_bool().unwrap_or(true),
    }
}

/// Game frames from a server record: each line's `{ kind, body }` wherever it sits.
fn frames_of(path: &Path) -> Vec<(String, Value)> {
    fn find(value: &Value) -> Option<(String, Value)> {
        if let Some(kind) = value.get("kind").and_then(Value::as_str)
            && kind.starts_with("pt.")
            && let Some(body) = value.get("body")
        {
            return Some((kind.to_string(), body.clone()));
        }
        match value {
            Value::Object(map) => map.values().find_map(find),
            Value::Array(items) => items.iter().find_map(find),
            _ => None,
        }
    }
    let file = std::fs::File::open(path).expect("the record can be read");
    std::io::BufReader::new(file)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str::<Value>(&line).ok())
        .filter_map(|v| find(&v))
        .collect()
}

/// Prints each check as `ok   name: detail` or `FAIL name: detail`, or with `json` one array of
/// `{ name, ok, detail }` for the harness.
fn verify_file(path: &Path, readers: Option<&Path>, json: bool) -> bool {
    let frames = frames_of(path);
    let mut uploaded: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    if let Some(dir) = readers {
        for entry in std::fs::read_dir(dir).expect("the readers directory can be read") {
            let bytes = std::fs::read(entry.unwrap().path()).unwrap();
            uploaded.insert(tape::sha256_hex(&bytes), bytes);
        }
    }
    let report = verify(&frames, &uploaded);
    if json {
        let rows: Vec<Value> = report
            .iter()
            .map(|(name, ok, detail)| json!({"name": name, "ok": ok, "detail": detail}))
            .collect();
        println!("{}", Value::Array(rows));
    } else {
        for (name, ok, detail) in &report {
            println!("{} {name}: {detail}", if *ok { "ok  " } else { "FAIL" });
        }
    }
    report.iter().all(|(_, ok, _)| *ok)
}

type Report = Vec<(String, bool, String)>;

/// Every seat's file after a tick, by seat id.
type Files = BTreeMap<String, [f32; READER_FILE_LEN]>;

fn prior_of(k: usize) -> [f64; OUTCOMES] {
    score::prior(k)
}

/// Every check of section 11 that a record alone can answer.
fn verify(frames: &[(String, Value)], uploaded: &BTreeMap<String, Vec<u8>>) -> Report {
    let mut report: Report = Vec::new();
    let mut check = |name: &str, ok: bool, detail: String| report.push((name.into(), ok, detail));
    let rules = rules_of(frames);
    let entries = &frames.iter().find(|(k, _)| k == "pt.entries").unwrap().1;
    let loader = Runner {
        fixed: Some(Duration::from_secs(10)),
        swap: BTreeMap::new(),
    };

    // Readers.
    let mut readers: BTreeMap<String, Option<Box<dyn Reader>>> = BTreeMap::new();
    let mut dark: BTreeSet<String> = BTreeSet::new();
    let mut house_seats: BTreeSet<String> = BTreeSet::new();
    for seat in entries["seats"].as_array().unwrap() {
        let id = seat["seat_id"].as_str().unwrap().to_string();
        if seat["dark"].as_bool().unwrap_or(false) {
            dark.insert(id.clone());
            readers.insert(id, None);
            continue;
        }
        let bytes = match seat["house_id"].as_str() {
            Some(h) => {
                house_seats.insert(id.clone());
                house::house(h).map(|h| h.bytes.to_vec())
            }
            None => uploaded.get(seat["digest"].as_str().unwrap_or("")).cloned(),
        };
        let reader = bytes.and_then(|b| loader.load_reader(&b, Duration::from_secs(10)).ok());
        if reader.is_none() {
            check(
                "reader files",
                false,
                format!("no file for {id}; its calls are not rerun"),
            );
        }
        readers.insert(id, reader);
    }
    let disqualified: BTreeMap<String, u64> = frames
        .iter()
        .filter(|(k, _)| k == "pt.disqualified")
        .map(|(_, b)| {
            (
                b["seat_id"].as_str().unwrap().to_string(),
                b["at_ms"].as_u64().unwrap(),
            )
        })
        .collect();

    // Calls and files.
    let mut replay = Replay::new(rules.rounds, rules.warmup_ms, rules.trading_ms);
    let mut files: BTreeMap<String, [f32; READER_FILE_LEN]> = readers
        .keys()
        .map(|id| (id.clone(), [0.0; READER_FILE_LEN]))
        .collect();
    let mut pending: Option<tape::ReplayedTick> = None;
    let (mut reran, mut mismatched, mut late_house) = (0u64, Vec::new(), 0u64);
    // Per round: per trading tick, the files after it.
    let mut samples: BTreeMap<u32, Vec<(u64, Files)>> = BTreeMap::new();
    let mut round = 0u32;
    let mut k_of: BTreeMap<u32, usize> = BTreeMap::new();
    for (kind, body) in frames {
        match kind.as_str() {
            "pt.round" => {
                replay.round(body);
                round = body["round"].as_u64().unwrap() as u32;
                k_of.insert(round, body["k"].as_u64().unwrap() as usize);
            }
            "pt.tape" => pending = replay.tape(body),
            "pt.call" => {
                let Some(tick) = pending.as_ref() else {
                    continue;
                };
                for (seat, calls) in body["calls"].as_object().unwrap() {
                    let file = files.get_mut(seat).unwrap();
                    for (i, call) in calls.as_array().unwrap().iter().enumerate() {
                        let chunk = &tick.chunks[i];
                        let input = tape::input_bytes(&chunk.tape[..], &chunk.context, file);
                        if call["input_sha256"].as_str() != Some(&tape::sha256_hex(&input)) {
                            mismatched.push(format!("tick {} {seat} chunk {i} input", tick.tick));
                        }
                        let status = call["status"].as_str().unwrap_or("");
                        if status == "late" && house_seats.contains(seat) {
                            late_house += 1;
                        }
                        if status != "ok" {
                            continue;
                        }
                        let Some(Some(reader)) = readers.get(seat) else {
                            continue;
                        };
                        match reader.read(&chunk.tape, &chunk.context, file) {
                            Ok(out) => {
                                reran += 1;
                                let digest = tape::sha256_hex(&tape::file_bytes(&out));
                                if call["output_sha256"].as_str() != Some(&digest) {
                                    mismatched.push(format!(
                                        "tick {} {seat} chunk {i} output",
                                        tick.tick
                                    ));
                                }
                                *file = out;
                            }
                            Err(e) => mismatched
                                .push(format!("tick {} {seat}: rerun failed: {e}", tick.tick)),
                        }
                    }
                }
            }
            "pt.case" => {
                let mut after = BTreeMap::new();
                for (seat, text) in body["files"].as_object().unwrap() {
                    let bytes = tape::unbase64(text.as_str().unwrap()).unwrap_or_default();
                    if bytes.len() != 4 * READER_FILE_LEN {
                        mismatched.push(format!(
                            "tick {} {seat}: file of {} bytes",
                            body["tick"],
                            bytes.len()
                        ));
                        continue;
                    }
                    let recorded = tape::file_from_bytes(&bytes).unwrap();
                    if let Some(Some(_)) = readers.get(seat)
                        && files[seat] != recorded
                    {
                        mismatched.push(format!(
                            "tick {} {seat}: pt.case differs from the rerun",
                            body["tick"]
                        ));
                    }
                    // What follows reads the recorded file, so one mismatch is not counted twice.
                    files.insert(seat.clone(), recorded);
                    after.insert(seat.clone(), recorded);
                }
                if round > 0 {
                    samples
                        .entry(round)
                        .or_default()
                        .push((body["at_ms"].as_u64().unwrap(), after));
                }
            }
            _ => {}
        }
    }
    let shown: Vec<_> = mismatched.iter().take(5).cloned().collect();
    check(
        "calls rerun",
        mismatched.is_empty(),
        format!(
            "{reran} calls rerun, {} mismatches {shown:?}",
            mismatched.len()
        ),
    );
    check(
        "no late house calls",
        late_house == 0,
        format!("{late_house} late"),
    );

    // Commitments, outcomes, scores, busts, closes, forfeits and the pot.
    let by_round = |kind: &str| -> BTreeMap<u32, Vec<&Value>> {
        let mut map: BTreeMap<u32, Vec<&Value>> = BTreeMap::new();
        for (_, b) in frames.iter().filter(|(k, _)| k == kind) {
            map.entry(b["round"].as_u64().unwrap() as u32)
                .or_default()
                .push(b);
        }
        map
    };
    let lottery_commits = by_round("pt.lottery_commit");
    let lottery_opens = by_round("pt.lottery_open");
    let choice_commits = by_round("pt.choice_commit");
    let choice_opens = by_round("pt.choice_open");
    let reveals = by_round("pt.reveal");
    let scores = by_round("pt.score");
    let busts = by_round("pt.bust");
    let opts: Vec<(u32, bool, u64)> = frames
        .iter()
        .filter(|(k, _)| k == "pt.opt")
        .map(|(_, b)| {
            (
                b["trader"].as_u64().unwrap() as u32,
                b["out"].as_bool().unwrap(),
                b["at_ms"].as_u64().unwrap(),
            )
        })
        .collect();
    let round_start: BTreeMap<u32, u64> = frames
        .iter()
        .filter(|(k, _)| k == "pt.round")
        .map(|(_, b)| {
            (
                b["round"].as_u64().unwrap() as u32,
                b["at_ms"].as_u64().unwrap(),
            )
        })
        .collect();
    let (mut lottery_ok, mut choice_ok, mut score_ok, mut bust_ok, mut close_ok, mut pot_ok) =
        (true, true, true, true, true, true);
    let mut problems: Vec<String> = Vec::new();
    let mut last_insiders: BTreeSet<u64> = BTreeSet::new();
    let (mut busted_n, mut unbusted_n) = (0, 0);
    let (mut lotteries_n, mut drawn_n, mut choices_n, mut closes_n, mut broke_n) = (0, 0, 0, 0, 0);
    let (mut forfeited_sum, mut paid_sum) = (0.0f64, 0.0f64);
    let mut pot_left = 0.0f64;
    let mut max_score_err = 0.0f64;
    for r in 1..=rules.rounds {
        let Some(open) = lottery_opens.get(&r).and_then(|v| v.first()) else {
            continue;
        };
        let commit = lottery_commits[&r][0];
        let commitment = Commitment {
            digest: commit["commitment"].as_str().unwrap().into(),
        };
        let opening = Opening {
            salt: open["salt"].as_str().unwrap().into(),
            value: open["value"].clone(),
        };
        if !commitment.verify(&opening) {
            lottery_ok = false;
            problems.push(format!(
                "round {r}: the lottery does not open to its commitment"
            ));
        }
        if !lottery::redraw_matches(&open["value"], rules.insiders, rules.real_first) {
            lottery_ok = false;
            problems.push(format!("round {r}: the redraw differs"));
        }
        let start = round_start[&r];
        let insiders: Vec<&Value> = open["value"]["insiders"]
            .as_array()
            .unwrap()
            .iter()
            .collect();
        let now: BTreeSet<u64> = insiders
            .iter()
            .map(|i| i["trader"].as_u64().unwrap())
            .collect();
        for code in &now {
            let opted = opts
                .iter()
                .rfind(|(c, _, at)| u64::from(*c) == *code && *at <= start)
                .is_some_and(|o| o.1);
            if opted || last_insiders.contains(code) {
                lottery_ok = false;
                problems.push(format!("round {r}: #{code:04} should not have been drawn"));
            }
        }
        lotteries_n += 1;
        drawn_n += now.len();
        last_insiders = now;
        // Choices.
        let mut outcomes = [0usize; COMPANIES];
        let mut chosen_cells: BTreeMap<usize, u64> = BTreeMap::new();
        for open in choice_opens.get(&r).into_iter().flatten() {
            let slot = open["slot"].as_u64().unwrap();
            let company = open["company"].as_u64().unwrap() as usize;
            let event = outcome_index(open["event"].as_str().unwrap()).unwrap();
            let commit = choice_commits[&r]
                .iter()
                .find(|c| c["slot"] == slot)
                .unwrap();
            let value = json!({"round": r, "slot": slot, "company": company, "event": OUTCOME_LIST[event].key});
            let ok = Commitment {
                digest: commit["commitment"].as_str().unwrap().into(),
            }
            .verify(&Opening {
                salt: open["salt"].as_str().unwrap().into(),
                value,
            });
            let on_list = insiders
                .iter()
                .find(|i| i["slot"] == slot)
                .is_some_and(|i| {
                    i["shortlist"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|c| c == company)
                });
            if !ok || !on_list {
                choice_ok = false;
                problems.push(format!("round {r} slot {slot}: the choice does not check"));
            }
            choices_n += 1;
            outcomes[company] = event;
            chosen_cells.insert(
                OUTCOMES * company + event,
                commit["at_ms"].as_u64().unwrap(),
            );
        }
        let reveal = reveals[&r][0];
        let recorded: Vec<usize> = reveal["outcomes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|o| outcome_index(o.as_str().unwrap()).unwrap())
            .collect();
        if recorded != outcomes {
            choice_ok = false;
            problems.push(format!("round {r}: the outcomes do not match the choices"));
        }
        // Closes.
        for c in 0..COMPANIES {
            let fair = reveal["fair_end"][c].as_f64().unwrap();
            let applied = reveal["applied"][c].as_f64().unwrap();
            let close = reveal["closes"][c].as_f64().unwrap();
            let expect = (fair * (1.0 + applied) * 100.0).round() / 100.0;
            let broke = busts
                .get(&r)
                .is_some_and(|b| b.iter().any(|b| b["company"] == c));
            let jump_ok = if broke {
                true
            } else {
                applied == OUTCOME_LIST[outcomes[c]].jump
            };
            closes_n += 1;
            broke_n += usize::from(broke);
            if (close - expect).abs() > 1e-9 || !jump_ok {
                close_ok = false;
                problems.push(format!(
                    "round {r}: company {c} closes at {close}, expected {expect}"
                ));
            }
        }
        // Scores and busts from the files.
        let k = k_of[&r];
        let prior = prior_of(k);
        let ticks = samples.get(&r).cloned().unwrap_or_default();
        let bust_at: BTreeMap<usize, u64> = busts
            .get(&r)
            .into_iter()
            .flatten()
            .map(|b| {
                (
                    b["company"].as_u64().unwrap() as usize,
                    b["at_ms"].as_u64().unwrap(),
                )
            })
            .collect();
        let mut frozen: BTreeMap<(String, usize), [f64; OUTCOMES]> = BTreeMap::new();
        let mut points: BTreeMap<String, Vec<f64>> = BTreeMap::new();
        let mut holds = vec![Hold::default(); CELLS];
        let mut busted_seen: BTreeMap<usize, u64> = BTreeMap::new();
        for (at, after) in &ticks {
            let mut qs: BTreeMap<String, [f64; CELLS]> = BTreeMap::new();
            for (seat, file) in after {
                let mut q = score::read(file, &prior, rules.floor_mix);
                for c in 0..COMPANIES {
                    if let Some(f) = frozen.get(&(seat.clone(), c)) {
                        q[OUTCOMES * c..OUTCOMES * (c + 1)].copy_from_slice(f);
                    }
                }
                points
                    .entry(seat.clone())
                    .or_default()
                    .push(score::points(&q, &outcomes, &prior));
                qs.insert(seat.clone(), q);
            }
            let pooled_seats: Vec<[f64; CELLS]> = qs
                .iter()
                .filter(|(s, _)| !dark.contains(*s) && disqualified.get(*s).is_none_or(|d| d > at))
                .map(|(_, q)| *q)
                .collect();
            let pooled = score::pool(&pooled_seats, &prior);
            for cell in 0..CELLS {
                let c = cell / OUTCOMES;
                if cell % OUTCOMES == 0 || busted_seen.contains_key(&c) {
                    continue;
                }
                let line = holds[cell].tick(*at, pooled[cell], rules.threshold);
                if score::busts(line, rules.hold_ms)
                    && chosen_cells.get(&cell).is_some_and(|chosen| chosen <= at)
                {
                    busted_seen.insert(c, *at);
                    for (seat, q) in &qs {
                        let mut f = [0.0; OUTCOMES];
                        f.copy_from_slice(&q[OUTCOMES * c..OUTCOMES * (c + 1)]);
                        frozen.insert((seat.clone(), c), f);
                    }
                }
            }
        }
        if busted_seen != bust_at {
            bust_ok = false;
            problems.push(format!(
                "round {r}: busts {bust_at:?} but the files say {busted_seen:?}"
            ));
        }
        busted_n += bust_at.len();
        unbusted_n += chosen_cells.len() - bust_at.len();
        if let Some(sc) = scores.get(&r).and_then(|s| s.first()) {
            for (seat, pts) in &points {
                let expect = score::round_score(pts);
                let got = sc["seats"][seat]["score"].as_f64().unwrap_or(f64::NAN);
                max_score_err = max_score_err.max((expect - got).abs());
                if (expect - got).abs() > 1e-9 {
                    score_ok = false;
                    problems.push(format!(
                        "round {r} {seat}: score {got} recomputes to {expect}"
                    ));
                }
            }
        }
        // Forfeits and the pot.
        let forfeited: f64 = reveal["forfeits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["forfeit"].as_f64().unwrap())
            .sum();
        let pot = &reveal["pot"];
        let before = ((pot_left + forfeited) * 100.0).round() as i64;
        let to = pot["to"].as_u64().unwrap() as i64;
        let each = if to > 0 {
            (before / to) as f64 / 100.0
        } else {
            0.0
        };
        let left = (before - (each * 100.0).round() as i64 * to) as f64 / 100.0;
        if (pot["each"].as_f64().unwrap() - each).abs() > 1e-9
            || (pot["left"].as_f64().unwrap() - left).abs() > 1e-9
        {
            pot_ok = false;
            problems.push(format!(
                "round {r}: the pot recomputes to {each} each, {left} left"
            ));
        }
        forfeited_sum += forfeited;
        paid_sum += pot["paid"].as_f64().unwrap_or(0.0);
        pot_left = pot["left"].as_f64().unwrap();
    }
    check(
        "lotteries open and redraw",
        lottery_ok,
        format!(
            "{lotteries_n} lotteries open to their commitments and redraw the same {drawn_n} insiders; nobody opted out or drawn twice running"
        ),
    );
    check(
        "choices open, on their shortlists",
        choice_ok,
        format!(
            "{choices_n} choices open to their commitments, each on its shortlist, and are the outcomes revealed"
        ),
    );
    check(
        "closes",
        close_ok,
        format!(
            "{closes_n} closes are the fair value at the end times the jump ({broke_n} after a bust, at fair value)"
        ),
    );
    check(
        "scores recompute",
        score_ok,
        format!("largest difference {max_score_err:e}"),
    );
    check(
        "busts are the first windows",
        bust_ok,
        format!(
            "{busted_n} busts each at the first tick its pooled belief had held over the line; none missed"
        ),
    );
    check(
        "forfeits and pot shares",
        pot_ok,
        format!(
            "{forfeited_sum:.2} forfeited, {paid_sum:.2} paid in equal hundredths, {pot_left:.2} left"
        ),
    );
    check(
        "a bust and an insider not busted",
        busted_n > 0 && unbusted_n > 0,
        format!("{busted_n} busted, {unbusted_n} not"),
    );
    let checks: Vec<&Value> = frames
        .iter()
        .filter(|(k, _)| k == "pt.checks")
        .map(|(_, b)| b)
        .collect();
    let ledger = checks.iter().all(|c| c["ok"] == true);
    check(
        "ledger",
        ledger && !checks.is_empty(),
        format!(
            "{} checks{}",
            checks.len(),
            if checks.is_empty() {
                " (admin frames missing)"
            } else {
                ""
            }
        ),
    );
    if let Some((_, people)) = frames.iter().find(|(k, _)| k == "pt.people") {
        let list = people["people"].as_array().unwrap();
        let sorted = list.windows(2).all(|w| {
            let (a, b) = (
                w[0]["cash"].as_f64().unwrap(),
                w[1]["cash"].as_f64().unwrap(),
            );
            a > b || (a == b && w[0]["rounds_traded"].as_u64() >= w[1]["rounds_traded"].as_u64())
        });
        check("people's ranking", sorted, format!("{} people", list.len()));
    }
    for p in problems.iter().take(10) {
        eprintln!("  {p}");
    }
    report
}
