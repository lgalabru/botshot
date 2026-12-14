# Paper Trail

**Status: built**: the rules (`crates/botshot-games/src/paper_trail/`), the house readers and their
training kit (`apps/harness/kit/paper_trail/`), the screens (`apps/web/src/lib/games/paper_trail/`) and
the harness scenario (`apps/harness/src/games/paper_trail.ts`). [Games.md](../../Games.md#6-paper-trail) format 6, a module game on [the platform
contract](../platform.md); its model files follow The Squeeze's page (`docs/games/the-squeeze.md`). Numbers are
starting values for rehearsal; keys, fields, kinds and event names are fixed.

## 1. The format

Six fictional companies trade as tokens on botshot's exchange; spectators trade them with play balances by
tapping, beside about a hundred simulated traders. Each round a committed lottery secretly makes a few traders
**insiders**; each picks a company from a shortlist of two and an **event** from a menu, which fixes the jump at
the **reveal**, and trades on it. Two to eight teams each enter a **reader**, an ONNX file that sees only the
**tape** (every order and fill, with trader codes) and its own 1 KB **case file**, which it rewrites every few
seconds and which holds its probability for every company and outcome; it scores on the probability put on the
true outcomes across the round. If the readers' pooled belief in an insider's event stays over a threshold, the
insider is **busted**: the story breaks and the round's profit goes to the **pot**.

| This version | Games.md | Why |
| --- | --- | --- |
| Weight class is the file's size in bytes (256 KiB default); readers run on CPU | VRAM cap | Owner decision: no GPUs |
| One stage: a warm-up, then rounds as phases | Six 10-minute rounds | Accounts, codes and case files carry; the warm-up makes the first draw fair |
| Six events: Games.md's four, leaked earnings split into beat and miss, plus a recall | Four events | Two events fall, so insiders short as well as buy |
| Each insider is dealt two companies, distinct across insiders, and picks one | Picks any company | One outcome per company; no insider learns where another is |
| A bust breaks the story: the event is published and the price jumps at once | Busted, forfeits profit | The readers' boards move prices through the bust, which Games.md intends |
| The tape holds the orders the game sends and every fill; makers' quotes are the book, not rows | "Every order and fill" | Makers requote every step: noise |
| Simulated traders backfill to `crowd_target` and can be drawn as insiders; commitments are record frames | "About 100 traders" | Owner decisions: any crowd, no chain |

## 2. Rules

**Companies**, in index order (the order of every array on this page), with warm-up opening prices: 0 `HALO`
Halden Optics 48.00, 1 `MRSH` Marsh Freight 72.00, 2 `KITE` Kitewing Air 100.00, 3 `PLUM` Plumtree Foods 125.00,
4 `VOLT` Voltaic Grid 160.00, 5 `ORCA` Orca Biosystems 240.00. **Outcomes** per company, index 0–6, with the
jump each fixes: 0 `none`; 1 `ipo_filing` IPO filing +15 %; 2 `product_launch` Product launch +10 %; 3
`earnings_beat` Leaked earnings: beat +8 %; 4 `earnings_miss` Leaked earnings: miss −12 %; 5 `merger` Merger (it
is the target) +20 %; 6 `recall` Product recall −15 %. Indexes 1–6 are the **menu**.

**Clock and markets.** `warmup` (round 0), then per round `trading` → `reveal` → `break`, then `over`; a show
runs 60 s plus 6 × (540 + 20 + 40) s, 61 min. The exchange steps every `step_ms`; a **tick** comes every
`call_ms` from each `warmup` and `trading` start (0 included). Each round `r` lists six perpetuals
`<TICKER>.<r>` on `botshot-exchange`: tick 0.01, lot 1, initial margin 0.5, maintenance and penalty 0 (keeper
off), taker fee `taker_fee_bps`, the default maker ladder at half depth, noise off, fair value
`FairRegime::calm()`; each round after the warm-up opens at the previous round's close. Each account is capped
at `floor(max_notional / open)` lots a market. When trading ends the markets `halt`; at the reveal each is
`settle`d at its close (warm-up markets at fair value), so every round starts flat and an account's equity
between rounds is its cash.

**Traders.** Every account the game opens gets a **trader code** drawn without repeats from 1–9999 by
`ctx.rng("codes")`, shown `#0412`, fixed for the match; maker accounts are code 0, `house`. A spectator gets
`start_balance` credits when the game first sees it in `ctx.spectators()`. **Backfill:** `crowd_target`
simulated accounts open at stage start; each round `max(backfill_min, crowd_target − real_active)` are active
(`real_active`: spectators who acted in the last 120 s), each reset to `start_balance` by a bank `transfer` or
`charge`. **The tape** is the game's log: an **order** row per order it submits (`trade`, `close`, backfill: all
immediate-or-cancel), each followed by a **fill** row per trade in its `OrderReport`, in submission order.

**The lottery**, at each round's start. **Eligible:** accounts with at least `eligible_trades` fills as taker in
the previous round (the warm-up, for round 1), not opted out, not an insider last round, sorted by code.
`ctx.rng("lottery/<r>")` gives a `seed` (`next_u64`); `Rng::new(seed, "draw")` draws slot 1 by `below(n)` over
the eligible **people** when `real_first` and there are any, each later slot by `below(n)` over all eligible not
yet drawn, up to `insiders` (`k` is the count drawn), then `shuffle`s the company indexes and deals pairs to
slots in order: the **shortlists**. A backfill insider's `style` is `careful` on `chance(0.5)`, else `obvious`.
`pt.lottery_commit` commits to `{ round, seed, eligible, insiders: [{ slot, trader, kind: 'person' | 'backfill',
shortlist, style }] }` before anyone is told; `pt.lottery_open` opens it at the reveal. The round's prior,
public at its start: `none` 1 − k/6, each event k/36.

**The choice.** A drawn spectator is told at once (private event `you_are_insider`) and has until `choose_s`
into trading to `choose` a company from its shortlist and an event; then an unchosen slot is filled by
`ctx.rng("auto/<r>/<slot>")` (company `below(2)`, event `1 + below(6)`), `by: "auto"`. Backfill insiders choose
so at `range(5, choose_s)` s. A choice is committed when made (`pt.choice_commit`) and opened at its bust or the
reveal (`pt.choice_open`). **Reveal:** per company, `close = round_to_tick(fair_end × (1 + jump))`, `fair_end`
the fair value at the last trading step, jump 0 for `none` and for a company whose story broke (its jump is in
fair value already); then settle, open every commitment, score, forfeit, pay the pot.

**Score.** A case file is read per company `c` from values `7c … 7c + 6`: `raw = max(0, x)`, `q = raw / Σraw`
(the prior when `Σraw = 0`), `q' = (1 − floor_mix) · q + floor_mix · prior`; before its first valid file a seat
reads zeros, the prior. At each trading tick, after the calls, each seat is **sampled**: `pts = Σ_c [ln
q'_c(o_c) − ln prior(o_c)]`, `o_c` the true outcome. `round_score = 100 × mean(pts)` over the round's samples;
`score` sums round scores. The prior scores 0, confident wrong files go below it, and an early right file beats
a late one. A company whose story broke is sampled at each seat's `q'` of the bust. Ranks: `score`, last round
score, fewer `late + invalid` calls, smaller file; then, within a group still tied, a seat whose file is a
copy of a house reader seated in the group (same digest) ranks below that house seat, so uploading a house
file never wins on seat order; the rest of the group is ordered by `ctx.rng("tiebreak")`. Either way the
order is posted as a `ruling` ("Tie on score: Skeptic wins the draw." or "Tie on score: Fixer plays the
house's own file, so it ranks below it.") and each tied row's `detail.tie` says `{ with, by: 'copy' |
'original' | 'draw' }`. The live board breaks a score tie the same way, copies below originals, then seat
order. Scores stay hidden
until each reveal: they would leak the truth.

**Pool and bust.** At each trading tick `pooled` is the mean `q'` per cell over the **pooled seats** (not
`dark`, not disqualified). An insider's cell is **over** from the first tick with `pooled ≥ bust_threshold`; a
tick below clears it; at a tick when it has been over at least `bust_hold_s`, the insider is **busted**:
`pt.choice_open` is written, event `busted` names company and event, `Jump { fraction: jump }` is scheduled on
that market for the next step, and the round's profit is forfeit. The insider's code is shown only at the
reveal. **Forfeit:** `max(0, cash after settlement − cash at round start)`, moved by `charge` to the `pot`
account. **Pot:** after settlement, split equally in hundredths among spectators an order of whose (a `trade` or a
`close`) filled this round and who were not insiders; the remainder stays. A refused tap earns no share,
so the pot cannot be farmed by tapping into an empty book.

**Worked example.** Show, six seats, `k` 3, a line of 0.50 for round numbers (the default is 0.14): prior `none`
.5, each event 1/12. Round 2: 61 eligible (38 people); slot 1, `#0412`, gets VOLT and ORCA, chooses ORCA `merger`
(+20 %) at 0:31 and buys 3 × 20 lots at 240.62 average (fee 14.44). At 5:00 Flow reader's ORCA row is `[.2, .1, .1,
.05, 0, .55, 0]`: `q'(merger) = .98 × .55 + .02/12 = .5407`, `ln .5407 − ln .0833 = +1.870`; KITE (no event) at
`none` .7 gives `q' = .696`, `+0.331`. Pooled ORCA·merger: .54, .61, .48, .70, .08 (Prior), .58 = .4989. It reads
.52 at 5:03 (over), .55 at 5:06, and at 5:09, over for 6 s ≥ 5, `#0412` is busted; ORCA's fair value jumps 241.10 →
289.32 at the next step and ends at 290.00, the close. Profit 60 × (290.00 − 240.62) − 14.44 = 2,948.36, forfeit:
37 active spectators get 79.68 each and 0.20 stays. ORCA's samples from 5:09 use the files of 5:09.

**Edge cases.** *Late, invalid or failed call:* the file before it stands; counted in `faults`. *Reader that
will not load at stage start:* `dark`, the prior all match, out of the pool, `model_fault`. *Pause:* nothing
steps or ticks; calls are synchronous, so none is in flight; timers run on the show clock. *Cancel*
(`Flow::Stop`): return at once, `voided`. *`end_round`:* trading ends after this step. *Disqualified seat:* out
of the pool, ranked last. *An insider who leaves:* its choice stands or is made for it. *Nobody eligible:* `k`
0, prior `none` 1. *`forfeit`:* as a bust's.

## 3. Settings

| Key | Kind | Default | Range | show | demo | quick_test |
| --- | --- | --- | --- | --- | --- | --- |
| `rounds` / `taker_fee_bps` | int | 6 / 10 | 1–12 / 0–50 | 6 / 10 | 3 / 10 | 2 / 10 |
| `warmup_s` / `trading_s` | int, s | 60 / 540 | 5–600 / 10–1800 | 60 / 540 | 30 / 120 | 5 / 20 |
| `choose_s` | int, s | 45 | 2–120, < `trading_s` / 2 | 45 | 20 | 4 |
| `reveal_s` / `break_s` | int, s | 20 / 40 | 2–60 / 0–300 | 20 / 40 | 10 / 10 | 3 / 2 |
| `step_ms` / `call_ms` | int, ms | 500 / 3000 | 100–2000 / 500–10000, a multiple of `step_ms` | 500 / 3000 | 500 / 2000 | 250 / 1000 |
| `deadline_ms` / `max_model_bytes` | int, ms per call / bytes | 100 / 262144 | 10–1000 / 16384–4194304 | 100 / 262144 | 100 / 262144 | 100 / 262144 |
| `insiders` / `real_first` | int / bool | 3 / true | 1–3 | 3 / true | 2 / true | 1 / true |
| `bust_threshold` / `floor_mix` | float | 0.14 / 0.02 | 0.1–0.95 / 0.001–0.2 | 0.14 / 0.02 | 0.12 / 0.02 | 0.14 / 0.02 |
| `crowd_target` / `backfill_min` | int | 100 / 10 | 0–300 | 100 / 10 | 100 / 10 | 30 / 10 |
| `bust_hold_s` / `backfill_gap_s` | int / float, s | 5 / 60 | 0–60 / 2–120 | 5 / 60 | 4 / 60 | 1 / 4 |
| `start_balance` / `max_notional` | int, credits | 10000 / 20000 | 1000–1000000 | 10000 / 20000 | 10000 / 20000 | 10000 / 20000 |
| `taps_per_10s` / `eligible_trades` | int | 6 / 3 | 1–50 / 0–50 | 6 / 3 | 6 / 2 | 10 / 0 |
| `seed` | text | empty | any | | | |

Demo 30 + 3 × 140 = 450 s; quick_test 5 + 2 × 25 = 55 s. `GameInfo`: seats 2–8, `stage_label` "Match", one
stage. Blockers: under two seats; a seat without a passed entry; no `Env.loader`.

## 4. The entry

```ts
EntrySpec = { text: null, options: [], rewrite_between_stages: false, public: false,   // digests public at once
  files: [{ slot: 'reader', label: 'Reader model', accept: '.onnx', required: true, max_bytes: max_model_bytes,
            help: 'ONNX reader/1: reads the tape, rewrites its 1 KB case file.' }] }
```

**Check**, on every change: at most `max_model_bytes` (`over_cap`); loads as `reader/1` (`not_a_model` with the
runner's message, or `bad_contract` naming the tensor); 300 qualification calls on fixed seeded inputs, each
under `deadline_ms / 5` (`slow`); the same input twice gives the same bytes (`not_pure`). `summary`: `Reader ·
182.4 KiB` or `House: Whale watcher`. House files: `crates/botshot-games/src/paper_trail/house/<id>.onnx` with a
`manifest.json` of bytes and digests, built in with `include_bytes!`.

| id | label | What it is |
| --- | --- | --- |
| `prior` | Prior | Zeros in the answer: always the prior. Scores 0; the baseline |
| `flow_reader` | Flow reader | Per company, decayed signed taker notional and the price move; a trained readout |
| `whale_watcher` | Whale watcher | Flow reader plus 16 hashed trader slots of net notional per company: a concentration feature |
| `hothead` | Hothead | Whale watcher's readout at temperature 0.7: early, confident, fooled by trails |
| `skeptic` | Skeptic | Flow reader at temperature 2, mixed half and half with the prior |

**The training kit** (harness builder): `apps/harness/kit/paper_trail/make_readers.py`, Python with `numpy` and
`onnx` only, pinned in a `requirements.txt` beside it, run from a virtual environment outside the repository
with `OPENBLAS_NUM_THREADS=1`; run twice it writes the same bytes, checked against `manifest.json`. With no
human data before the first event, it trains on the game's own backfill.
- **In:** `calls.bin` and `rounds.json` from `paper_trail_sim dump --seeds 1-200 --crowd 30 --out <dir>`, an
  example in `botshot-games`: stages with no seats, demo timings, every trader backfill on odd seeds and 30
  reacting spectators on even ones (a reader that never saw a crowd reads it as insiders); per call the exact
  `tape` and `context` of every chunk, and per round the outcomes and any bust.
- **Features**, the same arithmetic in numpy and the graph, kept in the notes. Per company: `flow_c ←
  0.99^since_last · flow_c + Σ_rows side · notional · [company = c]` (notes 48–53) and the same for gross
  notional (54–59), from which `lean = flow / (gross + 1)` and `|lean|`; `move` and `|move|` from `context`.
  Whale watcher and Hothead add slot `trader mod 16` net notional per company (notes 60–155), not decayed, so a
  bet keeps its size until the round ends; from it `conc_c = max_slot |net| / (Σ_slot |net| + 1)`, the largest
  long and short and their squares. `new_round` zeroes everything.
- **Readout:** logits `[6, 7] = F [6, f] · W [f, 7] + b`, one `W` for all companies; multinomial logistic
  regression in float64 on standardized features, L2 10⁻², 200 full-batch gradient steps of 0.5 from zeros,
  folded back to raw weights and cast to float32. The character's temperature `T` scales the departure from
  the prior, not the logits alone: `softmax(logits / T + (1 − 1/T) · ln prior)`, so a cooled reader is never
  worse than the prior by being flatter than it; Skeptic then mixes half and half with the prior. Into 0–41.
  **Graph:** opset 13, IR 7, standard operators only. Sizes: Prior 1,247 bytes, Flow reader 3,602, Whale
  watcher 5,247, Hothead 5,707, Skeptic 4,196.
- **Sweep:** `paper_trail_sim sweep --readers <dir> --seeds 1-50` seats the readers on backfill rounds and prints
  mean round score, bust rate and false alarms per reader; `--crowd 30` adds the harness scenario's 30
  spectators (section 11, the same rules), `--field houses|scenario|eight` picks the seats (default
  `scenario`: the five and Fixer, a team with Flow reader's file), `--preset show` the timings. Per seed it
  writes to stderr who won, busts and getaways, and per round busted / got away / false alarms and whether the
  board was still open before the last round. It must show `prior` at exactly 0, every reader above it,
  careful insiders busted far less than obvious ones, and in at least 19 of 20 demo matches a bust and an
  insider who got away; if not, backfill styles, the readers or `bust_threshold` are retuned, never the
  contract.

  The house readers, no crowd (`--field houses --set bust_threshold=0.14`, demo, seeds 1–50):

  | Reader | Mean round score | Sd | False alarms per round | Busts joined | Wins |
  | --- | ---: | ---: | ---: | ---: | ---: |
  | Prior | 0.0 | 0.0 | 0.00 | 0 | 4 |
  | Flow reader | 47.2 | 79.0 | 3.53 | 50 | 3 |
  | Whale watcher | 89.0 | 111.1 | 3.83 | 101 | 12 |
  | Hothead | 94.3 | 143.6 | 7.14 | 102 | 31 |
  | Skeptic | 19.6 | 21.3 | 0.16 | 0 | 0 |

  300 insiders, 102 busted (34 %): careful 5 of 132 (4 %), obvious 97 of 168 (58 %); 45 of 50 matches with a
  bust and a getaway. A false alarm is a reader's `q'` on an event that is not happening rising through the
  threshold.

  The harness room (`--crowd 30`, demo, the scenario's six seats, line 0.12), seeds 1–20:

  | Reader | Mean round score | Sd | False alarms per round | Busts joined | Wins |
  | --- | ---: | ---: | ---: | ---: | ---: |
  | Prior | 0.0 | 0.0 | 0.00 | 0 | 0 |
  | Flow reader | 20.4 | 75.1 | 13.63 | 33 | 2 |
  | Whale watcher | 63.5 | 101.8 | 14.83 | 55 | 11 |
  | Hothead | 48.9 | 131.4 | 20.70 | 55 | 5 |
  | Skeptic | 16.8 | 18.7 | 1.00 | 0 | 2 |
  | Fixer | 20.4 | 75.1 | 13.63 | 33 | 0 |

  120 insiders, 57 busted (48 %): careful backfill 2 of 21, obvious backfill 17 of 25, careful people 5 of 31,
  obvious people 33 of 43; 20 of 20 matches with a bust and a getaway. Seeds 21–100: 80 of 80; wins Whale
  watcher 39, Hothead 20, Skeptic 14, Flow reader 6, Prior 1; 216 of 480 busted (45 %), careful people 17 %,
  obvious people 75 %. Fixer scores exactly what Flow reader does and never wins: the tie rule puts a copy
  below its house. Before the readers were refitted on this room (Hothead at 0.5, line 0.14) seeds 1–20 gave 12
  of 20 matches with both, all misses for want of a bust.

  The crowd in that room, per company and round on the cell acted on (seeds 21–100): random tapping −37.6
  (−498 over a match, about 5 % of the stake); following +390 on the true cell and +407 on another event the
  same way, −105 on a false trail and −1,013 on an event the other way; fading −422 on the true cell, −90 on a
  false trail, +662 on an event the other way. Fading does no better than random on a false trail: a trail
  never jumps, so there is nothing to win on either side of it, only fees and spread. Insiders' round profit
  and what they kept: careful people +1,377 made, +1,138 kept; obvious people +1,968 made, +376 kept; careful
  backfill +685 / +646; obvious backfill +1,582 / +545.

  **Do followers move prices?** No, not measurably. After a line is crossed with no bust the price's premium
  over fair value moves −0.005 % (sd 0.124, 1,742 crossings) in the event's way over the next 15 s. Makers
  quote around fair value and refill each step, so a follower's buying is absorbed. Stronger followers were
  tried (every 3 s, 2.5 × size, a 0.12 trigger): the premium rose to at most 0.17 %, the readers were fooled
  more often (Skeptic and Prior won more) and busts did not rise, so the followers were left as they are. The
  readers' boards move prices through the bust: a broken story jumps at once.

  `--preset show --crowd 30`, seeds 1–10: busts, getaways and false alarms in every stretch of the six rounds
  (busts in 48 of 60 rounds, getaways in 50, false alarms in all 60); the board still open before the last round
  in 9 of 10 (the leader's margin under the spread of last-round scores); 89 of 180 insiders busted; wins Flow
  reader 5, Skeptic 3, Whale watcher 1, Hothead 1. Without a crowd (`--field houses`) the board is open in 7 of
  10.

  A room of 300 (`--crowd 300`, demo, seeds 1–10) still busts a third of insiders (20 of 60, a bust and a
  getaway in 10 of 10), but every house reader scores below the prior (Flow reader −163, Whale watcher −110,
  Hothead −178, Skeptic −1.1) and the prior wins 6 of 10: the readers were fitted on a room of 30, and 300
  tappers drown Whale watcher's 16 trader slots. Readers for a big room need training data from one.

## 5. The model loop

**Contract `reader/1`**, all float32: inputs `tape` `[1, 128, 16]`, `context` `[1, 16]`, `case_file` `[1, 256]`;
output `case_file_out` `[1, 256]`; no `state`: the host keeps nothing for a reader but the 256 values (1,024
bytes) it last returned. Named addition: `botshot-proto` gains `reader.rs` (`READER_LAYOUT_VERSION = 1`, the
tables below); the kit's `Loader` gains `load_reader(bytes, deadline) -> Box<dyn Reader>` and `qualify_reader`,
`Reader::read(tape, context, file) -> Result<[f32; 256], PolicyError>`, which `botshot-runner` implements beside
its Trader with the same file rules and refusals.

**A tick**, seats in an order rotating by one each tick: the **slice** is the rows timed after the previous tick
up to this one, oldest first, cut into **chunks** of 128; one call per chunk, each handed the file the call
before returned. At most 4 chunks: past 512 rows the oldest are dropped and counted in `dropped`. A tick with no
rows still makes one call. Calls are synchronous, through `ctx.loader()`, each with `deadline_ms`.

**`tape` row**, unused rows all zero: 0 `present` 1; 1 `kind` 0 order, 1 fill; 2 `company` 0–5; 3 `side` +1 buy,
−1 sell (a fill: the taker's); 4 `price` 100 × (price / round open − 1), an order's limit; 5 `notional` size ×
price / 10,000; 6 `ago` seconds from the row to the tick; 7 `trader` the order's account or the fill's taker,
its code (0 house); 8 `counter` the fill's maker code, −1 for an order; 9 `filled` an order's share filled at
once, 1 for a fill; 10 `elapsed` the row's time as a share of its phase; 11–15 0. **`context`:** 0 `round` (0 in
warm-up); 1 `rounds`; 2 `time_left`, the share of the phase left; 3 `since_last`, seconds since the previous
tick; 4 `rows` in this chunk; 5 `dropped`; 6 `chunk` from 0; 7 `chunks`; 8 `insiders` (`k`, 0 in warm-up); 9
`new_round`, 1 on a phase's first call; 10–15 `move`, per company 100 × (last fill price / open − 1), 0 with no
fill. **`case_file`:** 0–41 the **answer**, index `7c + o`; 42–47 reserved (kept, ignored); 48–255 **notes**,
free. A value not finite makes the call `invalid`. Nothing else reaches a reader: no pooled map, no bust, no
other file.

## 6. Actions

| Type | Who | Fields | Result | Errors |
| --- | --- | --- | --- | --- |
| `trade` | spectator | `company` (ticker), `side`, `size` ∈ {5, 20, 50} lots | `{ order_id, filled, avg_price, position, cash, equity }` | `market_closed`, `unknown_company`, `bad_size`, `over_cap`, `insufficient`, `no_liquidity`, `rate_limited` |
| `close` | spectator | `company` | as `trade` | `market_closed`, `unknown_company`, `flat`, `no_liquidity`, `rate_limited` |
| `choose` | spectator | `company`, `event` | `{ round, company, event, jump_pct, commitment }` | `not_insider`, `already_chosen`, `choose_closed` (also once the choice was made for it), `not_on_shortlist`, `unknown_event` |
| `opt_out` | spectator | `out` (bool) | `{ eligible_next }` | none |
| `ruling` | organizer | `text`, `seat_id?` | `{ event_id }` | `bad_text` |
| `end_round` | organizer | none | `{ round, at_ms }` | `not_trading` |
| `forfeit` | organizer | `trader` (code), `reason` | `{ round, trader }` | `unknown_trader`, `not_trading` |
| `disqualify` | organizer | `seat_id`, `reason` | `{ seat_id }` | `unknown_seat`, `seat_out` |

A `trade` is an immediate-or-cancel limit 1 % through the touch; `close` sends the opposite of the position the
same way; `taps_per_10s` counts both (`rate_limited` with `retry_in_ms`). Seats have no actions. Errors use the
host's general codes and a message that starts with the error name. **Backfill.** Each step each active account
orders with probability `step_ms / (1000 × backfill_gap_s)`, size 5, 20 or 50 (weights .6, .3, .1), 0.5 %
through the touch, by a character fixed at stage start by `ctx.rng("backfill")`: `noise` .55, random company and
side; `momentum` .20, the largest 30 s move, with it; `follower` .20, the pooled cell above 0.15 with the highest
belief, in its event's direction, once every 20 s on average (else noise): the crowd reacting to the board (the
makers absorb it: section 4);
`trail` .05, a decoy company and side each round, traded like a careful insider on a decoy event of that side:
false trails. A backfill **insider** trades its company in its event's direction until the mark has moved half
the jump, sized to the news: its bet is `min(|jump| / 0.20, 1)` of its cap. `careful` orders once every 10 s on
average, sizes 5 and 20, 40 % of orders noise elsewhere, to 60 % of that bet; `obvious` once every 3 s, size
50, to all of it. The insiders' pace is fixed in seconds, not tied to `backfill_gap_s`, so a quieter crowd makes
them stand out. All hold to the reveal. Draws: `ctx.rng("bf/<r>")`.

## 7. The live document

Credits are numbers with two decimals. `Heat` is `[company][outcome]` of `q'`, three decimals.

```ts
type Phase = 'warmup' | 'trading' | 'reveal' | 'break' | 'over';
type Outcome = 'none' | 'ipo_filing' | 'product_launch' | 'earnings_beat' | 'earnings_miss' | 'merger' | 'recall';
type Heat = number[][];
interface PtPublic {
  clock: { phase: Phase; label: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
  board: { seat_id: string; rank: number; value: number; label: string; delta?: number;
           status: 'in' | 'out' | 'winner' }[];            // value = score at the last reveal; delta = that round
  round: number; rounds: number; prior: [number, number];  // [none, each event]
  menu: { event: Outcome; label: string; jump_pct: number }[];
  companies: { ticker: string; name: string; price: number; open: number; change_pct: number; volume: number;
               story: { event: Outcome; jump_pct: number; at_ms: number } | null }[];   // broken by a bust
  insiders: { count: number; chosen: number; busted: number }; threshold: number; hold_ms: number;
  sizes: number[];                                         // the lot sizes a tap may send: 5, 20, 50
  pooled: Heat; hot: { company: number; outcome: number; pooled: number; over_ms: number }[];   // cells ≥ threshold
  seats: { seat_id: string; name: string; entry: string; digest: string; bytes: number; heat: Heat; file: string;
           status: 'ok' | 'late' | 'invalid' | 'failed' | 'dark' | 'out'; faults: { late: number; invalid: number; failed: number };
           score: number; round_scores: number[] }[];       // file: base64 of the 1,024 bytes
  tape: { id: number; at_ms: number; kind: 'order' | 'fill'; company: number; side: 'buy' | 'sell'; price: number;
          size: number; trader: string; counter: string | null; filled: number | null }[];   // newest last, 40
  crowd: { real: number; real_active: number; backfill: number; pot: number;
           people: { rank: number; name: string; equity: number; profit: number }[] };   // top 10
  reveal: { round: number; outcomes: Outcome[]; jumps: number[]; fair_end: number[]; closes: number[];
            insiders: { slot: number; trader: string; kind: 'person' | 'backfill'; company: number; event: Outcome;
                        by: 'person' | 'auto' | 'backfill'; profit: number; busted: boolean; forfeit: number }[];
            scores: Record<string, number>; pot_paid: { each: number; to: number } } | null }   // reveal, break, and the last round's once over
interface PtSpectatorMine {
  spectator_id: string; name: string; trader: string; cash: number; equity: number; profit: number; rank: number;
  positions: { company: number; size: number; avg_price: number; pnl: number }[]; max_lots: number[];
  taps_left: number; eligible_next: boolean; opted_out: boolean; insider_rounds: number[];
  insider: { round: number; slot: number; shortlist: [number, number]; choose_ends_in_ms: number | null;
             choice: { company: number; event: Outcome; jump_pct: number; by: 'person' | 'auto'; commitment: string } | null;
             danger: { pooled: number; threshold: number; over_ms: number; bust_in_ms: number | null;
                       by_seat: Record<string, number> } | null;
             round_pnl: number; at_risk: number; busted: boolean; forfeit: number | null } | null }
interface PtSeatMine { seat_id: string; timing: { calls: number; max_micros: number; mean_micros: number };
  last: { tick: number; chunks: number; rows: number; dropped: number; status: string; micros: number } }
interface PtAdmin { fair: number[]; backfill: { active: number; by_character: Record<string, number> };
  lottery: { round: number; eligible: number; real_eligible: number; seed: string; insiders: { slot: number; trader: string;
             spectator_id: string | null; style: string | null; shortlist: [number, number]; choice: Json | null;
             pooled: number; over_ms: number }[] };
  ledger: { cash_sum: number; positions_net: number[]; pot: number; fees: number; ok: boolean };
  origins: { distinct: number; max_accounts: number } }
```

`at_risk` is the round profit at the mark, at least 0; `danger.by_seat` is each pooled seat's `q'` on the
insider's cell. **Series:** `prices` `[at_ms, p0 … p5]` and `flow` `[at_ms, orders, fills, real_orders]` each
tick; `scores` `[at_ms, round, s_0 … s_n]` in `seats` order, each reveal; `pot` `[at_ms, pot]` on change.

| Event kind | `data` | Example `text` |
| --- | --- | --- |
| `stage_started` | `{ seats, rounds, companies }` | Six readers, six companies, six rounds. |
| `round_started` | `{ round, insiders, prior, real, backfill, commitment }` | Round 2: three insiders drawn. |
| `you_are_insider` (private) | `{ round, slot, shortlist, choose_ends_in_ms }` | You are an insider. Pick VOLT or ORCA. |
| `insider_chosen` | `{ round, slot, commitment, by }` | An insider has chosen: 2 of 3. |
| `line_crossed` / `line_cleared` | `{ company, outcome, pooled }` / `+ over_ms` | The room is over the line on ORCA · Merger. / It falls back after 4.2 s. |
| `busted` | `{ round, slot, company, event, jump_pct, pooled }` | BUSTED: ORCA · Merger. The story breaks: +20 %. |
| `trade_rejected` (private) | `{ reason, max_lots?, retry_in_ms? }` | Over your cap in ORCA: at most 83 lots. |
| `reveal` | `{ round, outcomes, closes }` | Round 2: HALO launch +10 %, ORCA merger, MRSH recall −15 %. |
| `round_scored` | `{ round, scores, best }` | Whale watcher reads round 2 best: +214. |
| `pot_paid` | `{ round, pot, each, to }` | 2,948.36 forfeited: 79.68 to each of 37 traders. |
| `model_fault` | `{ seat_id, detail }` | Team Ledger's reader failed to load: it reads the prior. |
| `eliminated` | `{ seat_id, cause: 'disqualified' }` | Team Ledger is disqualified. |
| `ruling` | `{ seat_id?, text }` | Tie on score: Skeptic wins the draw. |
| `stage_ended` | `{ winner, score, people_winner }` | Whale watcher wins with 1,040. Top trader: tidepool. |

## 8. Results

`standings` are the readers' ranks. Row: `score`; `headline` `Won · 1,040 · 182 KiB` or `4th · 310`; `detail`:
`{ score, round_scores, bytes, digest, calls, late, invalid, failed, busts_joined, lead_s, tie }` (`busts_joined`:
busts while its `q'` on the cell was over the threshold; `tie` as in section 2, null without a tie). `summary`: `{ rounds, insiders: { total, people,
backfill, auto, busted }, pot: { forfeited, paid }, people: [{ rank, name, trader, profit, rounds_traded,
insider_rounds, busted }], audit }`. People rank by final cash, then rounds traded, then earlier join.

## 9. Record frames

| Kind | Body | Visibility |
| --- | --- | --- |
| `pt.entries` | per seat: entry digest, house id, bytes, layout `"reader/1"`, qualification; before the warm-up | public |
| `pt.round` | `{ round, markets, opens, prior, k, real_active, backfill_active }` | public |
| `pt.lottery_commit` / `pt.lottery_open` | Kit `Commitment` over the draw (section 2); its opening at the reveal | public |
| `pt.choice_commit` / `pt.choice_open` | `{ round, slot, at_ms, by, commitment }`; `{ round, slot, company, event, salt }` | public |
| `pt.tape` | per tick `{ tick, at_ms, rows }`, a row `[id, at_ms, kind, company, side, price, size, trader, counter, filled]`; at a phase's end `{ tick, at_ms, rows, tail: true }` with the rows after its last tick, which no reader sees | public |
| `pt.call` | per tick per seat: `[{ chunk, input_sha256, output_sha256, status, micros }]`; inputs hashed as `tape ‖ context ‖ case_file` bytes | public |
| `pt.case` | per tick `{ tick, files: { seat_id: base64 } }`, the files after the tick's calls (about 12 MB for an eight-seat show) | public |
| `pt.bust` | `{ round, slot, company, event, ticks: [[at_ms, pooled]], forfeit }` | public |
| `pt.reveal` | `{ round, fair_end, jumps, closes, settlements, forfeits, pot: { paid, each, to, left } }` | public |
| `pt.score` | per round `{ round, samples, seats: { seat_id: { score, per_company } } }` | public |
| `pt.opt` / `pt.people` / `pt.audit` | `{ trader, out, at_ms }`; at the end per spectator `{ trader, name, cash, rounds_traded, insider_rounds }`; section 11 | public |
| `pt.origins` / `pt.checks` | per spectator `{ spectator_id, trader, origin }`; per tick cash sum, positions per market, pot, fees | admin |

**Conservation**, every step: exchange cash, bank included, sums to 0 and each market's positions net to 0.

## 10. The screen

```
+------------------------------------------------------------------------------------------------+
| PAPER TRAIL  ROUND 2/6  REVEAL IN 3:48   3 INSIDERS · 3 CHOSEN · 1 BUSTED   POT 0              |
+-------------------------------------------------+---------------------------+------------------+
| THE ROOM          none ipo lau bea mis mer rec  | HALO  49.20  +2.1% ╱╲╱╱   | TAPE             |
|  HALO  ████ ░   ▒   ░   ·   ·   ·               | MRSH  71.40  −0.8% ╲╱╲    | 5:11 #0412 B 20  |
|  MRSH  ██   ·   ·   ·   ▒   ·   ▓     LINE 0.50 | KITE 100.90  +0.9% ╱╱╲    |   ORCA 240.66    |
|  KITE  ████ ·   ·   ·   ·   ·   ·               | PLUM 124.10  −0.7% ╲╲╱    | 5:11 #2207 S 5   |
|  PLUM  ███  ·   ▒   ·   ·   ·   ·               | VOLT 161.30  +0.8% ╱╲╱    |   HALO 49.18     |
|  VOLT  ████ ·   ·   ·   ·   ·   ·               | ORCA 241.10  +0.5% ╱╱╱    |   fill · house   |
|  ORCA  ▒    ·   ·   ·   ·   ███ ·  0.52 ⚠ 2.1 s |                           |                  |
+-------------------------------------------------+---------------------------+------------------+
| READERS [Whale ▦] [Flow ▦] [Hothead ▦] [Skeptic ▦] [Prior ▦] [Ledger ▦]  each: map, top, score |
| TOP TRADERS  1 tidepool +1,204  2 quill +880 …   CROWD 38 people + 62 simulated   flow ▁▃▅▇▅   |
+------------------------------------------------------------------------------------------------+
```

The spectator view at 1600×900. **The room** is the pooled map, cells shaded by probability; a cell over the
threshold glows red with its hold timer; a company whose story broke is struck through with it. Nothing public
marks a cell true before its story breaks. **Banners:** round start ("THREE INSIDERS DRAWN. NOBODY KNOWS WHO.");
a line crossed; **BUSTED** (company, event, jump, the pooled bar filling past the line, the price jumping); a
false alarm; **the reveal**, a company at a time (the true cell lights on every map, the price jumps to its
close, the insider's code and profit appear, the board animates to the new scores); the pot paid; the winner and
the top trader. **The trading screen** (a phone): six token cards with price, move, position, P&L, **Buy** /
**Sell** in 5 · 20 · 50 and **Close**; the room in miniature; cash, equity, rank, taps left. **The insider's
screen** takes its top until the reveal: first the picker, then the secret and the danger.

```
+------------------------------------------+   +------------------------------------------+
| ███ YOU ARE AN INSIDER · ROUND 2 ███     |   | SECRET: ORCA · Merger · +20 % at reveal  |
| Pick one: [VOLT] [ORCA]       0:14 left  |   | THE ROOM ON YOU  ▓▓▓▓▓▓▓▓░░ 0.48 / 0.50  |
| IPO +15  Launch +10  Beat +8  Miss −12   |   | Whale .61  Flow .54  Hot .70  Skep .48   |
| Merger +20  Recall −15                   |   | ⚠ OVER THE LINE: BUSTED IN 2.9 s         |
+------------------------------------------+   +------------------------------------------+
```

The danger bar is amber above 70 % of the threshold, red over it, with the hold countdown and profit at risk.
The player's view adds its file as a strip, its last call and timing; the organizer's, the admin part and
buttons for `ruling`, `end_round`, `forfeit` and `disqualify`.

## 11. The harness scenario and the audit

**The audit** (`pt.audit`, at the end, from the public record): each lottery redrawn from its opened `seed` and
`eligible`, and eligibility from `pt.tape` and `pt.opt`; per insider and seat, `lead_s`, when its `q'` on the
true cell first reached 0.5 minus the median seat's time (null if never); `suspect`, seats with `lead_s ≥ 60`
for two or more person insiders of different codes, with the 10 tape rows before each lead. `pt.origins` groups
crowd accounts by a salted digest of the network address seen at join (named host addition: `Spectator.origin`,
empty in tests); the audit's admin copy adds lottery wins per origin. **The host can stop** cheap puppets
(eligibility costs trades and fees), one account drawn twice running, rich signals (three sizes,
immediate-or-cancel only) and a known cheat (`disqualify`, `forfeit`). **It cannot stop** one person with
several browsers, a team member in the crowd, signals in timing and choice of company, or a host that picks its
own seed: the audit only makes these visible.

`apps/harness/src/games/paper_trail.ts`, preset `demo`, six seats; no model gateway is used and `--model` is
noted and ignored.
- **Teams:** `fixer`, seated first so a copy of a house file would win a tie on seat order under a naive rule,
  uploads a text file (`not_a_model`), the Stop Hunt sample (`bad_contract`) and a 300 KiB file (the host
  refuses the body, `413 too_large`, before the game's `over_cap` check can see it), then `flow_reader`'s
  file; then the five house readers. `--seats 7` and `8` add Copycat and Doubter with Whale watcher's and
  Skeptic's files. `PAPER_TRAIL_FILES=<dir>` seats only teams with the directory's files, to measure a
  stage's start with files near the cap.
- **Crowd:** 30 spectators by actions (the runner's 22 and eight phones the scenario drives the same way,
  so a drawn phone is filmed at phone width), backfill to 100. Of every 30, 20 tap at random every 8–20 s
  (a quarter of their turns close a holding), 6 follow the room's hottest cell and 4 fade it (with no hot
  cell they close a holding); the first opts out in the warm-up. Every size fits the cap and the margin the
  screen shows. A drawn spectator chooses after 3–15 s and trades obviously (50 lots every 3 s) or
  carefully (20 lots every 20 s), alternately, the first drawn obviously; round 1's slot 1 first chooses
  off its shortlist, then an event not on the menu, then validly, then again; round 2's slot 1 chooses a
  second after its time, when the choice has been made for it. `paper_trail_sim sweep` plays the same
  crowd, so the sweep measures this room.
- **Live roles:** the organizer draws `not_trading`, `bad_text`, `unknown_trader` and `unknown_seat`,
  posts a ruling, pauses round 1 with nothing over the line and again while an insider's cell is over the
  line with its hold counting (when one is, in time); a heckler with four opted-out accounts draws
  `bad_size`, `unknown_company`, `bad_side`, `flat`, `not_insider`, `forbidden` and `unknown_action`, sweeps
  ORCA's asks with three accounts for `no_liquidity`, then `over_cap` and `insufficient`, eleven taps for
  `rate_limited`, and a trade and a close at the reveal for `market_closed`; the chooser's mistakes and the
  late chooser draw `not_on_shortlist`, `unknown_event`, `already_chosen` and `choose_closed`. Not reachable
  on a live server: `trade_failed` (the exchange's catch-all, behind the game's own checks) and the
  exchange's own cap and halt refusals (the game refuses first with the same names). An early bird taps from
  the stage's first instant. A second short match (`quick_test`, three house seats, two spectators) runs
  `forfeit` on the drawn spectator, then `end_round`, then `disqualify` in round 2, and checks each from its
  record.
- **Checks**, from `record.jsonl` by `paper_trail_sim verify --record <file> --readers <dir> --json`, each
  its own harness check: every `pt.case` file is 1,024 bytes and is what the seat's reader returns rerun on
  inputs rebuilt from `pt.tape` and its previous file alone, every `pt.call` digest equal; scores recompute
  from `pt.case`, the opened outcomes and the prior to 10⁻⁹; every bust is the first tick at which the pooled
  `q'` had been over the threshold for the hold, and no unbusted insider had such a window; each lottery
  opens to its commitment and redraws the same; each choice opens, on its shortlist; each close; cash and
  positions in every `pt.checks`; forfeits and pot shares; the people's ranking; a bust and an insider not
  busted; no late house calls. The scenario recomputes the arithmetic again in TypeScript (the kit's
  generator and commitments re-implemented): lotteries redrawn and eligibility recomputed from `pt.tape` and
  `pt.opt`, the opted-out never drawn and nobody twice running; choices opened; closes; insiders' profits
  from their fills, fees and the closes; forfeits and the pot; bust windows from the pooled belief rebuilt
  from the case files; the people's ranking; the audit naming no suspect. **Secrecy:** no public document
  (replay or live) and no spectator's feed holds an insider, a choice, a shortlist or an answer before the
  reveal, nor a story before its bust; each insider's part is its own drawn slot; only the organizer's feed
  has the lottery. The chain verifies; no feed gaps.
- **Determinism** (a rules test on the kit's test host): same seed and scripted actions, same `pt.tape`,
  `pt.case` and `pt.score`. **Stills:** the warm-up room; an insider choosing; a line crossed; the first
  BUSTED; a false alarm; each reveal; the board after it; the winner; and through `views`, a drawn phone
  while it chooses and while it is in danger, and the organizer's console.

## 12. Open questions for the owner

1. **Where the pot goes.** Default: equal shares to the round's active non-insider spectators.
2. **A bust breaks the story.** Default: event and jump at once; or announce the bust and keep the event.
3. **Pooling.** Default: the mean of `q'` over seats; a log pool would let one confident reader bust.
4. **Shortlists.** Default: two companies per insider; a free choice needs a rule for two on one company.
5. **Origins.** Default: recorded for the audit, never to block (rooms share a network); team members may trade.
6. **Case files in public.** Default: all 256 values live, notes included, and the record (codes, never names)
   is the training set for the next match; or the answer only until the end.
