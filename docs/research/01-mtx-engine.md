# MTX engine research: `core`, `kit`, `runtime`, `grader`

Source: `lgalabru/machine-trading` main @ `0bb8bda` (2026-12-11), shallow clone. All paths are relative to the MTX repo root.
Legend: **[code]** = confirmed by reading the code. **[doc]** = stated only in docs. **[unverified]** = could not confirm.

---

## 1. Embedding MTX as a dependency

**Crates and how they're published**
- Workspace: edition 2024, version 0.1.0 for every crate, `license = "MIT"` (`Cargo.toml:9-12`). Toolchain is pinned to **1.97.1** (`rust-toolchain`). `default-members = ["crates/cli"]` (`Cargo.toml:6`). [code]
- `mtx-core` and `mtx-kit` don't inherit workspace settings. Their manifests say they "ship inside the task image at /opt/mtx/sdk, where bots build against it outside this workspace" (`crates/core/Cargo.toml:1-3`, `crates/kit/Cargo.toml:1-3`). Neither sets `publish = false`. [code]
- `mtx-runtime` and `mtx-grader` are `publish = false` (`crates/runtime/Cargo.toml:7`, `crates/grader/Cargo.toml:6`). [code]
- Internal crates depend on each other by path (`Cargo.toml:15-19`). The grader depends on **git-only** Surfpool crates pinned to rev `2d45b5a7…` (`Cargo.toml:41-43`). crates.io rejects git dependencies, so the grader cannot be published there as it stands. I did not check crates.io itself [unverified]. In practice the crates are **git-only**: a host would use `mtx-grader = { git = "https://github.com/lgalabru/machine-trading", rev = "…" }` and inherit the Surfpool git pins.

**Licence**
- There is **no root LICENSE file**. The only licence text in the repo is `crates/acp/LICENSE` (Apache-2.0), and that crate declares `license = "Apache-2.0"` (`crates/acp/Cargo.toml:6`). The engine crates declare MIT only in Cargo metadata (`Cargo.toml:12`, `crates/core/Cargo.toml:9`, `crates/kit/Cargo.toml:9`). The repo has no MIT text and no copyright notice. That is a legal gap to settle before depending on it. [code]

**Heaviest dependencies** (from `Cargo.lock`, which has 1,258 packages) [code]
- **Surfpool** 1.9.0 (git), the in-process Solana simnet. `surfpool-core` depends on **`litesvm` 0.18.3** and the Agave crates at **4.3.2** (`solana-svm`, `solana-program-runtime`, the geyser plugin interface, `agave-io-uring`). The grader also uses `litesvm` directly as a dev-dependency (`crates/grader/Cargo.toml` dev-deps).
- **wasmtime / wasmtime-wasi 50.0.1** (`crates/runtime/Cargo.toml:54-55`).
- **phoenix-rise =0.10.2** (`Cargo.toml:25`).
- Solana client crates at 3.x/4.x, plus tokio, reqwest and axum.
- Native/C crates in the lock: `openssl-sys`, `aws-lc-sys`, `ring`, `libsqlite3-sys`, `diesel`. Which system packages they need is [unverified].

**Feature flags**
- kit: `default = ["phoenix"]`. Also `chain`, `component` (WIT bindings, for wasm32-wasip2), `venue`, per-venue features and their `*-venue` wasm-safe variants, `pyth`, `test-util`, and `candle` (CPU only) (`crates/kit/Cargo.toml:11-123`).
- runtime: `live` (TPU/QUIC, OTLP telemetry, geyser feed) (`crates/runtime/Cargo.toml:93`).
- grader: `generators` (`crates/grader/Cargo.toml:75`).

**Unix/Linux-only parts** [code]
- Turn sockets use `UnixStream` (`crates/grader/src/session.rs:31`). `Turns` is `#[cfg(unix)]` (`crates/core/src/lib.rs:85-86`).
- Bot isolation runs bots as setuid users `mtx-bot…mtx-bot-16` (`session.rs:94-111`, `1834-1855`) and uses `libc::getuid/getpwnam/flock/kill` and a fixed lock dir `/tmp/mtx-bot-users` (`session.rs:1886`).
- `std::os::unix` permissions are used in `SessionDir` and `PrivateDir` (`session.rs:1789`, `grade.rs:655`).
- Docs say canonical scenario fingerprints need Linux (`docs/README.md:108-109`) [doc]. Expect Linux in production; macOS works for development.

**Entry points a host would call** [code]
| Purpose | API |
|---|---|
| Load a scenario | `grader::scenario::Scenario::load(path)` (`scenario.rs:495`); v1 and v2 files load into the same struct (`scenario_v2.rs:1-27`) |
| Session keys and seeds | `grader::keys::SessionKeys::{from_eval_seed, random}` → `.session(name)` → `SessionKeyring` (`keys.rs:40-75`) |
| Run one session | `grader::session::run(SessionOptions) -> Result<SessionReport>` (`session.rs:632`). `SessionOptions` (`session.rs:115-148`) takes `snapshot_dir`, `&Scenario`, `bot_dir`, `bot_log`, `slot`, `keys`, `observer`, `rules`, `host` |
| Run a graded set | `grader::grade::grade(GradeOptions) -> Result<GradeReport>` (`grade.rs:554-618`, `766`) |
| Score | `grader::scoring::score(&[scoring::Session], &Params, …)` (`scoring.rs:571`); `grade::rescore` (`grade.rs:1178`) |
| Host a component without the grader | `runtime::host::WasmStrategy::{load,start,step,end}` (`host.rs:625`, `863`, `904`, `947`); `runtime::desk::WasmBot::{start,turn,end}` with your own `Desk`/`Seat`s (`desk.rs:161-185`, `308`, `716`) |

**Designed for external callers? Mostly no.** `mtx-grader` describes itself as "Shared logic for the mtx Solana trading benchmark" (`grader/src/lib.rs:1`). Its options are file-path based: the bot is a directory holding `bot.wasm` or a `Justfile` (`wasm.rs:61`, `session.rs:1940-1964`). The session-kind setup (`perp/spot/amm/lending::prepare`), the `Account` trait and `Prepared` are all `pub(crate)` (`perp.rs:116`, `spot.rs:643`, `amm.rs:217`, `lending.rs:812`, `session.rs:662`, `703`), so a host cannot add a session kind without forking. `core` and `kit` *are* meant for outside use, by strategy authors. `runtime::host` and `runtime::desk` are reasonably clean libraries, since both the grader and the live runtime use them.

## 2. Session and time model (`crates/grader/src/session.rs`)

- **Unit of time:** Surfpool slots, produced only on command. The surfnet runs with `BlockProductionMode::Manual`, so it has no clock (`snapshot.rs:253-255`, `session.rs:21-24`). One **step = `SLOTS_PER_STEP` = 2 slots** (`session.rs:69`, `phoenix.rs:185`), except on trigger steps, which end on a scripted transaction (`trigger.rs:1-12`, `session.rs:927-941`).
- Simulated seconds per slot are not consistent across the code:
  - 250 ms in the surfnet clock (`snapshot.rs:43`) and `scenario::SLOT_SECONDS = 0.25` (`scenario.rs:477`).
  - 0.4 s for actor calibration rates (`actors/library.rs:85`).
- Scenarios in the repo run 40–1,071 slots, so seconds to a few minutes of simulated time [code, by grepping the test and bench fixtures]. A 60-minute game would be around 7,000–9,000 slots (3,600–4,500 steps). No session of that length exists in the repo.
- **One step** (`session.rs:1124-1391`), in order:
  1. Sample the bot's resting quotes.
  2. `cast.before_blocks()`: the takers trade.
  3. An optional clock warp (lending only).
  4. For each slot: the tx layer plans and commits its block, then `SimnetCommand::SlotForward`, then `wait_for_slot` polls `getSlot` every 1 ms over HTTP (`1739-1751`).
  5. Land the trigger, if any. Release held sends (faults). Run the cranks, which include the liquidation keeper.
  6. `cast.after_blocks()`: the maker requotes and the library actors act.
  7. `account.step()` measures the account, through RPC reads.
  8. Check for a drawdown stop-out.
  9. **The bot's turn.** A component goes through `WasmBot::turn`, which reads the market, calls `step`, plans the sheet and sends its lines. A process bot gets a `Step` JSON line and the session waits for `done`.
- **Can an outside controller step or pause it? Not directly.** `run()` owns the entire loop and returns only when the session ends (`session.rs:632-640`). There is no "advance one step" API.
- Two indirect hooks exist:
  - `StepObserver::step` is called synchronously after each component step through `block_in_place`. Its docs say it "may block (to wait for a key): the world waits for the strategy" (`desk.rs:111-129`, `1009-1012`). A blocking observer can therefore hold the world for a wall-clock deadline.
  - `TurnHost` (`session.rs:150-158`) hands the turn socket to an external player.
- **Pacing:** the loop runs as fast as possible. The world never moves while the bot thinks (`session.rs:19-21`).
  - The only built-in real-time behaviour is the legacy process bot that never answers the hello. The loop then sleeps 500 ms per step (`session.rs:1374-1377`).
  - Process bots get `TURN_WALL` 5 s per turn, `HELLO_WALL` 10 s, and a total budget of 500 ms × steps. Trusted bots get 120 s per turn with no budget (`session.rs:70-80`, `1672-1711`).
  - Components get no wall deadline in a grade (`step_deadline: None`, `session.rs:1028`). Fuel is their only limit.
- **Cost per step:** I found no measurement in the repo [unverified]. Each step does at least two slot productions with 1 ms `getSlot` polling, several RPC reads for the account and market, and actor transactions. Fuel is sized at about 0.1 s of strategy CPU per step (`host.rs:99-103`). Each session world takes about 1 GiB besides the strategy's 1 GiB cap (`grade.rs:1825-1832`), and at most 32 component sessions run at once (`grade.rs:1600`). `StepRecord.turn_ms`, `TurnReport.wall_ms` and `SessionReport.wall_ms` record timings (`session.rs:462-465`, `523-531`, `324-325`), so the cost can be measured.

## 3. Strategy interface

- **WIT world** `mtx:strategy@0.5.0` (`crates/kit/wit/strategy.wit:36`, `806-827`):
  ```wit
  import log: func(line: string);
  import rpc: func(method: string, params: string) -> result<string, string>;
  import send: func(tx: raw-transaction) -> result<raw-receipt, string>;
  export start: func(session: session) -> result<_, string>;
  export step: func(market: market) -> result<list<intent>, string>;
  export end: func(last: option<market>);
  ```
  The host also accepts worlds 0.1–0.4 and picks the newest one that type-checks (`host.rs:42-90`, `675-707`).
- **Observations** come in the `market` record (`strategy.wit:262-312`):
  - step and slot, mark/oracle/index, best bid/ask, position, cap, max-drawdown
  - resting totals, PnL/peak/drawdown, timestamp
  - per-venue `venue-view`: depth, tape, position, orders, liquidity, lending health, stats (`200-223`)
  - fate of last step's sends, own fills, RFQs, planner notes, fee view, trigger, pending intents
  - There is **no perp margin or health field**. Lending positions have `health` (`strategy.wit:194-196`).
- **Actions** (`strategy.wit:547-588`): `target`, `quote`, `market`, `limit`, `cancel-all`, `cancel(id)`, `respond` (RFQ), `swap`, `cycle(digest)`, add/remove liquidity, `deposit`, `withdraw`, `borrow`, `repay`, `liquidate`, `flash`, `push-price`. Each `intent` can carry a venue, client id, reduce-only flag and `tx-options` (priority fee, tip, bundle, route, retry, `atomic` group) (`609-651`).
- **How orders become transactions:** `WasmBot::turn` (`desk.rs:716-915`):
  1. `mtx_kit::plan_sheet_under` cuts the sheet to the mandate's caps (`desk.rs:798-801`).
  2. The taking guard checks each line.
  3. Each line goes to `Seat::send(&Planned)`. Atomic groups go through `atomic::build` → `Seat::send_plan` (`desk.rs:919-991`).
  4. The `Seat` trait (`runtime/src/venue.rs:476-511`) builds the venue instructions through kit adapters, then signs with the bot key and sends.
  5. Execution stops at the first failed order (`desk.rs:830-843`).
- **Is Wasm the only path? No.** There are three non-Wasm paths:
  1. A **native process bot**: implement `mtx_kit::Strategy` (`kit/src/strategy.rs:52-68`, synchronous `start/step/end`) and call `mtx_kit::run` (`kit/src/run.rs:68-76`). It speaks `mtx-turn-1` over FD 3 (`core/src/turns.rs:1-52`), and the grader spawns it with `just run` (`session.rs:1968-2022`). A process bot can make network calls: the grader only does `env_clear`, uid separation and process groups. Any network sandbox comes from the container [unverified]. But untrusted process bots are held to 500 ms per step on average (`session.rs:80`, `1704-1709`). That is far too little for LLM calls unless the bot runs as `trusted`, which allows 120 s per turn.
  2. **`TurnHost`** (`session.rs:150-158`): the grader plays turns with an external host, which today is the live runtime inside a geyser plugin.
  3. Fork `WasmBot`.
- **The narrowest "model bridge" seam** is `WasmBot.strategy: Option<WasmStrategy<R>>` (`desk.rs:256`). The desk only calls three methods on it:
  ```rust
  async fn start(&mut self, session: &mtx_kit::Session) -> Outcome<()>;
  async fn step(&mut self, market: &mtx_kit::Market) -> Outcome<Vec<(Intent, LineOptions)>>;
  async fn end(&mut self, last: Option<&mtx_kit::Market>) -> Outcome<()>;
  ```
  (`host.rs:863`, `904`, `947`, called from `desk.rs:387`, `738`, `1016+`.) Turning this into a trait is the smallest change that keeps every downstream behaviour: mandate cutting, seats, fates, observer, scoring. An LLM adapter would map JSON to `Vec<Intent>` (`kit::Intent`/`Action`, re-exported at `kit/src/lib.rs:146-155`).
- **Can a Wasm strategy make outbound calls? No.** [code]
  - WASI has TCP, UDP and DNS disabled, wall and monotonic clocks stopped, randomness seeded, and no files or env (`host.rs:7-13`, `551-573`, `709-720`).
  - `rpc` only allows read methods from `mtx_kit::RPC_METHODS`, at most 256 calls per step, all against the session's guarded chain (`host.rs:189-197`, `406-421`).
  - `send` is refused unless the scenario enables `raw_sends` with an allowlist drawn from 5 programs (`host.rs:427-445`, `scenario.rs:330-384`).

## 4. Resource limits (`crates/runtime/src/host.rs`)

- These are **compile-time constants** [code]:
  - `FUEL_PER_CALL = 10_000_000_000` (`host.rs:97`)
  - `FUEL_PER_STEP = 2_000_000_000` (`host.rs:103`)
  - `MEMORY_BYTES = 1 GiB` across all memories (`host.rs:107`)
  - 8 memories, 32 instances, 16 tables (`host.rs:113-118`)
  - 1 MiB of printed output per call (`host.rs:207`)
  - 256 `rpc` and 256 `send` calls per step (`host.rs:190`)
- `WasmStrategy::load(path, reads, log, seed, session_fuel, deadline)` (`host.rs:625-632`) takes the **session fuel** and an **epoch wall deadline** as arguments, so those two could differ per bot. But `WasmBot::start` hard-codes `session_fuel = (steps + 2) × FUEL_PER_STEP` (`desk.rs:339`), and the grader passes `step_deadline: None` (`session.rs:1028`). Memory comes from `Limits::new()` with the constant (`host.rs:128-142`), and the per-call cap is always `min(fuel_left, FUEL_PER_CALL)` (`host.rs:806`).
- **Changing limits mid-session: not supported.** `fuel_left`, `deadline` and the limiter are private, with no setter (`host.rs:605-619`). In the live runtime, `step_deadline_ms` is one setting for the whole runtime, not per strategy (`live/strategies.rs:76-81`, `1191`).
- Halving a bot's limits every 10 minutes would need setters on `WasmStrategy` (fuel per call, fuel left, memory cap in `Limits`, epoch deadline). That is a small, local change.
- Note that Games.md's VRAM caps apply to host-side GPU inference, which MTX does not run at all. The kit's `candle` is CPU-only, inside Wasm (`kit/Cargo.toml:121-123`).

## 5. Multiple entrants

- **No existing grader path puts more than one entrant on one simulated market.** [code]
  - `Prepared` holds a single `bot: Keypair`, one `guard`, one `account` and one `env` (`session.rs:662-697`). The loop gives one bot one turn per step (`1320-1390`).
  - Keys are "the bot's own, and the grader's takers and maker" (`keys.rs:1-2`).
  - Concurrent sessions "share nothing: each has its own surfnet, ports, RPC" (`grade.rs:1602-1605`).
  - Every other participant is a grader-run actor (§6).
- **The live runtime** runs several strategies at once on one chain, each with its own keypair (`live/strategies.rs:1-17`; `live/bot.rs:112-152`). It steps on chain slots in real time, skips steps that overrun, takes commands over a Unix socket and keeps its state on disk. But it targets a real chain (a validator through `mtx-geyser`; "surfpool, in tests", `live/mod.rs:1-16`) and has no scenario or actors. Order between strategies is just landing order.
- **Order priority in the sim:**
  - Without the tx layer, the bot's sends execute as they arrive during its turn. The guard holds sends only *outside* turns (`guard.rs:12-18`).
  - With the tx layer (`scenario.tx_layer`), sends go into a pool, and a seeded block builder ranks **every sender's entries by the same rules**, with actors under their own names (`txlayer/engine.rs:31-54`; `actors.rs:96-102`). That is the most direct building block for a defined N-entrant priority. Today its fee ledger follows only the bot's wallet (`engine.rs:41`).
- **Attribution** is per session:
  - PnL, value and drawdown in `SessionReport` (`session.rs:176-331`)
  - per-fill records: `spot`, `perp_fills`, `making_fills`
  - tx records (`TxRecord`, `session.rs:492-519`)
  - for actors, an `ActorTally` per kind with wallets, bought and sold (`actors/library.rs:696-717`)
- **Sub-accounts and shared budgets:**
  - Phoenix cross-margin subaccounts are read by the meter and the keeper (`keeper.rs:11-14`).
  - Shared **portfolio/wallet/strategy budgets** exist only in the live risk authority (`docs/adr/0004…:13-17`, `85-86`; `runtime/src/live/risk/`) [doc + module names; I did not trace the code].
  - The mandate is per account (`core/src/mandate.rs:107-121`).
- **What N entrants on one market would need:**
  1. Make `Prepared` and the loop hold `Vec<(Keypair, Guard, Box<dyn Account>, Bot)>`.
  2. A per-step ordering policy: sequential turns with immediate execution, or every entrant's sends collected into the tx layer and landed by its ranking.
  3. A per-entrant `Account`, mandate audit and report.
  4. Per-entrant fee ledgers in the tx layer.
  5. Seeded keys per entrant (`keys.rs` already derives keys by role and index: `SessionKeyring::keypair(role, index)`, `keys.rs:158`).
  RFD 0005 calls shared markets "a separate step with explicit ordering" (`docs/rfd/0005…:16-17`) [doc].

## 6. Actors

- **The list.** The engine itself has two actors: `takers` (the scenario's taker tape) and `competitor` (a competing maker) (`actors.rs:24-29`). The library, a serde struct with `deny_unknown_fields` (`actors/library.rs:88-128`), adds:
  - `noise`, `informed`, `chasers`, `decoys`, `index_chasers`
  - `spoofers`, `icebergs`, `stop_hunters`, `front_runners`
  - `arbitrageur`, `rfq_clients`, `liquidator`, `refill`, `pool` (shared wallets)
  Separately there are the Phoenix keeper (`keeper.rs`) and searchers in amm/backrun scenarios.
- **Configuration:** scenario JSON. Sizes and pace are multiples of a calibrated `Scale` (`library.rs:130-150`). Each actor kind has its own seed (`library.rs:398-420`).
- **The `Actor` trait** (`actors.rs:60-110`):
  ```rust
  async fn before_blocks(&mut self, last: &Moment); async fn after_blocks(&mut self, now: &Moment);
  async fn end(&mut self, last: &Moment); fn wants_flow(&self)->bool; async fn flow(&mut self, &StepFlow);
  fn send_hook(&self) -> Option<Arc<dyn SendHook>>; fn attach_tx(&mut self, Arc<TxEngine>); async fn report(..);
  ```
- **Privileges entrants don't have:**
  - Actors trade through the grader's **internal endpoint**, with no method allowlist and no turns (`guard.rs:30-31`; `spot.rs:655-690`, `perp.rs:133-147`).
  - They act at fixed points before and after the blocks (`actors.rs:7-16`).
  - **Informed** traders get the scenario's path function, which includes the future (`library.rs:458`, `472`, `486`; `Setting.path`, `library.rs:606`).
  - **Send hooks** see each of the bot's transactions before it is forwarded, like mempool access (`guard.rs:33-38`; `front_runner.rs:8-13`).
  - Their keys come from the grader's secret (`keys.rs:3-10`).
  - The market path itself is made of cheatcode overrides registered before `cheatcodes().lock(all)` (`perp.rs:619-647`).
  - RFD 0005 lists actor privileges as a risk (`docs/rfd/0005…:38`) [doc].
- **Could an entrant drive an actor?** Not without code changes. `Actor` and `Cast::add` are `pub` (`actors.rs:223-227`), but the cast is built inside the `pub(crate)` `prepare` functions from the closed `Library` schema. A "hunter" that an entrant controls with a capped order-flow budget needs two things:
  1. A new actor kind, or a hook to inject `Box<dyn Actor>` into `prepare`.
  2. A policy bridge, like §3, called in `before_blocks` or `after_blocks`, with budget enforcement inside the actor.
  Spectators as order flow would be an actor that drains a queue each step. That only makes sense once the session paces itself to wall-clock time (§2).

## 7. Markets and venues

- **Engine:** real mainnet programs run on an **offline copy of mainnet accounts** in Surfpool. Snapshots hold every account and program loaded during a recipe-driven fork, gzipped (`snapshot.rs:1-16`, `277-326`). The SVM is Surfpool's, built on LiteSVM 0.18.3 and Agave 4.3.2 crates (`Cargo.lock`) [code].
- **The repo has 9 snapshots**, 23 MB in total (`snapshots/`): Phoenix perps, SPCX/ANT/CBRS, SOL-USDC spot, Kamino, atomic-arb, thin-pools.
- **Venues** [code, by module; `docs/adr/0002…:28-38` for the capability table]:
  - **Perps:** Phoenix Eternal, the main session kind (`perp.rs`). Margin and liquidation are real Phoenix. An opt-in keeper sends `LiquidateViaMarketOrder`/`LiquidationTransfer` when Phoenix's margin view says the account is liquidatable (`keeper.rs:1-24`). Without the keeper, ending liquidatable disqualifies (`scenario.rs:200-206`). `SessionReport.liquidatable` (`session.rs:194`) is the "health bar"/knockout signal, but strategies never see margin (§3).
  - **Spot CLOBs:** Phoenix v1 and OpenBook v2 (`spot.rs:1-23`). "Nothing moves the market here but the bot: the scenario has no path" (`spot.rs:22-23`).
  - **AMMs:** Orca Whirlpool, Raydium CLMM, Meteora DAMM v2 and DLMM, PumpSwap pools cloned into snapshots (`pools.rs`, `amm.rs`; `grader/Cargo.toml:18-19`).
  - **Lending:** Kamino (`lending.rs`, `scenario.rs:114-117`).
  - **Prop AMMs:** observation only (`docs/adr/0002…:34`).
  - **Prediction markets:** a Jupiter Forecast **offline fixture**, with one historical round replayed, synthetic quotes written each step, and resolution from a recorded issuer instruction. It runs **outside the strategy-component path** (`forecast.rs:1-14`; `docs/adr/0011…:13-16`, `65-71`) [code + doc].
- **Fictional tokens and markets:**
  - **Yes, at snapshot-build time.** Recipe actions `create-mint`, `phoenix-v1-market` and `openbook-v2-market` create real-program markets with a fixed ladder of liquidity, and the manifest flags them as `simulated` (`simulated.rs:1-16`) [code].
  - There is **no way to create markets mid-session** and **no contract that settles to a referee-chosen value**. Forecast resolution is fixed by the recorded round (`docs/adr/0011…:69-75`). Perps would need a Phoenix market listing, which I did not see supported [unverified].
- **Price paths:**
  - A scenario is a list of `Waypoint`s (`scenario.rs:386-400`), compiled into Surfpool overrides such as `phoenix-market-move`/`uncross` in ≤4% steps (`phoenix.rs:183-228`).
  - Optional `impact` makes trades move the book (`scenario.rs:207-212`).
  - Market model v2 (`market/model.rs:1-32`) draws paths from `calibration/market/*.toml` (NVDA, QQQ, SOL-USD, SPCX, SPY, TSLA). It uses a calendar, volatility regimes with switching, GARCH with t innovations, Poisson jumps, open gaps and joint correlated draws.
  - There is **no news or text event channel** (no `news` concept in the grader).
- **Scheduled events supported:**
  - waypoints and regime switches
  - trigger transactions (`trigger.rs`)
  - execution faults: latency, congestion, blockhash expiry, 429s (`faults.rs:1-14`)
  - oracle failures (`scenario.rs:110-113`)
  - off-hours closures and reopen (`scenario.rs:48-52`)
  - clock warps, lending only (`scenario.rs:125-128`)
  **Not supported:** trading halts (no halt mechanism found), new listings, or injecting any event after setup. Overrides are registered and then cheatcodes are locked before the bot starts (`perp.rs:619-647`; also `spot.rs:749`, `lending.rs:1232`).

## 8. Determinism, records, replay

- **Seeds** [code]:
  - One secret, from the eval seed or random, derives every keypair and strategy seed (`keys.rs:1-15`, `40-60`).
  - Actors (`library.rs:398-420`), faults (`faults.rs:1-6`) and the tx-layer builder are seeded.
  - WASI randomness is seeded and clocks are frozen (`host.rs:709-716`).
- **The claim is that a grade is "a function of the bot, the snapshot and the scenarios alone".** `mtx grade --replay N` reruns it and compares the reports byte for byte, ignoring `wall_ms` (`replay.rs:1-19`, `31-36`). This is **rerun determinism**: the whole session is re-executed, strategy included. There is no replay that feeds recorded actions back in.
- **What is recorded:**
  - `SessionReport` (JSON, `session.rs:176-331`)
  - a `Timeline` with per-step `StepRecord` (market, account, turn timing), the bot's `TxRecord`s, the RPC `CallLog` and taker orders (`session.rs:391-470`)
  - gzipped JSON detail files per session, written **after** all sessions end (`grade.rs:724-763`)
  - the bot log
- **Surviving a restart:**
  - In the grader, no. The surfnet is in memory, and `session_checkpoint` only stores *completed* sessions (`session_checkpoint.rs:1`). ADR 0007 says a checkpoint "does not suspend an active simulation" (`docs/adr/0007…:54-56`).
  - The live runtime persists its desired strategy set and restarts strategies from `start`, not from where they were (`live/strategies.rs:11-14`).
- **A live event stream at engine level:**
  - In the grader, only through `StepObserver` (`desk.rs:87-129`): per component step it gets the market, prints, intents, sends and their states, fuel and account. There is nothing per slot, nothing for actors, and nothing for process bots.
  - The live runtime has a real sidecar event socket (JSON lines, a snapshot hello, bounded queues, a `Lagged` event) (`core/src/events.rs:1-35`). It is the better model for a scoreboard feed.

## 9. Mandate, risk, accounting

- **Shape** (`core/src/mandate.rs:107-121`):
  - `Mandate { setup, version (v0.1–v0.4), term, universe: Vec<Allowance>, limits }`
  - `Allowance` (`162-200`): instrument, `max_position`/`min_position`, sides, price bounds, hedge, taking rule, flash cap
  - `Limits` (`543-566`): `max_drawdown_usd`, `max_gross_notional_usd`, exposures, inventory, `max_costs_usd`
  - Spec: `specs/mandate.md`
- **Enforcement in simulation** [code]:
  1. *Before sending:* the sheet is cut to the caps (`desk.rs:798-801`), the taking guard refuses risk-increasing takes (`desk.rs:917-928`), and raw sends are simulated and audited (`strategy.wit:814-823`).
  2. *During the session:* an optional risk desk force-closes on drawdown (`scenario.rs:194-199`, `session.rs:1222-1303`), and the optional keeper liquidates.
  3. *After the session:* `Mandate::audit(&Observed)` (`mandate.rs:1356`) runs on `SessionReport::observed()` (`session.rs:556-601`). A breach is penalised in scoring.
- **Equity:** perp value = collateral + unrealised PnL + wallet USDC (`session.rs:188-189`). Spot is valued at the snapshot's Pyth price throughout (`spot.rs:14-23`). Tx-layer fees can count in PnL (`session.rs:1208-1217`, `1531-1547`). The PnL the *strategy* is shown is the desk's own estimate from mark moves, not the session's measured value (`desk.rs:486-490`).
- **What is incomplete:** the exact phrase "reserving and valuing all trading capital still needs more work" does not appear in this checkout. The nearest statements:
  - "Fee accounting is not complete portfolio valuation" (`docs/adr/0004…:87`)
  - "These records do not establish complete portfolio valuation" (`specs/contracts/live-risk.md:102`)
  - "Strategies sharing a payer must share one authority and ledger… Independent ledger files do not coordinate a shared payer across machines" (`docs/adr/0004…:85-86`; `docs/adr/0003…:833-834`)
  - Drawdown is not enforced from results for settlement assets without a trusted price (`docs/adr/0004…:66-72`, see line 70)
  [doc]

## 10. Scoring

- **API:** `scoring::score(sessions: &[scoring::Session], params: &Params, fatal: Option<String>, eval_seed_sha256: Option<&str>) -> Result<Score, String>` (`scoring.rs:571-576`).
  - Inputs per session (`276-324`): bot PnL, reference, informed and nop PnL, hindsight bounds, worst loss, breach, drawdowns, stopped-out flag, markout.
  - `Params` (`178-195`): loss weight, anchor floor, risk weight, `ScoringPlan` (Headline or Diagnostic(Ceiling)), hindsight cost, resamples.
- **Formula:** a single anchored benchmark formula. Doing nothing scores 0, the reference 0.5, the informed bot 1. Losses are weighted, with breach and near-breach charges (`scoring.rs:1-90`). ADR 0006 says "We support one scorer" (`docs/adr/0006…:18`). It is configurable only through `Params`, which `spec_hash` captures (`scoring.rs:205`).
- **Custom scores** (PnL plus volume share, Brier) **don't belong inside this function.** They need cross-entrant inputs or no trading at all, while this scorer assumes one bot against anchors on matching draws. The clean route is a separate pure function over `SessionReport`s, which are `pub` and `Serialize`. They already hold PnL, per-fill records (`making_fills`, `spot`, `perp_fills`) and taker flow (`flow: FlowReport`) for volume share. A Brier score needs no trading engine; it is a referee computation over probability submissions, outside MTX.

---

## (a) Natural extension seams
1. **The strategy call triple** on `WasmBot.strategy` (`desk.rs:256`, `host.rs:863/904/947`). Turn it into a trait and a native "model bridge" can sit there and reuse the planning, seats, mandate and fates.
2. **`mtx_kit::Strategy`** (`kit/src/strategy.rs:52`), the portable native strategy trait, plus `step_offline` for tests (`strategy.rs:2415`).
3. **`TurnHost`** (`session.rs:154`): an external player behind the turn protocol.
4. **`StepObserver`** (`desk.rs:113`): per-step trace, and it can block, so it doubles as pacing.
5. **The `Actor` trait / `Cast`** (`actors.rs:60`, `215`): new market participants, including policy-driven ones.
6. **`Seat`** (`runtime/src/venue.rs:476`): new venues and execution backends. `Reads` and `RawSend` (`host.rs:289`, `355`) control a strategy's reads and sends.
7. **The tx layer** (`txlayer/engine.rs`): a multi-sender block builder with seeded ordering.
8. **`VenueCrank`** (`crank.rs`; the keeper uses it): per-step upkeep and referee actions with grader authority.
9. **Scenario v2 sections**, each validated on its own (`scenario_v2.rs:1-27`); and recipes and `simulated.rs` for invented tokens and markets.
10. **The live runtime's control and event sockets** (`core/src/control.rs`, `core/src/events.rs`) as a model for match control and spectator feeds.

## (b) Hard limits a live multiplayer competition would hit
1. **One bot per session**, a single keypair, account and turn (`session.rs:662-697`, `1320-1390`).
2. **A monolithic, as-fast-as-possible lockstep loop.** There is no external step, pause or resume API, and no wall-clock pacing (`session.rs:632`, `1124`).
3. **The scenario is fixed before the bot starts.** Overrides are registered and cheatcodes locked, so there is no mid-match event injection, halt, listing or referee settlement (`perp.rs:619-647`).
4. **Resource limits are constants.** Per-bot or mid-session changes need code (`host.rs:97-118`, `desk.rs:339`).
5. **Untrusted process bots get 500 ms per step on average.** Components can't reach the network. Neither suits LLM-in-the-loop play without changes (`session.rs:80`, `host.rs:717-719`).
6. **Spot markets have no price path**, and the perp path is scripted overrides, not emergent unless `impact` is on (`spot.rs:22`, `scenario.rs:207`).
7. **Prediction markets sit outside the strategy path.** One fixed historical round, no referee-chosen resolution (`docs/adr/0011…:13-16`, `69-75`).
8. **No mid-session persistence or crash recovery**, and detail records are written only after the session (`grade.rs:724-763`, `docs/adr/0007…:54-56`).
9. **Unix/Linux and root assumptions** for process-bot isolation (`session.rs:1834-1936`).
10. **Simulated time is ambiguous:** 0.25 s per slot in some code, 0.4 s in other (`scenario.rs:477` vs `actors/library.rs:85`). The longest repo scenario is about 1,071 slots.

## (c) Things to know before depending on it
- **Churn is very high.** The shallow clone's 50 commits span 2026-12-10 17:53 to 2026-12-11 14:47, about 21 hours (`git log`).
- **Interfaces change constantly and carry version numbers:**
  - WIT worlds 0.1 → 0.5, all still loaded (`host.rs:42-90`)
  - mandate v0.1 → v0.4 (`mandate.rs:22-35`)
  - scenario v1/v2 (`scenario_v2.rs`)
  - sidecar protocol 3 (`events.rs:34`)
  - scoring `CODE_VERSION` 2.1 (`scoring.rs:98`)
- **The docs were rebooted on 2026-12-05.** The earlier records survive only in the pre-reboot revision `20e39f1b`, where the **twelve botshot format sketches originally lived** (`docs/README.md:169-174`; `docs/rfd/0005…:44-47`). RFD 0005, "Choose a competition format before building a match server", is still in discussion. Its stated split: MTX keeps simulation, admission, accounting and replay; registration, audience and private models stay outside (`docs/rfd/0005…:33-34`).
- **The grader is a benchmark harness, not a library.** It is `publish = false`, its config is path-based, much of it is `pub(crate)`, it assumes root and bot users, and its constants are tuned to bench tasks. Plan on a fork or a thin upstream API rather than using it as-is.
- **Surfpool is pinned to an unreleased git revision**, a stack of PRs (`Cargo.toml:37-43`; `specs/reference/development.md:11-14`). Upgrades are coupled to that fork.
- **The licence position is unclear:** MIT declared in metadata only, no LICENSE file (§1).
- **Unverified:** cost per step, the system packages needed to build, crates.io status, network sandboxing for process bots (container-level), and whether the live runtime can actually run N strategies against a simulated (rather than real) surfnet end-to-end.

## Follow-up: seams for Fine Print and Stop Hunt

Labels: **[code]** read in source at the cited line; **[doc]** stated only in docs or comments; **[unverified]** inferred, not confirmed by reading or running. Paths are under `crates/` unless noted. Nothing was built or run.

### Q1. TurnHost in detail

**Types and call path [code].**
- `pub trait TurnHost: Send + Sync { fn connect(&self, env: &BotEnv, vars: &[(String, String)]) -> std::io::Result<std::os::unix::net::UnixStream>; }` (`grader/src/session.rs:154`).
- It is plugged in through `SessionOptions.host: Option<Arc<dyn TurnHost>>` (`grader/src/session.rs:147`), next to `trusted: bool` (`:136`) and `cranks: Option<&CrankFactory>` (`:131`).
- The host is consumed in `run_session` (`grader/src/session.rs:985-1106`).
  - When hosted, the Wasm-component check on `bot_dir` is skipped (`:986-987`).
  - `Error::NoBotUser` fires only if there is neither a host nor a bot user (`:1056-1058`).
  - The take gate is attached to the guard (`:1059-1062`).
  - `connect` is called with `env` and `told = component vars + session vars` (`:1063-1070`).
- The grader then speaks `mtx-turn-1` over the returned stream (`core/src/turns.rs:49`).
  - It sends `Hello` (with `turn_wall_ms = walls.announced()` and a seed) and waits up to `walls.hello()` (10 s) for `Ready`. A host that never answers gets a legacy session that moves at slot time.
  - Each step it calls `take_turn(writer, reader, step, walls.turn(spent))` (`grader/src/session.rs:1380`, defined at `:1715`).

**What the host provides [code].** Only a connected stream. The host receives a `BotEnv` (`kit/src/env.rs:15-40`, `Clone`):
- `rpc_url`, which is this session's **guard** URL;
- `keypair_path`, i.e. `SessionDir/keypair.json`, mode 0600 (`grader/src/session.rs:1784-1812`), chowned only when there is a bot user;
- `exchange_path`, `symbol`, `end_slot`, `max_position`, `max_drawdown_usd` and `mandate_path`.

**In-process with no subprocess, bot users or root: yes, with no MTX change [code].**
- `connect` can return one end of `UnixStream::pair()` and serve the other end from a thread in our own process.
- Bot users and root apply only to `spawn_bot` (`grader/src/session.rs:1074`).
- The only existing implementation is a test, `PluginHost` (`grader/tests/geyser_parity.rs:351-371`).

**`bot_dir` [code].** It is read only for component detection (`:987`) and `spawn_bot` (`:1074`). In hosted mode it can be any path.

**Walls and budgets [code].** Defined at `grader/src/session.rs:70-80`, with `Walls` at `:1672-1711`.
- Untrusted: each turn gets `min(TURN_WALL 5 s, TURN_BUDGET_PER_STEP 500 ms × steps − spent)`.
- `trusted: true`: 120 s per turn (`TRUSTED_WALL`) and no session budget.
- A turn past its wall counts as overrun. Sends that arrive while the world moves are refused and counted (`late_sends`, `:533`, `:1442`).
- Fuel and memory caps do not apply, because they are Wasm-only.

**StepObserver [code].** `step`/`started` are driven by the desk, so they fire only for Wasm components. `observer.rpc(url)` (`:888-890`), `before_lock` (`grader/src/perp.rs:644-646`) and `keep` (`session.rs:1522-1524`) still fire.

**Who signs [code].** The host signs.
- In hosted mode the grader neither plans, cuts nor sends intents.
- The only controls left are the guard's method allowlist (`grader/src/guard.rs:82-134`), turn gating (sends refused outside a turn) and the take gate.
- Mandate cutting (§9) therefore does **not** apply. The bridge must cut to caps itself, or rely on the post-session audit and the stop-out.

**Minimal sketch.** It uses only public items: `Turns::over` (`core/src/turns.rs:307`), `Turns::next` (`:363`, which answers `done` for the previous step, then blocks), `Trader::connect` (`kit/src/trader.rs:61`), `plan_sheet_with`, `Trader::executes` (`:271`) and `send_planned` (`:286`). It is **[unverified]**: not compiled, and exact paths and re-exports were not checked.

```rust
struct Bridge { policy: Arc<dyn Policy> }          // Policy::decide(&Market) -> Orders, async
impl mtx_grader::session::TurnHost for Bridge {
    fn connect(&self, env: &mtx_kit::BotEnv, _vars: &[(String, String)]) -> io::Result<UnixStream> {
        let (ours, theirs) = UnixStream::pair()?;
        let (env, policy) = (env.clone(), self.policy.clone());
        std::thread::spawn(move || {
            // multi-thread: the kit's RPC client blocks (kit/src/run.rs:81-87)
            let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
            rt.block_on(async move {
                let mut turns = mtx_core::Turns::over(theirs)?;      // reads Hello, answers Ready
                let trader = mtx_kit::Trader::connect(&env)?;      // reads keypair_path: key stays in OUR process
                while let Some(step) = turns.next()? {             // `done` for the previous step goes out here
                    let deadline = Instant::now() + TURN;          // wall-clock schedule, < 120 s when trusted
                    let market = build_market(&trader, &step).await; // copy of kit/src/run.rs:139-196 (private today)
                    let orders = policy.decide(&market).await;     // LLM every K steps, cached in between
                    let (planned, _) = mtx_kit::plan_sheet_with(&orders, &market,
                        |v, a| v.is_none() && mtx_kit::Trader::executes(a));
                    for p in &planned { trader.send_planned(p).await; }
                    tokio::time::sleep_until(deadline.into()).await; // hold the world: no `done` until the deadline
                }
                Ok::<_, mtx_kit::BotError>(())
            })
        });
        Ok(ours)
    }
}
// session::run(SessionOptions { host: Some(Arc::new(bridge)), trusted: true, bot_dir: any, .. })
```

**Costs.**
- `kit::run::session` (`kit/src/run.rs:90-217`) is private, so building the `Market` (`:165-196`) and `send` (`:224-262`) has to be duplicated.
- `Trader` covers Phoenix perps only.
- The grader does no mandate cutting in this mode.
- One OS thread and one runtime per session.

**Key custody.** The key never leaves our bridge process, and model workers receive only the `Market` JSON. The no-change fallback is a trusted native process bot via `mtx_kit::run`. It receives `keypair.json` and RPC access, which is acceptable only if that process is our own bridge, never model code.

**Upstream change:** none required. A nicety would be to make the kit's session loop public as `pub async fn session_over(turns: Turns, env: BotEnv, strategy)` (`kit/src/run.rs:90`), so hosts need not copy the `Market` building.

### Q2. Intent-sheet semantics [code]

The sheet is **imperative, per step**, and the planner is stateless. Each step plans from `market.position` and the resting orders (`kit/src/strategy.rs:1603-1666`, target logic `:1863-1960`).
- `Quote`: "Cancel every resting order, then rest a bid and an ask" (`kit/src/strategy.rs:966-1000`, `quote` at `:1272`).
- `Target { position, execution }`: trades toward the target only this step's slice. That slice is clamped by `Execution.max_per_step`, "the rest waits for the next steps" (`:941-953`), by cap room, and by `MAX_TARGET_ORDERS = 64` (`:1175`).

**After an empty list:**
- resting orders and quotes stay on the book (they are on-chain state until cancelled or filled);
- a `target` stops progressing, because nothing remembers it;
- nothing is cancelled.

**For "ask the LLM every K steps":** the bridge caches the last decision.
- Re-emit `Target` every step, or it stalls.
- Do **not** re-emit `Quote` unless it changed: re-emitting cancels and re-rests, which loses queue priority.
- Return empty to keep resting orders as they are.

### Q3. Can order flow liquidate someone?

**What sets mark and oracle.**
- Each scenario waypoint becomes a `market_move` (`phoenix-market-move` then `uncross` in steps of at most 4%, `grader/src/phoenix.rs:183-228`) plus an optional `oracle_move` (`phoenix-oracle-price`, `:228-240`; comment: "Phoenix recomputes the mark from the new reports") (`grader/src/scenario.rs:815-841`) **[code]**.
- The mark blends spot oracle, EMA gap, other perps and the book by `MarkConfig { spot_weight, perp_weight, book_weight, ema_ticks }` (`grader/src/phoenix.rs:308-319`), set from `Funding.mark` (`grader/src/scenario.rs:465-468`) **[code]**.
- The stored mark is the one the last crank wrote. Takers' trades don't crank, but path moves do. Between cranks, the Hawkeye view blends the book as it stands (`runtime/src/live/perp.rs:1-13`; `grader/tests/geyser_parity.rs:25-32`) **[doc, in code comments]**.

**`impact` [code].** Described at `grader/src/impact.rs:1-61`.
- Without it, makers re-centre at full depth on every planned move, so any push is erased at the next waypoint.
- With it, a Surfpool script reads the probe fills each slot pair. It keeps `permanent_share` of the walked distance, decays the rest with `half_life_slots`, and applies `resistance` zones. "Only the book moves: the oracles stay on the scenario's index."
- Impact is refused with the tx layer (`impact.rs:47-51`), with `making`, and with more than one market (`grader/src/perp.rs:600-610`).

**`stop_hunters` [code].** Config at `grader/src/actors/library/stop_hunter.rs:44-85`, behaviour at `:106-245`.
- It is a round-number pusher. When the book mid comes within `trigger_bps` of a `level_step_usd` multiple, it takes through the level with a single push, holds `hold_slots`, trades back, then cools down.
- It targets **levels, not accounts**. It reads no margin, and nothing triggers on stops unless a bot rests them.

**Bottom line.** Today a Hunter's flow can move the book. But liquidation is decided by Phoenix's margin check on the **mark**, and today's pinned oracle means a pushed book reaches the mark only through `book_weight` and at the next crank.
- **Unverified:** whether Phoenix's `is_liquidatable` reacts enough to a pushed book. It needs a test, which I did not run.
- Best no-change attempt: a flat path, `impact` on, `Funding.mark` with a high `book_weight`, and waypoints dense enough to crank the mark.
- What is probably needed: a **book-driven price mode**. The oracle (or the mark crank) would follow the book mid each step instead of the script, so that the Hunter's flow and its decay set the price.

**Upstream change:** a scenario option such as `price: "book"`. Each step it would write `phoenix-oracle-price` (or crank the mark) from the current book mid, with an optional anchor and leash to the script's index, and it would be allowed alongside `impact`. Before writing it, a spike test should show whether Phoenix liquidates on a book-led mark at all.

### Q4. Margin as a health bar

**Readable today from the host side, with no change [code].**
- `phoenix_rise` `HawkeyeClient::view_margin_for_trader` simulates a view instruction (`phoenix-rise-core-0.10.2/src/hawkeye_client.rs:118-124`, a cargo registry copy).
- `simulateTransaction` is on the guard's allowlist (`grader/src/guard.rs:82-134`), and the kit re-exports `phoenix_rise` (`kit/src/lib.rs:172-175`).
- So the bridge can read the Trader's margin each turn through its own guard URL.
- For the Hunter's side, the host can read the Trader's margin on the internal RPC from a crank (Q6).

**What `Account::step` measures [code].** `PerpAccount::step` (`grader/src/perp.rs:2083-2147`) measures:
- `value_usd` through the desk, `hold_usd` and drawdown;
- `view_bbo` for mark, index, bid and ask;
- `impact_bps`.

It returns `StepRecord` (`grader/src/session.rs:419-470`), which has **no margin field**. `mtx_core::session::Account` (`core/src/session.rs:12-32`) has none either.

**Is the keeper's view callable? [code]** No. `LiquidationKeeper` and `KeeperSetup` are `pub(crate)` (`grader/src/keeper.rs:297`), but the same Hawkeye call is public via `phoenix_rise`.

**Upstream change:** add `margin: Option<MarginRecord { equity_usd, maintenance_usd, ratio, liquidatable }>` to `StepRecord`. It would be filled in `PerpAccount::step` with one more `view_margin_for_trader` per step (`#[serde(skip_serializing_if = "Option::is_none")]`, so old reports still parse). Optionally, push `("margin_ratio", x)` into the venue-view `stats: list<tuple<string, f64>>` (`strategy.wit:220-222`), which needs no WIT version bump.

### Q5. Knockout

**Today [code].**
- Each turn the keeper reads `view_margin_for_trader` for every trader of the bot (`grader/src/keeper.rs:538-582`). When `is_liquidatable != 0` (`:556`) it waits `reaction_slots`, then liquidates: `LiquidateViaMarketOrder`, or `LiquidationTransfer` at risk tier ≥ 4.
- Each episode becomes a `ForcedClose { reason: Liquidation { by: Keeper } }` (`:584-603`).
- **The session continues.** The keeper liquidates again while the account stays liquidatable.
- The crank interface cannot stop the loop: `CrankOutcome` is `{ Done, Refused(String) }` (`grader/src/crank.rs:47-51`) and `Cranks::step` returns `Result<()>` (`:127`).

**Early-termination paths [code].**
- Stop-out on drawdown: `session_end = slot; break` (`grader/src/session.rs:1222-1303`, `:1299`), which sets `turns.stopped` (`:1421`). `StopRule` only has `Drawdown` (`grader/src/scenario.rs:233-240`).
- A process bot exiting does **not** end the world; the session runs on with no turns (`grader/src/session.rs:1305-1318`).
- Without a keeper, ending the session liquidatable disqualifies. With a keeper, liquidation is priced in scoring rather than treated as a breach (`grader/src/scenario.rs:200-206`).

**What "liquidation is terminal" takes.** The loop has to learn about the liquidation, then break like the stop-out does: drop held sends, set `session_end`, and record a terminal reason.

**Upstream change:**
1. Add `Liquidator.knockout: bool` (serde default `false`).
2. Add a `CrankOutcome::EndSession(String)` variant (or have `Cranks::step` return `Option<End>`).
3. The keeper returns it after its first liquidation when `knockout` is set.
4. The session loop handles it at the crank call (`grader/src/session.rs:1195-1206`) exactly like the stop-out branch, with `turns.stopped = "liquidated at step N"`.

Doing it through the crank also lets a host-injected crank end a session, so a host referee can call a knockout.

### Q6. Injecting an actor

**Where the cast is assembled [code].** In `grader/src/perp.rs`:
- `Cast::default()` (`:273`); takers and competitor are added at `:322-380`.
- Library wallets come from `library.wallets()` as `(role, n)` pairs (`grader/src/actors/library.rs:336-390`; roles include `"stop-hunter"`). Keys come from `opts.keys.keypair(role, n)`.
- Wallets are onboarded in a seeded order (`onboarding_order(seed("onboarding", 0))`) **before** the cheatcode lock (`grader/src/perp.rs:387-422`). The lock is at `:647`.
- After the lock, `library.build(seats, Setting { symbol, base_slot, path, settlement, send_reader, liquidations: None, rpc_url: Some(internal.url()) }, seed_fn)` is called and the result is passed to `cast.add` (`:648-686`).

**What an actor needs:**
- an endpoint: the internal, unguarded RPC;
- a keypair: `SessionKeyring::keypair(role, index)`, public (`core/src/keys.rs:158`);
- funding: onboarded before the lock, with `ACTOR_DEPOSIT_USDC = 100_000` (`grader/src/perp.rs:73`);
- a `Moment { at, level_usd, book_usd, fair_usd }` each step (`grader/src/actors.rs:45-58`).

**Privileged fields [code].** `fair_usd` and `Setting.path` (the whole future path; informed traders get it, `grader/src/actors/library.rs:458,472,486`). A Hunter controlled by an opponent must get neither.

**No-change route [unverified, plausible].**
1. Add a library `stop_hunters` entry with an `active` window that never opens. This yields a funded `"stop-hunter"/0` wallet.
2. The host derives the same key with `SessionKeyring::keypair("stop-hunter", 0)`.
3. The host drives that wallet from a `VenueCrank` passed through `SessionOptions.cranks` (`grader/src/session.rs:131`; `CrankFactory`, `grader/src/crank.rs:99`).
4. Cranks get the internal `RpcClient` each step, after held sends are released and before `cast.after_blocks` and the bot's turn (`grader/src/session.rs:1195-1206`).

Caveats:
- Cranks are built after the lock (`:1113`), so they cannot fund themselves.
- The Hunter's fills would be attributed to "stop-hunter" in the reports.
- Its budget must be enforced by our crank code.

**Proper upstream diff:**
- Add `SessionOptions.actors: Option<&ExtraActors>`, where `ExtraActors` provides:
  - `wallets() -> Vec<(role, n, deposit)>`, onboarded with the library wallets before the lock under deterministic `keys.keypair(role, n)`;
  - `build(seats, RedactedSetting) -> Vec<Box<dyn Actor>>`, where `RedactedSetting` omits `path` and `fair_usd`.
- Add an `extra: Vec<ActorTally>` slot to `ActorsReport` (`grader/src/actors.rs:112-125`, fixed fields today) and register the roles in `parties` so fills are attributed.
- Scenario schema: none, because it is host-side.
- Determinism: adding wallets changes the onboarding order and hence replay digests. It stays deterministic per seed when the extra actors are themselves deterministic. An LLM-driven Hunter is not, so the replay would need the Hunter's recorded actions.

Stop Hunt fits **one session per Trader**: the Hunter acts inside the Trader's market, so no multi-entrant change is needed.

**Upstream change:** `SessionOptions.actors` (wallet declarations plus a build closure with a redacted `Setting`), and an `extra` tally in `ActorsReport`.

### Q7. Many sessions in one process [code unless marked]

There is nothing global that forbids it.
- Each session has its own surfnet with ephemeral ports. Starts are serialised by `static STARTING` (`grader/src/snapshot.rs:213`).
- The guard binds `127.0.0.1:0` (`grader/src/guard.rs:284-287`).
- The snapshot decompression cache is shared but written atomically (`grader/src/snapshot.rs:433-466`).
- The remaining statics are caches: `NAMES` (`grader/src/session.rs:842`) and the wasmtime code `CACHE` (`runtime/src/host.rs:1793`).

Constraints:
- The session uses the blocking `RpcClient` inside async code, so the grader runs each session on `spawn_blocking` + `Handle::block_on` (`grader/src/session_workers.rs:1-5,40-42`, private module).
- The desk uses `block_in_place` (`runtime/src/desk.rs:401,406,1011`), which needs a multi-thread runtime.
- `MAX_COMPONENT_JOBS = 32` is a grade-level cap (`grader/src/grade.rs:1600`) that `session::run` does not enforce.
- Memory: about 1 GiB of world per session plus the strategy cap (`grader/src/grade.rs:1825-1832`) **[doc, in a comment]**. Budget about 2 GiB per session **[unverified]**.

### Q8. Step-cost evidence [doc: measurements in notes, not re-run]

Source: `ops/research/NOTES.md:817-848`. Harbor verifier, 4 CPUs, `--jobs 4`, 12 sessions per run:

| Task | Wall (published / worker pool) | CPU (published / worker pool) | Session length |
|---|---:|---:|---|
| market-making-cbrs | 923 s / 781 s | 2398 s / 2493 s | 1010–1383 slots (practice) |
| funding-carry-sol | 1294 s / 642 s | 2239 s / 2385 s | 1505–1769 slots (practice) |

That is about 200 CPU-s for a session of about 500–900 steps, which includes onboarding, anchors and setup. The ceiling is roughly 0.25–0.4 CPU-s per step.

`bench/tasks/funding-carry-sol/task.toml:34-40` agrees **[doc]**: "about a minute and a half for the anchors (1,440 to 1,920 slots)". That is about 800 steps in about 90 s, roughly 9 steps/s for a fast in-process bot, including setup.

A real-time heat needs 1,800 steps / 900 s = 2 steps/s. That points to roughly **0.2–0.7 core per session**, i.e. **about 1.5–4 concurrent real-time sessions per core** once setup is amortised. This is **[unverified]**: the figure is derived, not measured for this workload, and memory (about 2 GiB per session) will likely bind before CPU on small hosts.
