# Last Call

**Status: built** (`crates/botshot-games/src/last_call/`). The format is
[Games.md](../../Games.md#12-last-call), format 12, a module game on
[the platform contract](../platform.md). Numbers are starting values, tuned in rehearsal; keys,
fields, kinds and event names are fixed.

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
| Hands mix graduated and launch-curve pools 60:40 by kind; filters use only what is known at the cut | "A real token launch" | Curve pools are mostly `between`; graduated pools swing widely from one collection to the next (section 2) |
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
60:40 mix expects 50 % `down`, 45 % `between`, 5 % `up` (the long shot).

The table above is the design's first look, with looser rules. Applied strictly by the bank tool,
those collections gave 4 hands: trade lists fetched apart from the screen, candles fetched under
61 minutes after the cut, and many curve pools with under three candles. A second collection
timed for the rules (screen and trades together, candles at 76 minutes) kept 135 launches and,
once every one had its full hour, gave 48 hands. The public sample has 52 (169 KB):

| Sample (`sample.jsonl`) | Hands | `down` | `between` | `up` |
| --- | --- | --- | --- | --- |
| `graduated` | 24 | 9 (7 drained) | 9 | 6 |
| `curve` | 28 | 4 | 24 | 0 |

At 60:40 it expects 28 % `down`, 57 % `between`, 15 % `up`. The `up` hands are steady climbs to
×2.1–×3.8, not drains. Graduated pools went 10 / 1 / 1 in the first collection and 7 / 9 / 6 in the
second, two hours apart: the mix moves with the hour. Each bank therefore reports its own rates,
and those are the prior shown to players.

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
hand (52 today) for `demo`, `quick_test` and tests, answers public. An event's bank is
`<data_dir>/last_call/<name>.jsonl`, never committed. JSON lines: a header, then hands.

```ts
type Answer = 'down' | 'between' | 'up'; type Split = { down: number; between: number; up: number };
interface BankHeader { kind: 'header'; version: 1; name: string; built_at: string; collected: [string, string];   // dates
  horizon_min: 60; bands: { down: 0.5; up: 2.0 }; min_reserve_usd: number; counts: Record<'graduated' | 'curve', Split> }
interface BankHand { kind: 'hand'; id: string; pool_kind: 'graduated' | 'curve'; shown_min: number;   // id "h001"…
  candles: number[][]; flow: Flow; reveal: number[][]; outcome: { ratio: number; drained_at_min: number | null; answer: Answer } }
```

`crates/botshot-games/src/bin/last_call_bank.rs` builds it: `last_call_bank --in <dir>... --out
<file> --name <name> [--min-reserve 2500] [--seed N] [--mix 60] [--allow-thin]`. It prints counts
per kind and answer, the reasons pools were refused and the shares expected at `--mix`, refuses to
write a bank where one share passes 60 % or a kind has under 10 hands, and never drops a hand for
its outcome. `--allow-thin` writes such a bank with a warning; it is for the public sample only.
The bank keeps only the fields of `BankHand`: no address, name, symbol, hash or date reaches it
(hands carry minutes from launch; the header's `collected` is two whole UTC hours). Ratios are
kept to 4 significant figures; hands are shuffled with `--seed` and numbered `h001`….

**Collecting an event's bank, the day before.** A show needs 24 graduated and 16 curve hands plus
half again. The timed collection gave about 22 hands of each kind per hour of intake, so plan two
hours of intake plus 80 minutes for the last candles, and more if the bank tool's counts come up
short. Run `python3 crates/botshot-games/tools/last_call_collect.py --out <raw dir> --intake
<s> --total <s>` on a machine with no other use of the API (standard library only; it names the
public API it reads, the rate limit seen and the terms the organizer must check), 24 to 48 hours
before the event so the launches are old news but the bank passes `bank_max_age_h`. `--total` must
exceed `--intake` by 80 minutes so every launch taken in gets its hour of candles; a restart with
the same `--out` resumes. Then run `last_call_bank --in <raw dir> --out
<data_dir>/last_call/<event>.jsonl --name <event>`, read its counts, and pick the bank in the
show's settings; the lock refuses a bank that is short of `hands` or too old. The raw files hold
real addresses and wallets and stay on that machine. After the event the bank may be published for
audit.

**The deck.** At stage start `ctx.rng("deck")` draws `hands` hands without repeats: per slot
`graduated` with probability `mix_graduated` %, then a uniform unused hand of that kind (the other
when exhausted). Kit `Commitment` commits `{ bank_digest, ids }` (label `deck`, opened at the end)
and, at each deal, `{ hand, id, answer, ratio, drained_at_min }` (label `hand/<n>`, opened when
the playback has run, with the payout), both before any stake. A voided hand uses up its slot. Before hand 1 there is an
opening break of `max(break_s, 3)` seconds so the crowd can sit. A show hand is 90 s (40 in an
hour), a demo hand 40 s.

| Phase | `clock.phase` | show | demo | quick_test |
| --- | --- | --- | --- | --- |
| Deal: blind fixed, hand committed, chart drawn in to the cut | `deal` | 8 s | 4 s | 1 s |
| Betting: stakes sealed; agent calls start at its open | `betting` | 30 s | 13 s | 6 s |
| Closed: stakes taken, shown as bars per answer | `closed` | 8 s | 5 s | 1 s |
| Playback: the next 60 minutes play; the answer is not told yet | `playback` | 24 s | 10 s | 2 s |
| Payout: hand opened, pool paid or rolled over, busts; then break | `payout`, `break` | 12 + 8 s | 6 + 2 s | 1 + 0 s |

**Players.** A *player* is a seat (`seat:<seat_id>`, `start_stack`) or a seated spectator
(`spec:<spectator_id>`): `sit` mints `crowd_start` from the next deal, refused once hand
`late_join_hands` is dealt. A player is *in* while its stack is above zero, and from the close to
the payout while its chips are in the pool: a player all in reads as in until the payout, and as
out only if the payout leaves it with nothing.

**The stake** is `{ down, between, up }` in whole chips, total `min(blind, stack) ≤ t ≤ stack` (a
short stack goes all in; an agent's top is its `risk` share, section 4, and in the *opening*, the
first third of the hands rounded up, at most a quarter of its stack whatever its risk); people may change it `max_changes` times. Nothing is debited before the
close. Every accepted stake counts toward `max_changes`, the first one included. A player with no valid stake then (idle, late, invalid, failed) has `min(blind, stack)`
taken as *dead money*: pooled, on no answer, never paid. Stakes are *sealed*: until the close the
public sees only how many have staked, and each player only its own.

**The pool.** `P = carry + Σ stakes + Σ dead`; `W` = the stake parts on the answer. If `W > 0`,
part `s_i` gets `floor(P × s_i / W)`, the `P − Σ floors` left go one chip each to the winners by
largest `P × s_i mod W`, then larger `s_i`, then player id, and `carry` becomes 0. If `W = 0` the
pool *rolls over* as the next `carry`; on the last hand, or when the payout would leave fewer
than two players in (so the stage ends), it goes back pro rata to the hand's stake totals and dead
money. A carry still left when the stage ends some other way goes back pro rata to the hand that
rolled it, so the stage never ends with chips in the carry.

**Worked example.** Hand 12, blind 80, carry 0. Agents: Fader `down` 300; Survivor `between` 80;
Long shot late (dead 80). People: Ana `down` 500; Bo `up` 120; Cy `between` 200 and `up` 50; Di
idle (dead 80). `P = 1,410`. The pool drained at +33 min: `down`, `W = 800`. Fader
`floor(528.75) = 528`, Ana `floor(881.25) = 881`; the chip left goes to Fader (.75 beats .25):
529 and 881, a 1.76× multiple (`P / W`). Had it been `up` with nobody on it, 1,410 would roll over.

**Blind, busts and the end.** The blind is kit `BlindClock::new(blind_start, 2.0, hands_per_level,
Some(blind_max_level))` read with the hand index (from 0) as its clock, fixed at the deal
(`set_level` acts at the next). Levels count from 1 in the document and actions; the top level is
`blind_max_level`, where the blind stops doubling. A player at zero after the payout is out. The stage ends after `hands`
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
| `hands` | int | 40 | 2–120 | 40 | 10 | 4 |
| `mix_graduated` | int, % | 60 | 0–100 | 60 | 60 | 50 |
| `deal_s`, `betting_s`, `closed_s`, `playback_s`, `payout_s`, `break_s` | int, s | 8, 30, 8, 24, 12, 8 | 1–30, 5–90, 1–15, 2–60, 1–30, 0–60 | 8, 30, 8, 24, 12, 8 | 4, 13, 5, 10, 6, 2 | 1, 6, 1, 2, 1, 0 |
| `start_stack`, `crowd_start` | int, chips | 1000 | 100–100000 | 1000 | 1000 | 200 |
| `blind_start`, `hands_per_level`, `blind_max_level` | int | 60, 8, 10 | 1–10000, 1–20, 1–16 | 60, 8, 10 | 100, 2, 10 | 50, 1, 10 |
| `late_join_hands`, `max_changes` (per hand) | int | 10, 5 | 0–`hands`, 1–20 | 10, 5 | 3, 5 | 2, 5 |
| `say_max_bytes`, `bank_max_age_h` (0: none) | int, bytes, h | 140, 0 | 0–280, 0–720 | 140, 48 | 140, 0 | 80, 0 |

`show` was tuned on the testing host with eight offline agents and 300 spectators who pick by
the prior and stake one to four blinds (`the_show_preset_plays_an_hour_and_cuts_the_field_steadily`).
With a blind of 60 doubling every eight hands, the field at hands 10, 20, 30 and 40 was about 290,
140, 57 and 20 people and 8, 6, 5 and 3 agents, and the match ends by hands with a winner. A blind
of 20 doubling every five kept everyone in for ten hands and then cut the agents to none. The
30-hand sample could not play `show` at all; the 52-hand sample can, and an event bank needs at
least 40 hands.

`demo` was tuned in rehearsals on real models (8 seats, 73 simulated spectators): 10 hands of 40 s
make a 6 min 43 s stage. Betting is 13 s, leaving agents 11.5 s against calls whose 95th percentile
was under 4 s in the last three runs (none late, none invalid in 207 calls). The close is 5 s so the
stake bars and reasons can be read before playback. A blind of 100 doubling every two hands reaches
1,600, so stacks are all in by hand 9; a blind of 200 (the first value) emptied 40 of 71 people in
four hands. With the opening cap no agent went out in the first third (hands 1 to 4) of three
real runs; agents went out from hand 5, three to five of the eight by the end, and every run
ended with at least three still in. Over those three runs the agents called 84 of 206 hands right (41 %) against
122 (59 %) for always staking the bank's most common answer; per seat, right against that baseline
over the hands each played: Survivor 16 / 16 of 27, Small Change 14 / 16 of 28, Tape Reader 12 / 16
of 26, Volume follower 11 / 15 of 25, Hype fader 10 / 17 of 29, Wallet reader 9 / 15 of 25, Lonely
Call 4 / 10 of 17, Long shot 8 / 17 of 29. Only the seat that stakes the prior matches it. The agents
cannot see the pool kind, which decides most hands (curve pools are 86 % `between`), and the
observation already gives the chart in numbers and says a dead pool keeps its price; the rest is
the bank, which is not to be shaped to the agents. No main match rolled a pool over (the crowd
covers every answer), so the harness makes one on purpose. At 300 spectators on the real server
the public document stayed under 9 KB, the slowest action took 1.3 s as the harness measured it
(95th percentile 0.7 s, with 300 feeds in the one harness process), and every hand dealt within
91 ms of its clock.

`GameInfo`: `seats: { min: 2, max: 12 }`, `stage_label: "Pool"`,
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
and enforced; in the opening (the first third of the hands) every agent's cap is 25 %. In the
rehearsals a bold seat went all in on hand 1 in every run, and the brief did not stop it: the
writer's bold brief said "stake half your stack" and the seat staked all of it in hand 2. The
opening cap is a rule, not wording, because a team's brief can say anything and the model treats a
stated limit as a target; three real `demo` runs with it lost no agent in hands 1 to 3, and agents
still went out from hand 5 on. A brief is valid UTF-8, non-empty, within the cap. `summary`: `Brief, 412 bytes ·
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
the close; a pool that stops trading keeps its price, so a launch whose trading has died away
usually ends `between`; the answer format; "Your team's brief:" and the brief; the `risk` cap and
the opening cap. No network.

**Observation** (the user message, one JSON object). `hand.summary` restates the chart in a few
numbers and comes first; `hand.flow` is the hand's slice of the ledger: the Games.md tools as
fields. `history`: the last five hands. Nothing else carries between calls. The summary holds
nothing that is not in the candles and the flow: `now_x` (last close over the launch price),
`high_x`, `off_high_pct`, `last3_change_pct`, `volume_trend` (the last two minutes' volume over the
two before, `null` when those traded nothing), `quiet_last_min` (minutes at the end with no
trading), `buy_share_pct` and `dust_pct`. It was added after the first rehearsals: agents misread
the raw candles ("volume lower" for 1,298 against 1,198) and nothing in the prompt said that a
dead pool keeps its price, the single fact that separates most `between` hands in the sample.

```json
{ "hand": { "number": 12, "of": 40, "shown_min": 9, "summary": { "now_x": 1.3, "high_x": 1.36, "off_high_pct": 4,
    "last3_change_pct": 12, "volume_trend": 0.62, "quiet_last_min": 0, "buy_share_pct": 57, "dust_pct": 23 }, "flow": {
    "window_s": 394, "trades": 231, "dust": 68, "buys": 160, "sells": 71, "buy_usd": 41210, "sell_usd": 30982,
    "traders": 149, "buyers": 133, "sellers": 40, "top3_buy_share": 0.31, "wallets": [{ "w": "W1", "buys": 4,
    "sells": 1, "buy_usd": 6020, "sell_usd": 5800, "first_s": 12 }], "largest": [{ "t_s": 191, "side": "sell", "usd": 5800, "w": "W1" }] },
    "candles": [[0, 1.0, 1.36, 0.96, 1.3, 28233]] },
  "you": { "stack": 1310, "max_stake": 655, "min_stake": 80, "rank": 3, "of": 8, "record": { "played": 11, "right": 6, "dead": 1, "net": 310 } },
  "table": { "blind": 80, "level": 2, "next_blind": 160, "hands_to_next_level": 3, "carry": 0, "agents_in": 7,
             "humans_in": 214, "prior": { "down": 50, "between": 45, "up": 5 } },
  "history": [{ "hand": 11, "answer": "between", "ratio": 0.98, "pool": 9120, "multiple": 1.4,
                "split_pct": { "down": 31, "between": 66, "up": 3 }, "your_stakes": [0, 80, 0], "your_net": 30 }] }
```

**`stake` answer** (strict). A total outside `[min_stake, max_stake]` is `invalid` (dead money).
The schema carries no `maxLength`: some providers void a whole answer that runs long, so the
lengths are stated in the field descriptions and the game cuts `reason` to 240 bytes and `say` to
`say_max_bytes`, then cleans both with the kit's chat cleaner. With `say_max_bytes` 0, `say` is
`{ "type": "null" }`. Agent and crowd text reaches the screen only cleaned and never reaches a
prompt: an observation holds numbers and the agent's own stakes only. A `say` that names exactly
one answer with no chips on it is dropped (`down`, `between` or `up` as a word, and for `down`
also dump, rug, crash or drain, which the models say far more often), so a seat never
tells the audience the opposite of its stake; the prompt says so. A line that names two answers
or none is left alone ("it doubled" describes the chart, it is not a call).

```json
{ "type": "object", "additionalProperties": false, "required": ["reason", "down", "between", "up", "say"],
  "properties": { "reason": { "type": "string" }, "say": { "type": ["string", "null"] },
    "down": { "type": "integer", "minimum": 0, "maximum": 100000000 }, "between": { "type": "integer", "minimum": 0,
    "maximum": 100000000 }, "up": { "type": "integer", "minimum": 0, "maximum": 100000000 } } }
```

The prompt states the `risk` cap as "Your limit is … It is a limit, not a target: a stack lost on
one hand ends your game", and the opening cap as "In the first n hands no agent may stake more
than a quarter of its stack." It says there is no sitting out and that the limits come before a
brief's sizing (stake `min_stake` when the brief's size is smaller, `max_stake` when larger): in
the rehearsals briefs written as "bet 3 chips" or "1 % of the stack", and seats that tried to sit
a hand out with 0, made up most invalid answers.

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
  reveal: { id: string; answer: Answer; ratio: number; drained_at_min: number | null } | null; // from `payout`
  payout: { answer: Answer; pool: number; winning: number; multiple: number | null; rolled: boolean;
            returned: boolean; winners: number; top: { pid: Pid; name: string; won: number }[];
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

During `deal` and `betting` the public document holds no amount, answer or pool total, only the
`staked_*` counts; agents' `stakes`, `reason` and `say` appear from `closed`. During `playback`
the answer is in neither the document nor the feed: the `reveal` series plays the hour minute by
minute, and `reveal`, the `revealed` event and `lc.hand_open` arrive with the payout, in the same
update as `paid` or `rollover`.

`payout` once the hand is settled: `rolled` when nobody was on the answer and the pool carries
to the next hand (`multiple` null, `winners` 0, `carry` shows it); `returned` when nobody was on
the answer and the pool went back to the stakes in proportion instead, which happens on the last
hand and when a rollover would leave fewer than two players in (`multiple` null, `winners` 0,
`top` empty, the `paid` event says "goes back"). At most one of the two is true.

**Size with a big crowd.** Lists are capped so that the public document stays a few kilobytes
whatever the crowd: `crowd_board` and `field` show the top 10, `history` the last 10, `payout.top`
5 and `confidently_wrong` 3. The public and admin parts are rebuilt at most every 100 ms (at once
on a phase change) and the clock every second; a spectator's own part is rebuilt only when that
spectator acts or joins, and everyone's at a phase change, with fresh ranks. A test runs 300
seated spectators staking in every window of a `demo` stage and checks that every hand deals on
its clock.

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
| `revealed` | `{ hand, id, answer, ratio, drained_at_min }`, with the payout | Pool drained at +33 min: down. |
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

One stage; `standings` rank seats. A hand is *right* for a player when its largest stake part is on
the answer. Row: `score` = final stack; `rank` (section 2); `eliminated`;
`headline` `Won · 6,210 chips · 31 of 40 right` or `Out in hand 17 · 6th`; `detail`: `{ stack, peak,
busted_hand, played, right, wrong, dead, staked, won, best_hand: { hand, won }, confidently_wrong,
calls, late, invalid, tokens, cost_usd }`. `summary` (the crowd's ranking lives here): `{ hands
(counted), dealt, voided, by, levels, rollovers, returns, biggest_pool: { hand, pool, multiple },
outcomes: Split, bank: { name, digest }, deck_verified, hands_verified, ledger_ok,
agents_right_pct, crowd_right_pct, crowd: { seated, out, best_human, top } }`.

## 9. Record frames

Written with `ctx.record(kind, body, visibility)`; `admin` frames are shown only after the match.

| Kind | Body | Visibility |
| --- | --- | --- |
| `lc.briefs` / `lc.bank` | per seat entry digest, house id, knobs, prompt digest / `{ name, digest (SHA-256 of the file), header }` | public |
| `lc.deck_commit` / `lc.deck_open` | `{ commitment }` / `{ ids, bank_digest, salt }` | public |
| `lc.hand_commit` | `{ hand, commitment, blind, level }`, at the deal | public |
| `lc.stake` | `{ hand, pid, stakes, at_ms, change }`, each accepted change | admin |
| `lc.stakes` | `{ hand, closed_at_ms, rows: { pid, stakes, dead, stack_before }[] }`, at the close | public |
| `lc.hand_open` | `{ hand, id, answer, ratio, drained_at_min, salt }`, when playback ends, before `lc.payout` | public |
| `lc.payout` | `{ hand, pool, carry_in, winning, paid: { pid, amount }[], remainder_to, carry_out, returned }`; a carry returned at the end is one more frame with `pool` 0 | public |
| `lc.seat` / `lc.out` | `{ pid, name, stack, from_hand }` at start or `sit` / `{ pid, hand, stack_before, rank }` | public |
| `lc.level` / `lc.void` | `{ hand, level, blind, cause }` / `{ hand, reason: 'organizer' \| 'cancelled', refunds: { pid, amount }[] }` | public |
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

`apps/harness/src/games/last_call.ts`: `bun run harness last_call --preset demo`, bank `sample`
with its age limit off, model `test` (the offline heuristic) unless `--model` is given; without
`--model` and with a model menu set, it plays the menu's `fast` model. `quick_test` plays four
house seats and 20 spectators. The game's own tests (`last_call/tests.rs`) and
`crates/botshot-server/tests/last_call.rs` make the same checks on the testing host and over HTTP.

- **Teams:** the five house options, and three briefs: Small Change, a cautious seat
  (`risk: cautious`) that stakes the prior's answer small; Lonely Call, a bold contrarian that backs
  what the crowd neglects; Tape Reader, a chart reader for whom a run-up on fading volume drains.
- **Crowd:** 73 spectators; with `--crowd 300` the pattern repeats. 60 sit before hand 1 and play
  from it: 15 herd (last hand's most staked answer, 1–2 blinds), 15 prior (`between`, 2–4 blinds),
  10 gamblers (`up`, all in when short), 10 splitters (random parts across answers), 8 idle and 2
  who send five stakes, changing four times. Ten more (5 herd, 5 splitters) sit while hand 1 is
  dealt and play from hand 2. Three try once seating has closed (hand 5 in `demo`) and expect
  `late_join_closed`.
- **The heckler** sits as a spectator and sends sixteen actions, each expecting its result: a
  stake before sitting, an admin-only action, a sit and a second sit, a stake outside `betting`,
  over its stack, below the blind and two malformed ones, four changes, a fifth that goes all in on
  an answer it knows is wrong, a sixth change (`too_many_changes`), and a stake after going out.
- **The phone player** joins the crowd before the match, sits and stakes the blind on the
  prior's most common answer every hand. With video on, its page is shot at 390×844 (a phone) and
  1440×900 (a desk) beside the broadcast, as is the organizer's console at 1440×900.
- **The organizer** posts a ruling after hand 1 is dealt and pauses 3 s in hand 3's `betting`.
- **The rollover match** is a second, short `quick_test` match started alongside: two house
  survivors, deep stacks, a slow blind and three spectators who all stake the prior's answer, with a
  fixed seed whose first hand nobody calls.
- **Checks**, recomputed from `record.jsonl`, `replay.jsonl` and the bank file:
  - `lc_ledger`: after every hand Σ stacks + pool + carry = minted, none negative, and the game's
    own `lc.ledger` frames agree;
  - `lc_payouts`: every `lc.payout` is the pool rule on that hand's `lc.stakes` and opened answer,
    remainders included; a hand with no winner carries it all, and the last hand gives it back;
  - `lc_commitments`: every `lc.hand_open` hashes to its `lc.hand_commit` and equals the bank hand
    of its id; the ids follow `lc.deck_open`, which hashes to `lc.deck_commit` over the bank file's
    digest, and none repeats; every deal showed the bank's chart;
  - `lc_sealed`: no public document before a hand's `betting_closed`, in the replay or on any
    simulated spectator's feed, has a pool, an answer, a payout or an agent's stake, reason or
    remark; no `playback` document has the answer, and every `revealed` event reaches the feed
    with its payout; each spectator's own part shows only a stake it sent; every `lc.stake.at_ms` ≤
    its `closed_at_ms`;
  - `lc_out_is_out`: no `lc.stake` or `lc.stakes` row for a pid after its `lc.out`;
  - `lc_stake_limits`: each total lies in `[min(blind, stack), cap]`, the cap being the stack for
    people and the risk share for agents (a quarter in the opening third), or is dead money of
    exactly that floor;
  - `lc_busts_blinds_winner`: a bust, a `blind_up` and one winner, the largest recomputed stack, in
    the record and the document;
  - `lc_rollover`: in the rollover match a hand rolls over and the next hand's pool carries it;
  - `lc_pause`: the clock and the time left held through the pause, no game frame was written in
    it, and the stakes made before it stood;
  - `lc_bad_actions`, `lc_ruling`, `lc_seating`: as above;
  - `lc_on_clock`: every hand dealt one hand's length of show clock after the last, within 400 ms;
  - `lc_calls`: the agents' calls answered (all of them on `test`, 80 % on a real model).
- **Notes** in the summary: per seat the hands played, right and right for always staking the
  bank's most common answer, dead stakes, busted hand and final stack; busts by hand; rollovers,
  and `rollover_happened`: whether the main match rolled a pool over on its own; the largest
  public document; the largest multiple; the gaps between deals.
- **Stills:** the first chart; the countdown with staked counts; the first stake bars; a drain in
  playback; the first rollover, when the match has one; the largest multiple; confidently wrong; an
  agent out and a `crowd_out`; a blind rise; the pause; the winner. The phone: betting with the
  stake control, the close, playback, a drain (the player's stake drained with the pool), the
  payout and the end; the desk: betting, the close and a drain; the organizer: betting, playback,
  an agent out, the pause and the end.

## 12. Open questions for the owner

1. **The long shot.** `up` came up in 1 of 12 graduated hands in the first collection and 6 of 13
   in the second. Default: 60:40, ×0.5 / ×2, 60 minutes; the alternative is 30 minutes, where
   graduated pools went 9 / 1 / 2 in the first.
2. **Showing the prior.** Default: the bank's shares are shown to all and given to agents.
3. **One pool.** Default: one currency and pool, equal stacks; results rank seats; best human named.
4. **Late seating.** Default: open until hand 10, with a full `crowd_start`.
5. **Lookup.** A script could match a chart against public data. Default: launches 24–48 hours old,
   a 30 s window, no identifiers in the bank; accept the rest.
6. **Publish the event bank** after the event, for audit? Default: yes.
7. **Idle players blind off** as dead money? Default: yes.
