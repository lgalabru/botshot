# The Squeeze

**Status: built**: the game (`crates/botshot-games/src/the_squeeze/`), its house ladders, the
training kit (`apps/harness/kit/the_squeeze/`), the screens (`apps/web/src/lib/games/the_squeeze/`,
section 10) and the harness scenario (`apps/harness/src/games/the_squeeze.ts`, section 11).
[Games.md](../../Games.md#1-the-squeeze) format 1, a module game on
[the platform contract](../platform.md) and the first whose entry is a trained model (Pick-Off,
Paper Trail and Secret Ingredient follow it). Numbers are the tuned ones (section 4 shows the sweep
they pass); names and fields are fixed.

## 1. The format

Four to sixteen teams each enter a **ladder**: seven model files, one per **ring**, each within its
ring's **cap**. Every seat trades one shared market on botshot's exchange. At the end of each ring
the bottom of the board by **score** (profit, with multipliers) is **cut**; then the cap halves and
the host **swaps** in every survivor's next rung. A team may **drop** to its next rung early: what
it makes after the drop counts one and a half times. After ring 7 one seat is left: the winner.
Spectators bet play chips on who is cut next. No language model is called, so a match is decided by
its seed, its entries and the actions sent.

| This version | Games.md | Why |
| --- | --- | --- |
| The cap is the model file's size in bytes, 128 KiB halving to 2 KiB; models run on CPU | VRAM cap from 16 GB | Owner decision: no GPUs. Files this small run in microseconds and house ladders fit in the repository |
| One stage; rings are phases inside it, with a cut and a swap between them | "Every 10 minutes" | The book, positions and accounts carry across rings without stage carry-over |
| Cuts are back-loaded by a formula so that exactly one seat is left after ring 7, whatever the seat count | "The bottom slice" | Seven rings always run; small fields cut nothing early |
| Profit is the score; size enters only through the drop multiplier | Open question 2 | Cap as weight class keeps the score readable; the drop makes size a live choice |
| The multiplier applies to profit made after the drop, gains and losses alike | "A score multiplier" | A last-second drop gains nothing; a drop is a bet on the smaller model |
| A flat seat pays an idle fee | Not stated | Otherwise standing aside beats trading and nobody is cut for doing nothing |
| Rung digests are record frames, written before the first step | "Recorded before the start" | Owner decision: no chain |

## 2. Rules

**Caps**, fixed for every preset, since house ladders are built to them. A rung's size is the length
of its file. 2 KiB holds about 330 float32 weights beside the graph: barely able to trade.

| Ring | 1 | 2 | 3 | 4 | 5 | 6 | 7 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Cap, bytes | 131072 | 65536 | 32768 | 16384 | 8192 | 4096 | 2048 |
| House rung width `h`, about (section 4) | 1127 | 560 | 276 | 135 | 64 | 28 | 11 |

**Clock.** Phases `warmup`, then per ring `ring` → `cut` → `swap` (no swap after ring 7), then
`over`. `warmup` is 20 exchange steps with no seat trading, to fill the return history. A `ring` is
`ring_s` of steps of `step_ms`; the market is defined per step, so `step_ms` sets only the pace. In
`cut` and `swap` the exchange does not step and no seat is called. Before `warmup`, at stage start,
the market runs 240 steps unseen: on a market fresh from its first step every seat of a whole match
scored about a third less in ring 1 than once the market had run a few hundred steps, so ring 1
read as the poorest ring. The dump and the sweep start from the same settled market.

**The market.** One perpetual `SQZ` on `botshot-exchange`: fair value 100.00, tick 0.01, lot 1,
initial and maintenance margin 0 (keeper off; the game cuts), taker fee `taker_fee_bps`, no maker
fee. A seat's account opens with `start_equity` and a position cap of `max_position` units. Makers:
the default ladder at 8× depth, half-spread 0.08 %, quoting around fair value (`mid_weight` 0); the
mark is the mid each step (`mark_weight` 1). Noise traders: defaults; base volatility 0.12 % a step.
At 4× depth eight seats took each other's liquidity, and every ladder that turns over quickly lost
money in a whole match while profiting alone in the sweep. A mark averaged over steps (the
exchange's default) made mark returns predictable from their own past, which models chased and
could not trade. On top, three structures scaled by `signal_strength` (`s`), drawn at stage start from
`ctx.rng("market")`:

| Structure | How it is made | What reading it takes |
| --- | --- | --- |
| **Drift** | A `Regime` event every U(60, 180) steps sets drift to one of −8, −4, 0, +4, +8 × 10⁻⁴ · s per step; one falls on ring 1's first step and is never 0 (−4, −2, +2 or +4) | The mean of recent returns: a few weights |
| **Echo** | Every U(40, 100) steps a `Jump`. 30 % are decoys of ±U(0.3, 0.6) % · s that never echo; the rest are ±U(1.6, 2.6) % · s and with p 0.6 echo: a `Makers` event widens the half-spread ×3 for steps +1..+3, then `Jump`s of −0.5× at +4 and +0.25× at +8 | A large return 3 back *and* a wide spread: a threshold and an AND |
| **Whisper** | Every U(80, 200) steps the game's `flow` account rests post-only bids (or asks) one tick inside the touch for 6 steps, four times the far side's top size, so top imbalance passes 0.5; then a `Jump` of ±U(2.0, 3.2) % · s at +8. Half are decoys: `flow` lifts the asks for 3 steps instead and no jump follows, so the mark falls back | Imbalance high with flat returns: follow. Returns up with flat imbalance: fade. An interaction of inputs |

A flat regime at the start of ring 1 left every model sitting still and paying idle fees: one
market in five opened that way, and the whole field lost money in the first ring.
`flow` is a game account funded with 10⁷ credits. The schedule (events and `flow` script) is
committed in `sq.market_commit` and opened in `sq.market_open`. **Size must matter:** at `s` 1.0 the
offline sweep (section 4) must show the `full` ladder's rung 1 scoring at least three times its rung
7, rung 7 above a flat seat, and `trend`'s rung 7 at least 0.6 of its rung 1. If not,
`signal_strength` and the table above are retuned, never the caps. The sweep and twenty whole
matches are in section 4.

**A step**, seats in an order that rotates by one each step: (1) apply drops due now: the policy
becomes the next rung, state zeroed, and `Ed` is equity at the end of the previous step; (2) call
each live seat's policy on its observation (a fault keeps its last action); (3) per seat, cancel its
working order and place a new one (section 5); (4) place `flow`'s orders; (5) `exchange.step()`; (6)
charge `idle_fee / steps_per_ring` (remainder on the last step) with `Exchange::charge` to the
`idle` account from each seat with `|position| < min_exposure × max_position`; (7) mark equity,
update scores, ranks and zones, evaluate auto-drop rules (one that fires drops at the next step),
apply actions, append series, publish.

**Score.** Credits, kept as integers in the exchange's 10⁻⁸ units (named addition:
`Exchange::equity_units`). In ring `r`, with equity `E0` at its start, `Ed` at the drop and `E1` at
its end: `pre = Ed − E0`, `post = E1 − Ed` (no drop: `pre = E1 − E0`, `post = 0`), and
`ring_score = pre + floor(post × drop_mult / 10)`, `drop_mult` in tenths. `score` is the sum of ring
scores so far. Fees, slippage and idle fees are all inside equity.

**The drop.** Once per ring, rings 1–6, while `ring_elapsed < drop_close × ring_s`, by the `drop`
action (a person or a script), the organizer, or the entry's auto-drop rule. From the next step (or
`at_step`, section 6) the seat runs rung `r + 1` for the rest of ring `r`, working order cancelled,
state zeroed; position and cash carry. Refused when rung `r + 1` resolves to the file already
running (`no_smaller_rung`). Everyone moves to rung `r + 1` at the swap anyway, so a drop costs
capacity for the rest of one ring and multiplies only what follows: a late drop multiplies little,
the window shuts halfway, and behind the line a drop is a gamble, since losses multiply too. The
smaller model may inherit a position; it must still choose to hold it.

**The cut.** With `s` live seats at the end of ring `r`, the bottom `k = floor((s − 1) / (8 − r))`
by score are cut; ring 7 cuts `s − 1`. Cuts in rings 1–7, one digit a ring, by seat count: 4 seats
0000111; 6 seats 0011111; 8 seats 1111111; 12 seats 1112222; 16 seats 2222223. Ties, worst first:
lower score, lower equity, more faults this ring, then a draw by `ctx.rng("cut/<ring>")` announced
as a `ruling`. The **cut line** is the midpoint of the scores ranked `s − k` (last safe) and
`s − k + 1`; `null` when `k = 0`. A cut seat's score freezes at the ring's end; its position is then
closed by IOC orders at the touch, retried each later step until flat (`sq.close`); its cash stays;
it never trades again. Cut seats rank below survivors, later rings first, then by frozen score.
**The swap.** The cap halves; each survivor's working order is cancelled and rung `r + 1` (or its
fallback, section 4) replaces the running one, state zeroed. Account, position and return history
carry. A seat that dropped in ring `r` keeps the rung it runs, state included. Every rung is loaded
at stage start, so the swap is instant; `swap_s` is for the audience.

**Worked example.** Show, 8 seats, ring 3 (cap 32 KiB, 600 steps), 6 live, `k = floor(5 / 5) = 1`.
Early dropper enters with score 900, `E0` 10,900, rule `when_safe` at 600. At step 180 its score is
1,050; ranks 5 and 6 hold 420 and 180, so the line is 300 and its margin 750: the rule fires and it
runs its rung 4 (14,850 bytes) from step 181, `Ed` 11,050. It ends at `E1` 11,170: `pre` 150, `post`
120, `ring_score = 150 + floor(120 × 13 / 10) = 306`, score 1,206. Ending at 10,970 instead would
give `post` −80 and a ring score of 150 − 104 = 46. Ring-end scores 1,206, 640, 410, 95, −210, −210;
the two at −210 have equity 9,760 and 9,820, so the first is cut. A flat seat paid 400 in idle fees.

**Edge cases.** *Late, invalid or failed call:* the last action stands (target 0, urgency 0.5 if
none yet); a late call's state is discarded, an invalid one's kept, as the runner does; `faults`.
*Rung that will not load at stage start:* the fallback; with none, the seat is **dark** (target 0,
urgency 0.5 every step, event `model_fault`). *Pause:* the show clock holds and no step runs; calls
are synchronous on the stage thread, so none is in flight. *Cancel* (`Flow::Stop`): return at once;
the stage is voided, bets refunded. *`end_ring`:* the ring ends after the current step.
*Disqualified seat:* out at once, position closed, ranked last; `k` is computed from the seats left
at the ring's end; stakes on it refunded.

## 3. Settings

| Key | Kind | Default | Range | show | demo | quick_test |
| --- | --- | --- | --- | --- | --- | --- |
| `ring_s` | int, s | 600 | 4–1800 | 600 | 60 | 4 |
| `step_ms` | int, ms | 1000 | 50–2000; at least 20 whole steps a ring | 1000 | 250 | 100 |
| `cut_s` / `swap_s` | int, s | 8 / 6 | 0–30 | 8 / 6 | 4 / 4 | 1 / 1 |
| `start_equity` | int, credits | 10000 | 1000–1000000 | 10000 | 10000 | 10000 |
| `max_position` | int, units | 400 | 10–10000 | 400 | 400 | 400 |
| `min_exposure` | float, of `max_position` | 0.1 | 0–0.5 | 0.1 | 0.1 | 0.1 |
| `idle_fee` | int, credits per ring | 400 | 0–5000 | 400 | 400 | 400 |
| `taker_fee_bps` | int | 5 | 0–50 | 5 | 5 | 5 |
| `drop_mult` | int, tenths | 13 | 10–40 | 13 | 13 | 13 |
| `drop_close` / `bets_close` | float, share of ring | 0.5 / 0.5 | 0.1–0.9 | 0.5 / 0.5 | 0.5 / 0.5 | 0.5 / 0.5 |
| `signal_strength` | float | 1.0 | 0–3 | 1.0 | 1.0 | 1.0 |
| `deadline_ms` | int, ms | 50 | 5–500 | 50 | 50 | 50 |
| `line_band` | int, credits | 200 | 0–10000 | 200 | 200 | 200 |
| `crowd_start` | int, crowd chips | 1000 | 0–100000 | 1000 | 1000 | 200 |
| `seed` | text | empty | any | | | |

Lengths: show 20 + 4,200 + 84 + 8 s ≈ 72 min; demo 5 + 420 + 48 + 4 s ≈ 8 min (240 steps a ring);
quick_test 2 + 28 + 12 + 1 = 43 s (40 steps). `GameInfo.seats` 4–16, `stage_label` "Match", one
stage. Blockers: under four seats; a seat without an entry. A server with no `Env.loader` fails
every entry's check with `no_runner` (the blocker hook is given no `Env`), so the host's own
blocker on unpassed entries stops it.

## 4. The entry

```ts
EntrySpec = { text: null, rewrite_between_stages: false, public: false,   // digests public at once
  options: [ { key: 'auto_drop', kind: 'choice', choices: ['never', 'when_safe', 'always'], default: 'never' },
             { key: 'auto_drop_margin', kind: 'int', min: 0, max: 100000, default: 300 },   // credits
             { key: 'auto_drop_after', kind: 'float', min: 0.0, max: 0.9, default: 0.1 } ], // share of ring
  files: [1, 2, 3, 4, 5, 6, 7].map(k => ({ slot: `r${k}`, label: `Ring ${k} model`, accept: '.onnx',
           max_bytes: 131072 >> (k - 1), required: k === 7,
           help: `ONNX Trader, at most ${128 >> (k - 1)} KiB. Runs in ring ${k}.` })) }
```

**Auto-drop**, for a seat nobody is watching: evaluated after each step while the window is open,
the seat has not dropped this ring and `ring_elapsed ≥ auto_drop_after × ring_s`. `always` fires at
once; `when_safe` when `score − line ≥ auto_drop_margin` or the ring has no line. A live `drop`
works whatever the rule says.

**Check**, per file on every change: within its slot's cap (`over_cap`; the host already refuses an
upload over its slot's `max_bytes` with 413, so the game sees this only from a file that came
another way); loads with `Env.loader`
(`not_a_model`, with the runner's message); passes the runner's fixed 300-call qualification with
every call under `deadline_ms / 5` (`slow`). `r7` is required (`missing_r7`). `check.detail` lists
each slot. The kit's `Loader` gains `qualify(bytes, deadline) -> Result<String, String>`, which the
server's `RunnerLoader` already has for arena games (named addition). `summary`:
`Ladder 7/7 · 227 KiB · drop when_safe +300`, or `House: Full stack`. **Fallback.** A missing slot,
or one that fails to load at stage start, runs the nearest *smaller* rung that loaded (no r4: r5),
never a larger one. A ladder of only `r7` is legal and cannot drop.

**House entries** are ladders checked in at `crates/botshot-games/src/the_squeeze/house/<ladder>/`
as `r1.onnx` … `r7.onnx` with a `manifest.json` of bytes and digests, built in with
`include_bytes!`. Five ladders of about 0.9 × 254 KiB come to about 1.1 MiB; no file passes 128 KiB.

| id | label | Ladder | Horizon `H` | Inputs | Urgency | Auto-drop |
| --- | --- | --- | --- | --- | --- | --- |
| `trend_rider` | Trend rider | `trend` | 48 | returns 1–4 | 0.3 | never |
| `echo_fader` | Echo fader | `echo` | 4 | returns, spread 1–17 | 0.7 | never |
| `whisper_reader` | Whisper reader | `whisper` | 10 | market 1–18 | 0.6 | never |
| `full_stack` | Full stack | `full` | mean of 4 and 48 | all 0–23 | 0.4 | never |
| `early_dropper` | Early dropper | `full` | as `full_stack` | all | 0.4 | `when_safe`, 600, after 0.1 |
| `scalper` | Scalper | `scalper` | 2 | market 1–18 | 1.0 | `always`, after 0.1 |

**The training kit** (harness builder): `apps/harness/kit/the_squeeze/make_ladders.py`, Python with
`numpy` and `onnx` only, versions pinned in a `requirements.txt` beside it, run from a virtual
environment outside the repository with `OPENBLAS_NUM_THREADS=1`. Run twice, it writes the same
bytes; it compares its output with `manifest.json` and reports any difference.
- **In:** `observations.bin`, written by `the_squeeze_market dump --seeds 1-40 --steps 6000 --out
  <dir>`, an example the rules builder adds to `botshot-games` (`cargo run -p botshot-games
  --example the_squeeze_market -- …`): little-endian float32 rows of the 24 observation values,
  then the next 48 one-step log returns of the mark. No seat trades in the dump; indexes 19–23 are
  seeded uniform draws.
- **Teacher:** `y = tanh(S_H / (0.5 · σ_H))`, `S_H` the next `H` returns summed, `σ_H` its
  deviation.
- **Students** (inputs not in the ladder's list zeroed): one tanh layer on fixed random weights from
  `numpy.random.default_rng(i)`, `i` the ladder's place in `trend, echo, whisper, full, scalper`;
  output weights by ridge regression in float64 (λ = 10⁻³ × rows), cast to float32. Rung `k` takes
  the first `h_k` features, so each rung contains the next; `h_k` is the widest whose file is at
  most 0.9 × the cap, measured.
- **Betting what it knows.** A student does not trade its raw prediction `p`. It keeps a running
  average of `p` in `state[0]`, weight `a` (the ladder's smoothing) on the newest, and its target is
  `tanh(average)`. The output weights are scaled so that `gain` is the target's slope per deviation
  of the *reference* student's prediction, the student 1,024 features wide; every rung of a ladder
  shares that scale, so a narrower rung that predicts less moves its target less. Trading the raw
  prediction lost every student its edge in turnover. Scaling each rung by its own deviation made
  the smallest rungs trade their noise at full size, and `full`'s rung 7 lost more than a flat seat.

  | Ladder | `trend` | `echo` | `whisper` | `full` | `scalper` |
  | --- | --- | --- | --- | --- | --- |
  | Smoothing `a` | 0.04 | 0.1 | 0.1 | 0.1 | 0.2 |
  | Gain | 0.7 | 0.3 | 0.5 | 0.8 | 0.3 |

  `trend` reads only the last four returns: over sixteen, its 11-feature rung 7 caught too little of
  the drift once it bet in proportion to what it knew.
- **Graph** (opset 13, IR 7, as `make_samples.py`): `MatMul → Add → Tanh → MatMul → Add` is `p`;
  `state_out[0] = (1 − a) · state[0] + p`, the other 15 state values passed through; `Tanh` of it is
  `target`; `Concat` with the urgency constant is `action`.
- **Sweep:** `the_squeeze_market sweep --ladders <dir> --seeds 1-20` runs each rung beside a flat
  seat for one show ring per seed and prints mean and deviation of ring score by ladder and rung.
  Its markets come from other seeded streams than the dump's, so no rung is scored on the data it
  was fitted to. Section 2 says what it must show.

**The sweep**, house ladders as checked in, seeds 1–20, ring score in credits, mean ± deviation:

| Ladder | r1 | r2 | r3 | r4 | r5 | r6 | r7 | r1 / r7 | r7 / r1 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `trend` | 3336 ± 1957 | 3319 ± 1948 | 3306 ± 1938 | 3261 ± 1915 | 3146 ± 1851 | 2738 ± 1687 | 2050 ± 1475 | 1.63 | 0.61 |
| `echo` | 2385 ± 1182 | 2319 ± 1161 | 2203 ± 1140 | 2016 ± 1114 | 1750 ± 1059 | 1354 ± 991 | 926 ± 819 | 2.58 | 0.39 |
| `whisper` | 4101 ± 1981 | 3929 ± 1954 | 3782 ± 1923 | 3501 ± 1886 | 3124 ± 1833 | 2655 ± 1779 | 1409 ± 1215 | 2.91 | 0.34 |
| `full` | 4923 ± 2322 | 4695 ± 2396 | 4490 ± 2434 | 4006 ± 2367 | 3697 ± 2253 | 2648 ± 1843 | 1207 ± 1417 | 4.08 | 0.25 |
| `scalper` | 2358 ± 1200 | 2221 ± 1177 | 2047 ± 1161 | 1847 ± 1128 | 1452 ± 1066 | 860 ± 946 | −14 ± 572 | −163 | −0.01 |
| flat seat | −400 ± 0 | | | | | | | | |

`full` rung 1 makes 4.1 times its rung 7, whose 1,207 beats a flat seat's −400, and `trend` keeps
0.61 of its rung 1 at 2 KiB. On seeds 21–40 the same ladders give `full` 3.57 and `trend` 0.64.
`trend` smooths harder (0.04) and bets less (0.7) than the others so that its small rungs keep its
edge without its rung 1 winning most matches; `echo` and `whisper` smooth at 0.1, since at 0.2 they
turned over too fast for this market and went out first nearly every match. Rungs are 117,891,
58,922, 29,490, 14,719, 7,331, 3,583 and 1,815 bytes for `full` (widths 1127, 560, 277, 135, 64,
28, 11); the five ladders come to 1,168,561 bytes.

**Forty whole matches** of `demo` on the kit's test host (the six house entries, the `full` files
as an upload, and the `trend` files `r1`, `r4`, `r7` with `when_safe`; seeds 1–40): Full stack won
14, Early dropper 13, Trend rider 9 and the gappy `trend` upload 4. Ring 1 cut Scalper 17 times,
Echo fader 11, Whisper reader 8 and Early dropper 4. Of 254 drops, 183 paid (`post > 0`) and 71
cost; most are the rules' drops, made when clear of the line. The mean ring score of the seats still
playing falls as the cap shrinks, with bumps where the market of one ring was kinder: 1,521, 1,065,
1,232, 1,096, 1,509, 714 and 553 credits for rings 1 to 7. In 8 of the 40, most seats lost money in
ring 1: the market drew falling drift against upward jumps, and every ladder read it late. The
same on `show` (`SQ_PRESET=show`): Trend rider 16, Early dropper 13, Full stack 9, the gappy upload
2; Scalper first out 23 times, Echo fader 9, Whisper reader 4, Early dropper 4; ring means 3,304,
3,470, 3,238, 2,702, 3,007, 2,278 and 1,409.

**What a blind drop is worth.** The upload of the `full` files, which never drops by rule, drops at
a tenth of ring `r`, against the same match without the drop (seeds 1–20): it gained in 50 of 101
drops. Early it pays (mean gain 166, 130, 136 and 153 credits in rings 1 to 4); in rings 5 and 6,
a 4 KiB or 2 KiB rung for the rest of the ring loses more than ×1.3 wins back (−395, −527). At
×1.5 a blind drop gained in 50 of 90 and the rule-bound Early dropper won 11 of 20, so the
multiplier came down to ×1.3 and Early dropper waits until it is 600 clear of the line.

The tools: `cargo test --release -p botshot-games --lib <name> -- --ignored --nocapture` with
`twenty_demo_matches` (`SQ_SEEDS`, `SQ_PRESET`, `SQ_SET="drop_mult=12,idle_fee=500"`),
`what_a_blind_drop_is_worth`, `what_the_obvious_bet_is_worth` and
`harness_field_on_the_test_host` (`SQ_SEED=<seed text>`, `SQ_DROPS=1:45,2:50`: a harness match
replayed off the server).

## 5. The model loop

**Contract.** The Stop Hunt Trader, unchanged: `observation` `[1, 24]` and `state` `[1, 16]` in,
`action` `[1, 2]` (target, urgency) and `state_out` `[1, 16]` out, float32, layout version 1,
recorded as `"trader/1"`, loaded with `ctx.loader()` and `deadline_ms`. A Stop Hunt sample is a
legal rung. `Policy::call` returns only the runner's message; it gains a typed error so the game can
tell late, invalid and failed apart (named addition, small).

**Observation**, built after each step for each live seat; a ring plays the part of Stop Hunt's leg.

| Index | Name | Filled with |
| --- | --- | --- |
| 0 | `time_left` | Share of the current ring still to run, 1.0 → 0.0 |
| 1–16 | `returns` | One-step log returns of the mark in percent, newest first; carried across rings, `warmup` included |
| 17 | `spread` | (best ask − best bid) / mark × 100; the last value when a side is empty |
| 18 | `imbalance` | (bid size − ask size) / (bid size + ask size) at the touch |
| 19 | `position` | position / `max_position` |
| 20 | `equity` | equity / `E0` |
| 21 | `margin_ratio` | 0.10 × \|position × mark\| / equity, clamped to 0..2, and 2 when equity ≤ 0 (a notional 10 % maintenance; no keeper) |
| 22 | `unrealized` | unrealized profit / `E0` |
| 23 | `idle_charge` | 1.0 when the idle fee was charged this step, else 0.0 |

**Action to orders.** `desired = round(target × max_position)` units, `gap = desired − position`.
With `|gap| < 1` the working order is cancelled and nothing sent. Otherwise one good-till-cancelled
limit for `|gap|` lots: a buy at `bid + urgency × (ask × 1.003 − bid)` rounded down to the tick, a
sell at `ask − urgency × (ask − bid × 0.997)` rounded up (the mark for an empty side). Urgency 0
joins the touch; 1 reaches 0.3 % through it. One working order per seat, replaced every step.

## 6. Actions

| Type | Who | Fields | Result | Errors |
| --- | --- | --- | --- | --- |
| `drop` | seat; organizer with `seat_id` | `at_step?` (int, the step of this ring, counted from 1, at which the smaller rung first plays: from the next step to `ceil(drop_close × steps)`) | `{ ring, from_rung, to_rung, at_step, mult }` | `seat_out`, `drop_closed`, `already_dropped`, `no_smaller_rung`, `bad_step` |
| `bet_cut` | spectator | `seat_id`, `stake` (int ≥ 1) | `{ bet_id, ring, balance, pool }` | `betting_closed`, `no_cut_this_ring`, `unknown_seat`, `seat_out`, `bad_stake`, `insufficient` |
| `ruling` | organizer | `text`, `seat_id?` | `{ event_id }` | `bad_text` |
| `end_ring` | organizer | none | `{ ring, at_step }` | `not_in_ring` |
| `disqualify` | organizer | `seat_id`, `reason` | `{ seat_id, ring }` | `unknown_seat`, `seat_out` |

Errors use the host's general codes and a message that starts with the error name. `at_step` lets a
script fix the exact step, which the determinism check needs; it must fall inside the drop window.
**The pool.** Bets on ring `r` open at its first step and close at `bets_close × ring_s`; none when
`k = 0`. At the cut its stakes and any carry are split pro rata among stakes on the seats cut
(integer division, remainder to the crowd house); unwon, the pool carries on, after ring 7 to the
crowd house. Odds shown: `pool / stakes on the seat`. Crowd chips have their own `Ledger`.

## 7. The live document

```ts
type Phase = 'warmup' | 'ring' | 'cut' | 'swap' | 'over'; type Zone = 'safe' | 'line' | 'danger' | 'out' | 'winner';
interface SqPublic {
  clock: { phase: Phase; label: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
  board: { seat_id: string; rank: number; value: number; label: string; delta?: number;
           status: 'in' | 'out' | 'winner' }[];            // value = score; delta = last 60 steps
  ring: number; rings: 7; step: number; steps_per_ring: number; caps: number[];   // bytes, ring 1..7
  cap: { bytes: number; next_bytes: number | null }; cut: { count: number; survivors: number; line: number | null; band: number };   // count = k, by phase (below)
  drop: { open: boolean; closes_in_ms: number | null; mult: number };             // mult as 1.3
  market: { mark: number; fair: number; bid: number | null; ask: number | null; volume: number;
            last_event: { kind: 'drift' | 'echo' | 'whisper'; at_ms: number; text: string } | null };
  seats: SeatPublic[];
  tape: { at_ms: number; seat_id: string; side: 'buy' | 'sell'; price: number; size: number }[]; // seats, last 30
  swap: { ring: number; from_bytes: number; to_bytes: number;
          seats: { seat_id: string; from_rung: number; to_rung: number; bytes: number }[] } | null;
  last_cut: { ring: number; seat_ids: string[]; line: number | null; scores: Record<string, number> } | null;
  crowd: { ring: number; open: boolean; closes_in_ms: number | null; pool: number; carried: number;
           stakes: Record<string, number>; bettors: number } }
interface SeatPublic {
  seat_id: string; name: string; entry: string; zone: Zone; rank: number;
  rung: number; rung_bytes: number; digest: string;        // running rung; first 12 hex
  dropped: { at_ms: number; by: 'seat' | 'rule' | 'organizer' } | null;  // this ring
  mult: number; score: number; ring_score: number; margin: number | null;   // margin = score − line
  equity: number; position: number; target: number; urgency: number; edge_60: number; // pnl, last 60 steps
  faults: { late: number; invalid: number; failed: number }; dark: boolean; cut_ring: number | null }
interface SqSeatMine {
  ladder: { ring: number; slot: string; bytes: number; digest: string; resolved: string }[];
  auto_drop: { rule: string; margin: number; after: number };
  orders: { id: number; side: 'buy' | 'sell'; price: number; size: number }[];   // at most one
  last: { observation: number[]; action: [number, number]; status: 'ok' | 'late' | 'invalid' | 'failed'; micros: number } }
interface SqSpectatorMine { spectator_id: string; name: string; balance: number; won: number; bets: { bet_id: number; ring: number; seat_id: string; stake: number }[] }
interface SqAdmin {
  schedule: { step: number; kind: string; detail: Json }[];   // upcoming market structure
  ledger: { cash_sum: number; positions_net: number; idle: number; fees: number; ok: boolean };
  crowd_ledger: { balances: number; pools: number; house: number; total: number; ok: boolean };
  timing: Record<string, { calls: number; max_micros: number; mean_micros: number }> }
```

Credits are numbers shown with two decimals; crowd chips are integers; `seats` keeps seat order.
`zone`: `danger` below rank `s − k`; `line` for a safe seat with `margin < line_band`; `safe`
otherwise and whenever `k = 0`. **Series:** `scores` `[at_ms, ring, score_0, …, score_n]` in `seats`
order (`null` once cut), every 10 steps and at each phase change; `mark` `[at_ms, mark, fair]`,
every step; `cap` `[at_ms, ring, bytes]`, each swap; `pool` `[at_ms, ring, pool]`, each change;
`trades` `[at_ms, seat_id, side, price, size]`, every seat trade (the `tape` is only the last 30).
**`cut` by phase:** in `warmup` the first ring's count; in `ring` this ring's, with its line; in
`cut` the cut just made (`count` the seats cut, `survivors` everyone still live, `line` the line it
was made at); in `swap` the next ring's count, no line. Zones are `safe` outside `ring`.

| Event kind | `data` | Example `text` |
| --- | --- | --- |
| `stage_started` | `{ seats, start_equity, caps }` | Eight ladders, 10,000 credits each. Cap 128 KiB. |
| `ring_started` | `{ ring, cap, cuts }` | Ring 3: cap 32 KiB. One will be cut. |
| `rung_swapped` | `{ ring, seat_id, from_rung, to_rung, bytes, digest, fallback }` | Scalper now runs 14.6 KiB. |
| `dropped` | `{ seat_id, ring, from_rung, to_rung, from_bytes, bytes, at_step, by, score, margin }` | Early dropper drops to 14.6 KiB: ×1.3 from here. |
| `market` | `{ kind, sign, size_pct, decoy }` | Whisper: someone was buying quietly. +2.1 %. |
| `model_fault` | `{ seat_id, rung, status, detail }` | Echo fader's ring 5 model failed to load: running ring 6's. |
| `bets_closed` | `{ ring, pool, stakes }` | Bets closed: 640 on who goes in ring 3. |
| `cut` | `{ ring, seat_ids, line, scores, tiebreak }` | Ring 3 ends: one cut. Line at −58. |
| `eliminated` | `{ seat_id, ring, score, rank, cause: 'cut' \| 'disqualified' }` | Echo fader is cut in ring 3, 6th. |
| `bets_paid` | `{ ring, pool, winners, paid }` | 640 paid to 5 who called Echo fader. |
| `ruling` | `{ seat_id?, text }` | Tie at −210: lower equity goes. |
| `stage_ended` | `{ winner, score, rung_bytes }` | Full stack wins on a 2 KiB model. |

## 8. Results

`standings` are the stage's ranks. Row: `score` (frozen at the cut for cut seats); `eliminated`
for cut seats; `headline` `Won · +1,840 · 2 KiB` or `Cut in ring 4 · 5th`; `detail`: `score`,
`equity`, `cut_ring`, `drops`, `volume`, `max_micros`, and `rings`, one `{ ring, rung, bytes, digest,
pre, post, mult, ring_score, idle_paid, fees, faults }` per ring. `summary`: `seats`,
`cuts_per_ring`, `drops { count, by_rule, by_seat, paid_off }` (paid off: `post > 0`),
`market { echoes, whispers, decoys }`, `crowd { bettors, staked, paid_out }`.

## 9. Record frames

| Kind | Body | Visibility |
| --- | --- | --- |
| `sq.ladders` | per seat: entry digest, house id, options, and per ring `{ slot, resolved, bytes, cap, digest, qualify }`; layout `"trader/1"`. Written before step 1 | public |
| `sq.market_commit`, `sq.market_open` | Kit `Commitment` over the schedule; the opened schedule at the end | public |
| `sq.swap` | `{ ring, cap, seats: [{ seat_id, rung, digest, bytes, fallback }] }`; ring 1's at the first step | public |
| `sq.drop` | `{ seat_id, ring, step, by, from_rung, to_rung, digest, equity_at_drop, score }` | public |
| `sq.ring` | per seat per ring: `{ ring, seat_id, E0, Ed, E1, pre, post, mult, ring_score, score, idle_paid, fees, faults }`, in 10⁻⁸ units | public |
| `sq.cut` | `{ ring, survivors, k, line, ranked: [[seat_id, score, equity, faults]], cut, tiebreak }` | public |
| `sq.fills` | per ring, every fill with a seat's or `flow`'s account: `[step, taker, maker, side, price, size]`; a cut seat's first closing fills, made at the cut, are in the next ring's | public |
| `sq.close` | a cut seat's closing fills and the step it was flat (`null` if ring 7's close did not fill) | public |
| `sq.actions` | per seat per ring: SHA-256 over the float32 bytes of every action returned; call counts | public |
| `sq.crowd` | each bet, pool payout and carry, refund on a disqualified seat, and the void of a cancelled stage, by `kind` | public |
| `sq.checks` | every 50 steps: exchange cash sum, net position, crowd totals | admin |

**Conservation**, every step: exchange cash (the bank's included) sums to 0, positions net to 0, and
crowd balances, pools and crowd house sum to the chips handed out; a failure sticks in `ok`.

## 10. The screen

```
+------------------------------------------------------------------------------------------------+
| THE SQUEEZE  RING 3/7 [■■■□□□□]  CAP 32K → 16K   RING ENDS 06:12   DROPS CLOSE 01:12   1 GOES  |
+-------------+----------------------------------------------------------+-----------------------+
| CAP         | RACE                                    score   ring     | WHO GOES NEXT?  640   |
| 128K ░      |  1 Early dropper  r4 14.6K ×1.3 ████████ +1,206  +306    | Echo   ███ 220  2.9×  |
|  64K ░      |  2 Full stack     r3 29.4K      █████    +640    +95     | Scalper██  140  4.6×  |
|  32K █ ●●●● |  3 Trend rider    r3 29.1K      ████     +410    +40     | Whisper█    90  7.1×  |
|  16K ▒ ●●   |  4 Whisper        r3 29.4K      ██       +95    −120     | bets close 01:12      |
|   8K ░      | ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ CUT LINE −58 ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ ─ | [bet on a seat]       |
|   4K ░      |  5 Scalper        r4 14.8K ×1.3 ▌        −210   −90  ▲   |                       |
|   2K ░      |  6 Echo fader     r3 28.9K      ▌        −210  −260  ▼   | TAPE (seats only)     |
|             |  ✕ Copycat cut ring 2 · ✕ Bleeder cut ring 1             | Full  buy 40 @100.31  |
+-------------+----------------------------------------------------------+-----------------------+
| SQZ 100.42  mark and fair, a flag per echo or whisper, a dot per seat trade in its colour      |
| SCORES  one line per seat, rings as vertical bands, a cut seat's line ends in an ✕             |
+------------------------------------------------------------------------------------------------+
```

The spectator view at 1600×900. Rows take their `zone`'s colour (green safe, amber line, red danger,
grey out) and the cut line is a dashed red rule, so who is safe, who is on the line and how long is
left read in one glance. The gauge lights the current cap and puts a dot per seat on its rung; a
dropped seat sits a notch lower. Full-width banners: **swap** ("CAP HALVES: 32 KiB → 16 KiB", each
rung shrinking from old size to new); **drop** (seat, sizes, "×1.3 from here", margin); **cut**
(names, scores, line); **into the red** (a seat crossing the line in a ring's last 20 %);
`model_fault`; the winner, with the size of the model that won. The player's view adds its ladder
and digests, a **Drop now** button with the window's countdown, its last observation and action, and
timing; the organizer's, the hidden schedule, ledger checks, timing, and buttons for `ruling`,
`end_ring`, `disqualify` and `drop`.

## 11. The harness scenario

`apps/harness/src/games/the_squeeze.ts`, preset `demo`, 8 seats by default (`--seats` 4–16, house
entries repeating past six); no model gateway is used, and `--model` is noted and ignored.
- **Teams:** `captain` (seat 1), the `full` files minus `r4` (so `r5` runs in ring 4),
  `auto_drop: never`, its simulated captain sending `drop` with `at_step = step + 4` once a ring,
  between 15 and 40 % of it, when `margin ≥ 400` and the next rung is not the one running;
  `gambler` (seat 2), the `trend` files, `auto_drop: always`; then the six house entries. Before the
  lock `captain` uploads `r5`'s file to `r6`, which the host refuses with 413 `too_large` before the
  game sees it, and a text file to `r3`, which the check fails with `r3: not_a_model`; it then fixes
  both and the check passes.
- **Crowd:** 20 spectators; in each ring whose cut is not empty, while the window is open, each bets
  10–60 chips with probability 0.5 on one of the two lowest scores, except one who bets 50 on the
  lowest every ring. A heckler sends a `drop` with a spectator token, a stake beyond its balance, a
  bet on no seat, a stake of 0, a ruling, a bet after the close and a bet on a cut seat, and expects
  each error.
- **Organizer:** a ruling once ring 1 starts; a pause in ring 3 or later, between 45 and 60 % of the
  ring, held about 6 s. While it watches every organizer document: the exchange ledger balanced,
  the crowd's balances, pools and house equal to its total, the pool equal to the stakes plus the
  carry.
- **Checks**, recomputed from `record.jsonl`: each resolved rung is within its ring's cap and its
  digest is the uploaded (or checked-in) file's SHA-256, with fallbacks to the next smaller slot;
  `sq.swap` and `sq.drop` digests match `sq.ladders`; every `sq.ring` has `pre + post = E1 − E0` and
  `ring_score = pre + floor(post × mult / 10)`, with `post = 0` and `mult = 10` where no `sq.drop`
  exists; scores sum ring scores; drops fall in rings 1–6, in the window, one per seat per ring, and
  every drop the captain asked for is a `sq.drop` by `seat` at its step; each `sq.cut` is the bottom
  `k` of the recomputed scores by the formula and the tie order, with its line; no fill names a cut
  seat after its `sq.close`; cash sums to 0 and positions net to 0 in every `sq.checks` and organizer
  document; the crowd pool, replayed from `sq.crowd`, pays, carries and closes as recorded; one
  winner, ranks 1 to 8; no late, invalid or failed call; the refused uploads; the pause held the show
  clock and no `game` frame was written between the pause and the resume; the heckler's errors; the
  ruling. The chain verifies and no feed has a gap.
- **Determinism:** after the match, a second match on the same server with the same settings and
  roster, so the same seat ids. At the start of each ring it sends every drop the record shows was
  asked for (by the captain or the organizer, not by a rule) as `drop { at_step }`, and every bet of
  the ring from the same spectator. Its `sq.ring`, `sq.cut`, `sq.actions` and `sq.fills` frames and
  its standings must equal the first match's byte for byte, and each bet's payout the payout of the
  bet it repeats. The second match has no pause: a pause holds the show clock and runs no step, so
  the frames being equal is what shows the pause changed nothing.
- **Stills** (only without `--no-video`): the warm-up board with every ladder's sizes; the first swap
  banner; the first drop banner; a seat on the line late in a ring; each cut banner; the gauge at
  2 KiB; the paused board; the winner.

## 12. Open questions for the owner

1. **Is size the score?** (Games.md question 2.) Default: a weight class; size counts via the drop.
2. **The multiplier on losses.** Default: yes; multiplying gains only would make every drop free.
3. **One multiplier for every ring.** Default: ×1.3; growing it as caps shrink favours late drops.
4. **Publishing the files.** Default: digests public at the lock, the files with the result.
5. **The idle fee.** Default: 400 credits a ring when flat; or a minimum position, as Stop Hunt.
6. **Fair value on screen.** Default: shown to viewers and players, never to models.
7. **Partial ladders.** Default: any slot but `r7` may be empty and falls back to a smaller rung.
