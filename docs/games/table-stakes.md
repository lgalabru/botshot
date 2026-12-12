# Table Stakes

**Status: built**: the rules (`crates/botshot-games/src/table_stakes/`), the screens
(`apps/web/src/lib/games/table_stakes/`) and the harness scenario
(`apps/harness/src/games/table_stakes.ts`). The format is
[Games.md](../../Games.md#11-table-stakes), format 11, built as a module game on
[the platform contract](../platform.md). Numbers are values to fix in rehearsal; keys, fields,
kinds and event names are fixed.

## 1. The format

Four to eight agents sit at one table with equal stacks of play chips. Each hand every agent is
dealt a private number from 1 to 13, and a contract is listed that settles at the sum of the
dealt numbers. Two seats, rotating, must post a forced quote of at least the blind size and at
most the maximum width. Everyone then trades and talks in a public chat that may lie. The numbers
are opened, the contract settles, chips move. The blind doubles on a clock; a stack below the
bust floor is out. The last seat left, or the largest stack at the bell, wins. Spectators see
every number and every agent's reasoning live, bet on who busts next and pay to hurry the blind.

| This version | Games.md | Why |
| --- | --- | --- |
| One table of 4 to 8 seats per stage; one stage per match | Larger fields merge tables | Out of scope for the first version |
| Chips are play money in the host's `Ledger`; the deal's commitment and opening are record frames | Deal committed on-chain | Owner decision: no chain |
| An entry is a brief plus knobs; the host runs one agent loop per seat on one shared model | "An agent on the shared model" | Owner decision: teams run no code |
| Trading happens in decision rounds every 9 s | Continuous trading | A model answers in about 2 s; rounds give every seat the same number of turns |
| A seat is out below a bust floor that rises with the blind, not at zero | Out at zero chips | The position limit stops a stack reaching zero; the floor makes rising blinds bite |
| Crowd chips are their own currency; clock payments go into the bust pool | "Pay into the pot" | Table chips stay conserved among the agents |
| Position limit on worst-case loss | Not stated | No stack can go negative, so chips are conserved |

## 2. Rules

**Chips and prices.** Stacks are integers. The contract trades in whole chips (tick 1, lot 1).
With `n` seats in the hand, prices run from `n` to `13n`. One lot bought at `p` pays the buyer
`S − p` chips at settlement and the seller `p − S`, where `S` is the sum. Chips move only at
settlement. The exchange market is a settle-at-value contract with no house makers and no noise
traders; every fill is seat against seat, price-time priority, and an order that would cross the
same seat's resting order cancels that resting order first. The game does that cancel itself
before it submits: the exchange's self-trade prevention only cancels a seat's own order when
matching reaches it, after better-priced fills against others. An order that would cross the
seat's own forced quote while it is locked is rejected (`forced_locked`). Forced quotes are
tracked by their exchange order ids, since the exchange has no order tags. A hand, in order:

| Phase | `clock.phase` | show | demo | quick_test |
| --- | --- | --- | --- | --- |
| Deal: numbers drawn with `ctx.rng("deal/<hand>")`, committed, contract listed | `deal` | 2 s | 2 s | 1 s |
| Forced quotes: both blinds asked at once; phase ends when both answered or at the deadline | `quotes` | ≤ 7 s | ≤ 7 s | ≤ 5 s |
| Trading: `trading_s / round_s` decision rounds | `trading` | 90 s = 10 × 9 s | 36 s = 4 × 9 s | 12 s = 2 × 6 s |
| Settlement: opening, settle, stacks, busts, bets | `settle` | 8 s | 6 s | 2 s |
| Break | `break` | 2 s | 2 s | 0 s |

A show hand is about 109 s (about 33 hands to the 60-minute bell); a demo hand about 53 s (about
9 to the 8-minute bell). The blind in force at the deal holds for the whole hand.

**A decision round.** At the round's open every seat in the hand gets a `round` call built from
the state then. At the mark (open + `answer_ms`) the answers that arrived are applied in an order
shuffled by `ctx.rng("round/<hand>/<round>")`: per seat, its cancels, then its orders in the
order given (each checked against the limit as things stand; a rejection does not stop the
rest), then its chat line. Late, invalid and failed answers do nothing. The next round opens at
open + `round_s`; when trading ends all resting orders are cancelled. Chat and reasoning reach
the doc as they arrive; agents see chat in their next observation.

**Forced quotes.** The blinds are two adjacent seats among those still in; the pair moves one seat
clockwise each hand. Each must post `size ≥ required`, `n ≤ bid < ask ≤ 13n`, `ask − bid ≤
max_width`, where `required = min(blind, floor(stack / ceil((12(n−1) − max_width) / 2)))`
(`blind` if the divisor is not positive): the most a seat can quote at its safest prices, from its
stack alone, never its number. At the safest prices one lot risks `ceil((12(n−1) − max_width) /
2)` chips; the first draft divided by half of `12(n−1) − max_width` without rounding up, which
lets an odd divisor ask for more than the limit then allows. Both orders rest and cannot be cancelled until round 2 opens
(`forced_locked`). If `required` is 0 the duty passes to the next seat clockwise that can post;
with one seat able to post the hand has one blind, with none it has none.

**The default quote.** A blind whose answer is late or invalid gets `bid = 7n − floor(max_width/2)`,
`ask = bid + max_width`, size `required` (cut to what the limit allows at those prices), and pays
a fee of `blind × late_fee` chips to the house at settlement. A call that failed (the model
endpoint gave no answer at all) gets the default without the fee: that is not the seat's doing. The default ignores the seat's
number and is the widest legal quote, so it reveals nothing; it is a quote the seat could have
posted itself, plus a fee, so being late is never better than answering.

**The position limit.** For seat `a` with number `c` and `n` seats in the hand, `S` lies in
`[S_lo, S_hi] = [c + (n−1), c + 13(n−1)]`. Let `P` be its net lots (long positive), `C` the net
chips it has paid (buys add `q·p`, sells subtract), and its resting orders `(q, p)`. Then

```
W(S) = −(P·S − C) + Σ_bids q·max(0, p − S) + Σ_asks q·max(0, S − p)
an order or forced quote is accepted only if max(W(S_lo), W(S_hi)) ≤ stack − fees_owed
```

`W` is convex, so its endpoints are its worst case. The check uses only what the seat knows, and
a rejection (`over_limit`, with the largest size that would pass) goes only to that seat. Two
refinements: the entry's `risk` knob scales the budget for the seat's own orders (`stack × risk %
− fees_owed`), while forced quotes are checked against the whole `stack − fees_owed`; and an
order that does not raise the worst case passes even when the seat is already over its budget
(the cap is the larger of the budget and the current worst case), so a seat can always trade
down its risk. Every check is in a `ts.order` frame with the worst case before and after.

**Settlement.** The commitment is opened, `S` computed, `exchange.settle(market, S)` called, and
each seat's `q·(S − p)` summed over its fills and posted as a Ledger transfer, then fees. The
fills sum to zero. Example, eight seats, blind 4, width 6, numbers s1 4, s2 2, s3 11, s4 7, s5 13,
s6 6, s7 9, s8 3, so `S = 55`. Blinds s3 and s4. s3 posts 58/64 ×4; s4 is late and gets the
default 53/59 ×4 with a fee of 12. Round 1: s5 (holding 13) buys 4 at 59 from s4; s2 (holding 2)
sells 4 at 58 into s3's bid. Round 3: s2 says "I've got a 12" (claimed 12: BLUFF); s7 buys 3 at
60 from s2. Settled at 55: s5 −16, s4 +16 −12 = +4, s3 −12, s2 +12 +15 = +27, s7 −15; fills sum
to 0, house +12. Limit check on s2 with stack 1,000 after those trades: `S_hi = 93`, `P = −7`,
`C = −412`, `W(93) = 651 − 412 = 239`; a new ask of 25 at 60 adds `25 × 33 = 825`, total 1,064 >
1,000, rejected with "at most 23 lots".

**Busts.** Nobody busts mid-hand: chips move only at settlement and the limit covers the worst
case. After settlement a seat is out if its stack is below `blind × max_width`, using the blind
of the next hand. Its remaining chips stay on its row as its final stack. Busts in one
settlement rank by stack after settlement, then stack before the hand. If the floor would catch
every seat still in, the largest of them (by the same order) stays in and wins as the last seat:
in rehearsal a doubled blind once put all seven remaining seats under the floor in one
settlement.

**The bell.** At `bell_s` on the show clock no new hand is dealt; a hand in progress plays to
settlement. The largest stack wins. Ties: larger stack before the final hand, then fewer default
quotes, then a draw by `ctx.rng("tiebreak")` announced as a `ruling` event. The stage also ends
when one seat is left.

**Edge cases.** *Late or invalid answer:* in a round, nothing; for a forced quote, the default.
*Pause:* the show clock holds; the round or quote phase in progress is voided (nothing applied,
late arrivals discarded) and restarts with fresh calls on resume. The game sees the pause through
`ctx.pauses()` when the phase reaches its mark, announces it as a `ruling` event with `cause:
"pause"`, and asks again; chat lines that arrived before the pause were already said and stand.
A pause during the deal, settlement or break changes nothing but the clock. *Cancel:* `Flow::Stop` ends the
stage at once; the open hand is void, stacks stand at the last settlement, the result is `voided:
true`, open bets are refunded. *`void_hand`:* orders cancelled, numbers opened for the record,
no settlement, fees waived.

## 3. Settings

| Key | Kind | Default | Range | show | demo | quick_test |
| --- | --- | --- | --- | --- | --- | --- |
| `model` | choice (gateway menu) | first menu model | menu ids, `test` | default | default | `test` |
| `start_stack` | int, chips | 1000 | 100–100000 | 1000 | 500 | 200 |
| `bell_s` | int, s | 3600 | 30–14400 | 3600 | 480 | 40 |
| `trading_s` | int, s | 90 | 10–300, a multiple of `round_s` | 90 | 36 | 12 |
| `round_s` | int, s | 9 | 5–30 | 9 | 9 | 6 |
| `answer_ms` | int, ms | 7000 | 2000–20000, ≤ `round_s`·1000 − 1000 | 7000 | 7000 | 5000 |
| `settle_s` | int, s | 8 | 2–30 | 8 | 6 | 2 |
| `blind_start` | int, lots | 2 | 1–100 | 2 | 2 | 2 |
| `blind_level_s` | int, s | 600 | 20–3600 | 540 | 80 | 20 |
| `blind_max_level` | int | 10 | 1–16 | 10 | 6 | 10 |
| `max_width` | int, chips | 6 | 2–20 | 6 | 6 | 8 |
| `late_fee` | int, chips per blind lot | 3 | 0–20 | 3 | 3 | 3 |
| `max_open_orders` | int | 4 | 1–8 | 4 | 4 | 4 |
| `chat_max_bytes` | int | 200 | 40–500 | 200 | 200 | 120 |
| `crowd_start` | int, crowd chips | 1000 | 0–100000 | 1000 | 1000 | 200 |
| `advance_price` | int, crowd chips per second | 5 | 1–1000 | 5 | 10 | 1 |
| `advance_max_s` | int, s per action | 120 | 5–600 | 60 | 15 | 10 |
| `advance_cooldown_s` | int, s per spectator | 30 | 0–600 | 120 | 60 | 5 |
| `deal_s` | int, s | 2 | 1–10 | 2 | 2 | 1 |
| `break_s` | int, s | 2 | 0–30 | 2 | 2 | 0 |
| `seed` | text | empty | any | | | |

`demo` was tuned on real models. With three spectators pulling 20 s every 30 s the blind reached
its top level by about four minutes in every rehearsal: a per-spectator cooldown does not bound a
crowd. So the crowd may shorten each level by at most a third of its length, whatever its size
(section 6), and a pull is priced as a decision: in `demo` at most 15 s for 150 crowd chips, once a
minute per spectator, so two pulls use a level's share. With the crowd no longer racing the clock,
90-second levels reached the top (64 lots, a floor of 384 chips against a 500-chip start) at 6:37
in both real runs, leaving one or two hands for busts, so `demo` levels are 80 s: the top arrives
by 6:40 on the clock alone, about 6:00 with the simulated audience, and no earlier than about 5:20
however hard the crowd pulls; the late hands bust seats one or two at a time. `show` levels are
nine minutes, not ten: on the offline model ten-minute levels left most seats in at the bell and
put the busts in the last hand; nine minutes brings the first bust after about 35 minutes and
spreads three to five over the rest of the hour. Its pulls are at most 60 s, every two minutes. `deal_s` and `break_s` were fixed numbers in the phase table; as settings a test can shorten them.
`seed` is the host's usual stage seed.

`GameInfo`: `seats: { min: 4, max: 8 }`, `stage_label: "Table"`, `stage_count` 1. Blockers: fewer
than four seats; a seat with no passed entry.

## 4. The entry

```ts
EntrySpec = {
  text: { label: 'Brief', max_bytes: 800, placeholder: 'You are a patient trader who…',
          help: 'How your agent plays, talks and bluffs. The same model plays every seat.' },
  options: [ { key: 'risk', kind: 'choice', choices: ['cautious', 'normal', 'bold'], default: 'normal' },
             { key: 'table_talk', kind: 'bool', default: true },
             { key: 'temperature', kind: 'float', min: 0.0, max: 1.2, default: 0.7 } ],
  files: [], rewrite_between_stages: false, public: false,   // briefs are public when the match ends
}
```

`risk` caps the seat's limit at 40, 70 or 100 % of its stack and is stated in its prompt.
`table_talk: false` forces `say` and `claimed_number` to `null` in the schema. A brief must be
valid UTF-8, non-empty and within the cap. `summary`: `Brief, 412 bytes · bold · talks · t 0.7`,
or `House: Chronic bluffer`.

House options, with the parameters the offline heuristic (section 5) uses for them; full briefs
are in `crates/botshot-games/src/table_stakes/house.rs`:

| id | label | Character | `bluff_p` | `talk_p` | `trust_chat` | `edge` | `size_frac` |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `honest_quoter` | Honest quoter | Quotes tight round its estimate, never lies about its number | 0 | 0.5 | no | 2 | 0.3 |
| `chronic_bluffer` | Chronic bluffer | Claims the opposite of its hand, trades against believers | 0.8 | 0.9 | no | 3 | 0.3 |
| `silent_calculator` | Silent calculator | Never speaks; trades clear edges in size | 0 | 0 | no | 2 | 0.5 |
| `bully` | Bully | Hits the shortest stacks' forced quotes at full size, needles them | 0.3 | 0.6 | no | 2 | 0.4 |
| `copycat` | Copycat | Believes every claim, follows the last trade | 0.1 | 0.4 | yes | 1 | 0.3 |
| `rock` | Rock | Trades rarely, only at five chips of edge or more | 0 | 0.2 | no | 5 | 0.6 |
| (a team brief) | | | 0.2 | 0.4 | no | 2 | 0.3 |

## 5. The agent loop

Each seat runs on `settings.model` at its entry's temperature. Two calls, both `max_tokens` 400,
`deadline = answer_ms`, tagged `{ seat_id, purpose }`: `quote` when the seat is a blind, and
`round`, one per decision round. **System prompt, in outline:** the rules in plain words; the
price range, the seat's sum range and its limit; that chat is public and may be false; that
reasoning is never shown to other seats; the answer format; "Your team's brief:" and the brief;
the `risk` and `table_talk` knobs in words. It differs between seats only in brief and knobs.

**Observation** (the user message, one JSON object): `hand`, `round`, `rounds_left`; `you`
(`seat_id`, `number`, `stack`, `position`, `avg_price`, `orders` with ids and a `forced` flag,
`limit: { sum_range, worst_loss, room }`); for a blind's `quote` call, `quote` (`required`,
`max_width`, `default_bid`, `default_ask`, `late_fee`, and `safe_bid` / `safe_ask`: the widest
quote centred on the seat's own sum range, where the required size always fits); `table` (`seats_in_hand`, `price_range`, `blind`,
`max_width`, `blinds`, `level_ends_in_s`); `seats` (each other seat's name, stack, position, open
order count); `book` (`bids`, `asks` as `[price, size]`); this hand's `tape` (`price`, `size`,
`buyer`, `seller`, `ago_s`); this hand's `chat` (`from`, `text`, `claimed`, `ago_s`); `history`:
the last three hands' opened numbers, sums, your P&L, and every claim with its true number. No
memo; nothing else carries between calls.

**`round` answer** (strict; the price bounds are set per hand to `n`..`13n`):

```json
{ "type": "object", "additionalProperties": false,
  "required": ["reasoning", "cancel", "orders", "say", "claimed_number"],
  "properties": {
    "reasoning": { "type": "string" },
    "cancel": { "type": "array", "maxItems": 4, "items": { "type": "integer" } },
    "orders": { "type": "array", "maxItems": 4, "items": { "type": "object", "additionalProperties": false,
      "required": ["side", "price", "size", "tif"], "properties": {
        "side": { "enum": ["buy", "sell"] }, "price": { "type": "integer", "minimum": 8, "maximum": 104 },
        "size": { "type": "integer", "minimum": 1, "maximum": 500 }, "tif": { "enum": ["gtc", "ioc"] } } } },
    "say": { "type": ["string", "null"] },
    "claimed_number": { "type": ["integer", "null"], "minimum": 1, "maximum": 13 } } }
```

**`quote` answer:** the same object with `cancel` and `orders` replaced by required integers
`bid`, `ask` and `size`. `reasoning` and `say` carry no `maxLength`: in rehearsal a third of
the answers overran a 300-character cap on reasoning and were voided whole, so the prompt asks for
under 300 characters of reasoning and `chat_max_bytes` of chat, and the game cuts longer text. A
seat with `table_talk` off gets `say` and `claimed_number` typed `null`. The engine checks width, bounds, `required` and the limit; any failure
is `invalid` and posts the default. `claimed_number` without `say` is ignored. Orders beyond
`max_open_orders` resting are rejected (`too_many_orders`); `cancel` takes order ids from `you.orders`.

**Offline heuristic** for the `test` model (`Offline` closure capturing the observation, seeded):

1. Estimate `E = c + 7(n−1)`. A seat with `trust_chat` replaces 7 with each other seat's latest
   claim. If the tape has trades, `E ← 0.7·E + 0.3·vwap(last 5)`.
2. Quote: `bid = round(E − w/2 + u)`, `ask = bid + w`, `w = max(2, max_width − 2)`, `u` uniform
   in ±1, size `required`.
3. Round: if best ask `< E − edge`, buy IOC at it, size `min(ask size, size_frac × room / 12)`;
   if best bid `> E + edge`, sell the same way; else with probability 0.5 rest a quote of half
   that size (at least one lot) at `E ± w/2`. Cancel orders more than 4 from `E`. A `bully` first
   hits a blind whose stack is the table's smallest, with `size_frac` 0.8. The first draft took a
   fortieth of the room and rested single lots: stacks barely spread, and every demo bust came in
   the hand the blind reached its top.
4. Talk with probability `talk_p` (canned lines); with probability `bluff_p` claim `14 − c`
   ("Holding a 12. Good luck."), else claim `c`. Reasoning: `Own 4, est 52. Ask 49 cheap: buy 3.`

## 6. Actions

No seat action exists: nobody acts for a seat during a stage.

| Type | Who | Fields | Result | Errors |
| --- | --- | --- | --- | --- |
| `bet_bust` | spectator | `seat_id`, `stake` (int ≥ 1) | `{ bet_id, balance, pool }` | `betting_closed`, `unknown_seat`, `seat_out`, `bad_stake`, `insufficient` |
| `advance_clock` | spectator | `seconds` (int, 5..`advance_max_s`) | `{ paid, balance, next_level_in_ms, pool }` | `cooldown` (with `retry_in_ms`), `bad_seconds`, `insufficient`, `level_due`, `max_level`, `crowd_limit` |
| `ruling` | organizer | `text`, `seat_id?` | `{ event_id }` | `bad_text` |
| `void_hand` | organizer | none | `{ hand }` | `no_hand` (in `break`) |
| `disqualify` | organizer | `seat_id`, `reason` | `{ seat_id, effective_hand }` | `unknown_seat`, `seat_out` |
| `set_level` | organizer | `level` | `{ level, blind }`, from the next hand | `bad_level` |

Errors come back with the host's general code (bad request, conflict or forbidden) and a
message that starts with the error name: `cooldown: retry_in_ms 4200. …`.

**Betting.** Open during `break`, `deal` and `quotes`; closed in `trading` and `settle`, so
spectators bet knowing the cards but not the trading. All stakes and clock payments form one
pool. At the next settlement with a bust, the pool is split pro rata among stakes on any seat
that bust then; remainders of the integer split go to the crowd house. With no winning stake the
pool carries to the next bust. At the end of the stage open stakes are refunded and the clock
money left in the pool goes to the crowd house. Only stack busts pay the pool; a disqualification
decides no bets. **Advancing the clock** costs `seconds × advance_price`, paid into the pool, and
shortens the time to the next level; at zero the level is due and starts with the next hand.
The whole crowd together may shorten a level by at most a third of `blind_level_s`; past that a
pull is refused (`crowd_limit`) until the next level starts, and `crowd.advance_left_s` shows what
is left. Seconds past the next level or the crowd's share are neither applied nor charged. A disqualified seat is out at the end of the current hand and
ranks below every busted seat.

## 7. The live document

Table chips and crowd chips are integers. Seat order in `public.seats` is fixed for the stage.
`bluff` is `claimed !== number` when a claim is attached, else `null`.

```ts
type Phase = 'deal' | 'quotes' | 'trading' | 'settle' | 'break' | 'over';
interface TsPublic {
  clock: { phase: Phase; label: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
  board: { seat_id: string; rank: number; value: number; label: string; delta?: number;
           status: 'in' | 'out' | 'winner' }[];          // value = stack
  hand: number; round: number | null; rounds: number; range: [number, number];   // [n, 13n]
  level: { level: number; blind: number; next_blind: number; next_in_ms: number | null; due: boolean }; // null at the top level
  sum: number | null;                                    // the true sum: the audience knows it
  seats: SeatPublic[];
  book: { bids: BookLevel[]; asks: BookLevel[]; last: number | null; volume: number };
  tape: Trade[];                                         // this hand, newest last, at most 40
  settlement: { hand: number; sum: number; numbers: Record<string, number>;
                deltas: Record<string, number>; fees: Record<string, number>; busts: string[] } | null;
  crowd: { pool: number; carried: number; betting_open: boolean; stakes: Record<string, number>;
           bettors: number; advance_price: number; advance_max_s: number;
           advance_left_s: number } }                    // what the crowd may still pull this level; 0 when due or at the top
interface SeatPublic {
  seat_id: string; name: string; status: 'in' | 'out' | 'winner'; stack: number;
  entry: string; number: number | null;                  // entry summary; hole card, null in break
  position: number; avg_price: number | null; open_pnl: number | null;   // marked at `sum`
  blind: 'A' | 'B' | null; forced: { bid: number; ask: number; size: number; default: boolean } | null;
  thinking: boolean; reasoning: string | null;           // a call is out; latest, cleared each hand
  say: { text: string; claimed: number | null; bluff: boolean | null; at_ms: number } | null;
  busted_hand: number | null; stats: { defaults: number; bluffs: number; fills: number } }
interface BookLevel { price: number; size: number; by: { seat_id: string; size: number; forced: boolean }[] }
interface Trade { id: number; at_ms: number; price: number; size: number; buyer: string; seller: string;
                  aggressor: 'buy' | 'sell' }
interface TsSeatMine {
  seat_id: string; orders: { id: number; side: 'buy' | 'sell'; price: number; size: number; forced: boolean }[];
  limit: { sum_range: [number, number]; worst_loss: number; room: number };
  last_call: { purpose: 'quote' | 'round'; status: 'ok' | 'invalid' | 'late' | 'failed'; latency_ms: number;
               error: string | null } | null;
  usage: { calls: number; tokens: number; cost_usd: number | null } }
interface TsSpectatorMine { spectator_id: string; name: string; balance: number; won: number; paid_for_clock: number;
  bets: { bet_id: number; seat_id: string; stake: number; hand: number }[]; advance_ready_in_ms: number }
interface TsAdmin {
  deal: Record<string, number>; commitment: string; answers: Record<string, Json>;   // last raw answer per seat
  ledger: { stacks: number; house: number; total: number; ok: boolean };
  crowd_ledger: { balances: number; pool: number; house: number; total: number; ok: boolean };
  usage: Record<string, { calls: number; tokens: number; cost_usd: number | null; late: number; invalid: number }> }
```

| Series | Point | When |
| --- | --- | --- |
| `stacks` | `[at_ms, hand, stack_0, …, stack_k]` in `public.seats` order | each settlement and at the start |
| `trades` | `[at_ms, hand, price, size]` | each fill |
| `sums` | `[hand, sum, last_price \| null]` | each settlement |
| `blind` | `[at_ms, level, blind]` | each level |
| `pool` | `[at_ms, pool]` | each change |

| Event kind | `data` | Example `text` |
| --- | --- | --- |
| `stage_started` | `{ seats, start_stack, blind }` | Eight seats, 1,000 chips each. Blind 2. |
| `hand_dealt` | `{ hand, blinds, blind, commitment }` | Hand 14 dealt. Rock and Bully must quote. |
| `forced_quote` | `{ seat_id, bid, ask, size, default }` | Rock quotes 52 / 58 for 8. |
| `quote_default` | `{ seat_id, reason, fee }` | Bully was late: default 53 / 59 posted, fee 24. |
| `fill` | `{ trade_id, buyer, seller, price, size }` | Copycat buys 3 from Bluffer at 60. |
| `chat` | `{ from, text, claimed_number, bluff }` | Bluffer: "Holding a 12. Good luck." |
| `rejected` (private, seat) | `{ reason, max_size? }` | Your sell 25 @ 60 was over the limit: at most 23. |
| `settled` | `{ hand, sum, deltas, fees }` | Hand 14 settles at 55. Bluffer +27. |
| `eliminated` | `{ seat_id, hand, stack, rank }` | Honest quoter is out in 6th with 31 chips. |
| `blind_up` | `{ level, blind, cause: 'clock' \| 'crowd' \| 'organizer' }` | Blind up: 16 lots. |
| `clock_advanced` | `{ spectator, seconds, paid, pool }` | Spectator 7 pulls the blind 30 s closer (+90 to the pool). |
| `bets_paid` | `{ seats, pool, winners }` | Pool of 640 paid to 4 who called Rock. |
| `ruling` | `{ seat_id?, text }` | Tie at the bell: Rock wins the draw. |
| `stage_ended` | `{ winner, by: 'last_seat' \| 'bell', hands }` | Rock wins at the bell after 33 hands. |

## 8. Results

One stage; `standings` are its ranks. Each row: `score` = final stack (an out seat's stack at
bust); `rank` as in section 2; `eliminated` for out seats; `headline` `Won · 3,412 chips · 33
hands` or `Out in hand 17 · 6th`; `detail`: `{ stack, peak, busted_hand, hands, forced_quotes,
defaults, fees, fills, volume, pnl_forced, pnl_other, chat_lines, claims, bluffs, calls, late,
invalid, tokens, cost_usd }` (`pnl_forced`: fills against the seat's own forced quotes).
`summary`: `{ hands, by: 'last_seat' | 'bell', levels, crowd_levels, biggest_swing: { hand,
seat_id, delta }, volume, deals_verified, crowd: { bettors, pools_paid, paid_out, clock_seconds,
clock_paid } }`.

## 9. Record frames

Written with `ctx.record(kind, body, visibility)`. `public` is the kit's `Visibility::Public`;
`admin` is `Visibility::Admin`, which the server records at the referee tier: in the organizer's
download, and shown only after the match.

| Kind | Body | Visibility |
| --- | --- | --- |
| `ts.briefs` | per seat: entry digest, house id, knobs; the system prompt digest | public |
| `ts.deal_commit` | `{ hand, commitment }` from kit `Commitment` over `{ hand, numbers }` | public |
| `ts.deal_open` | `{ hand, numbers, salt }`; must hash to the commitment | public |
| `ts.forced_quote` | `{ hand, seat_id, bid, ask, size, required, default, fee, worst_loss, stack }` | public |
| `ts.order` | `{ hand, round, seat_id, order or cancel, accepted, reason, worst_loss, stack }` | admin |
| `ts.settlement` | `{ hand, sum, per seat: position, paid, delta, fee, stack }` | public |
| `ts.bust` | `{ seat_id, hand, stack, floor, rank }` | public |
| `ts.level` | `{ level, blind, cause }` | public |
| `ts.crowd` | bets, clock payments and pool payouts, one frame each | public |
| `ts.checks` | per hand: chip totals, crowd totals, limit audit | admin |

**Conservation.** After every hand the game checks that stacks plus the house equal seats ×
`start_stack`, and that crowd balances plus the pool plus the crowd house equal the crowd chips
handed out. The result is the `ts.checks` frame (`ledger`, `crowd`, and `limit: {
orders_checked, over_limit_accepted, min_stack }`) and the admin part of the document (`ledger`,
`crowd_ledger`, both with `ok`); the tests assert both.

## 10. The screen

Spectator view at 1600×900; the table is the centre, all cards face up.

```
+------------------------------------------------------------------------------------------------+
| TABLE STAKES · Hand 14 · Level 3 · blind 8   TRADING 4/10  0:52   next level 3:10   bell 31:05 |
+---------------------------------------------------------------------------+--------------------+
|        [Rock 1,310 (11) +2 A]           [Bully 870 (2) -5 B]              | BUST POOL  640     |
|        "est 63, hold"                   "short stack, left..."            | Honest  ███  220   |
| [Honest 1,020 (4)]  .--------------------------------.   [Bluffer 930 (2)]| Copy    ██   140   |
| "buying under 52"  /  ask 60  ▓▓    Bluffer 3         \  ("Holding a 12"  | ...                |
|                   |   ask 59  ▓▓▓▓  Bully* 4           |   BLUFF)         | [bet on a seat]    |
| [Calc 1,105 (9)]  |  ── 55 ── TRUE SUM ─────────────── |                  | [pull blind +30s]  |
| (silent)          |   bid 53  ▓▓▓▓  Rock* 4            |  [Seat7 ...]     |   cost 150         |
|                    \  bid 52  ▓     Honest 1          /                   | TAPE               |
| [Copy 760 (6)]      '--------------------------------'   [Seat8 ...]      | 59  3 Copy<-Bully  |
| "following the 59 buy"                                                    | 58  4 Rock<-Bluffer|
+---------------------------------------------------------------------------+--------------------+
| CHAT  Bluffer: "Holding a 12. Good luck." BLUFF (2) · Copycat: "Same, long here." · ...        |
| STACKS  one line per seat, hand on the x-axis                                                  |
+------------------------------------------------------------------------------------------------+
```

Each seat: name, stack, card, position, A/B blind marker, thinking dot, a speech bubble (red
BLUFF tag when `bluff`, TRUE when a claim is honest) and its latest reasoning in small type. The
ladder shows resting size per seat at each price, forced quotes starred, the true sum as a fixed
line. At settlement the cards flip in seat order, the sum counts up, chips slide by `deltas`.

Full-width banners: a bust; the blind going up ("brought forward by the crowd" when it was); a
settlement that moves 25 % of a seat's stack; a bluff that paid (a false claim this hand and a
gain of 50 chips or more); the winner. The player's view adds its own seat highlighted, its open
orders, its limit room and each call's status. The organizer's view adds the admin panel (deal,
raw answers, ledger checks, usage) and buttons for `ruling`, `void_hand`, `disqualify`, `set_level`.

## 11. The harness scenario

`apps/harness/src/games/table_stakes.ts`, preset `demo`. `--model test` plays the offline
heuristic; otherwise the menu id `fast` when the server offers it, or the model `--model` names.

- **Teams:** the six house options plus two team briefs written by the harness's writer model:
  Slow Hand, patient ("trade only when the tape and your card agree"), and Big Mouth, loud,
  `risk: bold` ("talk constantly, claim high when short").
- **Crowd:** 20 spectators. In each betting window each bets 10–50 chips with probability 0.4,
  mostly on the smallest stack. Three of them pull the clock 5–15 s now and then, more often when
  a seat they backed is short, while the crowd's share of the level lasts and until they have
  spent half their chips on it: an audience, not a script that pulls at every chance. A heckler
  joins the crowd and sends a bet during trading, an overspend, a bet on no seat, a zero stake, a
  two-second pull, the organizer's `set_level`, a second pull at once and a bet on a seat already
  out, and expects `betting_closed`, `insufficient`, `unknown_seat`, `bad_stake`, `bad_seconds`,
  `forbidden`, `cooldown` and `seat_out`.
- **Organizer:** a ruling when the first hand is dealt; a pause a second or two into round 2 of
  hand 2, held six seconds, then resumed.
- **Checks**, recomputed from the record and the live documents: every `ts.deal_open` hashes to
  its `ts.deal_commit` and the `hand_dealt` event's commitment; stacks recomputed from the `fill`
  events and the opened numbers match every `ts.settlement`, sum with the house to seats ×
  `start_stack` after every hand, never go below zero and agree with `ts.checks` and every
  organizer document; every settlement sums to zero before fees; every forced quote's worst case,
  recomputed from its prices, the seat's number and its stack at the deal, fits the stack less the
  fee, its required size recomputes, and every blind quoted or the hand was void (fewer than two
  blinds only when no other seat could post); every accepted order's worst case is within
  `max(budget, worst before)` and the stack less fees, with the budget recomputed from the stack,
  fees and risk share; every bluff flag matches the opened number; the bust pool, replayed from the
  `ts.crowd` frames, pays each pool split by the stakes on the seats that bust; crowd balances,
  pool and crowd house equal the crowd's total in every organizer document; at least one bust and
  one `blind_up`; one winner in `stage_ended`, the results, the standings and the board; the pause
  held the clock, wrote no game frame, and the round in progress was dropped and asked again
  (twice the seats' calls for it); the heckler got its errors; the record chain verifies; no
  feed gaps.
- **Stills:** the first deal with cards face up; forced quotes on the ladder; the first BLUFF
  bubble; a settlement mid-flip; each bust banner; the first blind banner and the first brought
  forward by the crowd; the pause; the winner.

## 12. Open questions for the owner

1. **Collusion.** Teams could signal numbers in chat. Default: allowed; the organizer can `disqualify`.
2. **Limit bounds.** Default: the seat's own number; the alternative is the public `[n, 13n]`.
3. **Bust floor.** Default: out below `blind × max_width`; the alternative is out at zero.
4. **Crowd betting with hole cards.** Default: bets close when trading opens.
5. **Clock payments.** Default: into the bust pool; the alternative is to burn them.
