# Research

**Note, 2026-12-12.** The project owner decided that botshot does not use Solana except as market
data: no game needs a wallet, a transaction or a program, and entries, commitments, balances,
fees and settlement are kept by the host in the match record. Report 05 (the Solana proof layer)
and the chain parts of the other reports, including the notes below on transaction sizes, rent,
prompt size and on-chain verification, are superseded by that decision. They are kept for
history. See the [architecture](../architecture.md#55-no-chain-the-record-is-the-proof).

Five reports written on 2026-12-11 as input to the [architecture](../architecture.md). They are
kept as written, as a record of what was known and how. Where the architecture and a report
disagree, the architecture is the decision and the report is the evidence.

| Report | Question it answers |
| --- | --- |
| [01 MTX engine](01-mtx-engine.md) | How MTX's simulator works inside: sessions, time, the strategy interface, actors, venues, determinism, and the exact seams botshot can attach to. Ends with a follow-up on the seams Fine Print and Stop Hunt need |
| [02 MTX surfaces](02-mtx-surfaces.md) | What MTX offers around the engine: CLI, Studio, live controls, agent tooling, benchmark harness, scenarios, records. Which parts are reusable and how best to integrate |
| [03 Game gap matrix](03-game-gap-matrix.md) | For each of the twelve games: what it needs, what MTX has, what is missing. A catalogue of 29 shared building blocks and a build order |
| [04 Model hosting](04-model-hosting.md) | Serving one shared language model fairly, running untrusted player models under a VRAM cap, the decision loop, run-to-run variance, metering |
| [05 Solana proof layer](05-solana-proof-layer.md) | Transaction sizes, putting prompts on-chain, commitments, play money, resisting duplicate wallets, cluster choice, legal flags |

## How they were made

- Each report was written by a separate research agent with a narrow brief.
- Reports 01–03 read MTX's source at revision `0bb8bda52a73009b8454e3e61f66677672a8d116`
  (`main`, 2026-12-11) and the design notes from
  [PR #171](https://github.com/lgalabru/machine-trading/pull/171) at its merge commit
  `32fd77710035deee234c65c59f33c86ef97d86a8`. **Nothing in MTX was built or run.** Claims are
  marked as read in code, read only in documentation, or unverified.
- Report 04 used public documentation and papers. It separates sourced facts from inference.
- Report 05 used the Solana documentation server and web sources, and marks each statement as
  sourced or inferred.

These are a snapshot. MTX changes daily and Solana's parameters are mid-rollout. Re-check
anything load-bearing against the pinned MTX revision and the live cluster before building on it.

## What has been checked since

- **MTX seams (report 01, follow-up).** The hosted-turn sketch there was not compiled by its
  author. `crates/botshot-mtx/tests/seams.rs` has since confirmed that the types and paths it
  uses are public and have the stated shape at the pinned revision. Real sessions now run
  through the seam in `crates/botshot-mtx/tests/arena.rs`, including a replay check.
- **Solana facts (report 05).** Re-read from the Solana documentation server on 2026-12-11 and
  confirmed: the 1,232-byte limit for legacy and v0 transactions; v1 transactions of 4,096 bytes
  live on mainnet since 15 September 2026; Alpenglow live on mainnet since 21 October 2026 with
  finality around 150 ms; the Memo program's UTF-8 check; `@solana/kit` with the Wallet Standard
  plugin as the current client stack.

## Corrections and caveats

- **Rent per byte (report 05).** The sources conflict. The report uses 2,575 lamports per byte,
  citing a LiteSVM changelog dated 2026-12-09. The Solana documentation read on 2026-12-11
  confirms only that the first reduction (to 6,333) is active on mainnet, with the later steps,
  including 2,575, scheduled for a later validator release. If the live rate is the higher one,
  every rent figure in the report is low by a factor of about 2.5. Read the rate from the
  cluster with `getMinimumBalanceForRentExemption` instead of hardcoding it. The amounts
  involved stay small either way.
- **Switchboard shutdown (report 05).** Cited from two news sites. The Solana documentation
  corpus does not confirm it. The design does not depend on it: each heat's seed is drawn by
  botshot at lock and sealed in the match record until the heat ends, with no blockhash, oracle
  or randomness service.
- **Serving capacity (report 04).** The shortlisted models are cited to primary sources. The
  sizing is not: "150–300 tokens in five seconds" and "2–4 GPUs" rest on one third-party
  benchmark of a different model, and assume turns are staggered. They are for planning
  rehearsals. The model itself is chosen by a bake-off.
- **Capacity figures (report 01, follow-up Q7–Q8).** CPU per step is derived from timing notes
  in MTX, not measured for this workload. The report budgets about 2 GiB per session; half of
  that is the Wasm strategy's memory cap, which a hosted session does not have, so the
  architecture uses about 1 GiB. Neither has been measured by botshot.
- **The hosted-turn seam (report 01, follow-up Q1).** A second read of MTX's code added limits
  the report does not state: MTX waits at most 120 seconds for a turn and then moves on, a late
  answer to its hello silently changes the session's mode, the kit's planner enforces only the
  position cap, and the mandate audit is not part of running a session. These are in
  [mtx.md](../mtx.md#the-hosted-turn-seam).
- **v1 transactions (report 03).** That report says Games.md's claim about the 4,096-byte format
  could not be verified from MTX's repository. Report 05 verifies it.
- **PR #171's notes.** Report 03 lists where they are now out of date against MTX's code (§5b),
  notably scoring, team budgets and replay.

## Where the architecture departs from a report

- **Key custody and the model bridge.** Report 03 concludes that the bridge to a hosted model
  must live inside MTX, because MTX's process bots are handed the session key. The follow-up in
  report 01 found that a turn host can run inside botshot's own process, so the key stays with
  botshot's engine and never reaches a model. The architecture uses that today and proposes the
  in-MTX version as a longer-term change ([mtx.md](../mtx.md#u9-a-decision-seam-inside-mtx)).
- **Game-currency ledgers.** Report 03 places a general seat ledger (chips, wages, call charges,
  stakes) in MTX. The architecture keeps those in botshot's match record and leaves MTX with the
  trading account only, which avoids a large upstream change for something that is not market
  simulation.
- **Prompt size.** Report 05 suggests a cap of about 900 bytes, set by what fits in a
  transaction. With no transaction, the owner set the cap at 1 KB (1,024 bytes), enforced by the
  host ([games/fine-print.md](../games/fine-print.md#the-entry)).
- **Pausing.** MTX's game notes say an organizer failure pauses the heat, and none of the
  reports asks how long MTX will wait. It moves the world on after 120 seconds, so the
  architecture pauses by ending the sessions and resumes by replaying the record
  ([architecture](../architecture.md#7-pause-recovery-replay-and-verification)).
- **Scoring.** MTX's game notes rank Fine Print on average return. The architecture follows
  report 04 instead and scores each heat by rank, so that one heat cannot decide a match.
