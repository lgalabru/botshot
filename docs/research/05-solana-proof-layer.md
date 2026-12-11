# 05 — Solana proof layer for botshot (research, 2026-12-11)

Scope: what the chain should do for **Fine Print** and **Stop Hunt** given the decisions already made (play money only, chain for proofs, online crowd with wallets), plus a feasibility check of later games.

**Conventions**
- **[S]** = sourced fact (source in brackets: a URL, or a `solana-mcp` doc source id such as `gh-simd`).
- **[I]** = my inference, estimate or recommendation.
- Byte budgets in Q1 are my arithmetic from the published wire formats. Treat them as **[I] derived from [S] specs**, and confirm with a simulated transaction before you fix any rule.
- Costs are in lamports and SOL (1 SOL = 10⁹ lamports). They are not converted to USD; multiply by the SOL price on the day.

**Network state on 2026-12-11.** Several things changed in the last quarter and affect this design:

| Change | Status on mainnet-beta | Source |
|---|---|---|
| v1 transactions (4,096 bytes) | Live since epoch 1035, slot 447,120,000, **15 Sep 2026**. Already live on devnet and testnet before that. | [S] solana.com/upgrades/larger-transaction-sizes; docs.chainstack.com/docs/solana-transaction-v1 |
| Alpenglow (Votor) consensus | Live since epoch 1064, **21 Oct 2026**. Finality is about 100–150 ms. `confirmed` and `finalized` now mean the same thing. On devnet since 25 Sep 2026. | [S] solana.com/upgrades/alpenglow; docs.chainstack.com/docs/solana-alpenglow-consensus |
| Slot time | Being cut from 400 ms to 200 ms. 250 ms was live in October, with the 200 ms step scheduled for epoch 1052. Devnet already runs at 200 ms. The ~150-block blockhash validity window is therefore now roughly 30 s. | [S] solana.com/upgrades/reduced-slot-times. The "now 200 ms, 30 s window" part is [I], corroborated by secondary sources. |
| Rent (SIMD-0437) | lamports_per_byte = **2,575**, down from 6,960. Two further steps (1,322 and 696) are pending, and a safeguard gate can restore 6,960. | [S] solana.com/upgrades/reduced-rent; LiteSVM CHANGELOG, "mainnet feature set as of 2026-12-09" (`gh-litesvm`) |
| Switchboard oracle and randomness | **Shut down**; services ended 25 Sep 2026. | [S] cryptobriefing.com/switchboard-oracle-shuts-down-migration; solanacompass.com news item |
| Civic Pass (identity) | **Sunset** in July 2025. Only Civic Auth remains. | [S] civic.com/news/an-update-on-civic-pass |

---

## 1. Transaction size facts

### 1.1 Verifying the claims in Games.md

| Claim in Games.md | Verdict |
|---|---|
| "A legacy transaction holds 1,232 bytes" | **Correct.** [S] The limit comes from the IPv6 minimum MTU of 1,280 bytes minus 48 bytes of IP and UDP headers (SIMD-0296, `gh-simd`). It applies to both legacy and v0 transactions. |
| "A v1 transaction holds 4,096 bytes … went live in September 2026" | **Correct.** [S] SIMD-0296 sets the size and SIMD-0385 defines the v1 wire format. The `txv1aq4pp281K9um3tnPgkfX8UqtFT6wcVW3hNezGLL` feature activated at slot 447,120,000 (start of epoch 1035) on 15 Sep 2026 (Chainstack; solana.com upgrades page). SIMD-0385 is marked "Activated". SIMD-0296 still says "Review" in the repo, but the size increase shipped through the v1 format. |
| "about 1 KB of text" (legacy) and "about 4 KB" (v1) | **Roughly right, but the usable figure depends on framing.** See 1.3. Legacy gives 850–1,062 bytes and v1 gives 3,700–3,914 bytes. |
| "the chain enforces the size limit" (Fine Print) | **Only loosely.** [I] The ceiling moves with the number of signers (for example a sponsored fee payer), the number of accounts, compute-budget instructions, and instructions a wallet may inject. If the rule is "N bytes", a program should enforce N explicitly. See Q2. |

### 1.2 Current state of large transactions

**Formats and limits [S]** (SIMD-0385 text, `gh-simd`; solana.com upgrades page):
- v1 transactions start with version byte `0x81`.
- They carry a `TransactionConfigMask` that replaces Compute Budget instructions: priority fee (a total in lamports), CU limit, loaded-accounts-data limit and heap size.
- They have **no address lookup tables** and up to 64 inline addresses. Duplicate addresses are rejected.
- Signatures move to the end of the message.
- Legacy and v0 transactions are unchanged and keep the 1,232-byte limit.

**Breaking defaults for senders [S]:**
- In v1, an unset CU limit means **0 CU**, and an unset loaded-accounts-data limit means **0**. Both must be set, or the transaction fails with `ComputationalBudgetExceeded` (Chainstack; solana.com).
- Compute Budget instructions are ignored in v1 for configuration purposes.

**RPC [S]** (Chainstack):
- Readers must pass `maxSupportedTransactionVersion: 1` as an integer. Otherwise `getBlock` and `getTransaction` return error -32015 on v1 data.
- `sendTransaction` accepts 4,096 bytes only as **base64**. **base58 submission is still capped at 1,232 bytes.**
- Minimum client versions: `@solana/kit` 7.1+ and web3.js 1.99+.
- The Solana Foundation dev skill now defaults to **kit 8 with v1 transactions** (`gh-solana-dev-skill`, SKILL.md v2.9.0). For Fine Print you would have to **force legacy or v0** deliberately.

**Wallets:**
- [S] **Phantom's extension** has a documented v1 recipe. Phantom also states that **Ledger cannot sign v1 transactions**, and that a wallet advertising v1 does not mean an attached Ledger can sign (docs.phantom.com, recipe "send-solana-v1-transaction"; `phantom-docs`).
- [S] Wallets advertise v1 through `supportedTransactionVersions` in `@solana/wallet-standard-features` 1.5.0+. Apps should check `supportedTransactionVersions.has(1)` and fall back to v0 (`gh-solana-dev-skill`).
- [S] The anza `wallet-adapter` Solflare adapter source still advertises `['legacy', 0]` (`gh-wallet-adapter`).
- [I] For Solflare and Backpack, v1 support is **unverified**; detect it at runtime.

**Devnet and testnet [S]:** v1 was activated before mainnet (solana.com upgrades page).

### 1.3 Usable text payload

**[I] Arithmetic from the [S] wire formats:**
- Legacy layout: compact-u16 signature count, 64-byte signatures, 3-byte header, compact-u16 key count, 32-byte keys, 32-byte blockhash, compact-u16 instruction count, then per instruction: program index, compact account list, compact data length, data.
- v1 layout: per SIMD-0385. Assumes the CU limit and loaded-data-size config values are set (8 bytes) and no priority fee is set (setting one adds 8 bytes).

| Format / shape | Overhead (bytes) | **Max text (bytes)** | With a separate sponsor fee payer (+1 signature, +1 key = 96 bytes) |
|---|---|---|---|
| Legacy, Memo, team pays its own fee (2 keys: team, Memo) | 170 | **1,062** (1,061 if the team is listed as memo signer) | **965** |
| Legacy, custom Anchor program (5 keys: team, prompt PDA, match state, System, program; 8-byte discriminator plus 4-byte length prefix) | 282 | **950** | **854** |
| Legacy, custom Pinocchio program (1-byte discriminator, no length prefix) | 271 | **961** | **865** |
| v1, Memo | 182 | **3,914** | **3,817** |
| v1, custom Anchor program (same 5 keys) | 294 | **3,802** | **3,706** |

Adjustments to the table [I]:
- Adding legacy Compute Budget instructions (CU limit plus CU price) costs about **52 bytes** more: one 32-byte key and two small instructions.
- v0 with a lookup table can save about 60–90 bytes on the custom-program row, at the cost of maintaining a lookup table.
- Wallets may **modify** a transaction before signing. Kit models this as a `TransactionModifyingSigner` (`gh-kit`). Leave about **100 bytes of headroom**, or a wallet that appends guard instructions can push a maximum-size prompt over the limit.

**Encoding [I]:** byte budgets are for UTF-8. An emoji is 4 bytes and accented Latin characters are 2. Define the rule in **bytes**, and show a live byte counter in the entry box.

### 1.4 Memo program constraints

**[S]** From the Memo docs (solana-program.com/docs/memo; `solana-program-site`):
- Memo **validates UTF-8** and fails with `Invalid UTF-8, from byte N` on bad input.
- Every account passed to it must be a signer.
- It logs `Memo (len N): "<text>"`.
- The program ID is `MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr`.

**Compute [S]:**
- The old SPL docs say "as of v1.5.1 an unsigned instruction can support … up to 566 bytes". That figure dates from much older compute budgets.
- Helius (Agave 4.1 post) reports **p-memo**, a Pinocchio rewrite, "live on mainnet": 287 CU with no signers and 513 CU with one signer, against 2,022 and 13,525 CU for the old program.
- [I] Neither source gives CU for a 1–4 KB memo. Simulate on the target cluster and set the CU limit explicitly. It is required in v1, and in legacy the default 200k per instruction is ample.

**Logs:**
- [S] The runtime truncates program logs past a per-transaction log byte limit. Surfpool mirrors the validator's limit at 10,000 bytes (`gh-surfpool`).
- [I] A 1–4 KB memo's log line fits, but **read prompt text from instruction data** (`getTransaction` or gRPC), never from logs.

---

## 2. Prompt-on-chain for Fine Print

### 2.1 Three designs compared

| | (a) Memo transactions, indexed off-chain | (b) Small program writing each version to a PDA | (c) Program that validates and emits events/logs only |
|---|---|---|---|
| **Size limit** | Implicit: whatever fits in the transaction (see 1.3, which varies with framing). The referee can apply a stricter byte cap off-chain. | **Enforced on-chain** as an explicit `len ≤ N` check, with N chosen to fit (for example 900 bytes in legacy). | Enforced on-chain, same as (b). |
| **Signer** | Transaction signature from the team wallet. The referee checks it against a published team-wallet list. | On-chain: the team wallet must sign and must be in the match's allowlist. | Same as (b). |
| **"Rewrite only in the window"** | **Verifiable, not enforced.** Publish a deterministic rule, for example: "the valid prompt for heat k is the last memo signed by team T whose slot lies between the organizer's OPEN(k) and CLOSE(k) memos". Anyone can recompute it from the ledger. | **Enforced.** The organizer flips a `phase` field in a match-state PDA (`Submission → Heat1 → Window1 → …`). The program rejects writes outside `Window` phases. Optionally also a `unix_timestamp`/slot deadline as a backstop (see note below). | Enforced, same as (b). |
| **Every version retrievable** | Only through transaction history: RPC history or explorers. Strong on mainnet; weak on devnet (2.4). | One PDA per (match, team, heat) holds the text: readable with one `getAccountInfo`, independent of history retention. The ledger also keeps every transaction. | Transaction history only, same as (a). |
| **Cost per version** | 5,000 lamports per signature. | 5,000 lamports fee plus rent for a ~1,051-byte PDA: (128 + 1,051) × 2,575 = **3,035,925 lamports ≈ 0.0030 SOL**. Refundable if closed, but you keep these accounts. About 0.0008 SOL if the 696 step activates. | 5,000 lamports. |
| **Build cost** | None on-chain. Off-chain indexer and rule engine. | A small program (about 4–5 instructions) plus tests plus deployment. | Slightly less than (b). |
| **Other programs or UIs can read it** | No, only clients reading history. | Yes. | No. |

Note on time [S]: under Alpenglow the leader sets `Clock.unix_timestamp`, bounded by parent ≤ ts ≤ parent + 2 × elapsed slot time (solana.com/upgrades/alpenglow). [I] It is fine as a coarse backstop, but an **organizer-driven phase flip is the cleaner window primitive**. It is itself a timestamped public transaction, and it removes clock arguments.

Rent and fee basis [S]: min balance = (128 + data_len) × lamports_per_byte, currently 2,575 (solana.com/upgrades/reduced-rent; `gh-litesvm`). Base fee is 5,000 lamports per signature (solana.com/docs/core/fees).

**Recommendation [I]: (b).**
- It is the only option that makes the game's promise literally true: the chain enforces size, signer and window, and keeps every version readable.
- Its cost per event is trivial: for 17 entries × 3 versions, about 0.15 SOL of rent locked plus about 0.0003 SOL of fees.
- **Use (a) as the prototype** while the program is built. Keep the off-chain rule engine either way, because the match server needs it to ingest.
- Instruction set:
  - `init_match` (organizer)
  - `register_team` (organizer adds a team wallet)
  - `set_phase` (organizer)
  - `submit_prompt(heat, bytes)` (team; allowed only in Submission and Window phases; checks length and UTF-8)
  - `anchor(root)` (organizer; optional, see Q3)
- **Write-once or overwrite within a window** is a product decision. A write-once PDA per heat is simplest. If overwrites are allowed, intermediate versions survive only in transaction history.

### 2.2 How the match server ingests prompts reliably

**What the providers offer [S]:**
- `logsSubscribe` takes exactly one `mentions` address, and its default commitment is finalized (solana.com/docs/rpc/websocket/logssubscribe).
- WebSocket subscriptions have **no replay after a disconnect**.
- `getSignaturesForAddress` pages with `before`/`until` up to 1,000 per call, and does not support the `processed` commitment.
- Helius webhooks retry 3 times and then drop the event. Helius enhanced `transactionSubscribe` and **LaserStream gRPC** (24-hour replay) work on mainnet and devnet. LaserStream on mainnet needs a higher plan (helius.dev docs).
- QuickNode Yellowstone gRPC covers mainnet and devnet on Scale or Business tiers (quicknode.com docs).

**[I] Recommended setup (at this scale, about 50 writes per event):**
1. `programSubscribe` / `accountSubscribe` on the prompt PDAs, or `logsSubscribe` mentioning the program, at `finalized`, for liveness.
2. A **reconciliation poll every 2–5 s**: `getProgramAccounts` filtered by match, or `getSignaturesForAddress(program, until=lastSeen)`. This catches anything the socket missed.
3. **An authoritative read at lock**, described below.

Geyser/gRPC is unnecessary for v1. Use a paid RPC provider rather than public endpoints.

**Which commitment before a heat locks:**
- [S] Under Alpenglow, `confirmed` and `finalized` are the same and finality takes about 100–150 ms. Unstaked or RPC nodes may learn of it about one block later (Chainstack; solana.com/upgrades/alpenglow).
- [I] Rule: the heat starts from the prompt set read at **finalized** with `minContextSlot ≥` the slot of the organizer's `set_phase(HeatK)` transaction. Because the program rejects post-close writes, there is no ambiguity about late submissions. Budget about 1 s between sending the close and starting the heat.

**Blockhash window [I]:** with 200 ms slots, about 150 blocks is roughly **30 s**. Teams that leave a wallet popup open for long will see expired blockhashes. Build, sign and send immediately, and retry with a fresh blockhash.

### 2.3 The crowd seat without write contention

**The real problem is not chain throughput [I].** [S] The per-writable-account CU cap is 20M CU per block (SIMD-0306, scaled for 200 ms slots per SIMD-0525/0698; `gh-simd`). A ~5k-CU line update could land in the thousands per block on one account. The real problems are:
1. A wallet popup and a SOL fee per edit.
2. Last-writer-wins thrash: a paid line overwritten 200 ms later feels like stolen money, and the ordering is decided by leaders.
3. The model needs **one** crowd prompt at heat start, not a live stream of edits.

**Recommended design [I]:**
- **Off-chain edits, on-chain result.**
  - Spectators sign in once with SIWS (Q4). Each line edit is an off-chain action authenticated by session, which debits the play-money balance.
  - The edit log is hash-chained and anchored (Q3).
  - At window close the organizer submits the resulting crowd prompt through the same `submit_prompt` path as a registered "crowd" team, with the edit-log root in the same transaction.
  - The crowd prompt is then exactly as public, size-limited and versioned as everyone else's.
- **A contention-free line market.** Any of these work; the choice is a product decision:
  1. **Per-line ascending auction** during the 5-minute window, with the highest bid at close winning the line.
  2. **King-of-the-hill with a price escalator**: each overwrite of a line costs, say, 1.5× the last, with a short cooldown.
  3. **Per-line vote among submitted candidates.**

  Options 1 and 2 rate-limit themselves and make the fee meaningful. Option 1 removes the thrash entirely.
- **If edits must be on-chain** (later): give each line its own PDA so edits don't all lock one account, sponsor fees, and use session keys. That roughly triples the build (see Q4).

### 2.4 Retention caveat (feeds Q6)

- [S] On mainnet, provider archives keep full history. Helius states "mainnet has unlimited retention; devnet is supported with 2 weeks of retention" for its address-history method (helius.dev/docs/rpc/migrate-to-gettransactionsforaddress).
- [I] "Keeps every version" is credible on mainnet. On devnet, rely on PDAs plus your own archive.

---

## 3. Commitments and audit trail

### 3.1 Model weight commitments (Stop Hunt; reused by Squeeze and Secret Ingredient)

**[I] Minimal pattern:**
1. Each team computes `H = SHA-256(manifest)`. The manifest is a canonical JSON listing SHA-256 of every weight shard, the tokenizer and config, and inference parameters such as quantisation, max tokens and temperature. Hashing a manifest rather than one blob handles multi-file checkpoints.
2. Before the deadline, the **team wallet signs** a memo of the form `botshot/stophunt/<event>/<team>/v1 trader=<H1> hunter=<H2>`. The organizer can be the fee payer. Team-signed commitments stop anyone claiming the organizer substituted weights.
3. At the deadline the organizer posts a memo with the deadline slot plus the Merkle root of all 32 commitments, which "closes the registry".
4. At load time the inference host recomputes the manifest hash and writes it into the match log, which gets anchored.
5. After the event, publish the weights (or escrow them with a neutral party) so anyone can check the hashes.

Using the custom program from Q2 instead (a `commit` instruction writing a PDA with an on-chain deadline) is equally cheap, if you want the deadline enforced on-chain.

**What it proves [I]:**
- It proves the committed files did not change after the deadline.
- It does **not** prove those files are what actually ran. Organizer-hosted inference is a trust assumption.
- Mitigations: log loaded-weight hashes; publish replays and seeds; allow spot re-runs. GPU nondeterminism makes exact replay hard, so define "replay within tolerance".

### 3.2 Commit–reveal of seeds, and whether a VRF is warranted

**Plain commit–reveal [I]:**
- The organizer posts `C = H(seed ‖ salt)` and later reveals `seed`, `salt`.
- **It proves** the seed was fixed at commit time.
- **It does not prove** the seed was chosen fairly:
  1. The organizer can **grind**, trying many seeds privately and committing the one with a favourable bracket or scenario.
  2. The organizer can **withhold** the reveal.
  3. Insiders can leak the seed.

**Cheap fix for draws [I]:**
- Commit `C` **before the inputs are final** (before the entrant list closes).
- Announce a future slot N, then derive `outcome = H(seed ‖ blockhash(first finalized block at or after N) ‖ H(entrant list))`.
- The organizer cannot predict the blockhash, so grinding no longer helps.
- A leader can bias its own blockhash, but without knowing the seed it cannot aim for an outcome. The remaining risk is organizer–leader collusion.
- Pre-announce a fallback for withholding: for example, the reveal is due within T minutes, or the draw is re-run from the blockhash alone.
- Supporting facts:
  - [S] Block hashes "can be predicted or manipulated by validators" (MagicBlock FAQ).
  - [S] Alpenglow adds explicit skip certificates and fast finality, which makes "first finalized block at or after N" easy to define (solana.com/upgrades/alpenglow).
  - [I] A blockhash or SlotHashes value alone is **not** acceptable entropy; only mixed with a hidden committed seed.

**Is a VRF warranted?**
- **For play-money seat, bracket and seed draws in v1: no** [I]. Commit-reveal plus a future blockhash is publicly checkable and needs no dependency.
- Consider a VRF only if real prizes depend on the draw:
  - [S] **MagicBlock VRF** costs 0.0008 SOL per request for under 500 ms, or 0.0005 SOL for 1–2 s. It uses a permissioned oracle set and verifies the proof on-chain (docs.magicblock.gg pricing/FAQ). Mainnet availability is unverified.
  - [S] **ORAO VRF**: program `VRFzZoJdhFWL8rkvu87LpKM3RbcVezpMEc6X5GVDr7y`, about 0.001 SOL per request according to third-party sources.
  - [S] **Switchboard is shut down** (see the table at the top). Ignore older docs that recommend it.

### 3.3 Anchoring the off-chain match record

**[I] Pattern:**
- **Hash-chain every event** as `h_i = H(h_{i-1} ‖ canonical(event_i))`. Events include sim ticks or orders, model outputs, prompt loads, spectator actions and scores.
- At each **round boundary**, build a Merkle root over that round's events. This allows per-event inclusion proofs, for example a spectator proving their prediction was counted.
- **Post** `{match_id, round, seq, chain_head, merkle_root, log_uri}` in one organizer-signed memo, or in the `anchor` instruction of the Q2 program.
- **Publish** the full log at `log_uri`: object storage plus a content-addressed mirror such as IPFS or Arweave.
- Anyone can then recompute the head and compare. Editing the log afterwards breaks the chain.

**Cadence and cost:**

| What | When | Count |
|---|---|---|
| Fine Print | One anchor per heat | 3 |
| Stop Hunt | One anchor per match | 15 |
| Both | Final event root | 1 |
| Optional live-credibility heartbeat | Every 30 s during play | about 120 per hour |

- [S] Each anchor costs 5,000 lamports (solana.com/docs/core/fees). A heartbeat-heavy event is about 150 memos ≈ **0.00075 SOL**.
- [I] A 48-byte "latest root" PDA costs (128 + 48) × 2,575 ≈ 0.00045 SOL once, if you want on-chain readability.
- [I] Account compression and ZK Compression are not worth it for anchoring. They pay off at millions of individually addressable records (`gh-ellipsis-spl`; `zk-compression-docs`).

**Keys [I]:**
- Publish the organizer's anchoring pubkey before the event (website plus a memo).
- Make the program's upgrade authority a Squads multisig, or make the program immutable once it is stable.

---

## 4. Play money with real wallets

### 4.1 Options compared

| | (a) Off-chain balances keyed by wallet; SIWS plus session; action log anchored | (b) SPL / Token-2022 play token; every action a transaction | (c) Hybrid: off-chain hot path, on-chain for a few "ceremonial" actions |
|---|---|---|---|
| **UX** | One SIWS signature, then **no popups**. No SOL needed. | A popup per action, unless you add session keys (custom program checks) and fee sponsorship. Each spectator also needs a token account. | One SIWS signature, plus at most one or two signed transactions per event (for example "lock my bracket"). |
| **Fees, SOL** | None for users. Organizer pays about 5,000 lamports per anchor. | 5,000 lamports or more per action, sponsored or paid by the user. [I] A Token-2022 account per spectator costs about 0.0007–0.0008 SOL of rent at 2,575 lamports/byte, i.e. about 1.5 SOL locked for 2,000 spectators. | Small. |
| **Throughput** (hundreds to thousands of concurrent users) | Trivial for a normal backend. | [I] Fine for L1 in aggregate (tens of TPS). Shared hot accounts such as a pot or market would serialise. | Fine. |
| **Cheating resistance** | Strong *if* every action is session-authenticated and the log is anchored with per-user inclusion proofs. The organizer remains the operator, and the anchors make edits detectable. | Rules on-chain, but sybil risk is unchanged (Q5). | As (a), plus selected on-chain receipts. |
| **Build cost** | Lowest. | Highest: token program config, session-key program, sponsor policy, indexer. | Low to medium. |
| **"Is it money?" risk** | Lowest; nothing transferable exists. | [I] A transferable token can acquire secondary-market value. Use the **NonTransferable** extension. Note that NonTransferable also blocks paying a pot by transfer, so actions become burns or need a PermanentDelegate. | Low. |

**Recommendation [I]: (a) for v1, with (c)-style receipts only where a public signed act is the point.** For example, an optional on-chain "I locked my bracket" receipt. The Fine Print team prompts are already on-chain through Q2.

**Authentication facts:**
- [S] Wallet-standard `solana:signIn` (SIWS), `solana:signMessage` and `solana:signOffchainMessage` exist. The off-chain message format is v1. SIWS can be wrapped in a v1 off-chain message so hardware wallets can sign it.
- [S] Verify with `verifySignIn` (`@solana/wallet-standard-util`) or Kit's off-chain-message helpers. Verification is a plain Ed25519 check (solana.com/docs/frontend/messages-and-auth; `gh-web3js` wallet-adapter README).
- [S] Phantom validates the SIWS domain and URI.
- [S] Ledger signs off-chain messages with Solana app 1.3.0+, not raw `signMessage` bytes.
- [I] Vendor support for `signOffchainMessage` is uneven: feature-detect it, and fall back to SIWS or `signMessage`.
- [I] Pattern: SIWS → a short-lived session token → actions. Use per-action signatures only for consequential acts such as locking picks, with a nonce and expiry.

### 4.2 Fee sponsorship, session keys, ephemeral rollups

**Kora** (Solana Foundation fee-payer relayer):
- [S] v3.1.0 was released 9 Dec 2026; v3.0.0 on 25 Nov 2026 was the first stable release since 2.0.5.
- [S] The user signs, Kora checks its policy, co-signs as fee payer and optionally submits.
- [S] Policy controls:
  - allowed and blocked programs, tokens and accounts
  - `max_allowed_lamports`, max signatures and max priority fee
  - per-instruction fee-payer policy, for example no transfers
  - global and per-wallet rate and usage limits (usage limits need Redis)
  - API key, HMAC or reCAPTCHA authentication
- [S] **v1 transactions are supported since v3.0.0.**
- [S] The audit covers code up to Nov 2025 only. The docs warn that the "free" pricing mode can be drained if the policy allows outflows (solana.com/docs/tools/kora; GitHub releases).
- [I] **Use Kora (or a tiny self-written fee-payer service) to sponsor the team prompt transactions and any on-chain receipts.** Allowlist only your program and Memo.
- [S] Other sponsors (`gh-*`, alchemy and phantom docs): Phantom embedded-wallet sponsorship via `presignTransaction`; Alchemy Gas Manager (Solana sponsorship appears to be Enterprise-only); Privy server fee payer; Circle Gas Station. [I] Octane appears unmaintained and superseded by Kora.

**Session keys:**
- [S] MagicBlock `session-keys` program `KeyspM2ssCJbqUhQ4k7sveSiY4WjnYsrXkC8oDbwde5`:
  1. The wallet signs once to create a session-token PDA scoped to a program, an ephemeral browser key and an expiry.
  2. The browser key then signs each action.
- [S] **Every target instruction must validate the token.** The token does not enforce budgets.
- [S] Use **SessionTokenV2**: anyone can revoke a V1 token, and the React hooks still create V1 (`gh-magicblock-dev-skill`).
- [I] Session keys are only needed if spectator actions go on-chain, which is option (b). Not needed for v1.

**MagicBlock Ephemeral Rollups:**
- [S] Live on mainnet in several regions and on devnet.
- [S] ER transactions are free. Delegating an account costs about 2.8–3.3M lamports, effectively consumed on undelegation, and plain commits are capped at 10 per delegation.
- [S] SDK lines are split: 0.18.x targets mainnet and 0.20 targets 2.0 validators.
- [S] A forged-buffer exploit in the ER SDK hit an integrator in July 2026, for about $100k.
- **[I] Overkill for v1.** Hundreds of play-money actions per minute need no chain at all, and even on L1 they would be about 5–20 TPS. Reconsider only for a later game with a **real on-chain market** and 100+ active traders hitting shared accounts (Paper Trail, Pick-Off).

### 4.3 Stop Hunt bracket predictions with play balances

**[I] Recommendation: off-chain pick'em, made tamper-evident.**
- **Format.** A 16-team bracket pick'em with round-weighted points (for example 1/2/4/8), optionally with a play-money **confidence stake** per match. Show crowd percentages ("62% picked Team X") for drama.
- **Integrity.** Picks lock per round. At lock, anchor a Merkle root of all picks (wallet, picks, stake, signature-or-session id) and give each user a receipt with their inclusion proof. The organizer then cannot edit picks after results, and users can prove theirs were counted.
- **Parimutuel vs pick'em.** Parimutuel pools (stakes pooled per outcome and split among the winners) are mechanically easy off-chain and fun, because odds move with the crowd. But a pooled-stakes structure with prizes resembles pool betting much more than a points contest does (see Legal flags).
  - For v1, **pick'em with points**.
  - If you want odds on screen, display *implied* crowd odds from the picks without paying out by pool share.
- **On-chain vs off-chain.** Off-chain plus anchored roots gives the same verifiability at far lower cost and friction. On-chain predictions would need a token, token accounts, sponsorship and session keys (4.1 b).

---

## 5. Sybil resistance for a wallet-based crowd

**Threat [I]:** wallets are free, so "one balance per wallet" means unlimited balances. The leaderboard then rewards whoever runs the most wallets, and copy-strategies across many wallets win by variance.

| Option | Availability in late 2026 | Effort | User friction | Signal strength |
|---|---|---|---|---|
| **Invite codes / registration** | Trivial | Low | Low to medium | Strong for a bounded audience; codes leak or get resold [I] |
| **Social/OAuth binding** (Discord, X, GitHub; one account ↔ one wallet; account-age thresholds) | Trivial | Low | Low | Medium to weak; accounts are cheap [I] |
| **Wallet-history heuristics** (age, activity, SOL balance; scoring APIs such as FairScale) | [S] FairScale offers 0–100 Solana scores (third-party listing) | Low | None | Weak to medium; aged or bought wallets defeat it. Use as a soft filter [I] |
| **Seeker Genesis Token** (one per Solana Mobile Seeker device) | [S] Checkable through any RPC with `@solana-mobile/skr-genesis-token`. Transferable between a user's own wallets, so record each SGT mint that has claimed (`solana-mobile-docs`) | Low | None for owners | Decent, but only covers Seeker owners [I] |
| **Solana Attestation Service (SAS)** with a KYC issuer | [S] Program `22zoJMtdu4tQc2PzL74ZUT7FrwgB1Udec8DdW4yw4BdG`. The deployed binary predates v2.0.0. Issuers include Sumsub (KYC → attestation to the wallet) and Solid. Checking means deriving the attestation PDA (credential, schema, wallet) and checking owner, discriminator and expiry (`gh-solana-attestation-service`; attest.solana.com) | Medium | High (KYC) | Strong; good for **prize payout**, too heavy as the entry gate [I] |
| **World ID** | [S] Bridged to Solana through Wormhole in 2024. 2026 status unverified | Medium | High (Orb visit) | Strongest personhood signal, but coverage is limited |
| **Civic Pass** | [S] **Sunset** in 2025 | — | — | Not an option |
| **Human Passport, Holonym, Humanity Protocol** | [S] EVM-centric or no Solana integration found | High | High | Not practical on Solana today [I] |

**Recommended v1 stance [I]:**
1. **The free play balance is gated by one social account (Discord recommended for a streaming community) bound to one wallet.** Add invite codes if the audience is small or partner-driven. Flat starting balance, no top-ups, so there are no faucet farms.
2. **Leaderboard = bragging rights by default.** If there are prizes, keep them small and require winners to pass a **payout-time check**: KYC through a provider (optionally issued as an SAS attestation for reuse) plus a manual review of linked-wallet patterns. Friction then falls only on the handful of winners.
3. Use wallet-history scores and SGT as soft signals, for example to flag clusters for review or grant a "verified" badge, not as hard gates.
4. Publish the anti-sybil rule in advance, and keep the anchored action log so post-hoc reviews are defensible.

---

## 6. Cluster choice for the proof layer

| | mainnet-beta | devnet | testnet | private or dedicated cluster |
|---|---|---|---|---|
| **Public credibility of proofs** | **High.** Independent validator set and permanent public history. | Low to medium. "Test network"; [S] resets have happened historically; provider history retention is short (Helius: 2 weeks for its address-history method). | Low (validator testing network). | **None.** The organizer controls the validators, so it could rewrite history. That defeats the purpose. |
| **Cost per event** | [I] Below about 0.01 SOL burned in fees; about 0.2–0.7 SOL of refundable rent (prompt PDAs plus program, see Q7). | Free, but SOL comes from faucets. | Free. | Infrastructure cost. |
| **Live-show reliability** | [S] Generally high, but the Alpenglow switch on 21 Oct 2026 had about 18 minutes in which user transactions did not land (Chainstack). | [I] Noisier: more experiments and earlier feature activations. | Lowest. | You control it. |
| **Wallet support** | Default in every wallet. | Requires users to switch their wallet to devnet or "testnet mode". | Same as devnet. | Custom RPC configuration. |
| **Faucet friction** | None if you sponsor fees. | [S] faucet.solana.com allows 2 requests per 8 hours (more with GitHub login); public devnet RPC is limited to 100 requests per 10 s per IP; CLI airdrops are unreliable. | Similar. | — |

**Recommendation [I]:**
- **mainnet-beta for anything presented as proof.** Teams' prompts, commitments and anchors are worth tens of thousands of lamports per event, and the organizer sponsors fees, so nobody needs SOL.
- **devnet for development and rehearsals**, with the exact same code paths. It is a fine dry run of v1 behaviours: 200 ms slots, Alpenglow and v1 transactions are all active there.
- Make every game **degrade gracefully if the chain stalls**:
  - The referee keeps running off-chain.
  - Anchors queue and post late.
  - For Fine Print, pre-announce a fallback: if the cluster is degraded during a window, a team's signed off-chain prompt (SIWS-authenticated, received by the deadline) is accepted and posted on-chain afterwards with its original signature and receipt time.

---

## 7. Build choices

**Programs:**
- **Memo** (`MemoSq4gq…`): prototype submissions, commitments, seed commit–reveal, anchors. No program to write.
- **Your own small registry program** for Fine Print (Q2b), with optional `commit` and `anchor` instructions.
- [S] Default stack per the Solana Foundation dev skill: **Anchor 1.2.x**, with Pinocchio 0.11+ "for performance". Anchor v2 is 2.0.0-rc.2 and **unaudited, not on crates.io** (`gh-solana-dev-skill`; `anchor-v2-docs`).
- [I] **Use Anchor 1.2.x.** A ~5-instruction program gets nothing from Pinocchio except 11 bytes of payload per transaction and some CU. Anchor's IDL, Codama clients and account constraints save more time. Choose Pinocchio only if you want to squeeze the legacy payload (961 vs 950 bytes).
- [S] Deployment rent: ProgramData is (128 + 45 + .so size) × 2,575. A 200 KB program costs about **0.515 SOL**, refundable on close. The deploy buffer temporarily needs the same amount again, so the peak wallet balance is about 2× (solana.com/docs/programs/deploying, figures computed by me).

**Clients [S]:**
- **`@solana/kit` 8** plugin clients: `createClient().use(...)`.
- Codama-generated program plugins (`anchor codama generate`).
- Wallet connection through **Wallet Standard** with `@solana/kit-plugin-wallet` (+`/react`).
- The dev skill says *not* to use `@solana/wallet-adapter-*` or framework-kit for new work (`gh-solana-dev-skill`).
- Testing: Surfpool (the default `anchor test` runner), LiteSVM, Mollusk.
- **Gotcha:** kit 8 defaults to v1 transactions. For Fine Print legacy (and Ledger users), build legacy or v0 explicitly and check `supportedTransactionVersions`.

**Indexing [I]:**
- A paid RPC provider with WebSockets plus polling reconciliation (Q2.2) is enough for v1.
- Store the off-chain logs and anchors in your own database.
- Consider Helius enhanced WebSockets or LaserStream, or QuickNode Yellowstone, only if a later game streams many accounts.

**Existing programs:**
- **Use for v1:**
  - **Memo**: removes the need for an anchoring or commitment program.
  - **SAS**: payout-time attestations, if needed.
  - **Squads**: multisig upgrade authority or treasury.
  - **Kora**: fee sponsorship.
- **Defer:**
  - SPL **Token-2022** (NonTransferable / PermanentDelegate): for a future play token.
  - **Account compression / ZK Compression**: only for millions of records.
  - MagicBlock **session keys**, **ER** and **VRF**; **ORAO VRF**.
  - Solana **payment channels** / MPP / x402 (Q8).
  - **Escrow** example programs (`gh-program-examples`, `gh-anchor-escrow-2024`) for swaps.

---

## 8. Later-game feasibility check

**x402-style per-call micropayments (Burn Rate)**
- **Feasible with changes.**
- Paying on-chain per call (the x402 `exact` scheme: one SPL transfer per call) works technically: about 150 ms finality, about 5,000 lamports each, 360–3,600 transactions per agent-hour. But it adds latency and a facilitator round-trip to every model call, and it turns RPC hiccups into eliminations.
- [S] The ecosystem answer is **channels**. Solana Payment Channels have been live since 3 Sep 2026: open an escrow deposit, sign an off-chain voucher per call, settle in batches. x402 also has the `upto` and `batch-settlement` schemes, and MPP has a `session` intent (solana.com/payment-channels; docs.x402.org schemes; `gh-solana-pay`).
- [I] For Burn Rate: each agent's wallet funds a channel at the start, so the deposit is the hard budget the chain enforces. Every call is a voucher the host verifies in microseconds and displays live. The channel settles at elimination or at the bell, and the final settlement is the on-chain proof.
- With play money, the "currency" is a play SPL token you mint. Facilitators target USDC, so self-host verification.

**One account per model rewritten every few seconds (Paper Trail's case file)**
- **Feasible as designed** for the case files.
- [I] 10 models × one write every 3 s is about 3 TPS on distinct accounts: no contention, about 0.006 SOL per model-hour in fees, and rent of about 0.003 SOL per 1 KB account.
- Two corrections:
  1. The "fits in one transaction" cap is a **rule your program must enforce** (whole-file rewrite in one instruction, `len ≤ N`). Accounts can hold up to 10 MiB, so the chain does not impose it.
  2. Paper Trail also assumes the *market itself* is on-chain, with 100+ spectators trading. That is the genuinely hard part: shared order-book or AMM accounts, sponsorship, session keys, and possibly an ER.

**On-chain sealed stakes revealed at close (Last Call)**
- **Feasible with changes.**
- [I] Classic commit–reveal needs every player to send a second, reveal transaction after betting closes. Across 40 thirty-second hands that is about 80 transactions per player-hour, plus rules for non-revealers. That is fine for agents and painful for humans.
- Practical variants:
  1. Players commit on-chain and send the opening to the organizer, encrypted or off-chain; the organizer reveals all at close and slashes mismatches.
  2. Off-chain sealed stakes with an on-chain commitment root at close plus per-player receipts. This is enough for play money.
  3. TEE-based privacy (MagicBlock Private ERs) or MPC (Arcium). [S] Both exist; their maturity for this use is unverified.

**Atomic agent-to-agent swaps (The Pit)**
- **Feasible as designed.**
- [I] One transaction containing both SPL transfers, **signed by both agents**, is atomic and needs no program. The agents' keys are server-held, so co-signing is instant. Watch the roughly 30 s blockhash window when passing a partially signed transaction between processes.
- Use an escrow program (standard examples exist) only if parties act at different times.
- With play tokens, mint authority stays with the organizer, and token accounts belong to organizer-run agent keys.

Brief notes on the other later items [I]:
- **Dealt-hand commit–reveal (Table Stakes):** feasible as designed, with one memo before and one after each hand. Mix in a future blockhash, or the commitment proves "unchanged", not "random".
- **Question-slot auctions (Earnings Call):** feasible. Run them on L1 with ~150 ms finality, or off-chain with anchored results for play money.

---

## Recommended minimal on-chain footprint for v1 (Fine Print + Stop Hunt)

**Cluster: mainnet-beta**, organizer-sponsored. Rehearse on devnet with identical code. [I]

1. **Organizer identity.**
   - Publish an organizer anchoring pubkey before the event.
   - The program's upgrade authority is a Squads multisig, or the program is frozen after it stabilises.
2. **One small Anchor 1.2 "registry" program** with:
   - `init_match`
   - `register_team` (allowlist of team wallets)
   - `set_phase` (organizer-driven heats and windows)
   - `submit_prompt(heat, utf8_bytes)`: team signer; only in Submission or Window phases; explicit byte cap, for example **900 bytes** in a **legacy** transaction, leaving headroom for sponsorship and wallet modifications; writes a write-once PDA per (match, team, heat)
   - optional `anchor(root)`
3. **Fee sponsorship** through Kora, or a minimal fee-payer service, allowlisted to the registry program and Memo. Teams need a wallet but no SOL.
4. **The crowd seat** is off-chain:
   - SIWS sessions, play-money line auctions or escalators, and a hash-chained edit log.
   - The result is posted through `submit_prompt` by a registered "crowd" team wallet, together with the log root.
5. **Stop Hunt commitments.**
   - Team-signed memos with manifest hashes for both models before the deadline.
   - An organizer memo closing the registry with the Merkle root of all commitments.
   - Weights published or escrowed after the event.
6. **Draws** (bracket seeding, seat assignment): organizer commit–reveal memos, mixed with the hash of the first finalized block at or after a pre-announced slot. No VRF.
7. **Audit trail.**
   - Hash-chain all match and spectator events.
   - Organizer memo anchors per heat or match plus a final root; optionally a 30 s heartbeat during play.
   - Logs published at a content-addressed URI.
8. **Spectators.**
   - Off-chain play balances keyed by wallet, opened by SIWS and gated by one social account per wallet.
   - Pick'em predictions locked per round, with the Merkle root anchored and per-user inclusion receipts.

**Estimated chain cost per event [I]:**
- Fees: well under 0.01 SOL.
- Refundable rent: about 0.15–0.3 SOL for prompt PDAs, plus about 0.5 SOL one-time program rent (refundable on close).
- Peak deploy balance: about 1 SOL plus margin.

## Defer (explicitly not in v1)

- v1 (4 KB) transactions for prompts. Revisit if the product wants ~1,000-token prompts. Note that Ledger cannot sign v1 and some wallets don't advertise it.
- Any play-money SPL or Token-2022 token, token accounts per spectator, and on-chain spectator actions.
- Session keys, ephemeral rollups, and on-chain markets or order books.
- VRF services. (Switchboard is gone; MagicBlock and ORAO VRF only if prizes ride on draws.)
- SAS or personhood gating at entry. Use KYC or SAS only at prize payout, if prizes exist.
- Geyser/gRPC indexing, account compression and ZK Compression.
- x402 and payment channels (Burn Rate), escrow and atomic swaps (The Pit), sealed-stake mechanics (Last Call), the on-chain case-file loop and market (Paper Trail).

## Open questions for the product owner

1. **Prompt size rule.**
   - The cap should be an explicit number of bytes (for example 900 or 1,000), not "whatever fits".
   - It needs to cover every team entry, including a sponsored (two-signer) transaction.
   - Is anyone expected to post from a Ledger? That rules out v1 and pushes toward legacy.
2. **Rewrites per window.** One write-once rewrite per window, or unlimited overwrites until close? (This decides whether intermediate versions live in PDAs or only in transaction history.)
3. **Crowd-seat mechanic.** Per-line auction, price-escalating king-of-the-hill, or votes? How many lines? Does the crowd edit only between heats or also during them?
4. **Prizes.** Any at all, for teams or spectators? Their size and form decide the sybil gate (Q5), KYC at payout, and the legal review below.
5. **Can play money ever be bought, earned through paid actions, or converted into anything?** The answer should be "never" to keep the model simple.
6. **Cluster.** Is mainnet-beta acceptable from a brand and compliance view, given its permanence? Prompts, wallet addresses and commitments are public forever.
7. **Weights disclosure.** Will Stop Hunt teams accept publishing their weights after the event (or escrow), so commitments can be verified?
8. **Fallback policy** if the chain is degraded during a submission window (Q6). It must be published before the event.
9. **Retention.** Do you want your own archive (and an IPFS or Arweave mirror) of all logs and prompts, independent of RPC providers?

## Legal and compliance flags (not legal advice; for counsel to review)

- **Prize + chance + consideration.** Even with play money, adding **prizes** brings in sweepstakes, lottery and contest rules in many jurisdictions. Watch especially any *paid* element: crowd-seat fees if play money can be bought, paid entry, or mainnet SOL fees paid by users themselves. Sponsoring fees and never selling play money keeps "consideration" out of the picture.
- **Pooled stakes and odds.** Parimutuel-style prediction pools, "bet on who gets cut next" (Squeeze), betting odds (Secret Ingredient) and "stakes split among the right answers" (Last Call) look like pool betting once prizes or transferable value are attached. Prefer points-based pick'em with prizes for skill, and avoid gambling vocabulary in the UI.
- **Transferable play tokens** can acquire market value on secondary markets, turning play money into money. Keep balances off-chain, or make any token NonTransferable.
- **Insider and informed-trader roles** (Pick-Off, Paper Trail) are fine as sim mechanics, but marketing should not suggest real-market trading or investment advice. Last Call uses real token launches, many of them scams, so its presentation needs care (Games.md already notes this).
- **Prize payouts to wallets.** Payouts may require KYC, sanctions screening, tax reporting and age limits.
- **Personal data and immutability.** Wallet addresses linked to social accounts are personal data. Prompts and commitments on mainnet cannot be deleted. Tell teams before they post, and avoid putting identifying data on-chain (names, emails) in memos or PDAs. This conflicts with erasure rights in some jurisdictions.
- **Streaming and promotions rules** (platform terms, regional promotion law) may apply to prize giveaways tied to a live stream.

---

## Things in Games.md that are wrong, imprecise or outdated

1. **Fine Print: "the chain enforces the size limit"** is imprecise. The usable legacy payload is 850–1,062 bytes depending on signers, accounts and wallet modifications, so enforce an explicit byte cap in a program. The 1,232 and 4,096 numbers and the September 2026 v1 date are **correct**.
2. **Paper Trail:** the memory cap "is what fits in one Solana transaction" is a game rule your program must enforce. Accounts can be up to 10 MiB. In v1 the realistic figure is about 3.7–3.9 KB, not 4 KB.
3. **Stop Hunt: "pot escrow and payouts"**, Pit and Table Stakes "fees going to the pot", Squeeze and Secret Ingredient "betting/bets": these are superseded by the play-money decision. Reword as predictions, points and play-money pools.
4. **Table Stakes: "committed on-chain … so anyone can check it was fair"** overclaims. Commit–reveal proves the deal wasn't changed, not that it wasn't chosen. Mix in public entropy (a future finalized blockhash) or use a VRF.
5. **Last Call: "stakes are committed on-chain and hidden until betting closes"** needs a reveal phase or organizer-held openings. It is feasible with changes, not as written.
6. **Burn Rate: "the chain enforces the budget"** holds only for a channel deposit. Per-call on-chain payments at LLM frequency should be vouchers with batched settlement.
7. **Timing assumptions are now better than the doc implies.** Finality is about 150 ms (Alpenglow) and slots are 200–250 ms, which helps Pick-Off and Paper Trail. Blockhash expiry is now about 30 s, which hurts slow wallet popups.

---

## Sources

**SIMDs (`gh-simd`; raw text fetched from github.com/solana-foundation/solana-improvement-documents):**
- 0296 Larger Transaction Size
- 0385 Transaction V1 Format
- 0437 Incremental Rent Reduction
- 0438 Rent Increase Safeguard
- 0525 Reduce Slot Times
- 0306 Writable-account CU limit
- 0596/0743 v1 account-limit increases (Draft)

**solana.com (via `solana-docs`):**
- /upgrades/larger-transaction-sizes
- /upgrades/reduced-rent
- /upgrades/reduced-slot-times
- /upgrades/alpenglow
- /upgrades
- /docs/core/fees
- /docs/tools/kora (operators, configuration, fees, providers)
- /docs/frontend/messages-and-auth
- /docs/rpc/websocket/logssubscribe
- /docs/programs/deploying
- /docs/references/clusters
- /x402
- /payment-channels
- /docs/payments/agentic-payments
- /docs/tools/attestations

**Chainstack:**
- docs.chainstack.com/docs/solana-transaction-v1
- docs.chainstack.com/docs/solana-alpenglow-consensus

**Helius:**
- helius.dev/blog/agave-v4-1 (p-memo CU figures)
- helius.dev/blog/agave-v4-2
- helius.dev/blog/solana-transaction-versions
- helius.dev/docs/rpc/migrate-to-gettransactionsforaddress (retention)
- helius.dev/docs/laserstream
- helius.dev/docs/faqs/webhooks

**Memo:**
- solana-program.com/docs/memo (`solana-program-site`)
- old SPL memo docs (`gh-ellipsis-spl`)

**Phantom:**
- docs.phantom.com recipes: send-solana-v1-transaction (Ledger cannot sign v1), sponsored-transaction
- signing-a-message

**Repository changelogs and sources:**
- LiteSVM CHANGELOG (`gh-litesvm`): mainnet rent at 2,575 as of 2026-12-09
- Kora GitHub releases (v3.0.0, v3.1.0)
- Solana Foundation dev skill SKILL.md v2.9.0 and compatibility matrix (`gh-solana-dev-skill`)
- `gh-kit`
- `gh-wallet-adapter`
- `gh-web3js` wallet-adapter README

**MagicBlock:**
- docs.magicblock.gg (session keys, ER, Magic Router, VRF pricing/FAQ)
- `gh-magicblock-dev-skill`
- status.magicblock.app

**ORAO:** ORAO VRF README (program IDs).

**Switchboard shutdown:**
- cryptobriefing.com/switchboard-oracle-shuts-down-migration
- solanacompass.com/news/switchboard-oracle-protocol-shuts-down-giving-solana-defi-six-days-to-migrate

**Identity:**
- civic.com/news/an-update-on-civic-pass
- SAS repository (`gh-solana-attestation-service`)
- attest.solana.com/use-cases/sumsub
- Solana Record Service (`gh-solana-record-service`)
- Seeker Genesis Token (`solana-mobile-docs`)

**x402:** docs.x402.org/schemes/overview; pay.sh reference (`gh-solana-pay`).

**Faucets:** faucet.solana.com.

**Method note:** solana.com pages returned HTTP 429 to direct fetches, so solana.com content was read through the `solana-mcp` corpus. Parts of Q4–Q8 were gathered by research subagents and spot-checked; the Switchboard shutdown was independently confirmed by web search. **Unverified items:** MagicBlock VRF mainnet status, ORAO's official fee, World ID's 2026 Solana status, Solflare and Backpack v1 and `signOffchainMessage` support, Arcium mainnet status, and the exact moment the 200 ms slot step landed on mainnet.
