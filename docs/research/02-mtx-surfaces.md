# MTX surfaces and operations: research for botshot

Source: `machine-trading` @ `0bb8bda` (2026-12-11), a shallow clone (50 commits, all dated 2026-12-10 and 2026-12-11, one author). Paths are relative to the MTX repo root.

Legend: **[code]** means I confirmed it in source. **[doc]** means I only read it in docs, READMEs or comments. **[unverified]** means I could not confirm it. I built and ran nothing.

---

## 1. CLI (`crates/cli`, binary `mtx`)

**Shape [code].** clap-derived. `main.rs:97-98` reads "Results go to stdout as JSON, logs to stderr". `run()` prints the command's output string to stdout at the end (`main.rs:2326-2328`). Feature gates set what exists in a build (`crates/cli/Cargo.toml:12-43`):
- `host` covers studio, bench, snapshots, live, wallet and ACP.
- `generate` adds `host` plus the scenario generators and the MCP server, and is on by default.
- The agent image builds with `--no-default-features`, which leaves only `grade`, `bot check` and `scenario check`.

**Exit codes [code].**
- 0: success. A grade with disqualified sessions still exits 0; the disqualification is reported in the JSON.
- 64: usage error (`main.rs:1098-1104`).
- 1: any `Err`. This includes grader failure, "scoring failed" and a replay mismatch (`main.rs:2040-2077`). `mtx gates` also exits 1 on a Failed verdict (`main.rs:1183-1188`).
- 2: wallet funding shortfall (`main.rs:2109-2115`).
- 3: verifier `test.sh` guard failure (`bench/tasks/flash-crash-nvda/tests/test.sh:21-31`).

| Command (main.rs line) | What it does |
| --- | --- |
| `grade` (250) | Runs a bot directory on scenario files, or on `--draw <family> --count N` with `MTX_EVAL_SEED`. Optional `--reference`/`--informed` anchors. `--jobs` sets parallel sessions. `--report`, `--reward` (Harbor) and `--details` (per-session `.json.gz`) write files. `--replay N` is a determinism check. `--evidence-only` skips scoring. |
| `rescore` (381) | Re-scores a finished grade from its report and detail files without running sessions. |
| `calibrate` (403) | Runs the reference or informed bot and writes its anchor PnL into scenario files or an anchors JSON. |
| `scenario check/generate/new/play` (891/902/920/935) | Validates files. Draws practice sets from a generator. Has a coding agent author a *Surfpool* scenario. Plays a scenario on a real-time surfnet with a web chart. |
| `bot new/practice/run/check/pack` (482/505/534/567/574) | Scaffolds a bot. Runs `just build` and grades on the practice set. Plays one session (`--debug` steps through it in the terminal). Checks that `bot.wasm` is a fresh component. Packs the source into a tarball with a manifest (task, mtx version, commit: `bot.rs:355`). |
| `studio` (224) | Browser workbench (see §2). |
| `bench review/publish/slim/card/upload/compact/export/rescore/compare` (722-853) | Result browsing, release publication to Hugging Face, static-site export. |
| `task new/status/guide/list/fingerprint/sync/check/anchor-digest` (635-673) | Task authoring and identity. |
| `gates` (136) | Task quality report (`gates.{md,json}`). |
| `snapshot build/verify/verify-fork` (1028-1054) | Builds a chain snapshot from a recipe by forking mainnet. |
| `prediction check/audit/run` (874-880) | Offline Forecast fixture. |
| `market-cal` (472) | Fits calibration files to real data. |
| `live …` (209) | Client of a running live runtime's control socket (§3). |
| `wallet`, `lookup-table` (199/205) | Wallet checks. `lookup-table` signs and spends. |
| `mcp` (170) | Serves task-authoring tools to Claude Code over MCP on stdio. |
| `claude-acp`, `codex-acp` (176/180, hidden) | ACP agent adapters (§4). |

**What an operator can script today [code].**
- **Run a bot on N scenarios:** `mtx grade --bot DIR --snapshot S [--draw F --count N | files…] --report r.json --details d/ --jobs J`. Inputs:
  - A bot directory holding a `bot.wasm` component, or a process bot with a `Justfile` `run` recipe.
  - A snapshot directory.
  - Scenario JSON files.
  - The report goes to stdout and to `--report`.
  - Detail files are `d/bot/<scenario>.json.gz` and `d/reference/<scenario>.json.gz` (`grade.rs:737-763`).
- **Re-score without re-running:** `mtx rescore`.
- **Replay:** there is no "replay a recorded session" command for perps. `--replay N` re-executes and compares byte for byte. Replay *viewing* is the review page reading detail files. `scenario play --prediction-replay` displays recorded prediction evidence only.

**Subprocess or link?** Driving `mtx grade` as a subprocess works for batch or after-the-fact scoring: clean JSON on stdout, files on disk, and a deterministic report under a fixed secret (`specs/reference/development.md:36-48`, [doc]; `--replay` is implemented at `main.rs:1985-2016`, [code]). It gives **no per-step stream**. The report and details are written only once every session has ended (`grade.rs:584-588`, [code]). Live per-step data exists only in process, through the `StepObserver` trait (`crates/runtime/src/desk.rs:113-133`). Studio, `bot run --debug` (`crates/cli/src/run.rs:193`) and a geyser-parity test use it, and the CLI passes `observer: None` (`main.rs:1952`). A live spectator feed from a grader session therefore needs either linking `mtx-grader` or a new MTX command that serialises `StepTrace` to stdout or a socket. Linking costs:
- `mtx-cli` and `mtx-grader` are `publish = false`, so they come in as a git dependency.
- The lockfile has about 1,258 packages, including `surfpool-core` pinned to a git revision (`Cargo.toml:38-43`).

---

## 2. Studio

**Server [code].** It lives inside `mtx` itself (`crates/cli/src/studio.rs`, 2,740 lines): axum 0.8 with routes `/` (page), `/dev` (protocol test page), `/studio/{*path}` (embedded assets) and `/ws` (`studio.rs:174-178`).

**Transport [code].** One WebSocket carrying JSON messages shaped like the Debug Adapter Protocol (`studio.rs:1-11`):
- Requests have a `command` such as `launch`, `continue`, `pause`, `next`, `terminate`, `setBreakpoints`, `setSpeed`, `restart`, `build`, `file/read|write`, `composer/send`, `agents/select` or `prediction/run` (`studio.rs:613-800`).
- Events are pushed to **every** connected page through a `tokio::broadcast` channel of 4,096 (`studio.rs:143`, `329-335`). A lagging page silently skips events (`studio.rs:548`).
- `session/history` replays the current session's events to a page that joins late (`studio.rs:620-628`, `1436-1445`).

**Step event payload [code].** `trace_json` (`studio.rs:1636-1686`) carries:
- step `k`, slot, mark, oracle, index, best bid and ask, position, cap, resting orders, PnL, peak PnL and drawdown;
- what the strategy printed, failures, its intents and order lines;
- the orders it sent, each with landed/pending/error and signature;
- fuel used and RPC calls;
- account value and PnL, impact in bps, and the step's trades.

**Frontend [code].** A single HTML file `crates/cli/src/studio.html` (146 KB) using vanilla ES modules and a hand-drawn **SVG chart** (`studio.html:135-136`, `984`). CodeMirror 6 is pre-bundled and committed (`crates/cli/src/studio/codemirror.js`, 475 KB; the build recipe is `crates/cli/studio-vendor/package.json`). Assets are embedded with `include_dir!` (`studio.rs:56-58`). `MTX_STUDIO_PAGE` serves the page from disk instead, for page development (`studio.rs:50-52`).

**What it shows [code + doc].** Code editor, Market (chart of price, position and PnL), Run (orders, logs) and Agent composer tabs (`studio.html:661-664`). Breakpoints can fire on step, orders, fill or trap. Pacing is `msPerStep` (`studio.rs:1406-1418`, `1524-1554`). A prediction view draws YES probability over steps (`specs/reference/studio.md:33-40`, [doc]).

**Coupling [code].**
- One workspace (a bot crate) per server.
- **One session at a time**: "a session is running: terminate it first" (`studio.rs:1127-1140`).
- The session is a `grade::grade` with `jobs: 1` and the observer set to the page controller, which *blocks the world* while paused (`studio.rs:1176-1199`, `1449-1470`).
- Keys are random per launch and there is no reference anchor (`studio.rs:1174`, `1184`).
- Perp scenarios assume Phoenix (ADR 0010:32-33, [doc]).

**Access boundaries [code].**
- Binds `127.0.0.1` by default.
- Any non-loopback `--host` generates a UUID token, required as `?token=` or an HttpOnly cookie (`studio.rs:173`, `413-455`).
- The token grants file editing, builds and the coding agent.
- The agent is spawned with `PermissionPolicy::AllowAll` (`studio.rs:2358`).
- Docs: "This is not a multi-user hosting or sandbox boundary" (`specs/reference/studio.md:54-58`).

**Reuse verdict.** The server is not reusable for spectators: anyone connected can edit, build and drive the agent, there is only one session, and the server owns pacing. Reusable pieces:
1. The `StepTrace` → JSON mapping (`trace_json`) as a draft schema for a per-step spectator event.
2. The DAP-style stop/step/pace controller (`Control`, `studio.rs:1360-1470`) as a pattern for paced replay.
3. The SVG chart code as a reference.

The **bench review page** (`crates/cli/src/review.html`, 216 KB, vanilla JS, fetches `/api/*` or static gz files) is closer to a recap or commentator screen. It has a leaderboard, an equity curve per run, a runs × scenarios grid, and "a column replays that scenario for every run" (`specs/reference/development.md:213-223`, [doc]; routes at `review.rs:255-268`, [code]). It only reads finished trials. `refresh()` discovers new trial directories on request (`review.rs:114-124`), and there is no push.

A third viewer, `mtx scenario play` (`crates/cli/src/play.rs`, `viewer.html`), is real time: a surfnet clock with Play/Pause/Reset/Stop. It uses HTTP **polling** of `/api/live/{from}` for samples taken every slot (`play.rs:556-562`, `753-771`; `viewer.html:767-771`). It plays Surfpool scenarios with no bot and no scoring.

---

## 3. Runtime controls and live updates ("sidecar")

**Where [code].** The *live* runtime (`crates/runtime/src/live/`) runs embedded as a geyser plugin (`crates/geyser/src/lib.rs:1-22`). It exposes two Unix sockets set in the plugin config (`specs/reference/sidecar.md:27-41`, [doc]):

- **Control socket.** One JSON line per request and per reply. `Command` is a serde enum (`crates/core/src/control.rs:150-245`) with variants including:
  - strategy lifecycle: `Add` (starts paused unless `run`), `Upgrade` (hot-swaps `bot.wasm`), `Pause`, `Resume`, `Mandate`, `Remove`, `Kill`, `Setup`;
  - read-outs: `Status`, `Markets`, `Executions` (paginated durable outcomes);
  - fee risk: `RiskStatus`, `RiskHold`, `RiskConfigure`, `RiskReconcileExpired`, `RiskRenewRun`, `RiskEndRun`;
  - `RouterSwap`.

  The `mtx live` subcommands map onto it, plus `Watch` and `Latency` (`crates/cli/src/live.rs:17-160`). A blocking Rust client is `mtx_core::control::Client`. Holds compose: operator, kill, feed, mandate and setup holds stack, and resume only lifts the eligible ones (ADR 0003:58-81, [doc]).
- **Event socket [code].** A hello first, then JSON `Line {at_us, event}` (`crates/core/src/events.rs:42-50`). Event kinds: `slot`, `step` (with stage timings and arrival), `step_skipped`, `stopped`, `state`, `fate`, `delivery`, `paper_fill`, `markout`, `trade`, `paused`, `command`, `lagged`, `quote`, `touch`, `obligation`, `reserve`, `pool` (`events.rs:151+`; table at `sidecar.md:207-227`). The client is `mtx_core::events::subscribe` (`events.rs:392`).

**Delivery guarantees [code].** `crates/runtime/src/live/events.rs:27-37`:
- broadcast queue `EVENTS_QUEUED_MAX = 8192`;
- `SUBSCRIBERS_MAX = 16`;
- a reader that blocks a write for more than 2 s is dropped;
- falling behind drops the oldest events and emits `Lagged {dropped}` (`events.rs:213-216`);
- nothing is serialised when nobody listens (`events.rs:55-58`).

The docs say it outright: "Socket delivery remains bounded and lossy" (`sidecar.md:75-77`), and "Live control events are not a durable match record" (RFD 0005:39). The durable records are the per-strategy journals `<logs>/<name>.{steps,shadow,fills}.jsonl` (`sidecar.md:14`; `crates/runtime/src/live/journal.rs`, which implements `StepObserver` at `journal.rs:295`) and the `Executions` durable outcomes.

**Version mismatch.** `sidecar.md:24-25` says protocol 2. The code says `PROTOCOL: u32 = 3` (`events.rs:35`).

**Grader sessions have no such stream.** In a benchmark or practice session, pause and stop exist only through `StepObserver` blocking (Studio) or by cancelling the grade future. Process bots speak `mtx-turn-1` over FD 3 (`crates/core/src/turns.rs:1-20`), and the world *waits for the bot* each step.

**Live on a simulated chain [code, test only].** `crates/grader/tests/live_control.rs:1-9` loads the geyser plugin into "a surfnet whose clock runs in real time". It then adds, pauses, re-mandates, resumes, restarts, kills and removes a strategy over the control socket (`just geyser-parity`, `Justfile:116-123`; marked `--ignored`). So a long-running "live runtime on a surfnet" exists as a tested configuration. Two caveats:
- It does not include the grader's scenario actors, paths or scoring; those live in the turn-based session loop.
- The test's `docs/rfd/0004` reference points to the *pre-reboot* RFD numbering.

---

## 4. `mtx-acp`

**What it is [code].** Rust ACP (Agent Client Protocol, JSON-RPC over stdio) *agent adapters* that drive locally installed coding-agent CLIs:
- `mtx claude-acp` runs the `claude` CLI with `--output-format stream-json --permission-prompt-tool stdio` (`crates/acp/src/claude/mod.rs:1-34`, `1286-1310`);
- `mtx codex-acp` runs `codex app-server` (`crates/acp/src/codex/mod.rs`).

The code is imported from "Axel" under Apache-2.0 (`crates/acp/src/lib.rs:1-18`; `crates/acp/LICENSE`). The ACP *client* is `crates/cli/src/acp.rs`, "ported from pay-acp" (`acp.rs:1-11`).

**Used by [code].**
- Studio's composer (`studio.rs:2358`).
- `scenario new/play` authoring (`author.rs:215`).

Both answer agent permission prompts with `AllowAll`. Studio's agent list is Claude (Opus/Sonnet/Fable/Haiku models) and Codex (`studio.rs:1810-1822`).

**Sandboxing.** None from MTX. Codex modes map to Codex's own sandbox and approval policies (`codex/mod.rs:244-278`). Claude's `bypassPermissions` is refused as root unless sandboxed (`claude/mod.rs:268`). Docs: the Studio agent "is not the isolated Harbor agent" (`specs/reference/studio.md:42-50`).

**Metering [code].**
- `usage.rs` turns each harness's reports into per-turn token deltas and cost, sending `_axel/usage` progress notifications and a final reply (`crates/acp/src/usage.rs:1-28`).
- `pricing.rs` is a hard-coded per-million-token table labelled "estimates only" (`pricing.rs:1-40`).
- Benchmark metering is a separate Python path: `bench/harness/key_proxy.py` appends one line per call to `usage.jsonl`, with route, trial, tokens and `cost_usd` when the provider reports it (`bench/harness/usage_log.py:1-17`).
- The proxy enforces route/model/path allowlists and connection caps (`key_proxy.py:66`, `87-96`). It has **no spend cap**: metering is after the fact.

**A hosted LLM during a *trading* session? No, as far as I found [code].**
- Components run in Wasmtime with fuel at 10B per call and 2B per step, and a 1 GiB memory cap (`crates/runtime/src/host.rs:97-107`). They get no files and no network (`specs/reference/development.md:54-56`).
- RPC is read-only and allowlisted (`specs/guides/bots/writing-a-bot.md:375-377`).
- No provider URLs appear in grader or runtime code. The only `api.openai.com` strings are publish-refusal tests in `publish.rs:1640-1645`.
- *Process* bots are native executables with `MTX_RPC_URL` and a keypair (`writing-a-bot.md:418-436`). In principle one could call an LLM, but:
  - turn walls are 5 s per turn and a 500 ms/step average budget for untrusted bots (120 s for trusted) (`crates/grader/src/session.rs:71-80`);
  - the verifier runs with `network_mode = "no-network"` (`bench/tasks/*/task.toml`);
  - the benchmark grades only components (`--components-only`).
- In-wasm ML exists as an example: `bots/examples/candle-mlp` ships a `model.safetensors`.

**Research harness (RFD 0003) [doc].** Discussion state only. It says "the harness is implemented infrastructure; this experiment is not a deployed adaptation service" (RFD 0003:30-31). Nothing beyond Hermes, the key proxy and usage logs exists for it.

---

## 5. Benchmark harness and ops

**End-to-end trial [code].**
1. `just bench models k n version limit together effort agents cached grading_slots graceful` (`Justfile:654`):
   - checks release identity;
   - preflights models;
   - creates `jobs/bench/<ts>-x<limit>/`;
   - draws `MTX_EVAL_SEED` (32 random bytes) and stores it in `.seed` with umask 077;
   - writes `batch.json`;
   - runs `harbor run` (or `managed_job.py` when graceful) per model (`Justfile:654-800`).
2. **Harbor** (an external tool, installed with `uv tool install harbor`) pulls the *released* dataset from its registry, not from the checkout (`specs/reference/development.md:119-122`, [doc]). It starts the agent container from `ghcr.io/solana-foundation/machine-trading:<tag>-<task>`. Per `task.toml`:
   - agent: 4 CPU, 6 GB, 3,600 s timeout, `user = "agent"`, network `public` or `allowlist`;
   - the only artifact passed on is `/app/bot` minus `target` (`bench/tasks/flash-crash-nvda/task.toml:3`, `51-77`).
3. The agent is **Hermes**, pinned at `v0.23.1` (`Justfile:20`). It reaches the model only through `key_proxy.py` on the docker bridge, using a per-route token. Keys never enter the container (`bench/harness/README.md:24-44`).
4. Practice: `mtx-practice` runs `mtx grade` on `/opt/mtx/practice/*.json` with the verifier's scoring flags (`bench/image/mtx-practice`). There is **no count limit**, only the agent's clock. `time-left` reports the remaining time (`bench/image/time-left`).
5. Verifier: a separate container (`environment_mode = "separate"`, `no-network`) runs `tests/test.sh`. It refuses to run without `MTX_EVAL_SEED` and runs `mtx grade --draw <family> --count 72 --reference … --informed … --jobs 4 --scoring headline --scoring-sessions --components-only --reward/--report/--details` (`tests/test.sh:27-60`). Reward: 0 for doing nothing, 0.5 for the reference, 1 for the informed bot (`test.sh:2-7`).
6. After the batch:
   - `finish_trials.py` merges usage into `result.json`;
   - every file is scanned for keys, writing `.scan-passed` or `.quarantined` (`bench/harness/README.md:46-50`, `130-143`);
   - `just publish` runs.

**Private draws [code].** The seed is SHA-256(`"mtx-eval-seed:" + secret`), the first 8 bytes taken as a u64. Reports carry only SHA-256(secret) (`main.rs:2465-2484`). Session keypairs also derive from the secret, so they replay identically. The agent's `mtx` is built without `generators`, so `GENERATORS` is empty (`crates/grader/src/generators.rs:84-87`).

**Parallelism and resources.**
- [code] A grade runs sessions in parallel with `--jobs`: up to 32 components or 16 process bots, one Unix "bot user" each (`main.rs:603-613`; `session.rs:94`).
- [code] The production worker profile is 8 CPUs and 64 GiB per grading slot and 16 GiB per agent, keeping 25% headroom, with at most 128 slots (`bench/harness/worker_profile.py:7-41`). `just bench` passes these to `mtx_verifier:CachedVerifier` (`Justfile:747-752`).
- [doc] "A trial takes about 8 CPUs while it grades; market-making's verifier alone runs about an hour" (`development.md:145-146`).
- [doc] Six trial slots and three model slots per job, at most 24 graders per worker, needs up to 96 logical CPUs (`bench/harness/README.md:170-182`).

**Checkpoints, drain/resume, regrade [code].**
- Per-session atomic checkpoints for component grades, enabled when `MTX_SESSION_CHECKPOINT_DIR` is set (`crates/grader/src/session_checkpoint.rs:1-40`; `grade.rs:1640-1660`; set by `worker_environment.py:54`). They are refused when an observer or turn host is attached (`grade.rs:1642-1645`).
- `managed_job.py` gives drainable jobs (`TRIALS_MAX` 10,000, `JOBS_MAX` 128).
- `resume_batch.py` and `recovery_verifier.py` regrade a saved artifact without model calls.
- `verifier_cache.py` holds a private anchor cache.
- GitHub reaches the worker through a restricted SSH dispatcher (`ops/bench/bench-dispatch:1-30`).
- Multi-machine is manual: share the seed and copy the job directories (`development.md:181-187`, [doc]).

**Reuse for N entrants × M seeds live.** `mtx grade --draw F --count M --jobs J` per entrant gives fair, deterministic, matched draws. The anchor cache (`--anchors-out` / `--anchors-from`, `main.rs:283-296`) avoids re-running references per entrant. Harbor, Hermes and the key proxy are batch tooling with hour-scale deadlines and no live progress. Sessions run "on no clock" (`development.md:41-42`), so wall-clock pacing for an audience must be added by botshot.

**"Build a strategy in 40 minutes."** The pieces map closely:
- Harbor task with `[agent] timeout_sec`;
- `time-left`;
- an agent image whose `mtx` cannot draw hidden sets;
- practice scenarios;
- a submission locked as the `/app/bot` artifact;
- a hidden verifier.

What is missing:
- a cap on practice runs (unlimited today);
- a *human* entrant path (Studio is local and single-user; `mtx bot pack` gives a tarball with a manifest);
- live progress during the build phase.

---

## 6. Scenario and task authoring

**Format [code + doc].** JSON v1 is the flat layout all shipped files use. v2 has sections `assets/venues/market_model/oracles/actors/faults/tx/mandate/order/scoring`, strict with unknown fields rejected (`specs/reference/scenario-format.md:8-60`; `crates/grader/src/scenario_v2.rs`). `Scenario::save` still writes v1 (`scenario-format.md:16-20`).

Practice sessions are 278–1,746 slots at 2 slots per step (`crates/grader/src/phoenix.rs:185`; measured from `bench/tasks/*/environment/practice/practice-1.json`). Studio's seed scenario is 10 slots (`crates/cli/src/studio/scenarios/practice-101.json`).

**Authoring.**
- Hand-written JSON, or `mtx scenario generate --family` from a registered **generator**. A generator is Rust code: a family in `crates/grader` plus a `GENERATORS` entry (`generators.rs:49-62`, `90+`; `development.md:371-372`). Eight or more generators exist (flash-crash, market-making variants, etc.).
- A new *market* needs:
  - a snapshot built from a `recipe.toml` by forking mainnet (`MTX_FORK_RPC_URL`; `specs/reference/snapshot-recipes.md:1-25`);
  - per-asset calibration files fitted by `mtx market-cal` (`specs/reference/market-calibration.md:1-30`).
- New tasks scaffold with `mtx task new` or the MCP server (`development.md:350-354`).

**Sizes [code, measured with `du`].**
- `snapshots/` is 23 MB across 9 snapshots. Each holds `surfnet.json.gz` (1.9–3.0 MB, about 900 accounts, including the real Phoenix program binaries, with fork slot and program hashes in `manifest.json`), plus `exchange.json` (about 300 KB) and `recipe.toml`.
- `calibration/` is 1.5 MB: 6 asset fits (nvda, qqq, sol-usd, spcx, spy, …), each a `.toml` plus an `.inputs.json` provenance file, and subfolders for correlation, funding, tape, tx_layer and weekend. Raw data is never committed.

**"Fingerprint generation requires Linux" [code].** `mtx task sync` refuses to write `tests/task.fingerprint` on non-Linux: "Platform-dependent floating point in scenario draws must not replace its canonical fingerprints" (`crates/cli/src/tasks.rs:741-766`). Anchor digests also need Linux, root, `just` and Surfpool (`anchors.rs:115`, `331`). In practice, any botshot draw that must match MTX's canonical draws, or be audited later, should be generated on Linux x86.

**Seeds [code].**
- A drawn set is `generator.hidden(count, seed_u64, tell)` with names `hidden-<n>`, stratified by the family's odds (`main.rs:896-900`, `1872-1884`).
- The bot's in-session RNG seed is salted with the secret, so a bot cannot tell which session it is in (`main.rs:2486-2495`).
- A graded set of files without a secret gets fresh random keys (`development.md:38-41`, [doc]).

---

## 7. Records and published outputs

| Artifact | Writer | Format |
| --- | --- | --- |
| `report.json` | `mtx grade --report` | `GradeReport` (`grade.rs:81+`): per-scenario `ScenarioResult` (session report, reward, PnL, bound, disqualified/tampered), anchors, risk stats (worst/tail PnL, max drawdown, Sharpe), scoring, versions (task fingerprint and scoring hash), `eval_seed_sha256`. Exact float round-trip for rescore (`Cargo.toml:27-29`). |
| `reward.json` | `--reward` | Harbor reward map. |
| `sessions/{bot,reference}/<scenario>.json.gz` | `--details` | `SessionDetail` {role, scenario, annotation, disqualified, bound, report, timeline} (`grade.rs:737-763`). `Timeline` holds steps (`StepRecord`: k, slot, mark, index, level, book, fair, bid/ask, impact, trades, position, value, PnL, hold, turn_ms, per-market), transactions, calls, taker orders (`session.rs:394-450`). |
| Trial dir (Harbor) | Harbor + harness | `result.json` (agent_result with tokens and cost), `agent/` (`trajectory.json`, `hermes-session.jsonl`, `usage.json`), `verifier/` (`bench/harness/README.md:101-106`). |
| Batch | `just bench` | `batch.json` plan, `.seed`, `usage.jsonl`, `preflight.json`, `.scan-passed`. |
| Release | `mtx bench publish` | `bench/results/<v>/release.json` (scores and store pointer). On Hugging Face: `<v>/release.tar` (compacted: logs cut to the first 8 KiB and last 24 KiB, no signatures, columnar steps, deduplicated scenarios and sources), `trials.jsonl`, `sessions.jsonl` (`bench/results/README.md:8-54`; `crates/cli/src/tables.rs`, `compact.rs`). |
| Live journals | runtime | `<logs>/<name>.{steps,shadow,fills}.jsonl` (`sidecar.md:14`). |

**Public explorer [code].** `mtx bench export <dir>` writes `index.html` (the review page with `window.MTX_STATIC = true`) and `api/**` JSON, gzipped, which the browser inflates with `DecompressionStream` (`review.rs:312-362`; `review.html:690-725`). GitHub Pages rebuilds when `bench/results` changes (`development.md:203-207`, [doc]).

**Live scoreboard from records?** Only coarsely. Report and details appear when a whole grade ends: minutes for a set of sessions, about an hour for some verifiers. Per-session granularity is possible only through the private checkpoint directory, and only for components without observers. Publication adds batch → HF → Pages latency of tens of minutes; the Pages wait alone is up to 45 minutes (`development.md:646`, [doc]). These records suit the **official post-match record and recap**. A live scoreboard needs a per-step stream (`StepObserver`), which botshot must add.

---

## 8. Product coverage (what an architect needs)

- **Perps with liquidation.** Phoenix Eternal is the only perp venue, on real program binaries in Surfpool (ADR 0012:13-16, 45-63). Multi-market perp sessions share one cross-margin account (`scenario-format.md:277-300`; `writing-a-bot.md:438-455`). Liquidation:
  - by default nothing liquidates, and ending liquidatable means **disqualification**;
  - an optional competing keeper, `venues.perp.liquidator {reaction_slots, check_every_steps}`, liquidates using Phoenix's margin view (`scenario-format.md:462-480`);
  - there is a `scoring.stop_out` risk desk (`scenario-format.md:336`).

  This is the closest fit for **Stop Hunt**. A *hostile entrant controlling order flow* has no implementation: actors are grader-privileged (RFD 0005:38).
- **Lending liquidations.** Kamino with Scope oracle pushes (`liquidation-flash` task; `specs/venues/kamino.md`).
- **Contracts that settle to a revealed value.** Only the **Jupiter Forecast binary fixture**: offline, a fixed historical round, synthetic zero-spread quotes, 1–24 steps, YES quoted 10–90%, winner-takes-collateral, no void or multi-outcome, no strategy-component interface, no benchmark task (ADR 0011:14-17, 69-79). It runs on in-process surfnets through the Surfpool SDK (`crates/grader/src/forecast.rs:34`, `167`). Note that ADR 0011's table still mentions a "Python executor" (line 66), but the code is Rust. **Table Stakes** (sum of hidden numbers) and **Earnings Call** (truth reveal) need a new settle-to-value instrument or a reuse of perp `fair_path` with close-out haircuts (`scenario-format.md` `scoring.close_out`, `net`).
- **RFQ / quote flows.** Implemented as simulated *clients* asking the bot for quotes: `rfq:<symbol>` venue, informed clients with `lead_slots`, bilateral settlement in one transaction both sides sign, reaching components only (`crates/grader/src/actors/library/rfq.rs:1-30`; `specs/reference/actors.md:101`; `bots/rfq-desk`). This fits **Pick-Off** with simulated rather than human order flow.
- **Spot / AMM.** OpenBook and Phoenix v1 spot. Orca and Raydium CLMM pools with whale triggers and competing searchers (amm sessions). Meteora DAMM v2. PumpSwap is proposed only. BisonFi and HumidiFi prop-AMM observations exist; their task is proposed (`specs/README.md:47-66`; `specs/venues/propamm.md:1-15`).
- **Multi-market scenarios.** Several perps (above), spot `markets`, amm pools plus lending. A single scenario takes exactly one venue kind (`scenario-format.md:24`). **The Desk's** "a dozen markets, four desks sharing an exchange" is beyond today's single-entrant session: every session is one bot against grader actors, and shared-market multiplayer is explicitly unbuilt (RFD 0005:8-10, 17).

---

## 9. `mtx-geyser` and the live path

`mtx-geyser` is a cdylib geyser plugin that copies the account, slot and block writes the runtime watches to the runtime's own thread (`crates/geyser/src/lib.rs:1-22`). It is built against Agave 4.3 (Surfpool) or 4.4 (mainnet) plugin ABIs (`crates/geyser/Cargo.toml:14-25`), and is operated on a dedicated non-voting mainnet RPC node (`ops/agave/README.md`). The live path adds:
- host admission and a durable fee/inventory reservation before transmit;
- guarded TPU/RPC/Jito delivery;
- finalized-receipt reconciliation (`specs/reference/live.md:36-53`; `sidecar.md:628-646`).

For a *simulated* competition this machinery is irrelevant, apart from one useful fact: the same plugin loads into a real-time **surfnet** and is controllable over the control and event sockets (`crates/grader/tests/live_control.rs:1-9`). For on-chain *settlement* of botshot pots, escrow or commitments, nothing in it helps. It trades Phoenix and pools with strategy wallets and has no escrow, payout or commit-reveal programs. The README warns it is unaudited (`README.md:13-20`).

---

## 10. Developer and deployment prerequisites

- **Toolchain [code].** Rust 1.97.1 (`rust-toolchain`), the `wasm32-wasip2` target for bots, and `just`. Surfpool comes through Cargo from a pinned git revision (`Cargo.toml:38-43`). `development.md:11-14` still names surfpool#902, which is stale against the `Cargo.toml` pin (#1002).
- **Benchmark only [doc].** Docker with buildx, Harbor, `uv`, the `hf` CLI with `HF_TOKEN`, provider API keys, and a mainnet RPC (`MTX_FORK_RPC_URL`) to build snapshots (`development.md:6-20`).
- **Linux only [code].** The verifier, canonical fingerprints and anchor digests. Bot-user isolation needs root (`session.rs:94`). macOS works for bots and Studio (`bot_check.rs:65`).
- **No local validator** is needed for grading, which uses in-process surfnets. Validators are needed only for `just risk-validator-check` and live (`docs/README.md:101`).
- **Memory [code + doc].** Each component is capped at 1 GiB, about two sessions per 6 GB. mimalloc is used because glibc arenas grew past the limit at 144 sessions (`main.rs:21-24`). Production: 64 GiB per grader slot, 16 GiB per agent (`worker_profile.py:16-19`).
- **Timings [doc].**
  - New-bot `cargo build` is about 15 s on a warm cache; a market starts in under a second (ADR 0010:48-56).
  - A session takes "a minute or two for most bots, about four at worst" (`flash-crash-nvda/task.toml:33-38`).
  - A prediction run takes "a few seconds" (`studio.md:37`).
  - The fast gate ladder takes about 30 minutes (`gates.md:188`).
  - No full `mtx` build time is documented. The Docker build pins `CARGO_BUILD_JOBS=6` because "memory, not CPUs, bounds a Solana build" (`bench/image/Dockerfile:40-42`). [unverified]

---

## Closing

### (a) Reusable as-is
- `mtx grade` / `grade::grade`: deterministic sessions, secret-seeded matched draws, reference and informed anchors, reports, rescore, detail files.
- Scenario format, generators, snapshots and calibration for perp, spot, amm and lending markets.
- Wasm strategy host: fuel and memory caps, no network, mandate audit.
- Bot SDK, `bot new/check/pack`.
- `mtx_core::control` and `mtx_core::events` clients, if botshot uses the live runtime on a surfnet.
- Static review/export page for post-match recaps.
- Key proxy and `usage.jsonl` metering as a pattern for hosted-model calls (formats 7–12).

### (b) Reference only; rebuild
- Studio, which is single-user, single-session and grants editing to anyone with the token.
- The `scenario play` viewer.
- Harbor/Hermes batch orchestration, which is hour-scale and has no live progress.
- The publication pipeline (HF, Pages).
- `mtx-acp`, which serves coding agents rather than trading agents.
- The live delivery and risk stack.

### (c) Integration options, ranked
1. **Link crates (`mtx-grader`, `mtx-core`) as a git dependency, wrapped in a botshot match service.** This is the only route to per-step data during a grader session (`StepObserver`; `GradeOptions.observer`/`host`, `grade.rs:599-611`) and to custom pacing. Costs: unpublished crates, about 1,258 packages, a pinned Surfpool git revision, and daily churn.
2. **Long-running MTX process: live runtime as a geyser plugin in a real-time surfnet.** It has a control socket (add/pause/resume/kill, 20 µs round trips per `sidecar.md`) and an event stream with step, trade and fill events. Evidence: `live_control.rs`. Limits: no grader actors, scenario paths or scoring; a lossy stream capped at 16 subscribers; Phoenix-centric; tested only as an ignored integration test.
3. **Drive the CLI as a subprocess.** It is simple and stable to script (JSON stdout, exit codes 0/1/2/64). It gives results only at the end of a grade, so it fits qualification rounds, the official record and the regrade path, not live screens. A small MTX change (a `--events` flag streaming `StepTrace` as NDJSON) would move this option to first place.

### (d) Surprises
- **Docs reboot on 2026-12-05.** ADR and RFD numbers were reused, and code comments still cite old numbers (`main.rs:207`, `live_control.rs:1` → "rfd/0004", now task evidence). RFD 0005 says the maintainers' **twelve earlier competition sketches lived in `docs/botshot`** at pre-reboot revision `20e39f1b` (RFD 0005:46-47). The name and format list overlap Games.md. [unverified: not fetched]
- **Churn.** 50 commits in the two days before the snapshot, all by one author, mostly `runtime`. The clone is shallow, so longer history was not visible.
- **Doc/code drift.** Event protocol 2 vs 3. Surfpool #902 vs #1002. The "Python executor" in ADR 0011.
- **License.** There is no root LICENSE file. The workspace declares `license = "MIT"` (`Cargo.toml:12`); `mtx-acp` is Apache-2.0 with a LICENSE file (imported from Axel).
- **No wall clock.** Grader sessions wait for the bot, so "live" matches need an external pacer. Process bots get 5 s per turn and 0.5 s per step on average, which is tight for an LLM call per step.
- **Single-entrant sessions only.** Simulator actors are privileged, and shared-market multiplayer is explicitly unbuilt (RFD 0005).
- **Private vs public.** Hidden draws depend on a host-held secret and on agent images built without generators. Operator sidecars (e.g. "luthor") are private (`sidecar.md:6`). Published results exclude seeds and keys and are scanned for them.
