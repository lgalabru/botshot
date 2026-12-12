# Stop Hunt

**Status: the first stage runs.** The format is defined in
[Games.md](../../Games.md#2-stop-hunt). This page is how botshot builds it on the
[architecture](../architecture.md), whose [vocabulary](../architecture.md#3-vocabulary) it uses.
A bracket of Trader models on a volatile scripted practice market, with liquidation as the
knockout, is built ([README](../../README.md#status)); Hunters, the sandbox and MTX markets for
this game are not. Every number below is a starting value to be fixed in rehearsal. Nothing in
this game is on chain ([architecture](../architecture.md#55-no-chain-the-record-is-the-proof)).

## The game in one paragraph

A one-against-one bracket. Each team trains two models. The **Trader** runs a leveraged position
in a simulated market. The **Hunter** controls a capped budget of order flow in the *opponent's*
market and tries to get their Trader liquidated. A match lasts five to eight minutes, is shown
split-screen, and is won by liquidation, or failing that by account value at the bell.

## Why it is harder than "the sim with a bracket on top"

Three things the format needs are not in MTX today ([mtx.md](../mtx.md#upstream-plan)):

1. **Order flow that can liquidate someone.** In MTX a pushed order book may not move the price
   that margin is checked against, or only weakly. This is untested (U7).
2. **A player-controlled trader inside another player's world.** MTX's built-in actors are
   privileged and come from a closed list (U8).
3. **Liquidation as the end of a round.** MTX liquidates and carries on (U6).

So Stop Hunt is built in two stages. The first needs no change to MTX.

| | Alpha (M3) | Full (M4) |
| --- | --- | --- |
| Each team brings | A Trader model | A Trader and a Hunter |
| The attack comes from | A volatile scripted price path, and MTX's built-in hunters if testing shows they add pressure | The opponent's Hunter, with a capped budget |
| Worlds per match | Two per leg, one per Trader | Same; each Hunter acts inside the opposing Trader's world |
| Changes needed in MTX | None required. U5 and U6 make it cleaner | U8, and U7 if the test shows it is needed |

The alpha is the version
[MTX's game notes](../mtx.md#the-relationship) recommend starting with: players face repeatable
built-in attacks on identical scenarios, and player Hunters are added "only after finding
settings where attacks sometimes succeed and their trades demonstrably cause the liquidation".

## Match structure

- **One world per Trader.** Each world is an MTX session on a Phoenix perpetual market with real
  margin and MTX's liquidation keeper. This fits MTX as it is: one account scored per world.
  The shared market (U10) is not needed, because a Hunter acts in a world with one competitor in
  it.
- **Two legs.** In each leg both Traders run at once, each in its own world, on the same
  scenario and turn schedule but different market seeds. In the second leg the two seeds are
  swapped, so each Trader plays both draws and neither can owe its result to the draw.
- **Bracket.** Sixteen teams, single elimination, fifteen matches. The first round runs eight
  matches at once, which is sixteen worlds: a light load.

Two legs are an addition to Games.md, taken from MTX's game notes. They cost a second three
minutes and buy fairness against the draw.

| | |
| --- | --- |
| Leg | 3 minutes. Two legs and a one-minute break make a 7-minute match |
| Step | Held 0.5 seconds: 360 steps per leg |
| Decision | Every step. Models are small and answer in milliseconds |
| Model deadline | 100 ms per call. On a timeout the Trader's last target stands, a Hunter sends nothing, and the runner discards the state the late call produced |

## Winning

A knockout decides. Account value decides when knockouts do not.

1. A Trader that is liquidated is **knocked out** of that leg. The leg is over for it, and its
   value for the leg is what the liquidation left. Any liquidation by the keeper counts, even a
   partial one.
2. **Fewer knockouts wins the match.** A team whose Trader survives both legs beats a team
   whose Trader was liquidated in either.
3. **If knockouts are level**, including none at all and both Traders liquidated in the same
   leg, the higher total account value across both legs wins.
4. **If that is level too**, a sudden-death leg on a spare seed committed in advance. If still
   level, the team whose entry was recorded first goes through: the earlier entry in the match
   record.

Scenarios for this game set no drawdown stop-out, so liquidation is the only way a session ends
early.

**Detecting a knockout.** MTX reports forced closes only when a session ends. During a leg the
adapter reads the Trader's margin and position every step, and declares the knockout when the
keeper has liquidated: the account was liquidatable and its position was cut without an order
of its own. It then closes that world's turn stream, after which MTX runs the session to its end
unattended.
Afterwards the knockout is confirmed against MTX's report, which records each stretch of
liquidations as a forced close with the step it began at and the account value before and
after. That entry, the liquidation transaction and the margin reading before it are the proof.
A paused market or a rejected order is not one. With U6, MTX ends the session itself.

## Sitting out

Games.md notes that flat positions need to bleed, or never opening a position is the winning
defence. MTX's game notes take the other view for a first version: if the task is protecting
money, staying out should be allowed, and they suggest trying one rule at a time.

Recommended for the alpha, as
[owner decision 4](../architecture.md#13-decisions-needed-from-the-owner):

- **Both Traders start each leg in the same leveraged position.** MTX supports sessions that
  start holding a position. The match begins with something at stake.
- **A minimum exposure.** While a Trader holds less than a set fraction of its starting
  position, it pays a per-step charge. The charge comes off its account value for scoring, in
  botshot's record. It does not touch its margin, so it cannot itself cause a liquidation. It
  stops when the Trader is knocked out.

The charge is the simplest version that needs nothing from MTX. Its weakness is that it is a
scoring rule and not a market cost. If rehearsals show Traders gaming it, the alternative is a
required position during announced windows with an emergency exit.

A consequence to design around: a known starting position tells a Hunter the Trader's direction,
its minimum size and roughly where it is liquidated. Drawing the starting direction and size
from the seed, and showing them to Traders only, restores the guessing.

## The health bar

Margin is the picture: how far each Trader is from liquidation.

Phoenix exposes a margin view for a trader (equity, maintenance requirement, whether it is
liquidatable). It is a simulated transaction, which MTX's guard allows, so the adapter can read
it every step with no change to MTX. With U5 the same figures arrive in MTX's own step record,
and the bar and the official record cannot disagree.

## The models

Entries are data files run by the organizer's runner
([architecture](../architecture.md#54-model-plane),
[research/04](../research/04-model-hosting.md) §3).

- **Format.** ONNX with standard operators at a pinned operator-set version, as one file with
  no external data. No custom operators, no pickle, no code.
- **Contract.** A pure function, `(observation, state) -> (action, state')`. The runner keeps
  the state between calls and resets it between legs.
- **Weight class.** One memory cap for everyone. How it is enforced depends on its size. A GPU
  slice or a whole GPU per seat enforces a cap in hardware, but the smallest slice on current
  cards is about 10 GB. Below that, the cap is enforced by the runner's own memory setting,
  which is binding because the runner is the organizer's code, and by qualification. Entries
  small enough to run pinned to CPU are simpler still and more repeatable. The cap and that
  choice are [owner decision 5](../architecture.md#13-decisions-needed-from-the-owner).
- **Qualification.** Before the bracket every entry is loaded and run on a practice scenario:
  it must stay inside the cap, answer inside the deadline, and produce valid actions. An entry
  that fails does not start.
- **Commitment.** The SHA-256 of each uploaded model file is written to the match record when
  the file arrives, and again when the bracket is drawn and the entries lock. The runner checks
  the hash of the bytes it actually loads. After the event the files are published, or handed
  to a third party, so that anyone can check them against the hashes.

The observation and action are fixed-size numeric arrays whose layout is part of the published
rules and is versioned.

| | Trader | Hunter (M4) |
| --- | --- | --- |
| Sees | Its market's recent prices, spread, depth and trades; its own position, account value and margin; time left | The opponent's market's recent prices, spread, depth and trades; its own budget left; time left |
| Does not see | The scripted future; the Hunter's budget | The Trader's position, margin or orders; the scripted future |
| Decides | A target position and how urgently to reach it | Side, size and aggressiveness of its next order, or nothing |

Whether a Hunter sees the opposing Trader's margin is a tuning choice. Withholding it makes the
Hunter infer where the stops are from the tape, which is the skill the name refers to. If
Hunters turn out to be ineffective, showing it is the first lever.

Spectators see both margins. That is safe because the models have no network and no human acts
during a leg.

## The Hunter (M4)

A Hunter is an ordinary trader with hard limits:

| Limit | Purpose |
| --- | --- |
| Total value traded | The attack budget. Buying and selling back does not refill it |
| Maximum loss | A Hunter may not burn unlimited money to move a price |
| Maximum order size, maximum open orders | No single order clears the book |
| Markets | The opponent's market only |

It places ordinary orders. It cannot set prices directly, advance time, create assets or read
anything private. The remaining budget is shown on screen next to the opponent's health bar.

**A Hunter's profit and loss is not scored.** The budget is there to be spent. Unspent budget is
worth nothing, and losses inside the loss cap cost the team nothing. Only the two Traders'
results decide the match.

How it gets into the opponent's world (the wallets here are accounts inside MTX's simulated
chain, not real ones):

- **With U8**, MTX funds a wallet for it before the session starts and builds it as an actor
  with a redacted view.
- **Without U8**, botshot declares an idle built-in actor to obtain a funded wallet and trades
  from it in a crank that runs once a step ([mtx.md](../mtx.md#u8-host-supplied-actors)). This
  route has not been run. Its costs: the crank uses MTX's unfiltered endpoint, so the Hunter's
  limits are enforced by botshot's code alone; and a crank runs before the Trader's turn, so the
  Hunter's orders always land first.

Either way a Hunter's decisions are recorded and replayed like any other role's, since a model
on a GPU may not repeat itself.

Each step, both worlds are read and all four models decide on that state. MTX's game notes
suggest reversing whose orders land first in the second leg, to test whether priority favours a
role. That is possible only with U8. On the crank route the Hunter always acts first, and the
rules say so.

## Whether attacks can work at all

This is the main risk in the full version, and it is settled by a test, not by argument.

- Run a leveraged account against scripted buying and selling pressure with MTX's `impact`
  feature on and the mark price weighted toward the order book.
- If the account can be liquidated by pressure alone, tune depth and budget until attacks
  sometimes succeed. A Hunter that always wins in a thin market, or never matters in a deep one,
  is not a game.
- If it cannot, U7 is needed: a price mode in which the order book leads.

The same test shows whether MTX's built-in hunters add anything in the alpha. Without `impact`
their pushes are erased at the next scripted price move. The alpha does not depend on the
answer: its liquidations come from the scripted path and the Trader's own leverage.

## What spectators see

- Split screen: two price charts, two health bars, and from M4 two attack budgets.
- A knockout as an event: the liquidation, the price that triggered it, and from M4 the Hunter's
  orders that led to it.
- The bracket, and picks on each match.

## Proofs

Everything is in the match record. Nothing is posted anywhere else.

| What | When | How |
| --- | --- | --- |
| Model file hashes | On upload, and at the lock when the bracket is drawn | `entry_submitted`, `entry_locked` |
| The bracket and the seed it was drawn with | At the first lock | `bracket_drawn` |
| Each round's seed | Sealed at the lock; public when the round ends | `seed_committed`, `seed_revealed` |
| Model files | After the event | Published by each team, or held by a third party |

Games.md gives bracket prediction markets, pot escrow and payouts. With play money those become
picks with play balances, kept by the host in the match record.

## What must be checked before the format is announced

- The memory cap holds, by the mechanism chosen for its size, against an entry built to exceed
  it.
- A model cannot carry state past the runner, and cannot reach the network.
- The same entry placed on either side of a match shows no lasting advantage.
- A timeout on the deciding step, two liquidations in the same step, and a crash before the
  last result is saved all resolve under the rules above.
- From M4: a Hunter cannot change prices except by trading, cannot fund itself, and cannot reset
  its budget by buying and selling in a loop.

## Open points

- How sitting out is discouraged (owner decision 4).
- The weight class and whether small models run on CPU (owner decision 5).
- Leverage and starting position: high enough that liquidation is a live threat, low enough
  that a leg is not over in ten seconds.
- Whether Hunters see the opponent's margin, and whether starting positions are hidden from
  them.
