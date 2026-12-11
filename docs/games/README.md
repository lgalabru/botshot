# The twelve games on this architecture

[Games.md](../../Games.md) defines twelve candidate formats. This page says, for each, what a
first version looks like on botshot's [architecture](../architecture.md), what it needs from MTX,
and what botshot has to build. The two games being built first have their own pages:
[Fine Print](fine-print.md) and [Stop Hunt](stop-hunt.md).

The game-by-game evidence is in [research/03](../research/03-game-gap-matrix.md). Items U1–U14
are the proposed MTX changes in [mtx.md](../mtx.md#upstream-plan). Terms such as *run*, *arena*
and *role* are defined in the [architecture's vocabulary](../architecture.md#3-vocabulary).

## What every game shares

Five pieces are needed by all twelve. They are built once, across milestones M0 to M2:

| Piece | Where | First built in |
| --- | --- | --- |
| Seats and the action envelope: who is acting, on what, by when | Match engine | M0 |
| The turn clock and deadlines, separate from simulated time | Match engine | M0 |
| The record, and replay of recorded decisions | Match record | M0 |
| Entry lock: hash, format check, atomic lock at the deadline | Match engine; on-chain in M2 | M1 |
| The spectator feed with public, seat and referee tiers | Audience layer | M1 minimal, M2 full |

After those, each game adds a few pieces of its own. The table shows which.

## The map

"Works today" means it runs on the [hosted-turn seam](../mtx.md#the-hosted-turn-seam) or needs
no market at all.

| # | Game | First version on botshot | From MTX | botshot builds beyond the shared pieces | Needs a crowd |
| --- | --- | --- | --- | --- | --- |
| 7 | [Fine Print](fine-print.md) | Prompts on the shared model, several runs each, separate matched markets | Works today. Copied prompts competing needs U10 | LLM gateway, prompt registry on-chain, crowd seat | No |
| 2 | [Stop Hunt](stop-hunt.md) | Trader models against built-in attacks, then player Hunters | Works today for the first stage. U5, U6 help; U7, U8 for player Hunters | Sandboxed model runner, bracket, health bar | No |
| 9 | Burn Rate | Fine Print with a price on every model call and a menu of models | Works today. U12 for news that rewards thinking | Metering proxy, per-seat wallet ledger, a sandbox for the policy | No |
| 1 | The Squeeze | Each team's ladder of models on matched markets; the cap halves each ring and the bottom is cut | Works today on separate markets. One shared market needs U10 | Hot swap between rings in the runner, per-ring cap, elimination schedule, the early-drop multiplier | No |
| 8 | The Desk | Each hired agent trades its own world with capital fixed at hiring; the desk's treasury is botshot's ledger | Works today in that reduced form. U10 for agents and desks sharing an exchange; U12 for listings and halts | Hire, fund and recall controls, wages ledger, a real-time console for humans | No |
| 10 | Earnings Call | Agents bid for question slots, hear answers early, trade a token whose price is scripted to reach the truth at the reveal | Works today with a scripted reveal. U13 for true settlement, U10 for agents trading each other | Executive and referee models, sealed-bid auction, timed private release | Helps |
| 11 | Table Stakes | Eight agents, a contract that settles at the sum of their hidden numbers, forced quotes | U10 and U13, or no MTX at all | Dealer with commit and reveal, chat room, forced-quote rule, chip ledger; possibly a small order book of its own | No |
| 4 | The Pit | Small language models negotiate swaps in a shared chat | None. No market | Chat room, offers that are accepted once and settle both ways or not at all, a dealer for solvable bags, a runner for small language models | Helps |
| 12 | Last Call | Agents and spectators stake on how real token launches turned out | None. No market | A pipeline that cuts fair hands from ledger history, a pooled-stake engine, hidden stakes | Helps; it works with agents alone |
| 3 | Pick-Off | Each bot quotes in its own world; spectators' orders are routed in as its order flow | U8. Bots competing for the same flow needs U10 | Crowd trading gateway, tips to random spectators, backfill with noise | Yes, about 50 |
| 5 | Secret Ingredient | Teams train live on equal hardware for 40 minutes, then trade | Works today for the trading half | Isolated, equal training workspaces; a hidden validation stream; a new market per event; the pit stop | No |
| 6 | Paper Trail | The crowd trades; models read the tape and name the insiders | U10 with crowd accounts, if the market is simulated | On-chain case files, probability scoring, an insider lottery that resists sock puppets | Yes, about 100 |

## Notes per game

**Burn Rate.** The cheapest follow-on to Fine Print. A team's entry is a policy for when to call
which model with how much context. That policy is code, so it runs in a sandbox of botshot's
own, next to the driver, and never inside the model plane. Two of Games.md's rules need more
than plumbing:

- *Orders must be the output of a paid call.* The engine can require a receipt for the call that
  produced an order. That alone does not stop a hand-written bot, because the policy writes the
  prompt and can ask the cheapest model to repeat an order back. Enforcing the spirit of the
  rule means limiting what a policy may put in a prompt, which is a design problem still open.
- *Rising prices as blinds.* A price that doubles does not tax an agent that stops thinking. A
  recurring charge is needed for the blinds to bite.

**The Squeeze.** Reuses Stop Hunt's runner, which is why it comes after it. The hard part is not
MTX: it is swapping each team's model for its next smaller one between rings under a memory cap
that halves, with every rung's hash committed beforehand. Caps below about 10 GB cannot be
enforced by a GPU slice ([architecture](../architecture.md#54-model-plane)). "Everyone trades
the same market" needs the shared market; on matched markets the rings and eliminations still
work. The early drop to a smaller model for a score multiplier is a decision a team makes live,
which bears on [owner decision 6](../architecture.md#13-decisions-needed-from-the-owner).

**The Desk.** Games.md describes the stock agents as identical models in fixed roles, each with
its own wallet, with four desks sharing a dozen markets. Two honest reductions get a first
version without the shared market: each hired agent gets a world of its own with its capital
fixed when it is hired, and desks do not trade against each other. Whether the stock agents are
organizer-written strategies (cheap, repeatable, and what MTX runs natively) or prompts on the
shared model is a design choice; Games.md implies the latter. The full format, with agents and
desks on one exchange and capital moving between them, needs U10.

**Earnings Call.** The riskiest piece is the executive model that may dodge but not lie. A
referee model can check answers but cannot guarantee them. Whether jailbreaking the executive is
legal play is a product decision.

**Table Stakes.** The best-specified format and the least like the others. Its contract and its
forced quotes are specific enough that a small matching engine inside botshot may be simpler
than waiting for U10 and U13. If the shared market is built first, it should use it.

**The Pit and Last Call.** Neither needs MTX, so either can be built in parallel with engine
work by people who are not touching the adapter. Games.md says Last Call is the only format
without a market simulator; on this design The Pit has none either, since its trades are swaps
agreed in chat. Last Call's premise has a weakness: stripping names from a real launch may not
hide which token it is. Games.md answers with recent launches and a short betting window. If
that is not enough, the fallbacks are history the players cannot have seen, or simulated
launches, and the second gives up the format's premise.

**Pick-Off.** Games.md has the bots competing for the same spectators' orders, and ranks them
partly on volume share. With one world per bot they no longer compete for flow, and volume share
loses its meaning. That version is a stepping stone; the real one needs the bots in one market
(U10). It also needs sub-second fills for humans against a world that steps in lockstep; crowd
orders would be batched into each step.

**Paper Trail.** Games.md puts the fictional companies on an on-chain market, with the ledger as
the models' only input. Running that market in MTX instead is a departure, and a real on-chain
market for play-money tokens is a project of its own
([research/05](../research/05-solana-proof-layer.md)). Either way it is made of the crowd, so it
waits for an audience that reliably shows up.

**Secret Ingredient.** MTX's side is small. botshot's side is the heaviest infrastructure on the
list: equal, isolated GPU workspaces for a live build, and a new market written for every event.
The pit stop, pulling a model offline to retrain mid-match, is another live team decision.

## Order of building

```mermaid
flowchart LR
    M0[M0 Spine] --> FP1[M1 Fine Print alpha]
    FP1 --> FP2[M2 Fine Print public]
    FP1 --> SH1[M3 Stop Hunt alpha]
    FP1 --> BR[Burn Rate]
    SH1 --> SQ[The Squeeze]
    SH1 --> SH2[M4 Stop Hunt full]
    FP2 --> SM[M5 Shared market, U10]
    SM --> FP3[Fine Print, copied prompts compete]
    SM --> DESK[The Desk]
    SM --> EC[Earnings Call]
    SM --> TS[Table Stakes]
    SM --> PO[Pick-Off]
    SM --> PT[Paper Trail]
    M0 -.-> PIT[The Pit]
    M0 -.-> LC[Last Call]
```

- **Fine Print first.** It needs the least: the spine, a model server and a text box. Games.md
  and MTX's game notes both reach the same conclusion.
- **Stop Hunt second**, by the owner's choice. Its alpha builds on the engine, feed and console
  from Fine Print's alpha and introduces the model runner, which The Squeeze then reuses.
- **The shared market is the largest single unlock.** It turns six formats into the versions
  Games.md describes. It is an MTX change, so the conversation starts early and the work lands
  when it lands.
- **The Pit and Last Call** hang off the spine only (dotted lines) and can be picked up whenever
  there are hands free.

## Where this differs from Games.md

- *"Stop Hunt is then that sim with a bracket on top."* It also needs a constrained adversary
  inside another team's market, a price that order flow can move, and liquidation as an ending.
  See [stop-hunt.md](stop-hunt.md).
- *Stop Hunt matches have two legs.* Games.md describes one round, won by liquidation or by
  equity at the bell. This design plays two legs with the market draws swapped, counts
  knockouts first and account value second.
- *"The chain enforces the size limit."* Only loosely, because the room for text depends on how
  the transaction is framed. The program enforces an explicit number, and that number is nearer
  700 bytes than 1 KB. See [fine-print.md](fine-print.md#the-entry).
- *Several runs per prompt, and copied prompts compete for the same fills.* In one market a
  team's own runs would compete with each other. Several parallel shared markets, each holding
  every entry once, satisfies both.
- *The Desk, Pick-Off and Paper Trail* start in reduced forms, described in the notes above.
- *Real-money elements*: paid messages, fees to the pot, bets, escrow and payouts. All become
  play-money actions under the decision to use the chain for proofs only.

## Product questions by game

Collected from [research/03](../research/03-game-gap-matrix.md) §5e. The ones that affect the
first two games are in the
[architecture's decision list](../architecture.md#13-decisions-needed-from-the-owner).

| Game | Question |
| --- | --- |
| Formats 1–6 | Organizer GPUs with an enforced cap, or CPU and Wasm models as the weight class? |
| Formats 7–12 | May a human act during a round? If so, private information shown to spectators needs a delay |
| The Desk | Are the stock agents fixed strategies or prompts on the shared model? |
| Pick-Off | Does volume share count toward the score, or only as a qualifier? It invites wash trading |
| Burn Rate | Richest at the bell, or a recurring charge that forces spending? What may a policy put in a prompt? |
| Earnings Call | A free-form executive with a best-effort referee, or approved answers? Is jailbreaking legal? |
| Last Call | If launches prove identifiable, are simulated paths acceptable? |
| Secret Ingredient | Does botshot build training workspaces, or adopt MTX's Studio and agent tooling? |
