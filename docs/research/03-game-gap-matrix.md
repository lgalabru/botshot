# 03: Per-game gap matrix (botshot × MTX)

Scope: the 12 formats in [`Games.md`](../../Games.md) (product intent, the source of truth), the 13 PR #171 drafts (`docs/botshot/` in MTX at merge commit `32fd777`, written 2026-12-03), RFD 0005 (`docs/rfd/0005-competition-formats.md` in MTX, what survived the reboot), spot-checked against MTX `main` @ 0bb8bda (2026-12-11). All `path:line` references are relative to the MTX repo root at that revision unless they start with `drafts/` (meaning `docs/botshot/` at the PR #171 merge commit). Nothing was built or run.

Verification marks:
- **confirmed**: the claim matches current `main` at the cited line.
- **stale**: the claim was true when written, or its link was, but `main` has moved on (the content was relocated, superseded or extended).
- **unverified**: the claim is about something that doesn't exist or could not be located. For claims that something is *absent*, "confirmed" means a targeted grep and the spec both show nothing.

## 0. Where the drafts' links point now

| Draft link (pre-reboot) | Current home on `main` |
| --- | --- |
| `docs/actors.md` | `specs/reference/actors.md` |
| `docs/scenario-format.md` | `specs/reference/scenario-format.md` |
| `docs/sidecar.md` | `specs/reference/sidecar.md` |
| `docs/grading.md` | `specs/reference/grading.md` (+ `specs/reference/scoring-migration.md`) |
| `docs/DESIGN.md` (risk & accounting) | `docs/adr/0004-mandate-and-authority.md` (authority, budgets), `docs/adr/0003-strategy-lifecycle.md` (lifecycle) |
| `docs/CONTRACTS.md` | `specs/contracts/{live-risk,live-execution,benchmark,prediction}.md` |
| `docs/rfd/0009-shared-execution-risk.md` | folded into ADR 0004 ("shared budgets", `docs/adr/0004-mandate-and-authority.md:14-16`) |
| "pending RFD 0012" (strategy-design tools) | `docs/rfd/0003-strategy-research-harness.md` (still discussion) + `docs/adr/0010-studio-research-loop.md` |
| `crates/runtime/src/host.rs`, `crates/runtime/src/desk.rs`, `crates/grader/src/session.rs`, `bench/tasks/*` | unchanged paths |

Since the drafts were written, three things landed on `main` that matter to games but that the drafts don't mention:
- the `TurnHost` seam: an outside party plays a session's turns while the grader moves the world and scores (`crates/grader/src/session.rs:147-158`);
- the prediction-market ADR and its offline binary resolve/redeem fixture (`docs/adr/0011-prediction-market-support.md:13-16`, `crates/grader/src/forecast.rs:1-9`);
- ADR 0004's live-host reservations of portfolio, wallet and strategy budgets (`docs/adr/0004-mandate-and-authority.md:14-16`).

## 0.1 MTX facts every sheet relies on

| Fact | Where |
| --- | --- |
| A session is one bot against one scenario in a fresh offline world. There is no multi-entrant session. | `crates/grader/src/session.rs:1-2,19-22` |
| The `mtx-turn-1` protocol: the world waits for the bot each step, up to `turn_wall_ms`. Sends that arrive while the world moves are refused. | `crates/core/src/turns.rs:1-14,63-65`; `TURN_WALL` = 5 s at `crates/grader/src/session.rs:72` |
| Wasm host: no files, env or network, seeded randomness. Fuel per call and per session; memory capped. | `crates/runtime/src/host.rs:7-13` |
| Limits are mostly constants. `FUEL_PER_CALL`, `FUEL_PER_STEP` and `MEMORY_BYTES` (1 GiB) are fixed; only `session_fuel` and an optional wall deadline are load parameters. | `crates/runtime/src/host.rs:97,103,107,625-632` |
| The desk reads the market, calls `step`, cuts the sheet to the mandate, checks it and sends. `WasmBot` is concrete over `WasmStrategy`, with no strategy trait at that point. | `crates/runtime/src/desk.rs:1-6,254-256` |
| Process bots receive the session keypair (`MTX_KEYPAIR`). This conflicts with the drafts' rule that only the MTX host holds keys. | `crates/kit/src/env.rs:19-21` |
| Library actors trade from their own wallets through seats. They run in perp sessions only, and in multi-market sessions only on the primary market. | `specs/reference/actors.md:9-15`; `specs/reference/scenario-format.md:312` |
| A scenario has exactly one venue kind (perp, spot, lending or amm). | `specs/reference/scenario-format.md:28` |
| The step tape can carry trades with taker and maker identities. | `crates/core/src/turns.rs:175-198` |
| Determinism and replay rely on no clock plus fuel. There is no notion of replaying saved *model answers*. | `crates/grader/src/replay.rs:1-19` |
| Hashed identities exist: `component_sha256` and the checkpoint identity (grader, snapshot and component hashes), plus `eval_seed_sha256`. | `crates/grader/src/saved_anchors.rs:356`; `crates/grader/src/session_checkpoint.rs:89-103`; `crates/grader/src/grade.rs:100` |
| Benchmark scoring has settled on one anchored scorer (nop 0, reference 0.5, informed 1). That is not a raw-return leaderboard. | `specs/reference/scoring-migration.md:3-5` |
| Live host (not the sim): durable reservations, hash-framed append-only WAL, per-step journal, and a sidecar whose event stream can drop events (`lagged`). | `docs/adr/0004-mandate-and-authority.md:14-16`; `crates/runtime/src/live/risk/wal.rs:1`; `crates/runtime/src/live/journal.rs:1-4`; `specs/reference/sidecar.md:12-13,222` |

---

## 1. Per-game requirement sheets

Each sheet has the same shape: **Game** (Games.md) · **Draft pilot** · **Dropped or changed** · **MTX claims checked** · **Add inside MTX** · **botshot** · **On-chain (Games.md version)** · **External deps** · **Numbers, failure rules, acceptance**.

### 1. The Squeeze

**Game:** a battle royale on one shared sim market. The VRAM cap halves every 10 min (16 GB down over 7 rings); the host swaps in each team's smaller model; the bottom slice by PnL is cut; dropping a size early earns a multiplier.

**Draft pilot:** one Wasm bot per level (4 levels × 8 entries = 32 bots), with fuel and memory shrinking per level. Every round starts on fresh, matching markets with equal balances. Ranking is the sum of % returns. The early-drop bonus is dropped (`drafts/01-the-squeeze.md:16-25`).

**Dropped or changed:**
- VRAM and GPU models are replaced by Wasm fuel and memory. The draft itself notes that halving these may not degrade trading.
- The *shared* market becomes separate matched copies.
- The early-drop multiplier, which Games.md calls "the live decision", is gone.
- Elimination becomes cumulative ranking: MTX ranks, botshot eliminates.
- The live model hot-swap with state carry-over is deferred.
- The on-chain weight-hash commitment and spectator betting are absent.

**MTX claims checked:**
- Wasm bots with fixed compute and memory limits: **confirmed**, `crates/runtime/src/host.rs:97-107`. Memory and per-call fuel are constants, so an organizer-set ladder is genuinely missing.
- Hidden scenarios: **confirmed**, `bench/tasks/README.md:40-43`.
- "Not GPU limits": **confirmed**. No network or devices (`host.rs:7`); embedded models are CPU candle inside Wasm (`crates/kit/src/nn.rs:1-10`).

**Add inside MTX:**
- Per-load limit profile (fuel per call and per session, total memory, I/O bytes), capped by host hard limits and recorded.
- Submission registry keyed by hash, with an interface-version check. Start from `component_sha256` at `saved_anchors.rs:356`.
- A matched-round evaluator with separate statuses for invalid, timeout, rule break and cancelled.
- Later: hand-off of state, orders and holdings between levels.

**botshot:** countdown, eliminations, level choices, standings. The GPU variant needs a separate GPU service reached through the model bridge.

**On-chain:** commit every rung's weight hash before start; spectator betting on the next cut.

**External deps:** for Games.md fidelity, organizer GPUs with an enforced VRAM cap that counts weights, KV cache and activations and blocks CPU offload.

**Numbers, failure rules, acceptance:**
- 4 levels, 8 entries; limits set after measuring reference bots.
- An organizer failure cancels the common round; exhausting fuel follows the published player-failure rule.
- Test exact limit boundaries, memory split across allocations, changed files, and a crash during save.
- Saved inputs must reproduce rankings.

### 2. Stop Hunt

**Game:** 1v1 bracket. Each team ships a leveraged Trader and a Hunter that spends capped order flow in the *opponent's* market to liquidate it. Matches run 5–8 min split-screen. Flat positions must bleed. 16 teams take 60–90 min.

**Draft pilot:** Traders face *built-in* hunters on identical scenarios, then seeds swap for leg 2. Ranking is account value after fees, and a liquidation ends the leg. One of two anti-idle rules gets tested (a minimum position window, or a forced equal start position) (`drafts/02-stop-hunt.md:17-26`).

**Dropped or changed:**
- The player-built Hunter, half of what a team brings, is deferred.
- The draft says staying out "should be allowed" if the task is protection, which contradicts Games.md's "flat positions need to bleed".
- GPU models become Wasm.
- On-chain bracket markets and escrow are absent.

**MTX claims checked:**
- An actor library with hunters, informed traders and liquidators: **confirmed**, `specs/reference/actors.md:48,54,58`. Caveat: `stop_hunters` push price through round levels and do not target a given trader's liquidation price. `liquidator` is a lending actor. The perp liquidation keeper is separate (`specs/reference/scenario-format.md:462-470`).
- Actors have trusted simulator access: **confirmed**. They use session keyring keys (`actors.md:11`), and informed actors see future levels (`actors.md:48`).
- The session loop runs one entrant: **confirmed**, `session.rs:1-2`.
- The link to `docs/actors.md`: **stale**, now `specs/reference/actors.md`.

**Add inside MTX:**
- A constrained adversary seat: verified identity, allowed markets, starting assets, a turnover budget that buy/sell loops cannot reset, max loss, order size, and an open-order cap. Ordinary checked orders only.
- A two-market lockstep turn schedule with a published ordering rule, reversed in leg 2.
- A liquidation proof record (tx, collateral, debt, bankrupt flag).
- An end-of-match valuation rule.

**botshot:** teams, bracket, clocks, health bars, broadcast delay for private positions, GPU hosting.

**On-chain:** bracket prediction markets, pot escrow, payouts.

**External deps:** GPUs, for the Games.md version.

**Numbers, failure rules, acceptance:**
- 4 players across 2 markets; one action list per player per turn.
- A risk pause or failed order is not proof of liquidation.
- Test self-funding, budget reset loops, simultaneous liquidations, and a crash before the final tx is saved.
- Identical bots swapping roles must show no lasting advantage.
- Calibrate budget against liquidity before adding player hunters.

### 3. Pick-Off

**Game:** model market makers quote bid and ask on a token. Spectators with wallets and play balances trade against them, and a random slice secretly sees where fair value is heading. Bots rank on PnL plus volume share; humans on what they extract. Needs a crowd of 50 or more, backfilled with noise bots.

**Draft pilot:** each bot gets its own desk. A spectator RFQ for a fixed size goes to all desks, which reply by a deadline; the spectator picks a price, or the best price wins with seeded tie-breaks. Play balances, noise-bot backfill. Ranking is profit after fees, with volume a *qualifier* and not added to PnL (`drafts/03-pick-off.md:16-27`).

**Dropped or changed:**
- Continuous two-sided quoting on one shared book becomes request-for-quote. Spectators no longer "swarm" a resting soft quote.
- The volume-share score component is removed.
- GPU becomes Wasm.
- Sub-second on-chain spectator trades are absent.

**MTX claims checked:**
- Market-making tasks: **confirmed**, `bench/tasks/market-making-cbrs/`.
- Random and informed traders: **confirmed**, `actors.md:47-48`.
- RFQs: **confirmed**, `actors.md:57,101-112`.
- Clients are only built-in actors: **confirmed** (`actors.md:57`). There is no external request path.
- Two-party trades: **confirmed**. Fills settle as one transaction both sides sign, but only because *the grader holds both keys* (`actors.md:107-112`). Spectator-signed settlement is new.

**Add inside MTX:**
- External RFQ intake (request id, seat, side, integer qty, expiry turn) and multi-desk offers.
- Accept-once with joint reservation of both sides; host-signed settlement.
- An unknown result keeps assets reserved.
- Private tips with recipients, release turn and hash.
- Reports that separate crowd fills from generated fills.

**botshot:** spectator identity and wallets (optional, and not sybil-proof), play-balance grants, tip lottery, backfill config, screens, standings.

**On-chain:** hundreds of small spectator trades with sub-second fills, which is the stated Solana fit.

**External deps:** a live crowd of 50 or more; GPUs.

**Numbers, failure rules, acceptance:**
- 4 bots, 64 spectators, 1 pending request each, 2 accepts per spectator per turn.
- Reject visibly; never silently delay. A disconnect blocks new actions but keeps fills.
- Test double accepts, simultaneous accepts, expired prices and late tips.
- Total assets must be conserved.
- Compare best-price routing with spectator choice.

### 4. The Pit

**Game:** 8–12 small LMs (4 GB cap) each hold a random bag and a secret target bag, and haggle swaps in one public chatroom. Lying and prompt injection are legal. Spectators pay to post. Four 15-min rounds.

**Draft pilot:** 4 agents and 3 assets. Chat is free, but binding offers state exact legs, and the recipient accepts by offer id. Fixed model turns. 4 short rounds with fresh bags (`drafts/04-the-pit.md:16-21`).

**Dropped or changed:**
- Field size shrinks from 8–12 to 4.
- The VRAM-capped SLMs become unspecified hosted models; the draft points GPU limits at the Squeeze service.
- Paid audience posts and the pot are omitted.
- On-chain atomic swaps are absent.
- Scoring becomes weighted distance-to-target improvement. Games.md never defines a score.

**MTX claims checked:**
- RFQ, two-party trades, balances, structured actions: **confirmed**, `actors.md:107-112` and `desk.rs:1-6`.
- No negotiation rules, chat or target scoring: **confirmed absent**. A grep for chat/negotiat in `crates/` finds only unrelated hits.
- The link to `docs/actors.md`: **stale**.

**Add inside MTX:**
- Two-asset offers (offerer, allowed acceptor, legs, sequence, expiry) with reservation while open.
- Atomic both-or-neither accept, and an accept-vs-cancel race with exactly one winner.
- A distance-to-target scorer with integer weights.
- A generator that proves the targets reachable by building a legal swap path first.
- Chat stored in the match record with bounded size.

**botshot:** model serving, chat moderation, injection-safe handling (opponent text never reaches keys or controls), offer and holdings UI.

**On-chain:** deals settle as atomic swaps; paid messages are transactions into the pot.

**External deps:** hosted SLMs, or a VRAM-capped GPU service.

**Numbers, failure rules, acceptance:**
- 8 open offers and 1 completed swap per player per turn.
- Chat: 2,048 B per message and 32,768 B of history per player per round, with a published trim rule.
- Test duplicate accepts, accept-vs-cancel, overflow and host impersonation.
- Show that honest scripted negotiators improve their bags before trying LMs.

### 5. Secret Ingredient

**Game:**
- An unseen sim market and dataset are revealed; each team gets the same GPU and 40 min to train.
- A hidden validation stream updates the leaderboard every minute.
- At the buzzer, weights are hashed on-chain; then 30–40 min of live trading.
- Teams may call a "pit stop" to retrain mid-match.

**Draft pilot:** teams code, tune or train small models but must submit a Wasm bot. 40 min build plus 20 min show, if grading fits. The live leaderboard runs on practice scenarios. An atomic lock at the deadline. No pit stop (`drafts/05-secret-ingredient.md:14-24,51-52`).

**Dropped or changed:**
- GPU training on the show clock becomes a Wasm build.
- The leaderboard is practice feedback, explicitly *not* a hidden validation set.
- The pit stop is cut.
- The show phase shrinks from 30–40 min to 20 min.
- "Rules nobody has seen" becomes the existing task framework. The draft doesn't size the per-event authoring of a novel market.

**MTX claims checked:**
- "Pending RFD 0012": **stale**. Superseded by `docs/rfd/0003-strategy-research-harness.md:1-17` (still discussion) and the Studio ADR 0010.
- Bot creation, practice runs, packaging, hidden tests: **confirmed**, `specs/guides/bots/writing-a-bot.md:330-337` (`mtx bot new/run/practice/check/pack`) and `bench/tasks/README.md:40-43`.
- Not mentioned by the draft: ACP drivers for Claude Code and Codex with usage metering (`crates/acp/src/lib.rs:1-4`, `crates/acp/src/usage.rs:1-20`).

**Add inside MTX:**
- Experiment records (bot hash, scenario set, limits, result, status, compute used).
- Atomic submit and lock that ignores the build folder and records toolchain versions.
- Candidate comparison on the same cases, with final sets excluding practice cases.
- Scenario secrets kept out of workspaces.

**botshot:** isolated team workspaces with equal compute, models or GPUs, clocks, resets, broadcast.

**On-chain:** the hash at the buzzer (proves identity, does not store the file); betting odds moving through training.

**External deps:** per-team GPUs (Games.md version); a coding agent per team (likely, given the 40 min).

**Numbers, failure rules, acceptance:**
- 2 concurrent runs and 40 practice evaluations per team.
- Interrupted builds can't be submitted; failed experiments still use the budget.
- Test uploads at the deadline, a coordinator crash after lock, and leakage through logs or caches.
- Rerunning the locked bot must reproduce results.
- Rehearse with 4 teams.

### 6. Paper Trail

**Game:**
- Fictional companies trade as tokens on an on-chain market traded by a crowd of 100 or more.
- A lottery makes some spectators insiders, who pick a company and event that fixes a price jump at reveal.
- Models see only the ledger and keep memory in a one-transaction case file.
- Scoring is time-integrated probability on the true events.
- If the models' combined belief busts an insider, the insider forfeits.

**Draft pilot:** simulated participants, 3 companies, 4 labels including "none". Models *predict without trading*. A heat map. A case file capped at 1,024 B as a game rule. Brier scoring. No insider busting (`drafts/06-paper-trail.md:16-24,50-55`).

**Dropped or changed:**
- The crowd (the game's premise) becomes simulated traders.
- Insiders, the lottery and busting are removed.
- The on-chain market and on-chain case file are removed.
- The draft argues tx size and account storage differ. True, but Games.md's bound is the *single-transaction rewrite*, which does cap the payload. This is a framing disagreement, not an error.

**MTX claims checked:**
- Informed, decoy and random traders: **confirmed**, `actors.md:47-51`.
- Reference bots told the roster: **confirmed**, `actors.md:78-93`.
- **Gap the draft missed:** library actors run only in perp sessions (`actors.md:14-15`) and only on the primary market of a multi-market session (`scenario-format.md:312`). A 3-company pilot needs informed and decoy actors on every market.
- Starting point the draft didn't cite: step tapes carry taker and maker identities (`crates/core/src/turns.rs:175-198`).

**Add inside MTX:**
- A prediction task type: per-turn bounded tape slice in, probabilities (integers summing to 10,000 per company) plus the next case file out.
- Brier scoring as `1 - error/2`, all turns weighted equally.
- Stateless calls with a versioned case-file compare-and-swap.
- Multi-market library actors.
- Queries limited to revealed data, with roles kept secret.

**botshot:** heat maps, audience roles, the later insider lottery (sybil resistance, choices locked before reveal), post-game audit.

**On-chain:** the market itself, the case-file account rewritten per tx, the public dataset after each match.

**External deps:** a crowd of 100 or more; GPU service enforcing statelessness; bot-driven training data before the first event.

**Numbers, failure rules, acceptance:**
- 120 turns, 64 KiB input per turn, 1 update per turn.
- An invalid update keeps the previous prediction and counts an error.
- Test identity leaks, future queries and repeated writes.
- Beat uniform guessing and match an informed reference; hold out actor-mix combinations, not just seeds.

### 7. Fine Print

**Game:**
- Every team gets the same model, tools and sim market; the entry is a prompt of about 1 KB posted on-chain in one legacy tx (1,232 B), public on posting.
- Three 15-min heats, with rewrites between heats.
- Copying is legal and kept unattractive by price impact (copies split fills).
- Several copies per prompt are averaged.
- A crowd-owned seat with paid line edits.

**Draft pilot:** each entry gets its own copy of the scenarios. Prompts lock per heat; balances reset. 3 seeds per prompt; ranking is average return after costs. 1,024 B UTF-8, with no tx-size assumption (`drafts/07-fine-print.md:14-26`).

**Dropped or changed:**
- **The "copies compete for the same fills" property is removed.** The draft says so (`:25-26`) and defers a shared market (`:55-59`).
- On-chain posting, chain-enforced size and version history are dropped.
- The crowd seat is deferred.

**MTX claims checked:**
- Market data and trading in `desk.rs`: **confirmed**, `desk.rs:1-11`.
- Trading limits: **confirmed**. The sheet is cut to the mandate (`desk.rs:2-4`).
- Separate scenarios and reports: **confirmed**.
- Wasm can't call a model: **confirmed**, `host.rs:7` and `writing-a-bot.md:356`.
- "RFD 0012": **stale** (now RFD 0003).
- Unmentioned starting points:
  - `TurnHost` (`session.rs:147-158`) lets an external host play turns while the grader scores.
  - The 5 s `TURN_WALL` (`session.rs:72`) already matches the draft's 5 s deadline.
  - Process bots get the keypair (`kit/src/env.rs:19-21`), so the bridge must not be built as a process bot.

**Add inside MTX:**
- **Model bridge.** Observation in (session/turn ids, market, permitted actions, remaining limits, bounded history); typed action list out.
- Strict validation (unknown fields, invalid numbers, unsupported actions mapped to error codes).
- No code execution; no self-modification of limits.
- Store exact inputs, answers, refusals, model version and usage; replay saved answers.

**botshot:** prompt entry and revisions, model hosting, equal compute, registration, screens.

**On-chain:** the prompt tx (size limit plus version history); crowd line-edit micropayments to the pot.

**External deps:** one hosted, version-pinned model (open weights per Games.md Q5).

**Numbers, failure rules, acceptance:**
- 1 call and 8 actions per turn, ≤2,048 output tokens, 5 s deadline.
- Late or invalid answers mean no action and no repair call.
- An organizer outage pauses or cancels the heat.
- Baselines: do-nothing, fixed rules, several prompts.
- Measure 8 entries × 3 runs before promising a heat length.

### 8. The Desk

**Game:**
- An RTS: 4 human desk heads share one exchange with a dozen markets and hire identical role agents (MM, trend, arb, scout) that draw a wage per minute.
- The sim shifts (listings, halts, volatility).
- 20-min games, 8 players in about 75 min.
- Each agent is a wallet, and each order to the swarm is a paid tx.

**Draft pilot:** 4 teams, 3 markets, ≤4 agents per team. Agents are public Wasm reference bots, each with its own account funded from the team budget. Teams play separate copies of the same markets (`drafts/08-the-desk.md:16-26`).

**Dropped or changed:**
- The shared exchange becomes separate copies, so desks no longer move each other's prices.
- 12 markets become 3.
- LLM agents become Wasm reference bots.
- "Every order is a transaction paid from treasury" (the price on micromanaging) is gone.
- Agent wallets on-chain are absent.

**MTX claims checked:**
- Runtime controls (start, upgrade, pause, remove, mandate): **confirmed**, `specs/reference/sidecar.md:12`, but they belong to the *live* runtime, not the sim.
- `rfd/0009` shared-risk: **stale**. Folded into ADR 0004, which now says admission "reserves portfolio, wallet and strategy budgets durably" (`adr/0004:14-16`), so "we still need a team budget" is partly stale for live.
- Fee-vs-full accounting distinction: **confirmed**, now at `adr/0004:87`.
- Market and actor combinations are restricted: **confirmed** (one venue kind, `scenario-format.md:28`; multi-market limits at `:310-325`).

**Add inside MTX:**
- Sim-side fleet commands (hire, allocate, retire, status) carrying match, team, command number and expected account version.
- Atomic hire (reserve plus start); retire as stop, cancel, close/transfer, then return.
- A team ledger (free, assigned, reserved, paid, debts, unpaid wages, holdings) in integer units, with wages by game time.
- Shared team-budget checks alongside per-agent mandates.

**botshot:** agent catalogue and roles, player controls, wages config, team-radio broadcast, bracket.

**On-chain:** agent wallets, funding, wages and recalls as visible transfers; tx-priced orders.

**External deps:** none for the pilot; hosted model for LLM agents and the orchestrator-agent variant.

**Numbers, failure rules, acceptance:**
- Running out of money stops trading and starts orderly cancellation; positions are not erased. An unvaluable holding means score unavailable, not zero.
- Test concurrent hires, repeated retires, wages during pauses, and a restart mid-allocation.
- Make sure no single dominant bot exists.

### 9. Burn Rate

**Game:**
- Each agent pays per token for its own model calls from a menu (cheap to expensive) out of its trading wallet.
- Prices double every 10 min; a wallet at zero is switched off.
- Last agent running or richest at 60 min wins.
- Orders must come from paid calls. x402-style micropayments.

**Draft pilot:** separate matched markets; 2 fixed-version models. Teams submit a small program that chooses when and which model to call and what context to send; only the model's returned actions become orders. Fixed finish with *no* escalation in trial 1 (`drafts/09-burn-rate.md:14-24`).

**Dropped or changed:**
- The doubling "blind" is removed for trial 1. The draft points out it does not force an idle agent to spend, a real design hole in Games.md.
- Shared market becomes separate markets.
- On-chain micropayments are absent.

**MTX claims checked:**
- Fee records track transactions, not model calls: **confirmed** (`adr/0004:14-16`, fee admission).
- Code can trade without a model: **confirmed**.
- Unmentioned: `crates/acp/src/usage.rs:1-20` meters per-turn token usage for coding agents, and `crates/acp/src/pricing.rs:1` holds a price table, but "estimates only". It is a pattern, not a receipt.

**Add inside MTX:**
- Bridge receipts: call id, input and model hashes, price-list version, token counts, reserved amount, final charge.
- Reserve max charge then settle once; usage is never invented.
- Single-use, expiring trade permission bound to the exact answer.
- Model costs kept separate from trading fees.
- **Implied but not stated:** a host import for a Wasm policy to *request* a model call, since Wasm has no network (`host.rs:7`).

**botshot:** model hosting, usage metering, price publication, balance and burn-rate display.

**On-chain:** the wallet balance is the budget; per-call x402 micropayment to the host.

**External deps:** 2+ hosted models with trusted usage metering.

**Numbers, failure rules, acceptance:**
- 1 pending call and 1 action list per player per turn; context and output caps bound the max charge.
- The price is fixed at acceptance; a timeout is not proof the call was free.
- Test receipt replay, changed answers, over-reserve usage, and two actions spending the last balance.
- Compare always-small, always-large, interval and event-triggered policies.

### 10. Earnings Call

**Game:**
- Each round, the sim invents a company with a hidden situation; an LLM CEO knows the truth and may dodge but not lie, with a referee model checking.
- Agents bid on-chain, from the trading bankroll, for question slots; the winner hears the answer 30 s early.
- The token trades throughout and settles at true value.
- Spectators see answers at once and may trade and bid.
- Six 10-min calls.

**Draft pilot:**
- Fixed hidden facts and allowed questions with approved answers or refusals; rewording only if checkable, else templates.
- 3 companies, 4 analysts, 6 rounds; winners hear answers 3 turns early.
- Sealed-bid auction with reserved bids; settle at hidden value (`drafts/10-earnings-call.md:14-23,33-43`).

**Dropped or changed:**
- The free-form evasive CEO becomes approved answers. The draft states a referee model "cannot guarantee truth either".
- **Spectators seeing answers immediately**, a core "why watch" in Games.md, becomes a delayed spectator stream.
- Spectator trading and slot bids are deferred.
- On-chain auction becomes an off-chain sealed bid.

**MTX claims checked:**
- Scripted markets and informed traders: **confirmed**, `actors.md:48`.
- No auctions, private answer schedules or executive: **confirmed absent** by grep.
- Settle-to-true-value: no direct support. The closest start is the offline binary resolve/redeem Forecast fixture (`adr/0011:13-16`), which is new since the draft.

**Add inside MTX:**
- Private timed release: question id, fact and answer hashes, recipients, private and public release turns; referee-only facts.
- Sealed-bid auction on the seat ledger: one bid per slot, seeded tie-break, winner pays, refund otherwise, idempotent.
- Refund and cancel the window if no valid answer.
- Settle holdings at the hidden value; question costs come out of PnL.

**botshot:** question bank, approved wording, CEO and referee models, narration, auction screens, stream delay.

**On-chain:** slot auctions paid from the trading bankroll.

**External deps:** CEO LLM plus referee LLM; an approved-answer authoring workflow.

**Numbers, failure rules, acceptance:**
- An organizer delay must not shorten the winner's advantage.
- Test leaks via logs and reconnects, repeated bids, and release exactly at a boundary.
- Baselines: no questions, random questions, good questions.
- Measure each question's information value before allowing free text.

### 11. Table Stakes

**Game:**
- 8 agents, each dealt a private 1–13 card; a contract settles at the sum of all 8.
- Two rotating blinds must post a forced two-sided quote (min size, max width), then 90 s of trading with free (possibly false) chat.
- Forced quote size doubles every 10 min; a zero stack is out.
- Spectators see numbers and private reasoning live, bet on busts, and pay to advance the blind.
- Deal committed on-chain; multi-table merge.

**Draft pilot:**
- 4 agents (contract range 4–52); a separate simulated account book.
- Sellers lock 52 chips per contract; no uncovered sales.
- Scripted players first, LLMs later.
- Keep the engine *separate* from MTX unless bounded-payout contracts help other tasks (`drafts/11-table-stakes.md:14-25,63-64`).

**Dropped or changed:**
- Field shrinks from 8 to 4.
- Full collateral may suppress trading (the draft flags this).
- **Live hole-card view** becomes "after the hand or on a delayed stream".
- Spectator betting and paid clock changes are dropped.
- On-chain chips and settlement are dropped.
- Possibly not an MTX engine at all.

**MTX claims checked:**
- Order books: **confirmed** (Phoenix perp; OpenBook spot `specs/venues/openbook.md:5-6`).
- Quoting requirements: **confirmed but observe-only**. Obligations are "reported, not scored: a shortfall is no breach" (`scenario-format.md:385-419`), so they cannot force a quote.
- No arbitrary-value payout: **confirmed**. ADR 0011's binary Forecast fixture is a partial start, binary only.

**Add inside MTX** (if built there):
- Shared multi-seat lockstep book with published priority and self-trade prevention.
- Integer chips with reservations for bids and max liability.
- Enforced forced quotes; eliminate before the deal anyone who can't fund one.
- Commit–reveal of the deal: hash of match, hand, seat, number and a long secret.
- Pay once and conserve chips.

**botshot:** seats, table merges, blind schedule, model calls, chat, delayed hole-card broadcast.

**On-chain:** chips as tokens, on-chain settlement, deal commitment, spectator bust betting, paid blind advance.

**External deps:** shared hosted model.

**Numbers, failure rules, acceptance:**
- 40 hands, 4 open orders per player, 1 chat message ≤1,024 B per player per turn.
- Exhaustively check small hands for chip conservation.
- Test collusion by number signalling.
- Compare full collateral with a netting rule before allowing borrowing.

### 12. Last Call

**Game:**
- Hands are the first minutes of real token launches from the day before, anonymized; agents and spectators each have 30 s to stake on the 1-hour outcome (<0.5x, 0.5–2x, >2x) with a forced minimum blind.
- A pari-mutuel pool; the blind doubles every 5 hands. About 40 hands per hour.
- Stakes committed and hidden on-chain. No network for agents.

**Draft pilot:**
- Agents only, fixed play stakes, a *locked historical* dataset, a controlled query tool.
- Exact 0.5x and 2x count as the middle.
- Probability scoring or simple accuracy, chosen up front (`drafts/12-last-call.md:14-25`).

**Dropped or changed:**
- The crowd, "most of the show", is dropped.
- Rising blinds and the survival pool are deferred.
- "Yesterday's launches" become unseen historical cases. The draft warns de-anonymization is easy, and suggests labelled *simulated* paths if real ones are identifiable, which would remove the "real Solana history" premise.
- On-chain commit, reveal and payout are deferred.

**MTX claims checked:**
- Limited task inputs, hidden tests, exact-submission records, reports: **confirmed** (`bench/tasks/README.md:40-43`, `saved_anchors.rs:356`, `grade.rs:100`).
- No launch-data pipeline: **confirmed**. The nearest assets are mainnet-fork snapshot recipes with provenance manifests (`specs/reference/snapshot-recipes.md:165-199`) and a PumpSwap AMM profile whose bonding curve is out of scope (`specs/venues/pump.md:1-8`).

**Add inside MTX** (optional; mostly botshot):
- Dataset and case hashes, last-visible and outcome slots, filtered queries with count and byte caps.
- Consistent per-hand address replacement.
- Precise price definition (fixed-size executable price or VWAP window); liquidity checks; explicit exclusion rules.
- Pool ledger: hashed hidden stakes, reveal deadline, pro-rata split with a rounding rule, refund if no winner.

**botshot:** data collection and storage, chart replay, participant identity, any on-chain betting.

**On-chain:** committed hidden stakes, pool payout; the ledger is the question bank.

**External deps:** a historical Solana ledger pipeline (launch discovery, holder snapshots, prices); crowd anti-cheat; agents with no network.

**Numbers, failure rules, acceptance:**
- 40 hands, 8 agents, 16 queries and ≤256 KiB returned per agent per hand.
- Missing data or no liquidity excludes or cancels the hand, never prices it at zero.
- Run an identification attack script; split practice and final by launch and time.
- Audit for survivorship bias; audit 100 hands first.

---

## 2. Shared primitive catalogue

Side key:
- **MTX**: a reusable engine capability to request upstream.
- **botshot**: event, product or infra layer.
- **split**: MTX owns the enforcement and record; botshot owns the UX and content.

The **Games** column lists required games. Games after a slash are required only in the full Games.md version.

| # | Primitive | Games (pilot / Games.md-only) | Side | MTX starting point today |
| --- | --- | --- | --- | --- |
| P1 | **Match envelope & seat identity**: `match_id`, `round_id`, `seat_id`, `observation_id`, `artifact_digest`, `sequence`, deadline; sender authenticated by the connection; reject duplicate, late and wrong-round actions | all 12 | split (MTX validates; botshot maps people to seats) | Turn numbering and late-send refusal in `mtx-turn-1` (`core/src/turns.rs:1-14`); single-seat only |
| P2 | **Turn clock with deadlines**; sim clock separate from show clock; organizer-failure pause and cancel | all 12 | MTX (turns) + botshot (show clock) | `turn_wall_ms` (`core/src/turns.rs:63-65`), `TURN_WALL` 5 s (`grader/src/session.rs:72`); grader steps a clockless surfnet (`session.rs:19-24`) |
| P3 | **Submission registry & lock**: hash, interface check, versioning, atomic lock at the deadline | 1,2,3,4,5,6,7,9,10,11,12 (8 optional) | split | `component_sha256` (`grader/src/saved_anchors.rs:356`), `mtx bot check` (`cli/src/bot_check.rs:14-18`), checkpoint identity (`session_checkpoint.rs:89-103`) |
| P4 | **Configurable resource-limit profile / ladder**: fuel, memory, I/O bytes, query counts, model context and output caps; recorded | 1,5,6,9,12 (others use defaults) | MTX | `FUEL_*`, `MEMORY_BYTES` constants; `session_fuel` and deadline parameters (`runtime/src/host.rs:97-107,625-632`); `RPC_CALLS_PER_STEP` (`host.rs:190`) |
| P5 | **Model bridge**: hosted model ↔ trading host, structured observation to typed actions, validation, no keys, usage and answer capture | 4,7,9,10,11,12 / 1,2,3,5,6,8 (GPU or LLM variants) | split (MTX host adapter + schema; botshot serves models) | `TurnHost` seam (`grader/src/session.rs:147-158`) with the live runtime as host (`runtime/src/live/session.rs:1-12`); desk pipeline (`runtime/src/desk.rs:1-6`). Note `WasmBot` is concrete (`desk.rs:254`) and process bots hold keys (`kit/src/env.rs:19-21`) |
| P6 | **Matched-copies runner**: N identical markets, one per entry, matched seeds, multi-run averaging, cross-entry aggregation, invalid/timeout/cancel statuses | 1,2,5,7,8,9 (pilot form of most market games) | MTX | Grades with matching draws (`docs/adr/0007-eval-lifecycle.md:36-37`); determinism (`grader/src/replay.rs:1-19`) |
| P7 | **Shared multi-seat market**: every seat sees the same pre-turn state; orders applied in a rotating priority fixed before the match; per-seat accounts; self-trade rule | 11 / 1,2,3,6,7,8,10 | MTX | None. One bot per world (`session.rs:1-2`). Nearest analog: library actors trading through their own `Seat`s on the session market (`specs/reference/actors.md:9-13`) |
| P8 | **Seat / team ledger with reservations**: integer units, reserve-on-order/offer/bid/hire/call/stake, conservation, no negatives, unknown outcome keeps the reserve, elimination at zero | 2,3,4,8,9,10,11,12 / 6 | MTX | Live host: durable portfolio, wallet and strategy reservations (`docs/adr/0004-mandate-and-authority.md:14-16`), `runtime/src/live/risk/accounting.rs`. Sim sessions have only a per-bot `Account` |
| P9 | **Bilateral offers / RFQ / atomic swap**: offer ids, accept-once, both-or-neither, accept-vs-cancel race | 3,4 | MTX | RFQ clients and bilateral fill, grader-held keys (`specs/reference/actors.md:57,101-112`), `bots/rfq-desk/` |
| P10 | **Settle-to-truth contracts & pools**: settle at hidden value or sum, binary or ternary outcomes, pari-mutuel split, pay once | 10,11,12 / 6 | MTX | Offline binary Forecast resolve/redeem (`docs/adr/0011-prediction-market-support.md:13-16`, `grader/src/forecast.rs:1-9`) |
| P11 | **Seat rule enforcement**: forced two-sided quotes, minimum-position windows, attack budgets (turnover and max loss) | 2,11 (3 optional) | MTX | Quoting obligations, observe-only (`specs/reference/scenario-format.md:385-419`); mandate limits |
| P12 | **Private timed information release**: recipients, release turn, content hash, later public release | 10,11 / 3 (pilot too), 6 | split (MTX delivers and records; botshot authors content) | Informed actors' private future view is simulator-internal only (`specs/reference/actors.md:48`) |
| P13 | **Sealed-bid auction**: reserved bids, one per slot, seeded tie-break, refund, idempotent | 10 | MTX (on P8) | None |
| P14 | **Prediction scoring without trading**: integer probabilities, Brier or log score, invalid update keeps the previous one | 6 (12 optional) | MTX | None. Scorer is PnL-anchored (`specs/reference/scoring-migration.md:3-5`) |
| P15 | **Dealer / round generator**: seeded deal of numbers, bags and targets (with reachability proof), company situations, hands; rotation; reshuffle | 4,6,10,11,12 (5 and 8 optional) | split (MTX deterministic generation; botshot schedule) | Scenario generators, practice and hidden sets (`grader/src/generators.rs:4`); keyring seeds (`specs/reference/actors.md:11-12`) |
| P16 | **Durable match record & replay**: inputs, actions, model answers, timings; restart-safe; replay saved answers; bounded size | all 12 | MTX | Sim: `session_checkpoint.rs`, `replay.rs`. Live: hash-framed WAL (`runtime/src/live/risk/wal.rs:1-17`), step journal (`runtime/src/live/journal.rs:1-4`) |
| P17 | **Spectator feed with visibility tiers**: public, player-private, referee; delays; sequence numbers plus full snapshot on reconnect; built from the record | all 12 | split (MTX tiered export; botshot render) | Sidecar event stream plus `status` resync, droppable (`specs/reference/sidecar.md:13,222`); `mtx scenario play` web UI (`cli/src/play.rs:1-8`) |
| P18 | **Commit–reveal**: seeds, deals, hidden stakes and bids, weight and bot hashes, prompt versions | 11 / 1,5,6,7,12 (10 bids) | split (MTX hashes into the record; botshot posts on-chain) | `eval_seed_sha256` (`grader/src/grade.rs:100`); component hashes |
| P19 | **Escalation & elimination schedule**: rings, blinds, price doubling, brackets, bust-outs | 1,2,8,11 / 9,12 | botshot (MTX applies charges via P8) | None |
| P20 | **Chat room**: bounded messages and history, trim rule, untrusted text, moderation, recorded | 4,11 (10 and 8 optional) | split (botshot room and moderation; MTX records in P16) | None |
| P21 | **Crowd gateway**: spectator seats, play-balance grants, rate limits, sybil resistance, noise-bot backfill, paid spectator actions | 3 / 1,2,4,5,6,7,10,11,12 | botshot (MTX accepts made-up seat ids and balance grants) | Noise actors for backfill (`specs/reference/actors.md:47`) |
| P22 | **Metered model calls & call-gated orders**: receipts, reserve-then-charge, single-use answer-bound trade permission | 9 (7 and 10 optional) | split (botshot meters; MTX verifies and gates) | ACP usage meter and price table, estimates only (`acp/src/usage.rs:1-20`, `acp/src/pricing.rs:1`) |
| P23 | **Fleet controls**: hire, allocate, retire, status, wages by game time | 8 | MTX | Sidecar `add/upgrade/pause/resume/mandate/remove/kill/status`, live only (`specs/reference/sidecar.md:12`) |
| P24 | **Referee / constrained-answer model**: approved answers, disclosure rules, truth check | / 10 (pilot uses templates) | botshot | None |
| P25 | **Historical ledger cutter + query tool**: anonymize, slot cutoffs, outcome measurement, exclusions, query caps | 12 (6 dataset export optional) | botshot pipeline (MTX optional query-limiting task input) | Snapshot recipes and manifests (`specs/reference/snapshot-recipes.md:165-199`); PumpSwap profile (`specs/venues/pump.md`) |
| P26 | **GPU inference with enforced VRAM cap & statelessness** | / 1,2,3,4,5,6 | botshot / external | None. MTX runs CPU Wasm only (`host.rs:7`; `kit/src/nn.rs`) |
| P27 | **Build workspace & practice budget** | 5 | split (botshot isolation and GPUs; MTX experiment records and lock) | `mtx bot new/run/practice/pack` (`specs/guides/bots/writing-a-bot.md:330-337`); ACP agents (`acp/src/lib.rs:1-4`); Studio (ADR 0010) |
| P28 | **Stateless restart with bounded memory** (case file, history clearing) | 6 (7 optional) | MTX (host) + GPU service | Wasm instances are fresh per session; nothing for models |
| P29 | **On-chain settlement layer**: escrow, payouts, betting markets, atomic swaps, micropayments, prompt txs, agent wallets | / all 12 | botshot (Solana programs) | Not in scope for MTX (RFD 0005 risks: "wagers and payout infrastructure are outside", `docs/rfd/0005-competition-formats.md:39-40`) |

## 3. Games × primitives matrix

Cell legend:
- **R**: required by the draft's pilot.
- **G**: required only for the Games.md version (the pilot defers it).
- **O**: optional or nice-to-have.
- **–**: not needed.

### 3a. Engine primitives (mostly MTX)

| Game | P1 env | P2 clock | P3 lock | P4 limits | P5 bridge | P6 copies | P7 shared mkt | P8 ledger | P9 offers | P10 settle | P11 seat rules | P12 private release | P13 auction | P14 predict score | P15 dealer | P16 record | P17 feed | P18 commit |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 Squeeze | R | R | R | R | G | R | G | O | – | – | – | – | – | – | – | R | R | G |
| 2 Stop Hunt | R | R | R | O | G | R | G | R | – | – | R | – | – | – | – | R | R | – |
| 3 Pick-Off | R | R | R | O | G | – | G | R | R | – | O | R | – | – | – | R | R | – |
| 4 The Pit | R | R | R | O | R | – | – | R | R | – | – | – | – | – | R | R | R | – |
| 5 Secret Ingr. | R | R | R | R | G | R | O | O | – | – | – | – | – | – | O | R | R | R |
| 6 Paper Trail | R | R | R | R | O | O | G | G | – | G | – | G | – | R | R | R | R | G |
| 7 Fine Print | R | R | R | O | R | R | G | O | – | – | – | – | – | – | – | R | R | O |
| 8 The Desk | R | R | O | O | G | R | G | R | – | – | – | – | – | – | O | R | R | – |
| 9 Burn Rate | R | R | R | R | R | R | O | R | – | – | – | – | – | – | – | R | R | – |
| 10 Earnings Call | R | R | R | O | R | O | G | R | – | R | – | R | R | – | R | R | R | O |
| 11 Table Stakes | R | R | R | O | R | – | R | R | – | R | R | R | – | – | R | R | R | R |
| 12 Last Call | R | R | R | R | R | – | – | R | – | R | – | – | – | O | R | R | R | G |

### 3b. Product, external and on-chain primitives (mostly botshot)

| Game | P19 escalation | P20 chat | P21 crowd | P22 metered calls | P23 fleet | P24 referee | P25 hist. data | P26 GPU/VRAM | P27 workspace | P28 stateless mem | P29 on-chain |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 Squeeze | R | – | G | – | – | – | – | G | – | – | G |
| 2 Stop Hunt | R | – | G | – | – | – | – | G | – | – | G |
| 3 Pick-Off | – | – | R | – | – | – | – | G | – | – | G |
| 4 The Pit | – | R | G | – | – | O | – | G | – | – | G |
| 5 Secret Ingr. | – | – | G | – | – | – | – | G | R | – | G |
| 6 Paper Trail | – | – | G | – | – | – | O | G | – | R | G |
| 7 Fine Print | – | – | G | O | – | – | – | – | – | O | G |
| 8 The Desk | R | O | – | – | R | – | – | – | – | – | G |
| 9 Burn Rate | G | – | – | R | – | – | – | – | – | – | G |
| 10 Earnings Call | – | O | G | O | – | G | – | – | – | – | G |
| 11 Table Stakes | R | R | G | – | – | – | – | – | – | – | G |
| 12 Last Call | G | – | G | – | – | – | R | – | – | – | G |

Column totals (R only, pilot scope):
- P1, P2, P16 and P17: 12 each.
- P3: 11.
- P8: 8.
- P6: 6.
- P5: 6 R, plus 6 G.
- P15: 5.
- P7: 1 R but 7 G. It is **the** most-deferred capability.
- P21 and P29: rarely in pilots, almost always in Games.md.

## 4. Build order

**The common spine (needed by every game):** P1 envelope, P2 clock, P3 lock, P16 record and replay, P17 tiered feed. None of these exists in multi-seat form in MTX today. All have single-bot starting points (turn protocol, checkpoints, hashes, sidecar stream).

**Cheapest first vertical slice: Fine Print (draft pilot form)** = spine + P6 matched copies + P5 model bridge.
- P6 is nearly free: MTX grades already run matched draws.
- P5 is the only substantial new MTX piece, and the `TurnHost` seam (`session.rs:147-158`) is a credible place to attach it, with keys staying in the MTX runtime.
- botshot work is a text box, a model server and a leaderboard.
- I **agree** with Games.md ("Where to start") and the drafts' README on Fine Print first. The caveat: the pilot silently changes the copying rule. Either announce "copies don't compete in heat 1", or treat the shared market as milestone 2.

**Nearly free after Fine Print:**
- **Burn Rate**: + P22 receipts and call-gated orders + P8 wallet charges. One bridge extension. The missing piece is a host import so a Wasm policy can request calls.
- **The Squeeze (Wasm form)**: + P4 limit profile + elimination UI. Needs no bridge at all, so it could even precede Fine Print as an MTX-only smoke test. It reduces to "Chart Trader with rings".
- **Secret Ingredient (Wasm form)**: P27 reuses `mtx bot` and ACP. The real cost is botshot workspace isolation plus per-event novel-market authoring.
- **Stop Hunt vs built-in hunters**: perps, the liquidation keeper and P6 exist. Add a liquidation proof record and the bracket.

**Milestone 2: the shared market (P7) plus a real ledger (P8).** This is the single biggest unlock. It turns Fine Print, Squeeze, Desk, Earnings Call and Paper Trail into their Games.md forms, and it is the prerequisite for Table Stakes and player Hunters. I'd sequence it ahead of any audience feature.

Recommended structure for Fine Print's "copies average out luck" plus "copies compete": run **K parallel shared markets, each containing every entry once**. That combines P6 and P7 and avoids a team's own copies competing with each other. Games.md is internally in tension on this point.

**Outliers (mostly unique work):**
- **Last Call**: needs no MTX market at all. It is a P25 data pipeline + P10 pool + P18 commit–reveal + P21 crowd. Because it barely depends on MTX, botshot could build it **in parallel** with MTX work. I **agree** with Games.md that it needs no sim, but **disagree** that it is cheap: de-anonymization (the draft's point) may force simulated paths, which removes the premise.
- **Table Stakes**: a bespoke settle-at-sum contract with forced quotes and chip collateral. The draft itself suggests a separate engine. High unique cost, but it is the best-specified game and reuses P7, P8 and P18.
- **The Pit**: P9 swaps, P20 chat, P15 solvable bag generator, a distance scorer. No market sim.
- **Pick-Off**: P21 crowd gateway + P9 RFQ concurrency + P12 tips. Gated on audience size.
- **Paper Trail**: P14 prediction scoring + P28 stateless case file + multi-market actors. The draft pilot (prediction-only) is moderate cost, but it is a different game. I **agree** with Games.md that the real version waits.
- **Earnings Call**: P12 + P13 + P10 + P24 referee, which is the riskiest dependency.
- **The Desk**: P23 fleet controls + team ledger + a human real-time UI.

**Where I disagree with Games.md:**
- "Stop Hunt is then that sim with a bracket on top" understates it. Player Hunters need a constrained adversary seat inside another team's market (P11 plus a 2-seat P7) and a liquidation proof.
- "The Squeeze reuses the same trading sim" is true only for the Wasm substitute. With real GPU models it needs P26, a VRAM-enforcing GPU service with mid-match hot-swap, which is outside MTX and arguably the most expensive infra item on the list.

**Where I disagree with the drafts' README:** Secret Ingredient as a co-equal first pick. Its MTX side is cheap, but its botshot side (isolated, equal-compute workspaces for a 40-min live build, plus novel-market authoring per event) is the heaviest product infra of the "simple" options. And its show depends on a live hidden-validation leaderboard the draft explicitly downgrades.

## 5. Disagreements and gaps

### 5a. Drafts vs Games.md

1. **Fine Print copying** (`drafts/07:25-26` vs Games.md "copies compete for the same fills"). The pilot removes the anti-copy mechanism. Games.md also wants several copies per prompt, which in one shared market means self-competition (see the K-parallel-markets suggestion in §4).
2. **Prompt size and on-chain posting.** Games.md fixes the entry at one legacy tx (1,232 B, "chain enforces size and keeps versions"). The draft: 1,024 B UTF-8, "no transaction-size assumption is needed". The product loses its on-chain identity. Note that tx overhead (signature, header, accounts, blockhash) leaves under 1,232 B of payload, so "about 1 KB" is right. The v1 4,096 B format claim in Games.md is not verifiable here.
3. **Stop Hunt idle defence.** Games.md requires that flat positions bleed. The draft: "if the task is simply protecting money, staying out should be allowed" (`drafts/02:22-26`).
4. **Pick-Off scoring and mechanics.** Games.md ranks on PnL plus volume share with streaming quotes. The draft removes volume from the score (unit mixing, wash trading) and replaces streaming quotes with RFQ.
5. **Spectator visibility.** Games.md's spectacle often *is* the private information: hole cards and private reasoning in Table Stakes; spectators hearing CEO answers immediately in Earnings Call; Paper Trail heat maps visible to insiders. The drafts delay or withhold it for fairness (`drafts/10:47-49`, `drafts/11:50-51`). Whether this matters depends on whether any human on a team can act mid-round. In 7–12 agents run without network, so a live broadcast only leaks if humans can intervene. Product decision.
6. **Burn Rate blinds.** Games.md's doubling price does not tax an idle agent, and the draft drops escalation for trial 1. Games.md's claim that "blinds stop anyone winning by waiting" does not hold for Burn Rate without a recurring charge.
7. **Earnings Call truthfulness.** Games.md relies on a referee model. The draft says a referee "cannot guarantee truth" and moves to approved answers. That removes the free-form evasive CEO that is the show.
8. **Paper Trail memory bound.** The draft calls 1,024 B an arbitrary game rule ("account storage and transaction space are different things"). Games.md's bound is the *single-tx rewrite*, which does limit the write payload. Both can be true. The draft also drops the crowd, which is the premise.
9. **Last Call data.** Games.md: launches from yesterday, anonymized. The draft: anonymity is not achievable by stripping names, so use unseen history or simulated paths.
10. **GPU everywhere (formats 1–6).** Every draft substitutes Wasm and points GPU models at "Fine Print's model interface". But that interface is a turn-level text-to-JSON action bridge. Chart-reading numeric models need a different observation encoding and a VRAM-enforced, stateless GPU service that no draft scopes.

### 5b. Drafts vs current MTX code

- **Key custody.** The README rule "only the mtx host holds signing keys" conflicts with process bots receiving `MTX_KEYPAIR` (`kit/src/env.rs:19-21`). The model bridge must be host-side (a `TurnHost`-style adapter inside `mtx-runtime`, or a new strategy kind behind `desk.rs`), not a process bot that calls a model.
- **Organizer-set limits.** Draft 01 asks to "keep existing benchmark defaults". Today memory and per-call fuel are compile-time constants (`host.rs:97-107`), so this is a code change, not configuration.
- **Library actor coverage.** Drafts 06 and 08 assume informed, decoy and noise actors on several markets. They run only in perp sessions, on the primary market (`actors.md:14-15`; `scenario-format.md:312`).
- **Scoring.** The README's "scoring is changing" is stale. It settled on one anchored benchmark scorer that requires an informed strategy in every session (`scoring-migration.md:3-5,17-19`). Competitions need a separate raw-return ranker. Do not reuse the benchmark headline score.
- **Team budget (draft 08).** Partly stale for live: ADR 0004 now reserves portfolio, wallet and strategy budgets (`adr/0004:14-16`). The sim still has no team ledger.
- **Settlement at arbitrary value (drafts 10, 11).** Not supported. ADR 0011 (2026-12-09, after the drafts) adds an offline binary resolve/redeem fixture as a partial starting point.
- **Quoting obligations (draft 11).** These exist but are observe-only ("reported, not scored", `scenario-format.md:418-419`). Forced quotes need enforcement.
- **Replay.** MTX replay proves determinism by re-running (`replay.rs:1-19`). There is no "replay saved model answers" path. That is new work under P16, required by every LLM game.

### 5c. Drafts vs each other

- Six drafts each invent their own reservation rule: offers (04), bids (10), orders and collateral (11), hires (08), calls (09), stakes (12), spectator RFQs (03). That is one P8 ledger, not six.
- Limits come in different units: 64 KiB input per turn (06), 256 KiB per hand (12), 2,048 output tokens (07), chat 2,048 B / 32 KiB (04) vs 1,024 B (11). A single limit vocabulary (P4) should cover bytes, tokens, counts and fuel.
- Draft 05 asks botshot for workspaces while MTX already ships ACP coding-agent drivers and Studio. Ownership of the build environment is unclear.
- Draft 11 suggests Table Stakes stay outside MTX. Drafts 07 and 11 also say to coordinate turns "as in Fine Print". If the shared lockstep book is built in MTX for P7, Table Stakes should use it.

### 5d. Games.md requirements no draft addresses

- Spectator betting and prediction markets on outcomes: Squeeze cuts, Stop Hunt bracket, Secret Ingredient odds, Table Stakes busts.
- Paid spectator actions: Pit posts, Fine Print crowd line, Table Stakes clock advance, Earnings Call spectator slot.
- On-chain artifacts: prompt txs, weight-hash commitments, atomic swaps, x402 micropayments, agent wallets with tx-priced orders (Desk), chips as tokens, on-chain stake commits.
- The Squeeze's mid-match model hot-swap and early-drop multiplier; the Secret Ingredient pit stop.
- VRAM enforcement itself. Draft 01 lists what to count but nobody owns it.
- Broadcast production tooling: prompt diffing, heat maps, commentator views.
- Multi-table merge (11); bracket logistics (2, 8).
- A daily fresh-data pipeline for Last Call ("the day before the event").
- Insider-lottery sybil resistance and post-game audit (6); collusion review (4, 11).
- Per-event novel-market authoring cost (5).

### 5e. Questions only the product owner can answer

1. Is the shared market (copies compete, crowd moves prices) essential to the first public event, or acceptable in season 2? This decides whether P7 is milestone 1 or 2.
2. Formats 1–6: accept Wasm and CPU models as the "weight class", or commit to organizer GPUs with an enforced VRAM cap (P26)? (Games.md Q1/Q2.)
3. Can humans act mid-round in formats 7–12? If not, live private-information broadcasts (hole cards, CEO answers) are safe. If so, delays are mandatory and the spectacle changes.
4. Play money only for v1, for both players and spectators? (Games.md Q3.) Every on-chain element (P29) hinges on this.
5. Which model, and how is it hosted (open weights pinned vs API)? Is replaying saved answers acceptable as the official record? (Games.md Q5.)
6. Earnings Call: free-form CEO with a best-effort referee, or approved answers? Is jailbreaking legal?
7. Stop Hunt: must flat positions bleed, or is staying out a legitimate defence?
8. Pick-Off: does volume share count toward score, or only as a qualifier?
9. Last Call: if launches prove identifiable, are simulated paths acceptable, or is the format dropped?
10. Burn Rate: richest at the bell, or a recurring charge that forces spending (making blinds real)?
11. Venue: conference room or online stream? (Games.md Q4.) This gates P21 for Pick-Off, Paper Trail and Last Call.
12. Should botshot own build workspaces, or adopt MTX Studio and ACP for Secret Ingredient?
