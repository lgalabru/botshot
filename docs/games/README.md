# The twelve games on this architecture

[Games.md](../../Games.md) defines twelve candidate formats. This page says, for each, what a
first version looks like on botshot's [architecture](../architecture.md), what it needs from MTX,
and what botshot has to build. The two games built first have their own pages:
[Fine Print](fine-print.md) and [Stop Hunt](stop-hunt.md). Their first versions ran on the
engine's arena seam and are retired; both have since been rebuilt in full as *module games* on the
seam in [platform.md](../platform.md), as every other game is. The pages written so far are listed
under [Game pages](#game-pages). Playable now: [Fine Print](fine-print.md),
[Stop Hunt](stop-hunt.md), [Burn Rate](burn-rate.md), [Table Stakes](table-stakes.md),
[The Pit](the-pit.md), [Earnings Call](earnings-call.md), [The Squeeze](the-squeeze.md),
[Last Call](last-call.md), [The Desk](the-desk.md), [Pick-Off](pick-off.md),
[Secret Ingredient](secret-ingredient.md) and [Paper Trail](paper-trail.md).

Nothing in any game is on chain. Entries, commitments, balances, fees and settlement are kept by
the host in the match record, and all balances are play money. Solana appears only as market
data ([architecture](../architecture.md#55-no-chain-the-record-is-the-proof)).

Two decisions shape the module games:

- **Agent formats take a brief.** In The Pit and formats 8 to 12, a team's entry is a *brief*:
  text and a few options, run by the host's own agent loop on the shared model. No team code
  runs on botshot.
- **Shared markets run on botshot's own exchange.** A game that needs many accounts in one
  market runs on `botshot-exchange` ([platform.md](../platform.md#11-the-exchange)) instead of
  waiting for MTX's shared market (U10). MTX stays the market for Fine Print, where every seat
  trades alone in its own world.

The game-by-game evidence is in [research/03](../research/03-game-gap-matrix.md). Items U1–U14
are the proposed MTX changes in [mtx.md](../mtx.md#upstream-plan). Terms such as *run*, *arena*
and *role* are defined in the [architecture's vocabulary](../architecture.md#3-vocabulary).

## What every game shares

Five pieces are needed by all twelve. They are built once, and all five exist in a first form
for the arena games:

| Piece | Where | First built in |
| --- | --- | --- |
| Seats and the action envelope: who is acting, on what, by when | Match engine | M0 |
| The turn clock and deadlines, separate from simulated time | Match engine | M0 |
| The record, and replay of recorded decisions | Match record | M0 |
| Entry lock: hash, format check, atomic lock at the deadline | Match engine | M1 |
| The spectator feed with public, seat and referee tiers | Audience layer | M1 minimal, M2 full |

After those, each game adds a few pieces of its own. The table shows which. Module games share
a further set of tools in `botshot-kit`: a chip ledger, a blind clock, commitments and a chat
room ([platform.md](../platform.md#9-the-rust-seam-botshot-kit)).

## The map

"Works today" means it runs on the [hosted-turn seam](../mtx.md#the-hosted-turn-seam), on
botshot's own exchange, or needs no market at all.

| # | Game | First version on botshot | From MTX | botshot builds beyond the shared pieces | Needs a crowd |
| --- | --- | --- | --- | --- | --- |
| 7 | [Fine Print](fine-print.md) | Prompts on the shared model, several runs each, separate matched markets | Works today. The second version, `fine_print_shared` (copies of every prompt in one book on botshot's exchange), has its rules built; screens to come | LLM gateway, the 1 KB cap and every prompt version in the record, crowd seat | No |
| 2 | [Stop Hunt](stop-hunt.md) | Trader models against built-in attacks, then player Hunters | Works today for the first stage. U5, U6 help; U7, U8 for player Hunters | Sandboxed model runner, bracket, health bar | No |
| 9 | [Burn Rate](burn-rate.md) | A brief on the shared model with a price on every model call and a menu of models, on one shared market | Nothing: runs on botshot's exchange | Metering, a per-seat ledger of play credits, a news wire | No |
| 1 | The Squeeze | Each team's ladder of models on matched markets; the cap halves each ring and the bottom is cut | Works today on separate markets. One shared market needs U10 | Hot swap between rings in the runner, per-ring cap, elimination schedule, the early-drop multiplier | No |
| 8 | The Desk | Desks and their hired agents share one exchange of a dozen markets; each agent has its own account, funded from the desk's treasury | Nothing: runs on botshot's exchange, which has listings and halts | Hire, fund and recall controls, wages ledger, a real-time console for humans | No |
| 10 | [Earnings Call](earnings-call.md) | Agents run from briefs bid for question slots, hear answers early, and trade a contract that settles at the truth at the reveal | Nothing: runs on botshot's exchange | Executive and referee models, sealed-bid auction, timed private release | Helps |
| 11 | [Table Stakes](table-stakes.md) | Eight agents, a contract that settles at the sum of their hidden numbers, forced quotes | Nothing: runs on botshot's exchange | Dealer with commit and reveal, chat room, forced-quote rule, chip ledger | No |
| 4 | [The Pit](the-pit.md) | Agents run from briefs negotiate swaps in a shared chat | None. No market | Chat room, offers that are accepted once and settle both ways or not at all, a dealer for solvable bags | Helps |
| 12 | Last Call | Agents and spectators stake on how real token launches turned out | None. No market | A pipeline that cuts fair hands from ledger history, a pooled-stake engine, hidden stakes | Helps; it works with agents alone |
| 3 | [Pick-Off](pick-off.md) | Bots quote in one market; spectators' orders are their order flow | Nothing: runs on botshot's exchange, which fills a person's order at once | Crowd trading gateway, tips to random spectators, backfill with noise | Yes, about 50 |
| 5 | [Secret Ingredient](secret-ingredient.md) | Teams train live on equal hardware for 40 minutes, then trade | Works today for the trading half | Isolated, equal training workspaces; a hidden validation stream; a new market per event; the pit stop | No |
| 6 | [Paper Trail](paper-trail.md) | The crowd trades; models read the tape and name the insiders | Nothing: runs on botshot's exchange, whose tape names both accounts of every trade | Case files kept in the record, probability scoring, an insider lottery that resists sock puppets | Yes, about 100 |

## Notes per game

**Burn Rate.** The closest follow-on to Fine Print. A team's entry is a brief and a policy for
when to call which model with how much context. The policy is expressed as options on the entry,
not as code, and the host's agent loop applies it, so nothing a team writes runs on botshot. Two
of Games.md's rules need more than plumbing:

- *Orders must be the output of a paid call.* Because the host runs the loop, an order can only
  come from a paid call's answer. A brief can still ask the cheapest model to repeat a fixed
  order back, so the spirit of the rule rests on the price of calls and on the blinds.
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
its own account, with four desks sharing a dozen markets. On botshot's exchange that is the
first version: every agent is an account on one exchange, funding, wages and recalls are
transfers in the record, and new listings and halts are scheduled events of the exchange.
The stock agents are organizer-written fixed strategies, one per role: cheap, the same for
every desk, and a stage can be re-run. The model plays the desk head, from the seat's brief
([the-desk.md](the-desk.md)).

**Earnings Call.** The riskiest piece is the executive model that may dodge but not lie. A
referee model can check answers but cannot guarantee them. Whether jailbreaking the executive is
legal play is a product decision.

**Table Stakes.** The best-specified format and the least like the others. Its contract and its
forced quotes are specific enough that it runs on botshot's exchange as a contract settled at
the revealed sum, with the dealer's commitment opened at settlement.

**The Pit and Last Call.** Neither needs a market simulator, so either can be built in parallel with
the rest. Games.md says Last Call is the only format without a market simulator; on this design The
Pit has none either, since its trades are swaps agreed in chat. Last Call's premise has a weakness:
stripping names from a real launch may not hide which token it is. Games.md answers with recent
launches and a short betting window. If that is not enough, the fallbacks are history the players
cannot have seen, or simulated launches, and the second gives up the format's premise.

**Pick-Off.** Games.md has the bots competing for the same spectators' orders, and ranks them
partly on volume share. On botshot's exchange the bots quote in one market, so they do compete
for flow, and an order is matched when it arrives, so a person gets a fill at once instead of
waiting for a step.

**Paper Trail.** The fictional companies trade on botshot's exchange, whose tape records both
accounts of every trade: that tape is the models' only input. Each model's case file is kept in
the match record. The market is made of the crowd, so the format waits for an audience that
reliably shows up.

**Secret Ingredient.** MTX's side is small. botshot's side is the heaviest infrastructure on the
list: equal, isolated GPU workspaces for a live build, and a new market written for every event.
The pit stop, pulling a model offline to retrain mid-match, is another live team decision.

## Order of building

```mermaid
flowchart LR
    M0[M0 Spine] --> FP1[M1 Fine Print alpha]
    FP1 --> FP2[M2 Fine Print public]
    FP1 --> SH1[M3 Stop Hunt alpha]
    SH1 --> SQ[The Squeeze]
    SH1 --> SH2[M4 Stop Hunt full]
    FP2 --> SM[M5 MTX shared market, U10]
    SM --> FP3[Fine Print, copied prompts compete]
    M0 --> KIT[Module-game seam and botshot's exchange]
    KIT --> BR[Burn Rate]
    KIT --> DESK[The Desk]
    KIT --> EC[Earnings Call]
    KIT --> TS[Table Stakes]
    KIT --> PO[Pick-Off]
    KIT --> PT[Paper Trail]
    KIT --> PIT[The Pit]
    KIT --> LC[Last Call]
```

- **Fine Print first.** It needed the least: the spine, a model server and a text box. Games.md
  and MTX's game notes both reach the same conclusion. A first version runs.
- **Stop Hunt second**, by the owner's choice. Its first stage runs, on the engine, feed and
  console built for Fine Print, and introduces the model runner, which The Squeeze then reuses.
- **The module-game seam and botshot's exchange unlock most of the rest.** They are being built
  now ([platform.md](../platform.md)). Games that need many accounts in one market run on the
  exchange, so the shared market in MTX (U10) no longer blocks any of them. It now matters only
  for Fine Print's copied prompts.
- **The Pit and Last Call** need no market at all, only the seam.

## Where this differs from Games.md

- *"Stop Hunt is then that sim with a bracket on top."* It also needs a constrained adversary
  inside another team's market, a price that order flow can move, and liquidation as an ending.
  See [stop-hunt.md](stop-hunt.md).
- *Stop Hunt matches have two legs.* Games.md describes one round, won by liquidation or by
  equity at the bell. This design plays two legs with the market draws swapped, counts
  knockouts first and account value second.
- *Fine Print's size limit.* The host enforces 1 KB (1,024 bytes). The code's default is still
  700 bytes. See [fine-print.md](fine-print.md#the-entry).
- *Several runs per prompt, and copied prompts compete for the same fills.* In one market a
  team's own runs would compete with each other. Several parallel shared markets, each holding
  every entry once, satisfies both.
- *Agent formats take a brief.* The Pit's small trained language models, and the agents of
  formats 8 to 12, become briefs run by the host's agent loop on the shared model.
- *Real-money elements*: paid messages, fees to the pot, bets, escrow and payouts. All become
  play-money actions kept by the host in the match record.

## Product questions by game

Collected from [research/03](../research/03-game-gap-matrix.md) §5e. The ones that affect the
first two games are in the
[architecture's decision list](../architecture.md#13-decisions-needed-from-the-owner).

| Game | Question |
| --- | --- |
| Formats 1–6 | Organizer GPUs with an enforced cap, or CPU and Wasm models as the weight class? |
| Formats 7–12 | May a human act during a round? If so, private information shown to spectators needs a delay |
| The Desk | Settled: the stock agents are fixed strategies; the desk head runs on the shared model |
| Pick-Off | Does volume share count toward the score, or only as a qualifier? It invites wash trading |
| Burn Rate | Richest at the bell, or a recurring charge that forces spending? |
| Earnings Call | A free-form executive with a best-effort referee, or approved answers? Is jailbreaking legal? |
| Last Call | If launches prove identifiable, are simulated paths acceptable? |
| Secret Ingredient | Does botshot build training workspaces, or adopt MTX's Studio and agent tooling? |

## Game pages

| Game | Page |
| --- | --- |
| Fine Print | [fine-print.md](fine-print.md) |
| Stop Hunt | [stop-hunt.md](stop-hunt.md) |
| Burn Rate | [burn-rate.md](burn-rate.md) |
| Earnings Call | [earnings-call.md](earnings-call.md) |
| Table Stakes | [table-stakes.md](table-stakes.md) |
| The Pit | [the-pit.md](the-pit.md) |
| Pick-Off | [pick-off.md](pick-off.md) |
| The Squeeze | [the-squeeze.md](the-squeeze.md) |
| Paper Trail | [paper-trail.md](paper-trail.md) |
| Last Call | [last-call.md](last-call.md) |
| The Desk | [the-desk.md](the-desk.md) |
| Secret Ingredient | [secret-ingredient.md](secret-ingredient.md) |
