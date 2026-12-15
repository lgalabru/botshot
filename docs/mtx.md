# MTX: the dependency and the upstream plan

[MTX](https://github.com/lgalabru/machine-trading) (machine-trading) simulates Solana markets and
runs trading strategies in them. botshot uses it as the market engine for every game that trades.

This page covers how botshot depends on it, what it does today, what it does not do, and the
changes botshot will propose upstream. File and line references are to MTX at the pinned
revision. The evidence behind each claim is in [research/01](research/01-mtx-engine.md) (engine
internals), [research/02](research/02-mtx-surfaces.md) (tools and operations) and
[research/03](research/03-game-gap-matrix.md) (game-by-game gaps). The claims on this page were
then checked a second time against the source by an independent reader. Most of them still rest
on reading MTX's code. What botshot has since built and run against MTX is in
[What botshot runs on MTX today](#what-botshot-runs-on-mtx-today).

## The relationship

- **Pinned, not forked.** botshot builds against one MTX git revision. A git dependency is the
  only route: two of the four crates botshot uses (`mtx-grader`, `mtx-runtime`) are marked
  `publish = false`.
- **Engine changes go upstream.** When a game needs something the engine lacks, botshot opens an
  issue on MTX, agrees the shape, and sends a pull request. MTX has no contribution guide; its
  README says an issue "may be more useful than starting a pull request, especially for larger
  changes".
- **Never a long-lived divergence.** While an upstream pull request is in review, botshot may pin
  to that pull request's head commit. It returns to a `main` revision as soon as the change
  merges. If upstream declines a change, botshot uses the fallback listed for it below.
- **MTX is already thinking along these lines.** Its own note on competitions,
  [RFD 0005](https://github.com/lgalabru/machine-trading/blob/0bb8bda52a73009b8454e3e61f66677672a8d116/docs/rfd/0005-competition-formats.md)
  (state: discussion), tentatively keeps simulation, admission, accounting and replay in MTX and
  leaves registration, audience and private models outside. It lists that split under its open
  questions. That RFD is the place to raise the larger items below.

A note on the pull request this project started from.
[PR #171](https://github.com/lgalabru/machine-trading/pull/171) added thirteen design notes under
`docs/botshot/`, one per game plus shared rules, and merged on 2026-12-04. A documentation
reorganisation the next day removed them from `main` and condensed them into RFD 0005. The
originals are still readable
[at the merge commit](https://github.com/lgalabru/machine-trading/tree/32fd77710035deee234c65c59f33c86ef97d86a8/docs/botshot).
They describe possible work, not features, and several of their statements about MTX's code are
now out of date ([research/03](research/03-game-gap-matrix.md) §5b). Other pages here call them
"MTX's game notes".

## The pin

| | |
| --- | --- |
| Revision | `e49060878fb1abf13fdd027c593a221bbf91208c` (`main`, 2026-12-15) |
| Crates used | `mtx-core`, `mtx-kit`, `mtx-runtime`, `mtx-grader`. All four must move together |
| Toolchain | Rust 1.97.1, edition 2024, resolver 3. `rust-toolchain.toml` here must match MTX's |
| Platform | Linux. MTX's session code needs Unix, and its reference scenario fingerprints are generated on Linux only |
| Weight | 1,171 packages in botshot's lockfile (MTX's own has 1,276), including Surfpool (pinned by git revision), Agave 4.3 and wasmtime. A first build takes a few minutes and several GB of disk |

What has been checked from this repository, with `cargo test -p botshot-mtx`:

- The four crates compile from outside the MTX workspace at the pinned revision.
- The manifest and the lockfile agree on the revision (`tests/pin.rs`).
- The seams this design relies on are public and have the expected shape: a `TurnHost` can be
  implemented outside MTX, `SessionOptions` accepts one together with the `trusted` flag, the
  bot side of the turn protocol and the kit's trader are reachable, and the session report
  exposes its step-by-step timeline and forced closes (`tests/seams.rs`).

No MTX session has been run from this repository yet. That is milestone M0.

### Bumping the pin

1. Change `rev` for all four crates in the root `Cargo.toml`, and `MTX_REV` in
   `crates/botshot-mtx/src/lib.rs`.
2. Set `rust-toolchain.toml` to whatever MTX's `rust-toolchain` file says at the new revision.
3. Replace `Cargo.lock` with MTX's own lockfile from the new revision, then run `cargo check`.
   Cargo keeps the versions MTX tested with and drops the packages botshot does not use.
   Resolving from scratch would pick newer versions of Solana crates that MTX has not run
   against.
4. Run `cargo test -p botshot-mtx`. A failure in `tests/seams.rs` names the seam that moved.
5. Read MTX's commits between the two revisions for changes to the turn protocol, the scenario
   format, the kit's planner and the session report.
6. Once it exists, run the replay conformance suite. Records made on the old revision are not
   expected to replay on the new one; they stay verifiable against the revision they name.

Bump on purpose, for instance when an upstream change botshot needs has merged. Freeze the pin a
few weeks before an event.

## What MTX provides today

| Capability | State at the pin | Where |
| --- | --- | --- |
| A market world: real Solana programs on an offline copy of mainnet state | Works | Surfpool; `crates/grader/src/snapshot.rs` |
| Perpetual futures with real margin (Phoenix) | Works; an optional keeper liquidates | `crates/grader/src/perp.rs`, `keeper.rs` |
| Spot order books, pools, lending | Work, with venue-specific limits | [research/01](research/01-mtx-engine.md) §7 |
| Price behaviour: scripted waypoints or a calibrated model with regimes and jumps | Works | `crates/grader/src/scenario.rs` |
| A library of simulated traders: noise, informed, spoofers, icebergs, stop hunters, front-runners and more | Works in perp sessions, on the primary market only. Plain takers and competing makers run on every market | `crates/grader/src/actors/` |
| Price impact from trading (`impact`) | Optional; refused together with several markets, market making, the transaction layer and some other features | `crates/grader/src/impact.rs` |
| One strategy per session, stepped in lockstep (a step is normally two slots) | Works | `crates/grader/src/session.rs:632` |
| Strategies as sandboxed Wasm components with fuel and memory limits | Works; limits are compile-time constants | `crates/runtime/src/host.rs:97-107` |
| Turns played by an outside host | Works; this is botshot's entry point | `crates/grader/src/session.rs:147-158` |
| A mandate: position and loss limits, and an optional drawdown stop-out | Works; the stop-out applies only if the scenario sets one | [research/01](research/01-mtx-engine.md) §9 |
| A session that starts already holding a position | Works | `crates/grader/src/perp.rs:244-265` |
| A report per session, with a step-by-step timeline | Works; available when the session ends; the timeline is not serialised with the report | `SessionReport`, `Timeline` |
| Determinism: the same inputs give the same report, wall-clock time aside | Tested by re-running, for Wasm strategies and trusted process bots | `crates/grader/src/replay.rs` |
| Several sessions in one process | MTX's own grader runs up to 32 at once; starts are serialised | `crates/grader/src/grade.rs:1600`, `snapshot.rs:209-213` |

## What MTX does not do

These are the limits a live multiplayer competition runs into. None is a criticism; MTX was built
to benchmark one strategy at a time.

- **One entrant per world.** There is no shared market with several competitors' accounts in it.
- **No outside clock.** The session loop runs to completion as fast as it can. Pacing is possible
  only by holding a turn open, and for no more than 120 seconds.
- **No live results.** Reports, forced closes and records are assembled when the session ends.
- **No replay of recorded decisions.** MTX tests determinism by running the same strategy again.
  It has no notion of feeding back saved answers.
- **No model calls.** Wasm strategies have no network. MTX's agent tooling drives coding
  assistants that write strategies; it does not call a model during trading.
- **No mid-session events.** No news, halts or listings, and no way for a referee to settle a
  contract at a chosen value. The simulator's special controls are locked before the bot starts.
- **Built-in traders are privileged.** They are handed the scripted future price and a fair
  value each step. A player-controlled actor must get neither, and today the cast is assembled
  from a closed list.
- **Competition scoring is not there.** The benchmark score is anchored to reference strategies.
  A competition needs its own ranking over the session reports.
- **The spectator surfaces are built for one operator**, and the live event stream may drop
  messages.

## The hosted-turn seam

This is how botshot drives MTX with no change to it.

A session is normally given a strategy to load. It can instead be given a `TurnHost`
(`crates/grader/src/session.rs:147-158`):

```rust
pub trait TurnHost: Send + Sync {
    fn connect(&self, env: &BotEnv, vars: &[(String, String)]) -> std::io::Result<UnixStream>;
}
```

With a host set, MTX loads no component and starts no process. It moves the world, then speaks
its turn protocol (`mtx-turn-1`, `crates/core/src/turns.rs`) over the stream the host returned:
one message per step, after which it waits for the host to answer "done".

botshot's adapter implements the host inside its own process:

1. `connect` creates a socket pair, returns one end to MTX at once, and hands the other to a
   thread.
2. The thread answers MTX's hello, then reads each step with `Turns::next`, builds the market
   view, and passes it to the match engine as an observation.
3. When the engine supplies orders, the thread plans them with the kit's planner
   (`plan_sheet_with`), then signs and sends them with the kit's `Trader`.
4. The thread answers "done" when the engine releases the step. That is the pacing.

Facts that shape the adapter, all read in MTX's code:

- **Time allowed per turn.** With `trusted: true`, MTX waits up to 120 seconds for each turn and
  there is no session budget. Without it the limits are 5 seconds per turn and an average of
  500 ms per step, which is too tight to pace a show. The 120 seconds is a private constant.
- **Past the limit, the world moves on.** The turn is counted as overrun, the step is recorded
  as unanswered, and a late "done" is ignored. Sends that arrive while the world is moving are
  refused and counted. A heat therefore cannot be paused by holding a step
  ([architecture](architecture.md#7-pause-recovery-replay-and-verification)).
- **The hello has a deadline too.** If the host does not answer MTX's hello in time (120 seconds
  when trusted, 10 otherwise), the session silently falls back to an older mode: no step
  messages, half a second per step, sends open throughout, and only a log line to show for it.
  `connect` is called on MTX's own task, so it must return immediately; the hello is answered on
  the host's thread, never inside `connect`.
- **If the host closes the stream**, every remaining turn fails at once and the session runs to
  its end without error.
- **Who signs.** The hosting process. MTX writes the session keypair to a file for it. Model
  workers are never given the file or the session's RPC address.
- **What MTX no longer enforces.** In hosted mode MTX does not plan or cut orders. What remains
  on the bot's endpoint is the guard (an allowlist of RPC methods) and turn gating.
- **What the planner enforces.** `plan_sheet_with` cuts each order to one position cap, the
  `cap` field of the market view it is given, counting the current position and resting orders.
  It does not check loss limits, price bounds or other mandate rules. The adapter must build
  that market view the way the kit does: the cap from the session's settings, the position from
  the trader, and resting-order totals carried from step to step.
- **The audit is not part of running a session.** The check of a finished session against its
  mandate, and the checks for refused calls and for ending liquidatable, live in MTX's grading
  code (`crates/grader/src/grade.rs`). A caller of `session::run` gets none of them and must run
  `report.mandate.audit(&report.observed())` and the other two checks itself.
- **The stop-out is opt-in.** MTX closes a position on drawdown only if the scenario sets a
  stop-out. When it fires, the forced close can take several steps, the session ends when the
  account is flat, and the host is sent "end" early.
- **The order sheet has no memory.** An empty sheet leaves resting orders on the book. A
  position target is worked toward only on steps where it is sent; with default settings it may
  be reached in one step, and with pacing settings it takes several. A quote first cancels
  every resting order, so quotes must not be re-sent unless they changed.
- **What the host gives up.** MTX's per-step observer callback fires only for Wasm components,
  so botshot reads live account figures itself and takes the official ones from the report's
  timeline when the session ends. The timeline is skipped when MTX serialises a report, so
  botshot saves it. Its turn-duration and answered-in-time fields are wall-clock values.
- **Venue coverage.** The kit's `Trader` covers one Phoenix perpetual market.
- **Copying.** The kit's own loop that builds the market view (`crates/kit/src/run.rs:90-217`)
  is private. The helpers it calls are public, so the adapter reproduces about sixty lines of
  glue until U2 lands.
- **Threads.** The kit's trader uses a blocking RPC client, and MTX's session makes blocking
  calls. A multi-threaded runtime is required, and a thread per arena is advisable.
- **Errors.** Failures before the bot starts, and crank failures, come back as a set-up error.
  MTX's grader retries those; botshot has to decide when to.

The sketch this is based on is in [research/01](research/01-mtx-engine.md) (follow-up Q1). It was
not compiled there; `tests/seams.rs` has since confirmed that the types and paths it uses exist.

## What botshot runs on MTX today

`crates/botshot-mtx/src/arena` plays real MTX sessions through the hosted-turn seam and offers
them to the match engine as the `mtx` market. A server built with the `mtx` feature runs Fine
Print on it: one MTX session per run of every seat.

| | |
| --- | --- |
| Scenarios | Four of MTX's own: three SPCX practice scenarios (5, 10 and 60 steps) and the NVDA flash-crash practice session (328 steps). Each was played to the end through the adapter |
| Orders | A target position or a two-sided quote per step, planned and signed with MTX's kit |
| The seed | Becomes MTX's session secret. It changes the simulated traders' draws, not the scripted price path |
| Checked | What the adapter reports at each step equals MTX's own step record for the same session |
| Data | MTX's snapshots and scenario files are read at run time from a checkout of the pinned revision (`BOTSHOT_MTX_ROOT`, or cargo's own checkout). None is copied into this repository: MTX has no licence file |

What it cannot do yet, and why:

- **Any length but the scenario's own.** A scenario is a script of slots. A Fine Print heat on
  MTX must be exactly as long as its scenario.
- **Stop Hunt.** These scenarios run no liquidation keeper, so nothing knocks an account out,
  and the adapter does not start a session already holding a position (botshot states the
  position as leverage at the first mark, which is not known until the world starts).
- **Pause.** A held turn is skipped by MTX after 120 seconds, so a pause has to stop and replay.
  Not built.
- **A second trader in the same world.** One trader per session (U8, U10).
- **Fills at the very last step.** They land in a slot that never closes while the adapter can
  read it, so they are not counted.

Measured through the adapter, on one development machine unless noted:

| | |
| --- | --- |
| Starting a session | 0.5 to 0.8 s alone. Starts are serialised: the 32nd of 32 started together took 26 s |
| One step | 175 to 315 ms |
| Memory | Just under 1 GiB per session: 5 at once peaked at 4.75 GiB in the service's container; 32 at once used 22.6 GiB |
| A turn held past 120 s | MTX skips the turn and the session carries on |
| A hello left unanswered past 120 s | MTX runs the session without turns; the adapter reports the arena as failed |

Not tested: what the adapter reports when Phoenix marks an account liquidatable.

## Upstream plan

The numbers are labels, not an order. U1–U4 and U14 are small and are raised first. Every item
but U1 has a way to proceed without it.

| # | Change | Needed for | Size | Without it |
| --- | --- | --- | --- | --- |
| U1 | A licence file at the repository root | Any public event (M2) | Trivial | None. A public event waits for an answer |
| U2 | Make the kit's session loop public | The arena adapter (M0) | Small | Reproduce about sixty lines of glue and re-check them at every pin bump |
| U3 | Step records for hosted sessions as they happen | Live scores (M1) | Small | Read account figures through the session's RPC each step; take official numbers from the timeline at the end |
| U4 | One definition of how long a slot is | Clock mapping | Small | Treat simulated seconds as approximate |
| U5 | Margin in the step record | Stop Hunt health bar (M3) | Small | Read Phoenix's margin view through the guard each turn |
| U6 | Liquidation can end the session | Stop Hunt knockout (M3) | Small | Detect the liquidation from botshot's own margin reads, close the turn stream, and confirm against the report afterwards |
| U7 | A price mode in which the order book leads | Player Hunters (M4) | Medium; test first | Built-in hunters and a volatile scripted path only |
| U8 | Host-supplied actors with a redacted view | Player Hunters (M4), Pick-Off | Medium | Borrow an idle built-in actor's wallet and drive it from a crank |
| U9 | A host-side decision seam inside MTX | Every hosted game, long term | Medium; discuss first | The hosted-turn seam above |
| U10 | Several seats in one world | Fine Print with competing prompts (M5), The Squeeze, The Desk, Table Stakes | Large; RFD | Separate matched markets |
| U11 | Resource limits as session settings | The Squeeze and Secret Ingredient in Wasm form | Small | GPU models run in botshot's runner, where the cap is botshot's |
| U12 | Mid-session scenario events | The Desk, Burn Rate | Medium | Script what can be scripted as price waypoints |
| U13 | Settle a contract at a host-supplied value | Earnings Call, Table Stakes | Medium | Script the price to converge on the true value at the reveal |
| U14 | A host-set turn limit, and a clean cancel | Pause and "cancel heat" (M1) | Small | A pause ends the sessions and resumes by replay; a cancel closes the turn stream and lets the session run out |

### U1. Licence file

See [Licence](#licence).

### U2. Public session loop in the kit

**Why.** A host has to build the same `Market` view a native bot gets. The code that does it is
private.

**Smallest change.** Expose the loop in `crates/kit/src/run.rs:90` as something like
`pub async fn session_over(turns: Turns, env: BotEnv, strategy: impl Strategy)`, or expose the
function that builds the `Market` (`:165-196`).

### U3. Step records for hosted sessions

**Why.** A live scoreboard should show MTX's own accounting, not a second calculation. Today
`StepObserver::step` fires only when the desk runs a Wasm component, and the `StepRecord`s
(`crates/grader/src/session.rs:419-470`) reach the caller only inside the final report.

**Smallest change.** A callback on `SessionOptions`, called with each `StepRecord` after the
account is measured, for every kind of session.

### U4. Slot length

**Why.** A slot is 0.25 s in `crates/grader/src/scenario.rs:477` and `snapshot.rs:42`, and 0.4 s
in `crates/grader/src/actors/library.rs:85`. botshot maps simulated time to show time and would
like one answer.

**Smallest change.** One constant, or one scenario field, read by all three.

### U5. Margin in the step record

**Why.** In Stop Hunt, margin is the health bar. `StepRecord` has no margin field, and the
keeper's own margin read is private to the crate.

**Smallest change.** Add `margin: Option<MarginRecord { equity_usd, maintenance_usd, ratio,
liquidatable }>` to `StepRecord`, filled in `PerpAccount::step`
(`crates/grader/src/perp.rs:2083-2147`) with one more margin view per step, and skipped when
absent so old reports still parse. Optionally also a `margin_ratio` entry in the strategy's
market statistics, which needs no interface version change.

**Without it.** The same Phoenix view (`view_margin_for_trader`) is a simulated transaction,
which the guard allows, so the adapter can read it each turn.

### U6. Knockout

**Why.** In Stop Hunt a liquidation ends the leg. In MTX today the keeper liquidates and the
session carries on; it may liquidate the same account again. The only early exit is the
drawdown stop-out, and a crank has no way to end a session (`CrankOutcome` is `Done` or
`Refused`, `crates/grader/src/crank.rs:47-51`). Forced closes reach the caller only in the
final report.

**Smallest change.** A `knockout` flag on the liquidator settings; a
`CrankOutcome::EndSession(reason)` variant; the keeper returns it after its first liquidation
when the flag is set; the session loop handles it where it calls the cranks
(`crates/grader/src/session.rs:1195-1206`) the same way it handles the stop-out. As a side
benefit a host-supplied crank could then end a session, which gives a referee a clean stop.

**Without it.** botshot detects the liquidation itself, from the margin view and the position
it already reads each step, and closes the turn stream. Afterwards it confirms the knockout
against the report, which records each stretch of liquidations as a forced close with the step
it began at and the account value before and after.

### U7. Order book leads the price

**Why.** A Hunter attacks with order flow. In MTX today that flow may not be able to liquidate
anyone:

- Without `impact`, each scripted price waypoint re-centres the market makers and erases any
  push.
- With `impact`, the book keeps the push, but the oracle stays on the script. Liquidation is
  decided on Phoenix's mark price, which blends in the book through a weighting that a scenario
  can set.
- The built-in `stop_hunters` actor pushes price through round numbers and trades back. It does
  not target accounts.

**Test first.** Whether Phoenix's liquidation check reacts enough to a pushed book is
*unverified*. A spike with a flat path, `impact` on, a high book weight in the mark settings and
dense waypoints answers it, and decides whether U7 is needed.

**Smallest change, if needed.** A scenario option, for example `price: "book"`, under which each
step writes the oracle (or recomputes the mark) from the current book mid, optionally tethered to
the scripted index, and which is allowed together with `impact`
(`crates/grader/src/impact.rs`, `phoenix.rs:183-240`, `scenario.rs:815-841`).

### U8. Host-supplied actors

**Why.** A player's Hunter is a trader inside the opponent's world. MTX builds its cast from a
closed list (`crates/grader/src/perp.rs:273-686`); wallets are funded before the simulator's
special controls are locked, and actors are built after. What an actor is handed includes the
whole scripted price path and, each step, the fair value. A player-controlled actor must see
neither.

**Smallest change.** `SessionOptions.actors`: a list of wallets to fund alongside the built-in
ones, plus a build function that receives a redacted setting with no path and no fair value. An
`extra` section in the actors report, so their fills are attributed. A say in whether the
actor's orders land before or after the bot's turn.

**Without it.** Declare a built-in `stop_hunters` entry whose active window never opens. That
yields a funded wallet. The host derives the same key with
`SessionKeyring::keypair("stop-hunter", 0)` and trades from it in a crank passed through
`SessionOptions.cranks`. Nothing in the code prevents this, but it has not been run, and it has
costs:

- A crank runs at a fixed point in each step, before the bot's turn. The Hunter's orders always
  land first; the order cannot be reversed.
- A crank uses MTX's unfiltered endpoint. Nothing in MTX limits what it sends, so the Hunter's
  budget is enforced by botshot's code alone.
- A crank that returns an error aborts the whole session.
- The Hunter's fills are reported under the built-in actor's name.

### U9. A decision seam inside MTX

**Why.** The hosted-turn seam works today, but it moves things out of MTX that MTX does well:
planning and cutting orders against the whole mandate, signing, and the code path whose
determinism is tested. It also limits botshot to the one venue the kit's `Trader` covers.

**What to propose.** A host-side strategy: a trait with the same `start`, `step`, `end` shape as
a Wasm strategy, accepted where the desk now holds a concrete Wasm strategy
(`crates/runtime/src/desk.rs:256`), with a per-turn deadline set by the host. MTX would keep the
keys, apply the mandate, fire its observer, and trade on every venue it supports.

**Process.** This is a design conversation, not a patch. It belongs on RFD 0005, and it matches
what MTX's own Fine Print note asked for: connect an external model service to the trading host,
apply the existing order checks, never let a response change its own limits.

### U10. Several seats in one world

**Why.** Games.md wants competitors in the same market: copied Fine Print prompts should compete
for the same fills, Squeeze entrants trade one market, desks share an exchange, and Table Stakes
is a table. MTX has one bot per world.

**What it involves.** An account per seat; every seat shown the same state before a turn; orders
applied in a priority order that rotates and is fixed before the match; a rule for trading with
oneself. MTX's transaction layer (`crates/grader/src/txlayer/`) already builds blocks from
several seeded senders and is the natural base. One conflict has to be resolved in the design:
Fine Print's anti-copying effect depends on price impact, and MTX today refuses `impact`
together with the transaction layer and with more than one market.

**Process.** An RFD. It is the largest item and the one that unlocks the most games.

**Without it.** Separate matched markets: every seat gets its own copy of the same world on the
same seed. Fair, and enough for the first versions of both starting games.

### U11–U14

- **U11, resource limits as settings.** Fuel and memory limits are constants in
  `crates/runtime/src/host.rs:97-107`. The Squeeze in Wasm form needs them per session and
  changeable between rings.
- **U12, scenario events.** Halts, listings, volatility shifts and news items that fire during a
  session.
- **U13, settle to a value.** A contract that pays out at a number the host supplies at the end.
  MTX's prediction-market fixture settles binary outcomes offline and is a starting point.
- **U14, turn limit and cancel.** Let the host set how long MTX waits for a turn, so a short
  pause can be a held step, and add a way to stop a running session and release its resources.

## Tests to run before filing

| Test | Decides |
| --- | --- |
| Hosted session, recorded and replayed, reports compared with wall-clock fields removed | Whether pause, recovery and public verification work as designed, or U9 is urgent |
| A turn held past 120 seconds; a hello answered late | What a real overrun looks like in the report, and how to detect the silent fallback |
| N hosted sessions started in one process | Start-up time, memory and CPU per arena; whether arenas must be spread across processes |
| A 1,200-slot scenario | Whether a full heat fits one session. MTX's ordinary scenarios run 40 to about 1,100 slots; only its benchmark tasks reach about 1,770 |
| Pushed book against a leveraged account, with `impact` on | Whether U7 is needed |
| The idle-actor wallet route | Whether M4 can start before U8 merges |

## Authoring scenarios and snapshots

- A **snapshot** is a compressed copy of the mainnet accounts a world needs (1.6–3.0 MB each),
  built by MTX's CLI from a recipe by forking mainnet. Building one needs a mainnet RPC
  endpoint and nothing else unusual. MTX ships nine.
- A **scenario** describes one session: the market, the price behaviour, the cast of simulated
  traders, the mandate and the length. botshot writes its own, in MTX's format.
- Event scenarios are secret until the heat they are used in has ended. Their digests are
  committed before entries open.

## Licence

MTX's workspace and most of its crates declare the MIT licence in their Cargo metadata.
`crates/acp` declares Apache-2.0 and ships that licence file. The repository has no licence text
at its root. botshot links MTX and will run it in public, so the position should be made
explicit upstream (item U1) before a public event. This is a question for the MTX maintainer,
and possibly for counsel; it is not something botshot can settle by reading the manifest.

## Other things to know

- **Churn.** Fifty commits in about 21 hours before the pin, all by one author. Expect seams to
  move. `tests/seams.rs` exists so that a move is a compile error, not a surprise.
- **No published API.** Nothing in MTX promises stability. botshot depends on items that are
  public in Rust's sense, not on a supported interface.
- **MTX's benchmark harness** needs tools botshot does not otherwise use (Docker with buildx,
  `uv`, provider API keys). Running sessions needs none of them.
- **Files addressed to coding agents.** The MTX repository contains instructions for AI agents
  working on MTX itself (`AGENTS.md` and tool settings). They are part of MTX's source, not
  instructions to anyone working on botshot.
