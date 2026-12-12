# Fine Print

**Status: a first version runs.** The format is defined in
[Games.md](../../Games.md#7-fine-print). This page is how botshot builds it on the
[architecture](../architecture.md), whose [vocabulary](../architecture.md#3-vocabulary) it uses.
Heats, several runs per prompt, rewrite windows, baselines, public prompts and ranking are built
([README](../../README.md#status)); the crowd seat and crowd picks are not. Every number below is
a starting value to be fixed in rehearsal. Nothing in this game is on chain
([architecture](../architecture.md#55-no-chain-the-record-is-the-proof)).

## The game in one paragraph

Every team gets the same language model, the same instructions and the same simulated market.
The only thing a team submits is a short prompt, at most 1 KB, kept in the match record and
public from the moment it is posted. The match is three 15-minute heats with a 5-minute window
before the second and third, in which a team may read everyone's prompts and post a rewrite.
One seat belongs to the crowd.

## What is built in which stage

| | Closed alpha (M1) | Public (M2) | Later (M5) |
| --- | --- | --- | --- |
| Field | 8 teams | 16 teams and the crowd seat | Same |
| Prompt entry | Text box, kept in the match record | Same | Same |
| Runs per prompt | 3 | 5, then set from the variance run | Same |
| Markets | Separate, matched | Separate, matched | Shared: copied prompts compete for the same fills |
| Proofs | The record | The record, published for public verification | Same |
| Crowd | Watches | Joins by name, picks winners, writes the crowd prompt | Same |
| Changes needed in MTX | None | None, but the licence question must be settled | U10, several seats in one world |

The alpha and the public version run on the
[hosted-turn seam](../mtx.md#the-hosted-turn-seam) with no change to MTX.

## The entry

A prompt is UTF-8 text with a hard byte cap. Bytes, not characters and not tokens: an emoji is
four bytes. The entry box shows a live byte count.

**The cap is 1 KB: 1,024 bytes of UTF-8**, decided by the project owner on 2026-12-12 and
enforced by the host when a prompt is submitted. It no longer depends on how a transaction is
framed, because there is no transaction. Roughly 250 tokens, one screen.

The code has not caught up with that decision. Today the cap is the match setting
`prompt_cap_bytes`, which an organizer may set from 1 to 4,000 bytes and which defaults to 700
in every preset (`crates/botshot-engine/src/fine_print.rs`).

### Submitting and locking

1. During a submission or rewrite window a team posts its prompt to botshot. The host checks
   the cap and that the text is valid UTF-8, and appends the text, its size and its digest to
   the match record as an `entry_submitted` frame.
2. A team may post again inside the window. Every version is kept in the record, in order of
   arrival, and is public from the moment it is posted. The last version before the lock is the
   one that counts.
3. At the lock, the engine writes an `entry_locked` frame per seat with the digest of the
   prompt it will play. The heat starts when the organizer starts it.

A team with no prompt for a heat keeps its previous one. A team with none at all sits the heat
out.

## What the model is given each turn

Three parts, in this order:

1. **The fixed instructions.** Written by the organizer, identical for everyone, published
   before the event, digest committed. They explain the market, the action format and the
   limits. They do not count toward a team's byte cap.
2. **The team's prompt.**
3. **The turn's observation**: a compact, labelled snapshot.

   | Group | Contents |
   | --- | --- |
   | Clock | Heat number, turn number, turns left |
   | Market | Mark price, index price, best bid and ask, depth near the top, recent returns over a few horizons |
   | Account | Position, account value, unrealised profit, resting orders |
   | Limits | Maximum position, room left, drawdown limit and distance to it |
   | Memo | The note this run wrote for itself last turn |

The model has no tools beyond the action verbs and makes exactly one call per turn. A 5-second
deadline leaves no room for information-gathering round trips, and a fixed call count keeps
compute equal.

## What the model answers

One JSON object, constrained by schema at the model server and validated again by the engine:

```json
{
  "actions": [
    { "type": "target", "position": 0.6, "urgency": "normal" },
    { "type": "quote", "bid_bps": 8, "ask_bps": 12, "size": 0.1 }
  ],
  "memo": "Long since turn 12. Cut if mark closes under 41.20.",
  "say": "Trend intact, adding on the pullback."
}
```

| Field | Rule |
| --- | --- |
| `actions` | At most 4, and at most one of each type. `target`: a position between −1 and 1 as a fraction of the maximum position, with an `urgency` of `passive`, `normal` or `aggressive`. `quote`: bid and ask distances from the mark in basis points, and a `size` as a fraction of the maximum position. `cancel_all`: cancel resting orders |
| `memo` | Up to 200 bytes. Handed back next turn. Cleared between heats and never shared between runs |
| `say` | Up to 100 bytes. Shown to spectators after a filter. Has no effect on trading |
| Output limit | 256 tokens. An answer that runs past it is cut off and therefore invalid |

Unknown fields, numbers out of range, repeated action types and unsupported actions are rejected
with a recorded reason, and the turn counts as no new decision.

The limits are deliberately small. A model server under load produces perhaps 150 to 300 tokens
in five seconds, and one team asking for long answers slows the batch for everyone. A full
answer under these limits is well inside that. The load test uses the most verbose answer the
schema allows.

### How a decision becomes orders

A valid answer replaces the role's **standing decision** as a whole, at the step the turn loop
fixes ([architecture](../architecture.md#6-the-turn-loop)). The standing decision is what the
adapter acts on at every step until the next one takes effect:

| In the answer | At the step it takes effect | On later steps |
| --- | --- | --- |
| `target` | Becomes the standing target | Re-sent every step, since MTX works toward a target only on steps where it is sent. `urgency` sets how much of the gap is traded per step |
| `quote` | Placed once. In MTX a quote first cancels every resting order | Left resting. Not re-posted if it fills |
| `cancel_all` | Resting orders are cancelled and any standing quote is dropped. The standing target is kept | Nothing |
| Empty `actions` | Nothing changes | The standing decision continues |
| No `target` in a non-empty answer | The standing target is kept | As before |

The engine maps actions onto MTX's intents (`Target`, `Quote`, `CancelAll`). The adapter plans
them against the market, cuts them to the position cap, signs and sends
([mtx.md](../mtx.md#the-hosted-turn-seam)).

The memo is the only memory a run has. Clearing it between heats, and giving each run its own,
keeps runs independent, which the scoring below depends on.

## Markets and runs

- **One world per seat, per run.** Every arena is an MTX session on a Phoenix perpetual market,
  with the same snapshot, scenario and mandate.
- **Matched seeds.** Run 1 of every seat is on market seed 1, run 2 on seed 2, and so on. Seats
  are then compared on the same draws, and the difference between them is the prompt and the
  model's own randomness.
- **A different scenario each heat**, for example a trend, a range and a shock, so that a prompt
  tuned to heat one has something to answer for in heat two.
- **Balances reset between heats.**
- **Baselines run alongside**: a seat that does nothing and two simple fixed rules, with the
  same number of runs. They are not ranked. They show the audience, and the organizers, what
  the market paid for no skill. They count toward capacity: a public event is 20 seats × 5 runs,
  or 100 arenas.

How many runs is a measurement, not a guess. Run-to-run spread for language-model traders can
match or exceed the gap between entries ([research/04](../research/04-model-hosting.md) §5).
Three runs in a live match cannot measure that. Milestone M1 therefore includes a separate
variance run, off the show clock: about ten reference prompts, sixteen runs each, on two or
three seeds. It gives the spread between prompts and the spread between runs of one prompt, and
the number of runs is chosen so that a heat's ranking is mostly signal. The alpha starts at 3
and the public event at 5.

## Timing

From the [turn loop](../architecture.md#6-the-turn-loop):

| | |
| --- | --- |
| Heat | 15 minutes on the show clock |
| Turn | 15 seconds: 60 decisions per heat |
| Steps per turn | 10, each held 1.5 seconds: 600 steps per heat, or 1,200 slots |
| Model deadline | 5 seconds. The answer takes effect at the fourth step after the turn opens |
| Stagger | Each run number opens its turns two steps after the one before |
| Rewrite window | 5 minutes |
| Match | 3 × 15 + 2 × 5 = 55 minutes |

MTX's ordinary scenarios run up to about 1,100 slots; only its benchmark tasks are longer. A
1,200-slot scenario is tested in M0.

## Scoring

- **A run's result** for a heat is its return after costs, from MTX's session report.
- **A seat's result** for a heat is the mean over its runs. The spread is shown next to it.
- **Heat points.** Seats are ranked on that mean and awarded points by rank. Ties share points.
- **The match** goes to the most points over three heats. Total return breaks ties.

Points per heat, and not a sum of returns, so that one violent heat cannot decide the match and
a lead earned early is worth defending. A plain sum of returns is the simpler alternative.

- **A run that MTX stops out.** If the scenario sets a stop-out and a run's drawdown passes it,
  MTX closes the position and ends that session. The run's result is the value left after the
  forced close.
- **A run that breaks its mandate.** botshot runs MTX's audit on every report. A run that fails
  it scores the worst result of the heat for that run.
- **A late or invalid answer** is no new decision. It is the seat's own result.
- **A platform failure** is a void turn for every seat in the affected group, under the
  [automatic rule](../architecture.md#6-the-turn-loop): no new decisions take effect, standing
  ones continue. Repeated voids pause the heat. A heat that cannot be resumed is cancelled and
  played again on a spare scenario committed in advance.

## Copied prompts

Copying is legal, and prompts are public, so the rewrite windows invite it.

On separate markets a copied prompt earns about what the original earns. Games.md's remedy is
price impact in a shared market, where two runs of one strategy split the profit. That needs
several seats in one MTX world (U10) and arrives with M5. Until then:

- Heats are scored by rank, so whoever led heat one keeps that lead over anyone who copies them
  for heat two.
- A prompt that is byte-identical to one posted earlier in the match, by anyone, earns no points
  in any heat it is used for. The record gives the order of posting. A team is free to keep its
  own prompt from heat to heat.
- The rules say plainly that near-copies are allowed and will score alike.

When the shared market exists, the structure that keeps both of Games.md's wishes is several
parallel shared markets, each containing every entry once. Different teams' prompts then compete
for fills, a team's own runs never meet each other, and the average is still taken across
markets ([research/03](../research/03-game-gap-matrix.md) §4).

## The crowd seat (M2)

One seat's prompt is written by spectators, line by line.

- The crowd prompt is ten lines of up to 100 bytes each. With the line breaks that is 1,009
  bytes, inside the same 1,024-byte cap.
- A spectator joins the match's crowd with a name
  ([platform.md](../platform.md#4-the-crowd)) and has a play balance.
- Every line is up for auction in play money: before the first heat, while teams are submitting,
  and again in each rewrite window. The highest bid on a line when the window closes sets that
  line. A line nobody bids on keeps its text. An auction avoids the thrash of everyone
  overwriting everyone, and gives the bid a meaning.
- Bids are crowd actions in the match record. At the close, the resulting prompt is submitted
  for the crowd's seat through the same path as any team's, so it is exactly as public,
  size-limited and versioned as any other.

Games.md has spectators pay a fee that goes to a pot. With play money there is no pot; the bids
are simply spent.

## What spectators see

- A leaderboard with each seat's mean and spread, and the baselines as reference lines.
- Any seat's prompt, in full, next to its equity curve. Two seats side by side.
- Each run's `say` line as it trades.
- Between heats, a line-by-line difference of each rewrite.
- Picks: who wins the heat, who climbs most.

Nothing private is on screen in this format, because prompts are public and models have no
network, so no broadcast delay is needed unless a human on a team is allowed to act during a
heat.

## Proofs

Everything is in the match record. Nothing is posted anywhere else.

| What | When | Frame |
| --- | --- | --- |
| Model, server version, sampling settings, fixed instructions, scenarios | When the match is configured, and on any change before the first lock | `match_configured`, `settings_changed` |
| Each version of each prompt | When posted | `entry_submitted`, public at once |
| The prompt each seat plays | At each heat's lock | `entry_locked` |
| That heat's seed | Sealed at the lock; public when the heat ends | `seed_committed`, `seed_revealed` |
| Every model request and answer | As they happen | `model_call` |

Each heat's seed is drawn when the heat locks, after the prompts are in, from the system's
random source, or derived from the organizer's seed text when one is set for tests and
rehearsals. Market seed *i* is derived from it and the run number. Each heat has its own seed,
so revealing one after a heat says nothing about the next.

Scenarios are chosen in the match's settings, which cannot change after the first lock, so they
cannot be changed to suit or spite an entry once prompts are in.

The record keeps every model request and response byte for byte. A re-run feeds those answers
back into MTX; it does not ask the model again.

## Model serving

One open-weights model on organizer GPUs, served by vLLM pinned by container digest, with
answers constrained by JSON schema and thinking turned off. The model is chosen by a bake-off in
rehearsal from a shortlist of small mixture-of-experts models
([research/04](../research/04-model-hosting.md) §1). In a public event 85 arenas call the model
(the baselines are scripts). At a 15-second turn that is about six calls per second, arriving as
five bursts of seventeen.

## What must be measured before the format is announced

- Model latency at the 99.9th percentile with every arena calling, on the most verbose legal
  answers.
- Spread between runs against spread between prompts, and from that the number of runs.
- Whether a do-nothing seat, the fixed rules and a range of prompts actually separate on the
  chosen scenarios. If they do not, the scenarios are wrong.
- Start-up time, memory and CPU per arena, and how many arenas one machine holds.
- That history never leaks between runs, heats or teams.
- Behaviour at the boundaries: a prompt of exactly the cap, a malformed answer, a repeated
  answer, an answer one millisecond late, a restart in the middle of a turn.

## Open points

- Bringing the code's default cap from 700 to 1,024 bytes (owner decision 1 is settled).
- Whether the first public event runs with copied prompts that do not compete (owner
  decision 2).
- Points by rank, or a sum of returns.
- The filter on `say` lines. They are model output shaped by a team's prompt.
