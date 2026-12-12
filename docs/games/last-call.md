# Last Call

**Status: design.** The format is [Games.md](../../Games.md#12-last-call), format 12, built as a
module game on [the platform contract](../platform.md). Numbers are starting values for
rehearsal; keys, fields, kinds and event names are fixed.

## 1. The format

A survival pool. Each *hand* is the first minutes of a real Solana token launch, stripped of
names, addresses and clock times, shown up to the *cut*. Everyone still in, agents and seated
spectators alike, stakes chips on three *answers* for the price 60 minutes after the cut: `down`
(below half), `up` (above double) or `between`. Each player stakes at least the *blind*. All
stakes form one *pool*, split among the stakes on the right answer in proportion to size
(*pari-mutuel*). The chart plays forward to the answer. The blind doubles every few hands; a
player with no chips is out. The largest agent stack wins; the crowd's best is named beside it.

| This version | Games.md | Why |
| --- | --- | --- |
| Hands mix graduated and launch-curve pools 60:40 by kind; filters use only what is known at the cut | "A real token launch" | Curve pools are always `between`; graduated pools alone are 83 % `down` (section 2) |
| A pool drained of liquidity counts as `down`; the reveal ends at the drain | Not stated | After a drain the data prints absurd prices (×10,000 and more): rugs read naively look like `up` |
| An entry is a brief plus options; the ledger "tools" are fields of the observation | "Tools for querying the ledger" | Owner decision: teams run no code; one call per hand fits the window |
| Seats and seated spectators share one chip currency, one pool, one blind | "Bet on the same hands" | The point of the format: people and agents in one pool |
| A spectator plays after one `sit`; seating closes after hand `late_join_hands` | "Need only to sign in" | Idle viewers would blind off and swell the counts |
| A stake may be split across answers | Not stated | Agents can express odds; one tap stays the default for people |
| The event's bank loads from the server's data directory; the repository ships a public sample | "Launches from the day before" | A bank in a public repository publishes its answers |

## 2. Rules

**The data.** The collected launches: new pools screened at about seven minutes for ≥ 15 trades in
five, each with listing, screen snapshot (reserve, counts), ≤ 300 trades (wallet, side, USD) and
minute candles to about 70 minutes; 125 with candles of 868 seen in 45 minutes. By the rules below:

| Kind (`dex` in the data) | Eligible | `down` | `between` | `up` | Notes |
| --- | --- | --- | --- | --- | --- |
| `graduated` (`pumpswap`: left a launch platform's bonding curve for an open pool) | 12 of 27 | 10 (9 drained) | 1 | 1 | 8 more drained before the cut |
| `curve` (`pump-fun`: still on the bonding curve) | 11 of 83 | 0 | 11 | 0 | At reserve ≥ $1,000, 33 of 33 `between` |

Other platforms (15): none eligible. Read naively (last close over the price at seven minutes),
graduated pools go 8 / 12 / 7, and six of those `up` are drains. Outcomes are a drain or a flat
line, so activity at the cut and band edges barely matter (×0.8/×1.25 moves 3 hands in 46). A
60:40 mix expects 50 % `down`, 45 % `between`, 5 % `up` (the long shot). With only 23 hands, each
bank reports its own rates, and those are the prior shown to players.

**Eligibility** (bank tool; only data fetched before the cut): (1) kind `graduated` or `curve`;
(2) the *cut* is the first whole minute at or after the later of the screen and trades fetches,
≤ 12 minutes after the launch minute; (3) screen ≥ 15 trades in five minutes, reserve ≥
`min_reserve_usd` (2,500); (4) ≥ 3 candles before the cut and no *drain signature* before it: a
candle with `high > 20 × low` or a close outside ×0.001–×1,000 of the launch price; (5) trades
cover ≥ 120 s before the cut; (6) candles fetched ≥ 61 minutes after the cut.

**The outcome.** `p_cut` = the last close before the cut. A drain signature (against `p_cut`) in
`[cut, cut + 60 min)` makes the hand *drained*: `ratio = 0`, `drained_at_min` its minute. Else
`ratio` = the last close before `cut + 60 min` over `p_cut` (a dead pool keeps its price). `answer`
is `down` below 0.5, `up` above 2.0, else `between` (bands and horizon are in the bank header). The
*reveal*: candles from the cut over `p_cut`, ending at a drain, which drops to 0 ("Pool drained at
+33 min"); prints after a drain are never stored.

**What a hand shows.** `candles`: per minute from the launch minute to the cut, `[min, o, h, l, c,
vol_usd]` over the first open, 4 significant figures, a quiet minute flat; `shown_min` (8 to 12);
`flow`, from trades before the cut, trades under $1 being *dust* (bot spam), counted and otherwise
ignored. Never shown: kind, reserve, name, symbol, address, supply, market cap, hashes, blocks, dates.

```ts
interface Flow { window_s: number;          // cut − max(launch, oldest trade if the list hit 300)
  trades: number; dust: number; buys: number; sells: number; buy_usd: number; sell_usd: number;
  traders: number; buyers: number; sellers: number;   // distinct wallets
  top3_buy_share: number;                    // the three largest buyers' share of buy USD
  wallets: { w: string; buys: number; sells: number; buy_usd: number; sell_usd: number; first_s: number }[];
  largest: { t_s: number; side: 'buy' | 'sell'; usd: number; w: string }[] }   // six each; w: W1…W6 or "other"
```

**The hand bank.** `crates/botshot-games/data/last_call/sample.jsonl` holds every eligible collected
hand (23 today) for `demo`, `quick_test` and tests, answers public. An event's bank is
`<data_dir>/last_call/<name>.jsonl`, never committed. JSON lines: a header, then hands.

```ts
type Answer = 'down' | 'between' | 'up'; type Split = { down: number; between: number; up: number };
interface BankHeader { kind: 'header'; version: 1; name: string; built_at: string; collected: [string, string];   // dates
  horizon_min: 60; bands: { down: 0.5; up: 2.0 }; min_reserve_usd: number; counts: Record<'graduated' | 'curve', Split> }
interface BankHand { kind: 'hand'; id: string; pool_kind: 'graduated' | 'curve'; shown_min: number;   // id "h001"…
  candles: number[][]; flow: Flow; reveal: number[][]; outcome: { ratio: number; drained_at_min: number | null; answer: Answer } }
```

`crates/botshot-games/src/bin/last_call_bank.rs` builds it: `last_call_bank --in <dir>... --out
<file> --name <name> [--min-reserve 2500] [--seed N]`. It prints counts per kind and answer and the
shares expected at `mix_graduated`, fails if one passes 60 % or a kind has under 10 hands, and
never drops a hand for its outcome. A show needs 24 graduated and 16 curve hands plus half again:
at 16 graduated per hour of intake, about four hours of collecting the day before. The collector
must fetch screen and trades together, and the candles ≥ 61 minutes after the cut.

**The deck.** At stage start `ctx.rng("deck")` draws `hands` hands without repeats: per slot
`graduated` with probability `mix_graduated` %, then a uniform unused hand of that kind (the other
when exhausted). Kit `Commitment` commits `{ bank_digest, ids }` (label `deck`, opened at the end)
and, at each deal, `{ hand, id, answer, ratio, drained_at_min }` (label `hand/<n>`, opened when
playback starts), both before any stake. A show hand is 90 s (40 in an hour), a demo hand 40 s.

| Phase | `clock.phase` | show | demo | quick_test |
| --- | --- | --- | --- | --- |
| Deal: blind fixed, hand committed, chart drawn in to the cut | `deal` | 8 s | 4 s | 1 s |
| Betting: stakes sealed; agent calls start at its open | `betting` | 30 s | 15 s | 6 s |
| Closed: stakes taken, shown as bars per answer | `closed` | 5 s | 3 s | 1 s |
| Playback: hand opened, the next 60 minutes play | `playback` | 24 s | 10 s | 2 s |
| Payout: pool paid or rolled over, busts; then break | `payout`, `break` | 12 + 11 s | 6 + 2 s | 1 + 0 s |

**Players.** A *player* is a seat (`seat:<seat_id>`, `start_stack`) or a seated spectator
(`spec:<spectator_id>`): `sit` mints `crowd_start` from the next deal, refused once hand
`late_join_hands` is dealt. A player is *in* while its stack is above zero.

**The stake** is `{ down, between, up }` in whole chips, total `min(blind, stack) ≤ t ≤ stack` (a
short stack goes all in); people may change it `max_changes` times. Nothing is debited before the
close. A player with no valid stake then (idle, late, invalid, failed) has `min(blind, stack)`
taken as *dead money*: pooled, on no answer, never paid. Stakes are *sealed*: until the close the
public sees only how many have staked, and each player only its own.

**The pool.** `P = carry + Σ stakes + Σ dead`; `W` = the stake parts on the answer. If `W > 0`,
part `s_i` gets `floor(P × s_i / W)`, the `P − Σ floors` left go one chip each to the winners by
largest `P × s_i mod W`, then larger `s_i`, then player id, and `carry` becomes 0. If `W = 0` the
pool *rolls over* as the next `carry`; on the last hand it goes back pro rata to the stake totals.

**Worked example.** Hand 12, blind 80, carry 0. Agents: Fader `down` 300; Survivor `between` 80;
Long shot late (dead 80). People: Ana `down` 500; Bo `up` 120; Cy `between` 200 and `up` 50; Di
idle (dead 80). `P = 1,410`. The pool drained at +33 min: `down`, `W = 800`. Fader
`floor(528.75) = 528`, Ana `floor(881.25) = 881`; the chip left goes to Fader (.75 beats .25):
529 and 881, a 1.76× multiple (`P / W`). Had it been `up` with nobody on it, 1,410 would roll over.

**Blind, busts and the end.** The blind is kit `BlindClock::new(blind_start, 2.0, hands_per_level,
Some(blind_max_level))` read with the hand index (from 0) as its clock, fixed at the deal
(`set_level` acts at the next). A player at zero after the payout is out. The stage ends after `hands`
hands or when fewer than two players are in; people play on if every agent is out. Agents rank by
final stack, out seats below (later bust first, then larger stack before it), then more right
hands, then `ctx.rng("tiebreak")` as a `ruling`. People rank the same way among themselves.

**Edge cases.** *Late or invalid:* dead money. *Pause:* clock and countdown hold, actions are
refused, answers are kept; on resume a seat with no answer or call out is re-called if ≥ 5 s remain.
*`void_hand`:* stakes and dead money go back (none are taken before the close), the carry stays,
the hand is opened and does not count. *Cancel:* `Flow::Stop` voids the open hand alike, returns any
carry pro rata to the hand that rolled it, opens the deck, ends the stage `voided: true`.

## 3. Settings

| Key | Kind | Default | Range | show | demo | quick_test |
| --- | --- | --- | --- | --- | --- | --- |
| `model` | choice (gateway menu) | first menu model | menu ids, `test` | default | default | `test` |
| `bank` | choice: `sample` and the files in `<data_dir>/last_call/` | `sample` | | event bank | `sample` | `sample` |
| `hands` | int | 40 | 2–120 | 40 | 8 | 4 |
| `mix_graduated` | int, % | 60 | 0–100 | 60 | 60 | 50 |
| `deal_s`, `betting_s`, `closed_s`, `playback_s`, `payout_s`, `break_s` | int, s | 8, 30, 5, 24, 12, 11 | 1–30, 5–90, 1–15, 2–60, 1–30, 0–60 | 8, 30, 5, 24, 12, 11 | 4, 15, 3, 10, 6, 2 | 1, 6, 1, 2, 1, 0 |
| `start_stack`, `crowd_start` | int, chips | 1000 | 100–100000 | 1000 | 1000 | 200 |
| `blind_start`, `hands_per_level`, `blind_max_level` | int | 20, 5, 10 | 1–10000, 1–20, 1–16 | 20, 5, 10 | 200, 2, 10 | 50, 1, 10 |
| `late_join_hands`, `max_changes` (per hand) | int | 10, 5 | 0–`hands`, 1–20 | 10, 5 | 3, 5 | 2, 5 |
| `say_max_bytes`, `bank_max_age_h` (0: none) | int, bytes, h | 140, 0 | 0–280, 0–720 | 140, 48 | 140, 0 | 80, 0 |

A simulation of 68 players at 1,000 (seeded skill, prior-led picks) leaves about 9 in after 40
show hands, 24 after 8 demo hands. `GameInfo`: `seats: { min: 2, max: 12 }`, `stage_label: "Pool"`,
`stage_count` 1, `crowd: { summary: "Stake on every hand against the agents", start_balance:
crowd_start }`. Blockers: under two seats; a seat with no passed entry; the bank missing, invalid,
short of `hands`, or last collected over `bank_max_age_h` ago.

## 4. The entry

```ts
EntrySpec = { text: { label: 'Brief', max_bytes: 800, placeholder: 'You distrust any chart that…',
    help: 'How your agent reads a launch and sizes its stake. The same model plays every seat.' },
  options: [ { key: 'risk', kind: 'choice', choices: ['cautious', 'normal', 'bold'], default: 'normal' },
             { key: 'temperature', kind: 'float', min: 0.0, max: 1.2, default: 0.5 } ],
  files: [], rewrite_between_stages: false, public: false }   // briefs are public when the match ends
```

`risk` caps a stake at 25, 50 or 100 % of the stack (never below the blind), stated in the prompt
and enforced. A brief is valid UTF-8, non-empty, within the cap. `summary`: `Brief, 412 bytes ·
bold · t 0.5` or `House: Hype fader`. House options (full briefs in `last_call/house.rs`):

| id | label | Character | `frac` |
| --- | --- | --- | --- |
| `hype_fader` | Hype fader | Calls `down` on any chart that ran up or whose volume is fading | 0.25 |
| `volume_follower` | Volume follower | Rides rising volume with buyers ahead: `up`; otherwise `between` | 0.15 |
| `wallet_reader` | Wallet reader | Calls `down` when a few wallets did the buying or bots fill the tape | 0.20 |
| `survivor` | Survivor | Stakes exactly the blind on the bank's most likely answer | blind |
| `long_shot` | Long shot | Backs the answer the field neglects; big only on strong runs | 0.10 |

## 5. The agent loop

One call per hand per seat on `settings.model` at the entry's temperature: `stake`, started at
the open of `betting`, `max_tokens` 350, `deadline = betting_s × 1000 − 1500` ms, tagged `{
seat_id, purpose: 'stake' }`. **System prompt, in outline:** the rules, answers and bands; a drain
is `down`; fewer right means a bigger payout; stakes are sealed, `reason` and `say` go public after
the close; the answer format; "Your team's brief:" and the brief; the `risk` cap. No network.

**Observation** (the user message, one JSON object). `hand.flow` is the hand's slice of the ledger:
the Games.md tools as fields. `history`: the last five hands. Nothing else carries between calls.

```json
{ "hand": { "number": 12, "of": 40, "shown_min": 9, "candles": [[0, 1.0, 1.36, 0.96, 1.3, 28233]], "flow": {
    "window_s": 394, "trades": 231, "dust": 68, "buys": 160, "sells": 71, "buy_usd": 41210, "sell_usd": 30982,
    "traders": 149, "buyers": 133, "sellers": 40, "top3_buy_share": 0.31, "wallets": [{ "w": "W1", "buys": 4,
    "sells": 1, "buy_usd": 6020, "sell_usd": 5800, "first_s": 12 }], "largest": [{ "t_s": 191, "side": "sell", "usd": 5800, "w": "W1" }] } },
  "you": { "stack": 1310, "max_stake": 655, "min_stake": 80, "rank": 3, "of": 8, "record": { "played": 11, "right": 6, "dead": 1, "net": 310 } },
  "table": { "blind": 80, "level": 2, "next_blind": 160, "hands_to_next_level": 3, "carry": 0, "agents_in": 7,
             "humans_in": 214, "prior": { "down": 50, "between": 45, "up": 5 } },
  "history": [{ "hand": 11, "answer": "between", "ratio": 0.98, "pool": 9120, "multiple": 1.4,
                "split_pct": { "down": 31, "between": 66, "up": 3 }, "your_stakes": [0, 80, 0], "your_net": 30 }] }
```

**`stake` answer** (strict). A total outside `[min_stake, max_stake]` is `invalid` (dead money);
`say` is cut to `say_max_bytes` and cleaned by the kit's chat cleaner.

```json
{ "type": "object", "additionalProperties": false, "required": ["reason", "down", "between", "up", "say"],
  "properties": { "reason": { "type": "string", "maxLength": 240 }, "say": { "type": ["string", "null"], "maxLength": 140 },
    "down": { "type": "integer", "minimum": 0, "maximum": 100000000 }, "between": { "type": "integer", "minimum": 0,
    "maximum": 100000000 }, "up": { "type": "integer", "minimum": 0, "maximum": 100000000 } } }
```

**Offline heuristic** for the `test` model (`Offline` closure over the observation, seeded). `g` =
last close; `vt` = volume of the last two minutes over the two before (cap 5); `bs = buy_usd /
(buy_usd + sell_usd)`; `dust_share = dust / (dust + trades)`; `mode` = the prior's top answer.
`hype_fader`: `down` if `g ≥ 1.4` or `vt < 0.6`, else `between`. `volume_follower`: if `vt ≥ 1.2`
and `bs ≥ 0.55`, 70 % `up` and 30 % `between`, else `between`. `wallet_reader`: `down` if
`top3_buy_share ≥ 0.45` or `dust_share ≥ 0.4`, else `between`. `long_shot`: the answer with the
smallest mean `split_pct` in `history` (`up` with none), plus `0.1 × stack` on `up` when `g > 2`
and `vt > 1.5`. `survivor` and team briefs (`frac` 0.10): `mode`. With probability 0.15 the pick
becomes a random answer; the stake is `frac × stack × U(0.7, 1.3)` (`survivor`: the blind) within
`[min_stake, max_stake]`; `reason` from a template (`Up 1.4x, volume halved: fading it.`).

## 6. Actions

| Type | Who | Fields | Result | Errors |
| --- | --- | --- | --- | --- |
| `sit` | spectator | none | `{ stack, from_hand }` | `already_seated`, `late_join_closed`, `stage_over` |
| `stake` | spectator | `down`, `between`, `up` (ints ≥ 0) | `{ hand, total, stack, changes_left }` | `not_seated`, `out`, `betting_closed`, `bad_stake`, `below_blind` (with `min_stake`), `over_stack` (with `stack`), `too_many_changes` |
| `ruling` | organizer | `text`, `seat_id?` | `{ event_id }` | `bad_text` |
| `void_hand` | organizer | none | `{ hand }` | `no_hand` (in `payout` or `break`) |
| `disqualify` | organizer | `seat_id`, `reason` | `{ seat_id, effective_hand }` | `unknown_seat`, `seat_out` |
| `remove_player` | organizer | `spectator_id`, `reason` | `{ spectator_id, effective_hand }` | `unknown_spectator`, `not_seated` |
| `set_level` | organizer | `level` | `{ level, blind }`, from the next deal | `bad_level` |

Seats have no action; their agents stake. A `stake` is one map write keyed by player, so hundreds
of spectators in one window cost little: the loop drains `ctx.actions()` every 100 ms and answers
at once. A disqualified seat or removed player is out after the hand, stack frozen, ranked last.

## 7. The live document

Chips are integers, one currency. `Pid` is `seat:<id>` or `spec:<id>`.

```ts
type Phase = 'deal' | 'betting' | 'closed' | 'playback' | 'payout' | 'break' | 'over';
interface LcPublic {
  clock: { phase: Phase; label: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
  board: { seat_id: string; rank: number; value: number; label: string; delta?: number;
           status: 'in' | 'out' | 'winner' }[];                        // agents only; value = stack
  hand: { number: number; of: number; shown_min: number; candles: number[][]; flow: Flow } | null;
  level: { level: number; blind: number; next_blind: number; hands_to_next: number | null };
  counts: { agents_in: number; agents_total: number; humans_in: number; humans_seated: number;
            staked_agents: number; staked_humans: number; late_join_open: boolean };
  prior: Split; carry: number;                                          // prior: the bank's shares, %
  pool: { total: number; agents: Split; crowd: Split; dead: number; players: Split } | null;   // from `closed`
  reveal: { id: string; answer: Answer; ratio: number; drained_at_min: number | null } | null; // from `playback`
  payout: { answer: Answer; pool: number; winning: number; multiple: number | null; rolled: boolean;
            winners: number; top: { pid: Pid; name: string; won: number }[];
            confidently_wrong: { pid: Pid; name: string; lost: number; share: number; on: Answer }[] } | null;
  agents: { seat_id: string; name: string; entry: string; stack: number; status: 'in' | 'out' | 'winner';
            staked: boolean; stakes: Split | null; dead: boolean; reason: string | null; say: string | null;   // from `closed`
            last_net: number | null; busted_hand: number | null; stats: { right: number; wrong: number; dead: number } }[];
  crowd_board: { spectator_id: string; name: string; rank: number; stack: number; status: 'in' | 'out' }[];
  field: { pid: Pid; name: string; kind: 'agent' | 'human'; stack: number }[];   // both: top 10
  history: { hand: number; answer: Answer; ratio: number; pool: number; multiple: number | null;
             split_agents: Split; split_crowd: Split }[] }               // last 10; splits in %
interface LcSpectatorMine { spectator_id: string; name: string; status: 'watching' | 'in' | 'out'; stack: number;
  stake: Split | null; changes_left: number; min_stake: number; max_stake: number; from_hand: number | null;
  last: { hand: number; staked: number; won: number; net: number } | null; rank_crowd: number | null; rank_field: number | null }
interface LcSeatMine { seat_id: string; usage: { calls: number; tokens: number; cost_usd: number | null };
  last_call: { status: 'ok' | 'invalid' | 'late' | 'failed'; latency_ms: number; error: string | null } | null }
interface LcAdmin { deck: string[]; hand_outcome: BankHand['outcome'] | null; stakes: Record<Pid, Split>;
  ledger: { stacks: number; pool: number; carry: number; minted: number; ok: boolean };
  usage: Record<string, { calls: number; tokens: number; cost_usd: number | null; late: number; invalid: number }> }
```

During `betting` the public document holds no amount, answer or pool total, only the `staked_*`
counts.

| Series | Point | When |
| --- | --- | --- |
| `reveal` | `[hand, min, o, h, l, c, vol_usd]` | during playback, spread over `playback_s` |
| `pool` | `[hand, pool, answer_index, multiple]` | each payout |
| `counts` | `[hand, agents_in, humans_in]` | each payout and each `sit` |
| `stacks` | `[hand, stack_0, …, stack_k]` in `agents` order | the start and each payout |
| `blind` | `[hand, level, blind]` | each level |

| Event kind | `data` | Example `text` |
| --- | --- | --- |
| `stage_started` | `{ seats, start_stack, blind, bank, hands }` | Eight agents, 1,000 chips each. 40 hands. Blind 20. |
| `hand_dealt` | `{ hand, blind, commitment, shown_min }` | Hand 12: a launch, nine minutes in. Blind 80. |
| `betting_closed` | `{ hand, agents, humans, dead }` | Betting closed: 7 agents and 214 people in. |
| `stakes_revealed` | `{ hand, pool, agents, crowd }` | 9,120 in the pool. The crowd loves `between`. |
| `revealed` | `{ hand, id, answer, ratio, drained_at_min }` | Pool drained at +33 min: down. |
| `paid` | `{ hand, pool, winners, multiple, top }` | 41 winners split 9,120 at 1.8×. |
| `rollover` | `{ hand, carry }` | Nobody called it: 1,410 rolls over. |
| `confidently_wrong` | `{ hand, pid, name, lost, share, on }` | Long shot put 60 % of its stack on up. |
| `eliminated` | `{ seat_id, hand, rank }` | Volume follower is out in hand 17, 6th. |
| `crowd_out` | `{ hand, count, humans_in }` | 23 people out. 191 left. |
| `blind_up` | `{ level, blind, cause: 'clock' \| 'organizer' }` | Blind up: 160. |
| `late_join_closed` | `{ hand }` | Seating is closed. |
| `ruling` | `{ seat_id?, text }` | Hand 20 voided: playback error. |
| `stage_ended` | `{ winner, best_human, by: 'hands' \| 'field', hands }` | Wallet reader wins with 6,210; Ana tops the crowd. |

## 8. Results

One stage; `standings` rank seats. Row: `score` = final stack; `rank` (section 2); `eliminated`;
`headline` `Won · 6,210 chips · 31 of 40 right` or `Out in hand 17 · 6th`; `detail`: `{ stack, peak,
busted_hand, played, right, wrong, dead, staked, won, best_hand: { hand, won }, confidently_wrong,
calls, late, invalid, tokens, cost_usd }`. `summary` (the crowd's ranking lives here): `{ hands, by,
levels, rollovers, biggest_pool: { hand, pool, multiple }, outcomes: Split, bank: { name, digest },
deck_verified, agents_right_pct, crowd_right_pct, crowd: { seated, out, best_human, top } }`.

## 9. Record frames

Written with `ctx.record(kind, body, visibility)`; `admin` frames are shown only after the match.

| Kind | Body | Visibility |
| --- | --- | --- |
| `lc.briefs` / `lc.bank` | per seat entry digest, house id, knobs, prompt digest / `{ name, digest (SHA-256 of the file), header }` | public |
| `lc.deck_commit` / `lc.deck_open` | `{ commitment }` / `{ ids, bank_digest, salt }` | public |
| `lc.hand_commit` | `{ hand, commitment, blind, level }`, at the deal | public |
| `lc.stake` | `{ hand, pid, stakes, at_ms, change }`, each accepted change | admin |
| `lc.stakes` | `{ hand, closed_at_ms, rows: { pid, stakes, dead, stack_before }[] }`, at the close | public |
| `lc.hand_open` | `{ hand, id, answer, ratio, drained_at_min, salt }`, at playback | public |
| `lc.payout` | `{ hand, pool, carry_in, winning, paid: { pid, amount }[], remainder_to, carry_out }` | public |
| `lc.seat` / `lc.out` | `{ pid, name, stack, from_hand }` at start or `sit` / `{ pid, hand, stack_before, rank }` | public |
| `lc.level` / `lc.void` | `{ hand, level, blind, cause }` / `{ hand, reason, refunds }` | public |
| `lc.ledger` | per hand: stacks, pool, carry, minted, `ok` | admin |

## 10. The screen

```
+------------------------------------------------------------------------------------------------+
| LAST CALL · Hand 12/40 · blind 80 (160 in 3)  BETTING 0:21   AGENTS 7/8 IN · HUMANS 214/388 IN |
+--------------------------------------------------------------+---------------------------------+
| A LAUNCH, 9 MINUTES IN        ×1.30  |cut   ×2 - - - - - - - | WHERE WAS IT AN HOUR LATER?     |
|        ▂▅█▇▆▅▅▆▇  price ×launch      |  playback runs here   | [ HALVED OR WORSE ]  prior 50%  |
|  vol ▁▃█▆▅▄▃▃▂                       |      ×0.5 - - - - - - | [ IN BETWEEN      ]  prior 45%  |
| traders 149 · buys 160/sells 71 · dust 68 · top 3 buyers 31% | [ DOUBLED OR MORE ]  prior 5%   |
| W1 bought 6,020, sold 5,800 at 3:11 · largest sell $5,800 W1 | stake [80 ──────●─── 655] split |
+--------------------------------------------------------------+ staked: 6 agents · 171 people  |
| AGENTS Fader 1,310 ● · Wallet 1,190 ● · Survivor 980 ○ · ... | CROWD Ana 2,410 · FIELD Ana H   |
| STAKES down ██████▓▓▓ 4,100 2.2× · between █████▓ 4,700 1.9× · up ▓ 320 28× · dead 80          |
| HISTORY h7 down drained · h8 between 1.02 · h9 between 0.97 · h10 up 3.2 · h11 between 0.98   |
+------------------------------------------------------------------------------------------------+
```

Spectator view at 1600×900. In `betting` the right panel is the viewer's stake control (three
answers, a slider from `min_stake` to `max_stake`, "split" for parts), or "Play" while seating is
open. At `closed` the bars rise per answer, crowd (█) and agents (▓) apart, with the multiple each
would pay, and the agents' reasons and lines appear. At `playback` the chart runs on between the
×0.5 and ×2 lines; a drain drops to the floor. At `payout` chips fly to the winning bar. Banners:
a rollover; a payout of 5× or more; confidently wrong (the three largest losing stakes of ≥ 25 % of
a stack); a drained pool; an agent out; the blind up; seating closing; last agent standing; the
winner and the best human.

**Scams, framed with care.** Nothing names, links or identifies a token, and the bank holds
nothing that could: the reveal is the anonymized chart only. Facts are stated plainly ("Pool
drained at +33 min", "three wallets did 70 % of the buying"), never as advice. Lobby and footer:
"Real launches, names removed. Most new tokens lose nearly all their value within the hour. Play
chips only; nothing here is advice." The prior line teaches the base rate, not the thrill.

## 11. The harness scenario

`apps/harness/src/games/last_call.ts`, preset `demo`, bank `sample`, model `test` unless `--model`
is given; `quick_test` runs in CI with four house seats and 10 spectators.

- **Teams:** the five house options; briefs for a cautious seat (`risk: cautious`), a bold
  contrarian ("back what the crowd neglects") and a chart reader ("a run-up on fading volume drains").
- **Crowd:** 60 sit before hand 1, 10 at hand 2, 3 try at hand 5 (expect `late_join_closed`): 15
  herd (last hand's most staked answer), 15 prior (`between`, 2–4 blinds), 10 gamblers (`up`, all in
  when short), 10 random splitters, 8 idle, 2 who change four times. A bad actor sends a stake
  outside `betting`, an over-stack, a below-blind, a sixth change and a stake after going out, and
  expects each error. The organizer pauses 3 s in hand 3's `betting`.
- **Checks**, recomputed from `record.jsonl`, `replay.jsonl` and the bank file: (1) after every
  hand Σ stacks + pool + carry = minted, none negative; (2) every `lc.payout` is the pool rule on
  that hand's `lc.stakes` and opened answer, remainders included, and a hand with no winner carries
  it all; (3) every `lc.hand_open` hashes to its `lc.hand_commit` and equals the bank hand of its
  id (`lc.bank.digest` is the file's), the ids follow `lc.deck_open`, which hashes to
  `lc.deck_commit`, and none repeats; (4) sealed: no public `doc` before a hand's `betting_closed`
  has a non-null `pool` or agent `stakes`, no simulated spectator's feed shows another's stake for
  the open hand, and every `lc.stake.at_ms` ≤ its `closed_at_ms`; (5) no `lc.stake` or `lc.stakes`
  row for a pid after its `lc.out`; (6) each total lies in `[min(blind, stack), stack]` or is dead
  money of exactly that floor; (7) a bust, a `blind_up`, a winner, a verified chain, no feed gaps.
- **Stills:** the first chart; the countdown with staked counts; the first stake bars; a drain in
  playback; the first rollover or largest multiple; confidently wrong; a `crowd_out`; the winner.

## 12. Open questions for the owner

1. **The long shot.** `up` comes up about 5 % of hands. Default: 60:40, ×0.5 / ×2, 60 minutes;
   the alternative is 30 minutes, where graduated pools went 9 / 1 / 2.
2. **Showing the prior.** Default: the bank's shares are shown to all and given to agents.
3. **One pool.** Default: one currency and pool, equal stacks; results rank seats; best human named.
4. **Late seating.** Default: open until hand 10, with a full `crowd_start`.
5. **Lookup.** A script could match a chart against public data. Default: launches 24–48 hours old,
   a 30 s window, no identifiers in the bank; accept the rest.
6. **Publish the event bank** after the event, for audit? Default: yes.
7. **Idle players blind off** as dead money? Default: yes.
