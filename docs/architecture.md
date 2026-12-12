# Architecture

**Status: partly built.** Written 2026-12-11 against MTX revision `0bb8bda`, revised
2026-12-12. A first version of two games runs end to end and is deployed as a test service:
Fine Print, and the first stage of Stop Hunt. What exists today is listed in
[section 9](#9-repository-layout-and-technology); the rest of this page is design. The other ten
formats are being built as *module games* on the seam in [platform.md](platform.md). Where a
claim about MTX was checked, the page says how; anything marked *unverified* still needs a test
before it is relied on.

On 2026-12-12 the project owner removed Solana from the games: no game needs a wallet, a
transaction or a program. Solana appears only as market data
([section 5.5](#55-no-chain-the-record-is-the-proof)).

Companion pages: [mtx.md](mtx.md) (the MTX dependency and the changes to send upstream),
[platform.md](platform.md) (how the module games plug in),
[games/](games/README.md) (all twelve games mapped onto this design),
[research/](research/README.md) (the five reports this design rests on).

## 1. What was decided before designing

| Question | Decision | Decided by |
| --- | --- | --- |
| Which games first | Fine Print, then Stop Hunt | Project owner |
| How botshot relates to MTX | MTX is a dependency pinned to one git revision. Engine changes go to MTX as issues and pull requests. botshot does not fork it | Project owner |
| Stakes | Play money. Nothing is on chain: entries, commitments, balances, fees and settlement are kept by the host in the match record | Project owner, 2026-12-12 (replacing an earlier plan to post proofs on Solana) |
| Audience | Online. A spectator joins a match's crowd with a name, no account and no wallet | Project owner |
| Where Solana comes in | Only as market data: MTX replays real Solana token trading, and Last Call's hands are cut from real launches | Project owner, 2026-12-12 |
| Markets | Simulated: by MTX, and for games that need many accounts in one market, by botshot's own exchange ([platform.md](platform.md#11-the-exchange)) | [Games.md](../Games.md); the exchange, 2026-12-12 |
| Model for formats 7–12 | One shared model. In the agent formats a team's entry is a brief, run by the host's own agent loop on that model | [Games.md](../Games.md) assumption, open question 5; the brief, 2026-12-12 |

## 2. Principles

1. **MTX owns market truth; botshot owns the match.** MTX decides what a trade does: fills,
   margin, liquidation, account value. botshot decides who is playing, when a turn closes, what
   counts as a valid answer, and who won. Neither reaches into the other's job.
2. **The match record is the source of truth.** Every input, decision and result of a match is
   appended to one hash-chained log with one writer. The scoreboard, the spectator feed, crash
   recovery and audits all read that log.
3. **A match can be re-run without asking any model again.** An MTX session is a function of the
   pinned MTX revision, the snapshot, the scenario, the seed and the decisions fed to it. Model
   answers are recorded and replayed, because a GPU model asked twice may answer differently.
4. **Show time is not simulated time.** MTX steps as fast as it is allowed to. botshot holds each
   step until the show clock says go. A 15-minute heat can cover any amount of simulated time.
5. **Models never hold keys and never touch the simulator.** A model receives a text or tensor
   view of the market and returns a decision. botshot's own process validates it, plans the
   orders, signs and sends.
6. **The record proves; no outside party referees.** Commitments are frames in the match
   record, sealed until they are revealed. Anyone holding the record can check its chain and
   re-run the match. Nothing outside botshot's own process is waited on to start or lock a
   stage.
7. **One crate imports MTX.** MTX changed 50 times in the 21 hours before the pin. Every use of
   it sits behind `crates/botshot-mtx`, so a pin bump is reviewed in one place.

## 3. Vocabulary

botshot's own terms:

| Term | Meaning |
| --- | --- |
| **Event** | One show: a date, a format and a field of teams |
| **Match** | One contest inside an event. In Fine Print the whole field plays one match of three heats. In Stop Hunt a match is two teams in the bracket |
| **Heat** | One timed round of a match with locked entries (a *leg* in Stop Hunt) |
| **Turn** | One chance to decide, with one deadline on the show clock |
| **Step** | MTX's unit of simulated time, normally two Solana slots. A turn spans several steps |
| **Seat** | One competitor's place in a match: a team, or the crowd |
| **Role** | What a seat fields. One per seat in Fine Print. Two in Stop Hunt: a Trader and a Hunter |
| **Entry** | What a seat submitted for a role in a heat: a prompt, or a model file. Identified by its SHA-256 |
| **Run** | One of several independent runs of the same entry, used to average out luck. A seat's third run is "run 3" |
| **Arena** | One simulated world: a single MTX session that botshot steps on its own clock. It has one *principal* (the account MTX scores) and, in Stop Hunt, a *guest* (the opponent's Hunter) |
| **Driver** | Whatever decides for a role: the shared language model, a player's model, a script, a recording |

Games.md calls runs "copies". This design says *run* for a repeat of one entry and *copied
prompt* for one team reusing another's text, because the two get confused.

MTX's terms, used throughout:

| Term | Meaning |
| --- | --- |
| **Snapshot** | A saved copy of the mainnet accounts a simulated world starts from |
| **Scenario** | The description of one session: market, price behaviour, simulated traders, limits, length |
| **Mandate** | The trading limits a strategy runs under: maximum position, loss limits and other rules |
| **Stop-out** | A scenario option: if the account's drawdown passes a limit, MTX closes the position and ends the session |
| **Kit** | MTX's library for writing strategies. Its *planner* turns requests such as "hold this position" into orders; its *trader* signs and sends them |
| **Guard** | The filtered RPC endpoint MTX gives the bot side. It allows only a fixed list of methods |
| **Crank** | Code MTX runs once per step on its unfiltered endpoint, for venue upkeep |
| **Keeper** | A crank that liquidates an account whose margin has run out |

## 4. System overview

```mermaid
flowchart TB
    subgraph people [People]
        team[Teams]
        crowd[Spectators]
        ops[Operators]
    end

    subgraph audience [Audience layer]
        web[Web app]
        feed[Feed gateway<br/>numbered messages, tiers]
        crowdsvc[Crowd<br/>join by name, play balance, crowd actions]
    end

    subgraph control [Control plane]
        reg[Registration, event config,<br/>bracket, operator console]
    end

    subgraph core [Match engine]
        clock[Show clock and turn loop]
        games[Game rules<br/>fine_print, stop_hunt]
        drivers[Drivers]
        record[(Match record<br/>append-only, hash-chained)]
    end

    subgraph models [Model plane]
        llm[Shared LLM gateway<br/>vLLM, JSON schema]
        runner[Sandboxed runner<br/>player models, VRAM cap]
    end

    subgraph mtx [botshot-mtx adapter]
        arenas[Arenas<br/>one MTX session each]
    end
    mtxdep[[MTX at a pinned revision]]

    team --> web
    crowd --> web
    ops --> reg
    web --> crowdsvc
    web --> feed
    web -- entries --> reg
    reg --> clock
    crowdsvc --> clock
    clock --> games
    games --> drivers
    drivers --> llm
    drivers --> runner
    clock --> arenas
    arenas --> mtxdep
    clock --> record
    record --> feed
```

Reading the picture from the middle outwards:

- The **match engine** runs the clock. Each turn it asks every arena what its role can see, asks
  the role's driver to decide, has the arena place the orders, and appends all of it to the
  record.
- The **adapter** hides MTX. An arena is one MTX session that botshot steps when it chooses to.
- The **model plane** answers drivers. It has no keys and no route to the simulator.
- The **record** feeds everything that shows or proves a result. Its hash chain, its sealed
  commitments and the ability to re-run a match are what make a result checkable; nothing is
  posted anywhere else.
- The **audience layer** and the **control plane** are ordinary web services around the engine.
  Entries go to the control plane and are locked by the engine.

This picture is the arena games' shape. Module games run a stage inside one Rust module and
publish a live document instead of arena ticks; how they attach to the same host, record and
feed is in [platform.md](platform.md).

## 5. Components

### 5.1 `botshot-mtx`: the arena adapter

MTX runs one strategy per session and steps the world itself, as fast as it can
([research/01](research/01-mtx-engine.md) §2). botshot needs the opposite: a world it steps on
its own clock, with decisions coming from outside.

MTX already has the seam for this. A session can be given a `TurnHost`, an outside party that
plays the bot's turns over MTX's turn protocol while MTX moves the world and scores
(`crates/grader/src/session.rs:147-158` in MTX). The host can live in our process: it hands MTX
one end of a socket pair and serves the other end from a thread. No bot process, no extra Unix
user, no Wasm component. After each step MTX waits for the host to say the step is done, for up
to 120 seconds, so withholding that answer is how botshot paces a heat. The seam's types are
checked at compile level by `crates/botshot-mtx/tests/seams.rs`, and real sessions run through
it in `crates/botshot-mtx/tests/arena.rs`. Details are in
[mtx.md](mtx.md#the-hosted-turn-seam).

The adapter turns that push-style loop into something the engine pulls. The trait is in
`crates/botshot-proto/src/arena.rs`; in outline:

```rust
/// One simulated world. Calls block; the engine gives each arena its own thread.
pub trait Arena: Send {
    /// Blocks until the world has moved one step and is waiting. `None` once the session is over.
    fn observe(&mut self) -> Result<Option<Observation>, ArenaError>;
    /// Plans one actor's orders against this step's market, cuts them to the cap, sends them.
    fn act(&mut self, actor: Actor, orders: &Orders) -> Result<Receipt, ArenaError>;
    /// Lets the world move one step.
    fn release(&mut self) -> Result<(), ArenaError>;
    /// Stops playing this world; the session runs to its end unattended.
    fn abandon(&mut self) -> Result<(), ArenaError>;
    /// After the last step: the simulator's results.
    fn finish(self: Box<Self>) -> Result<ArenaReport, ArenaError>;
}
```

What the adapter is responsible for, because in hosted mode MTX no longer does it
([research/01](research/01-mtx-engine.md), follow-up Q1; confirmed by a second read of the code):

- **Keys.** MTX writes the session keypair to a file readable by the hosting process. The
  adapter signs with it. The key never crosses into the model plane.
- **Position limit.** MTX does not plan or cut a host's orders. The adapter plans with the MTX
  kit's planner, which cuts orders to the position cap it is given and counts resting orders
  against it. The planner does not check the mandate's other rules.
- **The audit.** MTX's check of a finished session against its mandate, and its checks for
  refused RPC calls and for ending liquidatable, live in its grading code and are not part of
  running a session. The adapter runs the same checks on the report itself.
- **Order semantics.** MTX's order sheet is a fresh set of commands each step with no memory.
  When a model decides every tenth step, the adapter re-sends position targets on the steps in
  between and leaves resting quotes alone, because re-sending a quote cancels every resting
  order and re-rests, which loses queue position.
- **The timeline.** MTX leaves the step-by-step timeline out of the report it serialises. The
  adapter saves it.
- **Translation.** `Observation` and `Orders` are botshot types. MTX types stop at this crate.

Two limits to know now:

- **A step cannot be held for more than 120 seconds.** After that MTX moves the world on without
  a decision. The limit is a private constant in MTX. Pacing is far below it, but a pause is
  not, which shapes how pauses work ([section 7](#7-pause-recovery-replay-and-verification)).
- **The MTX kit's trader, which hosted mode relies on, covers Phoenix perpetuals only.** Games
  on spot books or pools need an upstream change ([mtx.md](mtx.md#upstream-plan), item U9).

### 5.2 Match engine

The engine is a state machine per match: *registering → locked → running (turn by turn) →
scoring → closed*, with *paused* and *cancelled* reachable from *running*.

- **Clock.** One show clock per match. Every arena in a heat steps on the same tick, so the
  screen shows one timeline.
- **Drivers.** The engine talks to a role through one interface and does not know what is behind
  it:

  | Driver | Used for |
  | --- | --- |
  | `llm` | A team's prompt on the shared model (Fine Print and formats 7–12) |
  | `runner` | A player-trained model in the sandbox (Stop Hunt and formats 1–6) |
  | `scripted` | Baselines (do nothing, simple fixed rules), rehearsals, load tests |
  | `replay` | Recorded decisions, for recovery and audit |
  | `human` | A person at a console (The Desk, later) |

- **Game rules.** Each game is a module that implements one trait: what an entry is, how arenas
  are laid out (which roles, how many runs, which scenarios), what a role sees, what it may do,
  how a heat ends, and how it is scored. Fine Print and Stop Hunt are the first two
  ([games/fine-print.md](games/fine-print.md), [games/stop-hunt.md](games/stop-hunt.md)).
- **Scoring.** botshot ranks on return after costs, read from MTX's session reports. It does not
  use MTX's benchmark score, which is anchored to reference strategies and built for a different
  purpose ([research/01](research/01-mtx-engine.md) §10).
- **Game-currency ledgers.** Chips, wages, model-call charges and score penalties are botshot's,
  kept in the record. MTX keeps only what it already keeps: the trading account.

### 5.3 Match record

An append-only log, one per match. Only the engine appends to it. When arenas move into worker
processes they send their frames to the engine, which orders and appends them.

| Field | Purpose |
| --- | --- |
| `seq` | Position in the log. The feed uses it to detect gaps |
| `prev`, `hash` | SHA-256 chain: each frame commits to the one before |
| `wall_ms`, `heat`, `turn`, `step` | When it happened, on both clocks |
| `visibility` | `public`, `seat(id)` or `referee` |
| `reveal` | When a non-public frame becomes public: usually at heat end |
| `salt`, `body` | The frame's content, and a random salt stored with it |

**The chain.** `hash = SHA-256(prev ‖ header ‖ body_digest)`, where
`body_digest = SHA-256(salt ‖ body)`. The public projection of the log carries the header and
`body_digest` of every frame, and the salt and body only of frames that are public. An outside
reader can therefore verify the whole chain while some bodies are still sealed, and check each
body against its digest when it is revealed. The salt stops anyone guessing a small sealed body,
such as a position target, from its digest.

**Durability.** A frame is flushed to disk before anything acts on it: before a decision is
sent to MTX, and before the feed may show it. A crash can then lose only frames nobody has seen
or acted on.

Frame types, in the order a heat produces them:

| Frame | Carries |
| --- | --- |
| `match_configured` | MTX revision and botshot revision, snapshot digest, scenario commitments, model and server versions, sampling settings, fixed system prompt digest, rules and limits |
| `seed_committed` / `seed_revealed` | The heat's seed, sealed with the referee when the heat locks; the same seed, public, after the heat |
| `entry_locked` | Seat, role, heat, entry digest |
| `turn_opened` | Turn number, step, digest of each arena's observation |
| `model_call` | Seat, role, run, turn, exact request and response bytes, token usage, latency, status |
| `decision` | Validated actions, or the reason an answer was rejected or late |
| `step_applied` | Arena, step, orders sent, account figures |
| `score` | Running score per seat, per run |
| `ruling` | A void turn, a pause, a resume, a cancelled heat, with its cause |
| `heat_closed` | Final results, and each arena's report digest |

The list in code (`crates/botshot-record/src/lib.rs`) also has the control-plane changes this
table leaves implicit: settings, seats, each submitted version of an entry, phase changes, and
Stop Hunt's bracket draw.

Large payloads (observations, model responses, MTX reports and timelines) are stored once by
content hash and referenced from frames.

**Crowd activity** (a spectator's actions, play balances, and in the formats that have them
stakes, fees and settlement) is not a separate log: it is part of the match record like
everything else a game does.

**The envelope.** Every action a seat or spectator sends carries the match, heat, seat, role,
the observation it answers, the entry digest, a sequence number and its deadline. The sender is
identified by the connection, never by an id inside the message. Repeated, late and wrong-heat
actions are rejected and the rejection is recorded. This is the envelope MTX's own competition
notes propose
([PR #171, shared rules](https://github.com/lgalabru/machine-trading/tree/32fd77710035deee234c65c59f33c86ef97d86a8/docs/botshot)).

### 5.4 Model plane

Two services with one rule in common: they receive data and return data.

**Shared LLM gateway** (Fine Print and the other prompt-and-agent formats). What follows is the
design for a public event. Today the prompt model is any OpenAI-compatible endpoint, or a
built-in test model; the module games' gateway, a menu of models behind one such endpoint, is
described in [platform.md](platform.md#10-the-model-gateway).

- One open-weights model, served by vLLM pinned by container digest. Answers are constrained to
  a JSON schema with `response_format`, not the tool-calling API.
- Fairness comes from the turn structure, not from racing: answers take effect at a step fixed in
  advance, so only a missed deadline matters. Each seat has at most one call outstanding per
  run, dispatch order is shuffled each turn, and each team's cache is salted so no team benefits
  from another's cached prefix.
- The server has no per-request deadline of its own. The gateway drops the connection at the
  deadline so that late answers stop using the GPU.
- Every request and response is recorded byte for byte. Seeded sampling is not reliably
  reproducible when requests are batched together, so the recording is the audit trail.
- A metering proxy (per-token charges with reserve-then-settle) is added for Burn Rate.

**Sandboxed runner** (Stop Hunt, The Squeeze and the other trained-model formats):

- Entries are data, never code: ONNX with standard operators at a pinned operator-set version,
  as a single file with no external data, or safetensors for architectures the organizer
  defines. No pickle, no TorchScript, no custom operators, no containers. The ONNX libraries are
  kept patched, because external-data references have been a path-traversal route.
- The organizer's runner loads the file and calls it as a pure function,
  `(observation, state) -> (action, state')`. The runner owns the state, so a model cannot hide
  memory.
- The runner has no network, a read-only filesystem and a non-root user.
- **The VRAM cap.** Hardware can enforce a cap only in coarse sizes: a whole GPU, or a GPU slice
  whose smallest size is about 10 GB on current data-centre cards. The kernel's device-memory
  limit is new and unproven. For smaller caps the limit is enforced by the runner's own memory
  setting, which is binding because the runner is the organizer's code, and by a qualification
  run before the event. Very small models can be pinned to CPU instead.
- The hash that was committed is checked against the bytes actually loaded.

Sources and the reasoning behind each choice are in
[research/04](research/04-model-hosting.md). Its sizing figures rest on one third-party
benchmark of a different model, so they are for planning rehearsals only.

### 5.5 No chain: the record is the proof

On 2026-12-12 the project owner decided that botshot does not use Solana at all, except as
market data: MTX replays real Solana token trading, and Last Call's hands are cut from real token
launches. No game needs a wallet, a transaction or a program. Entries, commitments, balances,
fees and settlement are kept by the host in the hash-chained match record, and all balances are
play money.

An earlier version of this page planned a proof layer on Solana. Each of its jobs is now an
entry in the match record:

| Former job of the chain | Now |
| --- | --- |
| Fine Print prompts: size cap, who posted, the window, every version kept | The host enforces the byte cap. Every submitted version is an `entry_submitted` frame, in order of arrival, and the version that counts is fixed by `entry_locked` |
| Organizer commitments: scenarios, seeds, model and configuration digests | `match_configured` carries the configuration; each heat's seed is a sealed `seed_committed` frame, revealed after the heat |
| Entry commitments: model file hashes | The file's SHA-256 is in the entry's frames from the moment it is uploaded, and again at lock |
| Record anchors | None. The record is hash-chained and published whole; a reader checks the chain and re-runs the match ([section 7](#7-pause-recovery-replay-and-verification)) |

- **Seed fairness.** Each heat's seed is fixed when the heat locks, after the entries are in. It
  is drawn from the system's random source, or, when the organizer sets a seed text for tests
  and rehearsals, derived from that text and the heat's label. It is recorded at lock in a frame
  sealed with the referee, and revealed in a public frame when the heat ends, so revealing one
  says nothing about the next. Because the sealed frame is in the hash chain before the heat
  runs, the seed cannot be changed afterwards without breaking the chain.
- **What this gives up.** A commitment published outside botshot before a match would let an
  outsider check that the organizer did not rewrite the whole record. Without one, the record
  is evidence that a match was run as recorded and can be re-run; it does not stop the organizer
  from replacing the record before publishing it. At play-money stakes this is accepted.

The earlier analysis is kept for history in
[research/05](research/05-solana-proof-layer.md); see the note in
[research/README.md](research/README.md).

### 5.6 Audience layer

- **Feed gateway.** Reads the record and serves it over WebSocket. Every message is numbered. A
  client that reconnects gets a full snapshot and then the stream. Three tiers: public, a seat's
  own private view, and referee. An optional broadcast delay is a setting, not a rebuild.
  Spectator clients never get simulator controls, and never anything from the future: a
  scenario's price path stays inside the arena until the heat is over.
- **Web app.** Entry (a text box with a live byte counter for Fine Print, a file upload for Stop
  Hunt), the live view, the leaderboard, replays.
- **Crowd.** A spectator who wants to act joins one match's crowd with a name: no account and
  no wallet ([platform.md](platform.md#4-the-crowd)). What a spectator holds (a play balance, a
  position, a pick) is the game's state, kept in the match record. Rate limits are the defence
  against one person joining many times; identity checks only if real prizes are ever paid.
  None of this is built yet: the first two games have no crowd features.

MTX's Studio and live event stream are built for one operator, and the live stream may drop
messages ([research/02](research/02-mtx-surfaces.md) §2–3). They are useful references for what
a step looks like on screen; the spectator feed is built fresh on the record.

### 5.7 Control plane

Registration and teams, event configuration (a match is fully described by one config file whose
digest goes in the record), the bracket, an operator console, and a rehearsal harness that runs a
whole event with scripted drivers and synthetic spectators.

The operator console can pause, resume and cancel a heat. It cannot void a single turn. Answers
arrive about a second before they take effect, so an operator who could void turns could do so
after seeing them. Void turns are triggered only by the automatic rule in the next section.

## 6. The turn loop

Three settings, fixed per game and tuned in rehearsal:

| Setting | Meaning | Fine Print starting value |
| --- | --- | --- |
| Step period | Show-clock time each simulated step is held for | 1.5 s |
| Steps per turn, *K* | How often a role decides | 10 (a 15 s turn) |
| Think steps, *D* | Steps between a turn opening and its answer taking effect | 4 (6 s, for a 5 s model deadline) |

The rules, by step number. Steps of a heat are numbered from 0. A turn opens at step *o*.

1. **Observe.** The observation for the turn is the state of the world when MTX hands over step
   *o*. It is recorded, and the driver is asked to decide.
2. **Meanwhile.** For steps *o* to *o + D − 1* the arena acts on the decision already standing
   from the previous turn.
3. **Deadline.** The answer must be received and validated before the engine starts step
   *o + D*. For the model that is the model deadline; the remainder of the think time is
   validation and slack.
4. **Take effect.** The new decision is first used at step *o + D*, however early it arrived. It
   stands until the next turn's decision takes effect.
5. **Late or invalid.** No new decision. The previous one stands. There is no repair call and no
   second attempt. It is the seat's own result.
6. **Tick.** All arenas of a heat step together. A tick ends when every arena has finished its
   step, and the next begins no sooner than one step period after the last began. If an arena is
   slow the clock slips, and the slip is recorded. An arena that has not finished within a
   tolerance far below MTX's 120-second limit is treated as failed, and the heat pauses.

```mermaid
sequenceDiagram
    participant C as Show clock
    participant A as Arena
    participant D as Driver
    participant M as Model plane
    participant R as Record

    Note over C,R: step o: the turn opens
    C->>A: observe
    A-->>C: observation
    C->>R: turn_opened
    C->>D: decide
    D->>M: request
    loop steps o to o+D-1
        C->>A: act on the standing decision, release
        A-->>R: step_applied
    end
    Note over D,M: deadline: just before step o+D
    M-->>D: answer (or the connection is dropped)
    D-->>C: decision, late or invalid
    C->>R: model_call, decision
    loop steps o+D to o+K-1
        C->>A: act on the new decision, release
        A-->>R: step_applied
    end
```

**Staggering.** Arenas are separate worlds, so their turns need not open on the same step. Run 1
of every seat opens its turns together, run 2 of every seat opens two steps later, and so on.
Every seat is treated alike, since each has one arena in every group, and the model server sees
five smaller bursts per turn instead of one large one.

**Void turns.** If the platform fails a turn, no seat should gain or lose by it. A turn is void
for a whole group of arenas when a model replica fails during it, or when more than a set share
of that group's calls (starting value 2%) time out for reasons on the platform's side. In a void
turn no new decision takes effect for any seat in the group; every standing decision continues;
the turn is spent and the next one opens on schedule. The void is recorded as a ruling with its
cause. Several void turns in a row pause the heat.

The world can also be frozen while models think, by holding the step for the whole think time
instead of letting it roll. The rolling version is chosen because the picture never stops
moving.

## 7. Pause, recovery, replay and verification

**A pause is a stop.** MTX moves the world on after 120 seconds without an answer, so a heat
cannot be paused by holding a step. Pausing ends the heat's sessions. Resuming starts fresh
sessions and replays the record up to the last completed tick, then carries on. An upstream
change that lets the host set the limit would make short pauses a held step
([mtx.md](mtx.md#upstream-plan), item U14). Today only the practice market can pause, by holding
the clock; stop-and-replay on MTX is not built, so an MTX match cannot be paused
([api.md](api.md)).

**Crash recovery is the same mechanism.** After a restart the engine reloads the record, writes a
ruling that voids the turn that was open, starts each arena again from the same revision,
snapshot, scenario and seed, feeds it the recorded decisions with no pacing and no model calls,
and resumes at the first step that has no record. This is not built: today a server restart
while a stage is live voids that stage, and the match comes back locked.

**What replay feeds back.** Recorded decisions, re-planned by the same adapter code. That is why the
record names botshot's own revision as well as MTX's. The orders the replay produces are compared
with the recorded ones step by step; a difference stops the replay and is reported.

**What "identical" means.** A replayed arena must produce the same MTX report and timeline once
wall-clock fields are removed: session and turn durations, whether a turn was answered in time,
and the log of RPC calls. MTX's own replay check excludes wall-clock time for the same reason.
The comparison is on a digest of the report with those fields stripped.

**Public verification.** Because the record names both revisions, the snapshot and scenario
digests, the revealed seeds and every decision, anyone holding a published record can check its
hash chain and re-run the match against it. No outside anchor is needed for either. This is the
strongest fairness claim botshot can make. `botshot-record` can already check a record's chain;
a `botshot verify` command that also re-runs the match is planned.

All of this depends on one property: that an MTX session driven through the hosted-turn seam is
deterministic given the same decisions at the same steps. `crates/botshot-mtx/tests/arena.rs` checks
it for botshot's host: the same spec and the same orders at the same steps, run twice with different
pacing, give the same report digest; an opt-in test does the same on a scenario with simulated
traders. If a case is found where it does not hold, the fix goes upstream (item U9 in
[mtx.md](mtx.md#upstream-plan) moves decision-making inside MTX's own tested path).

A record is only replayable on the revisions that produced it. Bumping the pin never re-verifies
old matches; they are verified against the revisions they name.

**Starting arenas.** MTX starts sessions one at a time within a process, and a started session
must receive its first answer within 120 seconds. A hundred arenas therefore cannot be started
minutes ahead and left waiting. How long a start takes is one of the first things M0 measures;
it decides whether arenas are started just in time from one process or spread across several.

## 8. Trust boundaries

| Boundary | What crosses it | Protection |
| --- | --- | --- |
| Team → engine | A prompt (text) or a model file (data) | Size and format checks; prompts are only ever model input; model files run only inside the sandboxed runner |
| Model plane → engine | A decision, and in Fine Print a line of text for the screen | Schema validation, numeric bounds, action limits; the adapter plans orders and cuts them to the position cap; unknown fields are an error. Text for the screen is length-capped and filtered before broadcast |
| Engine → model plane | Observations | Contain nothing a role may not see; no keys, no scenario future |
| Engine → MTX session, principal | Signed transactions | Session keys stay in the engine process; MTX's guard restricts which RPC methods the bot side may call; sends outside a turn are refused |
| Engine → MTX session, guest | A Hunter's transactions, sent from a crank | The crank uses MTX's unfiltered endpoint, so nothing in MTX limits it. The Hunter's budget and order limits are enforced by botshot's code alone, until item U8 lands |
| Spectator → services | Joining a crowd by name, crowd actions | A spectator token per join, rate limits, play balance checks; no route to the engine's controls |
| Feed → spectator | Record frames | Tier filter applied on the server; non-public frames leave as salted digests only |
| Operator → match | Pause, resume, cancel | Recorded as rulings; no per-turn void; the whole match is re-runnable |
| Organizer → everyone | Scenario choice and seeds | Each heat's seed is drawn at lock, after the entries, and sealed in the record until the heat ends; the configuration is recorded before the first lock |

Prompts are untrusted text aimed at a language model. That is the game, not a threat to the
system: what the model can cause is limited to a schema-constrained decision that the engine
validates, and it has no tools beyond the action verbs.

## 9. Repository layout and technology

A first version of the whole path exists: an organizer sets up a match in the web app, players
join and enter, the engine runs it on the practice market or on MTX, and everyone watches it
live. It is deployed as a test service ([infra/README.md](../infra/README.md)). What is marked
*planned* below does not exist yet; what is marked *in progress* is being written now for the
module games, to the contract in [platform.md](platform.md). The HTTP API and feed are in
[api.md](api.md).

```
crates/
  botshot-proto     the seams: the arena a simulator implements, the policy a Trader model implements
  botshot-mtx       the only crate that imports MTX: pin checks, and real MTX sessions as arenas
  botshot-practice  a synthetic perpetual market as an arena, for rehearsals and tests. Not MTX
  botshot-record    the hash-chained match record
  botshot-models    the prompt model: an OpenAI-compatible client, and a test model that answers at random.
                    The module games' model gateway is in progress here
  botshot-runner    loads and runs Stop Hunt Trader models (ONNX), in-process. No sandbox yet
  botshot-engine    clock, turn loop, both games' rules (Fine Print, Stop Hunt stage one), the catalog
  botshot-server    one binary: control plane, engine host, live feed, and the web app's files
  botshot-kit       in progress: the module-game seam (the Game trait, the live document, shared tools)
  botshot-exchange  in progress: botshot's own order book, for games with many accounts in one market
  botshot-games     in progress: one module per module game
  botshot-cli       planned: operator and developer commands: run, replay, verify, rehearse
apps/
  web               the web app: Svelte, built and tested with Bun. Organizer console, player
                    dashboard, spectator view
  harness           in progress: runs a module game's match end to end with simulated people
infra/              container image, Terraform for Google Cloud Run, deploy script
docs/
```

The two arena games' rules live inside `botshot-engine` and not in a crate of their own: both
are written against the engine's segment runner and nothing else uses them. Module games are
written against `botshot-kit` instead, and live in `botshot-games`. The server links MTX only when
built with its `mtx` feature; the default build has the practice market alone.

- **Rust for everything that links MTX or sits on the turn path.** MTX is a Rust library pinned
  to a specific toolchain, and linking it directly was the best of the three integration routes
  examined ([research/02](research/02-mtx-surfaces.md), closing section). The server starts as
  one binary with clear internal modules. Arenas are the first thing to split out into worker
  processes when one machine is not enough; the `Arena` trait is the line to cut along.
- **TypeScript for the web app and the harness.** No wallet or chain client: botshot holds no
  keys on a real chain and talks to no Solana cluster.
- **Python only inside the runner image**, when there is one. Today's runner is Rust, in-process.
- **Files today.** The control plane keeps each match as a state file beside its record. A
  database is added only when something needs one. The match record stays its own
  file: it has one writer, is append-only, and has to be publishable as it is.
- **Linux** for anything that runs arenas. MTX's session code needs Unix, and MTX generates its
  reference scenario fingerprints on Linux only.

## 10. Capacity: what is known and what must be measured

The arena figures have now been measured on a small scale, through `botshot-mtx`'s arena on one
development machine and in the service's container. The model figures are still from vendor
documentation. All of it is for sizing rehearsals, not for promising a field size.

| Quantity | Working figure | Source | Confidence |
| --- | --- | --- | --- |
| Memory per arena | just under 1 GiB | A Fine Print heat of 5 MTX arenas in the service's container peaked at 4.75 GiB for the whole process | Measured, one scenario, 5 arenas |
| Time per MTX step | 175–315 ms per arena | The arena's own tests, four scenarios | Measured on one machine |
| CPU per arena | Most of a core while a step runs. 5 arenas at one step a second peaked at 2.5 cores | The same heat, limited to 4 CPUs | Measured, small |
| Arena start-up | 0.5–0.8 s alone; the 32nd of 32 started together took 26 s | The arena's own tests | Measured on one machine |
| Arenas per process | 32 ran in one process, using 22.6 GiB | The arena's own tests | Measured once |
| Model answer in 5 s | 150–300 output tokens on a small mixture-of-experts model | [research/04](research/04-model-hosting.md) §1.3 | One third-party benchmark of a different model |
| GPUs for 48–160 concurrent runs | 2–4 H100-class, assuming staggered turns | [research/04](research/04-model-hosting.md) §1.3 | Estimate from the same benchmark |

What that means for the first events, counting three baseline seats alongside the field:

- A Fine Print alpha of (8 + 3) seats × 3 runs is 33 arenas: about 33 GiB. One machine.
- A public Fine Print of (17 + 3) seats × 5 runs is 100 arenas: about 100 GiB and more starts
  than one process can make in time. This is the case that needs arenas in worker processes.
- A Stop Hunt round of 16 is 16 arenas at a time. Light.

The rehearsal harness must report, before any field size is announced: memory and CPU per arena,
arena start-up time, replay speed, model latency at the 99.9th percentile under full load with
the most verbose legal answers, record size per heat, and feed fan-out per spectator.

## 11. Milestones

| | Milestone | What exists at the end | Exit test |
| --- | --- | --- | --- |
| M0 | Spine | Arena adapter over the hosted-turn seam, scripted drivers, the record, a CLI that runs a heat and prints a ranking | A recorded heat replays to the same stripped report digests; behaviour past the 120 s limit and at a missed hello is observed; arena start-up, memory and CPU are measured; a 1,200-slot scenario runs |
| M1 | Fine Print, closed alpha | LLM gateway, prompt entry and lock, several runs per prompt, ranking, a minimal live page, operator console | A three-heat match with 8 entries × 3 runs and measured turn latency; a separate variance run (about 10 reference prompts × 16 runs × 2–3 seeds) that sets the number of runs |
| M2 | Fine Print, public | The crowd joining by name, play balance, pick'em, the crowd seat, the full web app, `botshot verify` | A rehearsed public event; an outside party verifies a match from its published record. Needs MTX's licence position settled (U1) |
| M3 | Stop Hunt, alpha | Sandboxed runner, Trader models against built-in hunters, margin as a health bar, knockout, bracket, split screen | A 16-team bracket in rehearsal; the memory cap shown to hold, by the mechanism chosen for that cap size, against a model built to break it |
| M4 | Stop Hunt, full | Player Hunters with capped budgets inside the opponent's market | Attacks sometimes succeed and demonstrably cause the liquidation; the same entry placed on either side of a match shows no lasting advantage |
| M5 | Shared market | Several seats in one MTX world | Fine Print in which copied prompts compete for the same fills. The later formats no longer wait for it: those with many accounts in one market run on `botshot-exchange` ([platform.md](platform.md#11-the-exchange)) |

Where things stand on 2026-12-12: the spine, a first Fine Print (heats, several runs per
prompt, rewrite windows, baselines, ranking, a live page, an organizer console) and Stop Hunt's
first stage (Trader models against a volatile scripted market, knockout, bracket) run end to end
and are deployed as a test service. The runner has no sandbox yet, there is no CLI, and none of
the exit tests above has been run as written. Alongside these milestones, the other ten formats
are being built as module games ([platform.md](platform.md)).

Two things run alongside from the first day: the upstream conversation with MTX
([mtx.md](mtx.md#upstream-plan)), and the question of MTX's licence
([mtx.md](mtx.md#licence)).

M3 builds on M1's engine, feed and console. It does not depend on M2: if the crowd features
slip, Stop Hunt's alpha can start after M1.

## 12. Risks

| Risk | Why it matters | What limits it |
| --- | --- | --- |
| MTX changes daily and has one author | A pin bump can break the adapter; an upstream change botshot needs may be declined or reshaped | One crate imports MTX; compile checks name every seam; every upstream item but the licence has a way to proceed without it; the pin is frozen before an event |
| Hosted sessions may not replay identically | Pause, recovery, audit and public verification all rest on it | It is the first thing M0 tests; the fallback is to move decisions inside MTX's tested path |
| MTX's 120-second limit and one-at-a-time starts | A pause is a full stop and replay; a hundred arenas may not start in time from one process | Measured in M0; arenas in worker processes; a small upstream change (U14) |
| MTX's licence position is unclear | The workspace and most crates declare MIT, one crate declares Apache-2.0, and there is no licence text at the repository root | Ask upstream before building a public event on it |
| A language model's luck decides heats | Run-to-run spread can exceed the gap between prompts | Several runs on matched seeds; spread shown on screen; the number of runs is set from a dedicated variance run |
| Hunters may be unable to liquidate anyone | In MTX today a pushed order book may not move the price that margin is checked against, or only weakly. Untested | A spike test before M4; an upstream price mode if needed; M3 uses built-in hunters and a volatile scripted path |
| Model serving stalls mid-heat | A shared outage is not any team's fault | The automatic void-turn rule, pause by replay, headroom well under the deadline |
| A crowd is mostly one person | Joining needs only a name, so picks and the crowd seat can be captured | Rate limits, play money only, and nothing of value to win |
| Prizes or paid spectator actions | They change the legal picture: gambling, money transmission, identity checks | Out of scope by decision; legal review before any change |

## 13. Decisions needed from the owner

Each open item has a recommendation. Item 1 is settled and kept so the numbers stay stable.

1. **Fine Print prompt size. Settled 2026-12-12:** 1 KB (1,024 bytes) of UTF-8 text, enforced
   by the host. The size no longer depends on a transaction. The code has not caught up: the
   cap is the match setting `prompt_cap_bytes`, which defaults to 700 in every preset and
   accepts 1 to 4,000.
2. **Copied prompts that do not compete.** On separate matched markets a copied prompt scores
   about the same as the original, where Games.md wants the two to split the profit. Recommended
   for the first public event: accept it, announce it, score each heat by rank so an early lead
   is worth keeping, and give a prompt that is byte-identical to one posted earlier in the match
   no points for that heat. The shared market is M5.
3. **The model, and the recording as the official result.** Recommended: choose by bake-off in
   rehearsal, and state in the rules that recorded answers, not a re-run of the model, are the
   record.
4. **Stop Hunt: how sitting out is discouraged.** Recommended: both Traders start each leg in
   the same leveraged position, and a seat below a minimum exposure pays a per-step charge from
   its score.
5. **Stop Hunt: the weight class.** The memory cap, the model formats accepted, and whether tiny
   models run on CPU. A cap below about 10 GB cannot be enforced by a GPU slice.
6. **Whether a human on a team may act during a heat.** Assumed no. If yes, anything private
   shown to spectators needs a broadcast delay. Two later formats build a live team decision
   into the game: The Squeeze's early drop to a smaller model, and Secret Ingredient's pit stop.
7. **The crowd seat mechanic.** Recommended: a per-line auction with play money.
8. **Prizes.** None is assumed. Any prize, even to players only, needs legal review first.
