# Pick-Off

**Status: built**: rules (`crates/botshot-games/src/pick_off/`), house makers, training kit,
screens (`apps/web/src/lib/games/pick_off/`) and harness scenario. [Games.md](../../Games.md#3-pick-off) format 3, a module game on [the platform
contract](../platform.md), the second whose entry is a trained model file; it follows [The
Squeeze](the-squeeze.md). Numbers are for rehearsal; keys, fields, kinds and events are fixed.

## 1. The format

Four to twelve teams each enter a **maker**, an ONNX model file that quotes a bid and an ask in one
market, `PICK`, on botshot's exchange; there is no house liquidity. Spectators trade against the
book with one tap; **backfill** takers keep about fifty trading. **Fair value**, shown as the
**reference** (`ref`), drifts a little and **jumps** on a committed schedule. Before each jump a
**lottery** secretly **tips** a few takers with its direction and rough size. A tight maker wins
flow and spread; one that sells into tipped buying holds the wrong side at the jump and is **picked
off**. Makers rank on **score** = profit + **flow bonus** (their share of crowd flow); people on
what they **extracted**. No language model is called.

| This version | Games.md | Why |
| --- | --- | --- |
| Model files on CPU; weight class = file size, at most `model_cap_bytes` | A VRAM cap | Owner decision: no GPUs |
| Fair value is public; only the jumps are secret, and a tip is advance word of one | "Where fair value is heading" | One visible line to quote around; the only edge is the tip, so detecting informed flow is the game |
| Volume enters as a flow bonus: a pool per window split by counted lots, each taker counted at most `count_cap` per maker | "PnL plus volume share" | Volume share invites wash trading (README); makers cannot trade each other, and a sock puppet adds at most `count_cap` |
| A maker always quotes both sides, no wider than `max_offset_ticks` | Not stated | Quoting nothing is impossible; quoting wide meets only the informed, since jumps pass the widest quote |
| Up to `backfill_target` backfill takers, some of them tipped | "Backfilled with noise bots" | With no crowd there is still uninformed and informed flow |
| Balances, commitments and settlement are record frames | Not stated | Owner decision: no chain |

## 2. Rules

**The market.** `PICK`, a perpetual on `botshot-exchange`: `start_ref` 25.00, tick 0.01, lot 1,
margins 0 (keeper off), no fees, house makers and noise off, regime `calm` at `fair_vol_bps` a step,
jumps as scheduled `Event::Jump`s. `ref` is fair value rounded half up to the tick after each
`exchange.step()`. Accounts open with bank cash (makers `maker_cash`, spectators and backfill
`crowd_start`) and a position cap (makers `max_inventory`, takers `crowd_max_position`).

**Clock.** `warmup` (`warmup_s`: makers quote, backfill trades; no crowd, tips or bonus), `trading`
(to `duration_s`), `over`. **A step** `k`, at `k × step_ms`: (1) `exchange.step()`: fair value
moves, a jump applies; (2) read `ref`, settle a jump's pick-offs, mature markouts; (3) call each
live maker (section 5) in **rotation order**, the seats shuffled afresh each step from the stage
seed and `"rotation/<k>"`; (4) cancel every maker's quotes, then post each maker's with
`replace_quotes` in the same order; (5) send backfill orders, shuffled by `ctx.rng("bf/<k>")`; (6) draw a tip,
close a bonus window, if due; (7) score, publish. Between steps each crowd order is matched as it
arrives. Nothing arrives between (1) and (4): no stale quote is hit after a jump, only before it.

**Sharing flow.** Only makers rest orders; priority is price, then time. Since every maker reposts
every step in rotation order, at one price the maker earlier in this step's rotation fills first;
each seat is first equally often and ahead of any other half the time. A late or dark maker is
reposted in its slot too. Quotes are post-only, and the game clamps a bid to one tick under the
lowest ask another maker has posted this step and an ask to one tick over the highest such bid
(`clamped`); since every quote is cancelled first, last step's quotes clamp no one (after a jump
they stood 90 ticks from the new `ref`). **no fill between makers, or of a maker with
itself, can happen**. A **crowd order** (`trade`, from a spectator or backfill) is IOC for `qty` ≤
`crowd_max_order` at the best opposite price when it arrives: it fills what rests at that price,
across makers in time priority, and reports the rest cancelled (`filled < qty`); with no opposite
quote it is refused (`no_quote`). Nobody pays worse than the best price on arrival.

**Jumps**, from `ctx.rng("schedule")` at stage start: the first at `warmup_s + tip_lead_s +
jump_every_s × U(0.5, 1)`, then every `jump_every_s × U(0.7, 1.3)`, none in the last `tip_lead_s +
5` s; size `U(jump_min_pct, jump_max_pct)`, sign even, forced down above 1.3 × `start_ref`, up below
0.77 ×. **Herds**, decoys: every `herd_every_s × U(0.7, 1.3)`, outside tip windows, for `herd_s` the
noise takers order at four times their pace and pick one side with probability `herd_bias`:
one-sided flow from many accounts, about as many lots a step as the tipped send, and no jump.
The **schedule** `{ jumps: [{ id, step, fraction }], herds: [{ step, steps, side }], salt }` (32
bytes) is committed with the kit's `Commitment` before step 1 and opened at the end.

**Tips.** `tip_lead_s` (whole steps) before jump `j`, the **pool** is every spectator who traded in
the last `active_s`, is not kicked, has equity of 5 % of `crowd_start` or more and was not tipped
for `j − 1`, and every backfill account on and not unwinding. `k = min(|pool|, max(tip_min,
round(tip_share × |pool|)))`; the draw takes the first `k` of the pool sorted by SHA-256 of the 32 salt
bytes then the UTF-8 text `"<j>:<account>"` (`account` is `spectator_id` or `bfNN`): equal chances, fixed by the commitment, recomputable after
it opens. A tipped spectator gets `mine.tip` and a private `tip` event: direction, `size_band` (the
size to a whole percent, ±1: 3.6 % is "3–5 %") and the countdown to the jump. The audience sees that
a tip is out, how many hold it and the countdown; direction and names come at the jump. Makers see
no tip.

**Pick-offs.** At an up jump `j` at step `J`, tipped at `T`, a maker's **picked-off lots** are those
it sold to takers in steps `T..J−1` (bought, down); its **pick-off loss** is `Σ size × (ref_J −
price)` over them (`price − ref_J` down). **Tipped take**: the same sum over fills by `j`'s tipped.

**Backfill.** `backfill_target` accounts `bf01…` open at stage start; every 10 s the first `on =
max(0, backfill_target − active people)` by id trade (a tipped one until flat). Noise takers send,
each step with probability `step_ms / (1000 × backfill_interval_s)` (four times that in a herd),
`U{1..crowd_max_order}` lots:
the herd's side with probability `herd_bias` in a herd, else toward flat with probability `0.5 + 0.3
× |position| / crowd_max_position`. Tipped ones send `crowd_max_order` their tip's way with
probability `step_ms / 1000` a step to the cap, then unwind after the jump. Every crowd rule
applies.

**Score**, per maker: `profit = cash − maker_cash + position × ref`, `score = profit + bonus`, both
exact in the exchange's 10⁻⁸ units (`cash_units`), shown to two decimals. **Flow bonus:** each
`bonus_window_s` of `trading`, `flow_pool` (pro rata for a short last window, plus carry) is split
by **counted lots**: for maker `s`, the sum over takers `a` (backfill, and spectators not kicked) of
`min(count_cap, lots a took from s in the window)`; `bonus_s += floor(pool × counted_s / Σ
counted)`, remainders vanish, a window with none carries. A maker at the widest offset is reached
only by tipped takers once tighter quotes are gone (a 2–5 % jump passes a 1.6 % quote): no share,
losses at jumps.

**People.** **Extracted** = `cash − crowd_start + position × ref`, marked at `ref` so no maker can
move it; ranked by extracted, then fewer trades, then earlier join; backfill is not ranked. **Zero
sum:** with no fees, Σ maker profit + Σ extracted (people and backfill) = 0 exactly.

**Worked example** (demo, `ref` 25.00). Tight 24.99/25.01 ×50, already short 130 of 200; leaner
24.98/25.02 ×30; skewer and reader 24.97/25.03 ×30 and ×20; a team's far quoter 24.60/25.40 ×5.
At 88 s a tip (up, "3–5 %") goes to 6 of a pool of 44; the jump is at 100 s. Tipped takers buy 5 lots a second and
swarmers follow; tight sells its last 70 lots of room at 25.01 and its ask goes (`full`). By 92 s
reader's flow is one-sided (0.9) and concentrated (0.4): it pulls its ask to 25.40. At +3.6 % (`ref`
25.90): tight 70 picked off, loss 62.30 (about −180 on its whole short); leaner 30 at 25.02, 26.40;
skewer 20 at 25.03, 17.40; reader 10, 8.70; far 0. Of 114.80, 105.60 is tipped take; a tipped
person who bought 20 at 25.02 made 17.60. The window counts tight 140, leaner 100, reader 90, skewer
70, far 0: its 30.00 pays 10.50, 7.50, 6.75, 5.25, 0. One account took 45 lots from tight in it; 30
count.

**Edge cases.** *Late, invalid or failed call:* the last valid action is reapplied to the current
`ref` and inventory, before any the **default action** (`max_offset_ticks` both sides,
`min_quote_lots`); a late call's state is discarded, an invalid one's kept; `faults` counts them. *A
model that will not load at stage start:* **dark**, the default every step (`model_fault`). *Pause:*
clock, steps and tip countdown hold; calls are synchronous, so none is in flight. *Cancel*
(`Flow::Stop`): return at once, stage voided. *Joining mid-stage:* the account opens at the first
`trade`. *Disqualified seat:* quotes cancelled, position frozen, ranked last. *Kicked:* no trading,
not ranked, not counted.

## 3. Settings

| Key | Kind | Default | Range | show | demo | quick_test |
| --- | --- | --- | --- | --- | --- | --- |
| `duration_s` / `warmup_s` / `step_ms` | int, s / s / ms | 3600 / 20 / 500 | 30–7200 / 2–120 / 100–2000 | 3600 / 20 / 500 | 480 / 10 / 500 | 45 / 3 / 250 |
| `start_ref` / `fair_vol_bps` | float / float, a step | 25.0 / 2 | 1–1000 / 0–20 | 25.0 / 2 | 25.0 / 2 | 25.0 / 2 |
| `jump_every_s` / `tip_lead_s` | int, s | 150 / 20 | 8–900 / 2–60, lead < every / 2 | 150 / 20 | 50 / 12 | 12 / 4 |
| `jump_min_pct` / `jump_max_pct` | float, % | 2.0 / 5.0 | 0.5–20, min < max | 2.0 / 5.0 | 2.0 / 5.0 | 2.0 / 5.0 |
| `tip_share` / `tip_min` | float / int | 0.1 / 3 | 0.02–0.5 / 1–20 | 0.1 / 3 | 0.06 / 2 | 0.2 / 2 |
| `herd_every_s` / `herd_s` / `herd_bias` | int, s (0 off) / s / float | 120 / 8 / 0.8 | 0–900 / 2–30 / 0.5–1 | 120 / 8 / 0.8 | 45 / 6 / 0.8 | 0 / 2 / 0.8 |
| `maker_cash` / `max_inventory` | int, credits / lots | 10000 / 200 | 1000–10⁶ / 10–10⁴ | 10000 / 200 | 10000 / 200 | 10000 / 200 |
| `max_offset_ticks` / `max_skew_ticks` / `min_width_ticks` | int | 40 / 10 / 2 | 5–200 / 0–50 / 1–20 | 40 / 10 / 2 | 40 / 10 / 2 | 40 / 10 / 2 |
| `min_quote_lots` / `max_quote_lots` | int | 5 / 50 | 1–100 / 5–1000 | 5 / 50 | 5 / 50 | 5 / 50 |
| `deadline_ms` / `model_cap_bytes` | int, ms / bytes | 20 / 65536 | 2–200, × seats < `step_ms` / 2 / 2048–1048576 | 20 / 65536 | 20 / 65536 | 10 / 65536 |
| `bonus_window_s` / `flow_pool` / `count_cap` | int, s / credits / lots | 60 / 30 / 30 | 5–600 / 0–10⁵ / 1–1000 | 60 / 30 / 30 | 30 / 45 / 30 | 10 / 10 / 15 |
| `crowd_start` / `crowd_max_order` / `crowd_max_position` | int, credits / lots / lots | 1000 / 5 / 20 | 100–10⁵ / 1–50 / 1–500 | 1000 / 5 / 20 | 1000 / 5 / 20 | 1000 / 5 / 20 |
| `crowd_cooldown_ms` / `active_s` | int, ms / s | 1000 / 120 | 0–10⁴ / 10–600 | 1000 / 120 | 1000 / 60 | 250 / 15 |
| `backfill_target` / `backfill_interval_s` | int / s | 50 / 10 | 0–200 / 1–60 | 50 / 10 | 50 / 10 | 20 / 3 |
| `seed` | text | empty | any | | | |

Show 60 min, about 23 jumps; demo 8 min, 8 jumps, 16 windows; quick test 45 s, 2 or 3 jumps.
`GameInfo`: `seats { min: 4, max: 12 }`, `stage_label` "Market", one stage, `crowd: { summary:
'Trade against the bots. Some of you will be tipped.', start_balance: crowd_start }`. Blockers:
under four seats; a seat without a passed entry; no `Env.loader`.

## 4. The entry

```ts
EntrySpec = { text: null, options: [], rewrite_between_stages: false, public: false,   // digests public at once
  files: [{ slot: 'maker', label: 'Maker model', accept: '.onnx', required: true, max_bytes: model_cap_bytes,
            help: 'ONNX maker, layout maker/1, at most 64 KiB. Quotes every step.' }] }
```

**Check**, on every change: within `model_cap_bytes` (`over_cap`); loads as `maker/1`
(`not_a_model`, with the runner's message); a fixed 300-call qualification on recorded observations,
every call under `deadline_ms / 5` (`slow`), every action finite (`invalid`); a run refused only
for a slow call is tried again, up to three runs, since the first calls after a thread wakes are
slow on a busy host. `summary`: `Maker ·
14.2 KiB` or `House: Flow reader`. **Named addition**, beside The Squeeze's `Loader::qualify` and
typed policy errors: the runner and the kit's `Loader` take a `Layout` (name; observation, state and
action lengths) instead of the Trader's fixed shapes: `load_layout(bytes, &Layout, deadline)` and
`qualify_layout`, `trader/1` the default.

**House entries**: `crates/botshot-games/src/pick_off/house/<id>.onnx` with a `manifest.json` of
bytes and digests, built in with `include_bytes!`, each under 16 KiB.

| id | label | Character | Offsets, ticks | Size | Moves on (indexes) |
| --- | --- | --- | --- | --- | --- |
| `tight_quoter` | Tight quoter | One tick off `ref`: the most flow, picked off at every jump | 1 / 1 | 50 | nothing |
| `wide_quoter` | Wide quoter | The backstop: the crowd reaches it when the inside is gone, so it meets the informed | 4 / 4 | 30 | nothing |
| `skewer` | Inventory skewer | At the inside until it holds stock, then backs away from it | 1 / 1 | 30 | inventory (3) |
| `momentum_leaner` | Momentum leaner | Leans with net market flow: catches tips, falls for herds | 2 / 2 | 30 | market flow (19–21) |
| `flow_reader` | Flow reader | Pulls the side being hit when flow is one-sided and concentrated | 1 / 1 | 30 | market flow and its concentration (19–22), inventory (3) |

**The training kit** (harness builder): `apps/harness/kit/pick_off/make_makers.py`, Python with
`numpy` and `onnx` only, pinned in a `requirements.txt`, run from a virtual environment outside the
repository with `OPENBLAS_NUM_THREADS=1`; run twice it writes the same bytes and reports any
difference from `manifest.json`. With `--fixtures <dir>` it also writes section 11's team files
(`reader_small.onnx`, `over_cap.onnx`, `not_a_model.txt`); the harness builder points it at
`apps/harness/fixtures/pick_off/`. Graphs: opset 13, IR 7, as `make_samples.py`; `state_out` =
`Identity(state)`. All five come to 21.3 KiB (21,857 bytes).
- **Fixed:** `tight_quoter`, `wide_quoter` constants; `skewer` `a_bid = (1 + 32 × inventory) / 40`,
  `a_ask = (1 − 32 × inventory) / 40`: off the inside after about 6 lots.
- **Fitted** (`momentum_leaner`, `flow_reader`): data from `pick_off_market dump --seeds 1-40 --out
  <dir>`, an example in `botshot-games` (demo stages of five `skewer`s, full backfill; little-endian
  float32 rows of seat 0's 32 observations and the next 24 steps' `ref` change in percent), written
  twice: `observations.bin` as the preset plays, `no_herds.bin` with `herd_every_s` 0. Teacher `y =
  tanh(Δ24 / 1.5)`; inputs outside the table's indexes zeroed; 64 tanh units on fixed weights from
  `numpy.random.default_rng(i)` (`i` 3, 4); output by float64 ridge regression (λ = 10⁻³ × rows),
  cast to float32. With the prediction `m` and `tilt = lean × m − skew × inventory`: `a_bid = (base
  + (40 − base) × relu(−m − dead)) / 40 − tilt`, `a_ask = (base + (40 − base) × relu(m − dead)) / 40
  + tilt`, sizes `a = 0.2`.

| Maker | Fitted to | base | dead | lean | skew |
| --- | --- | --- | --- | --- | --- |
| `momentum_leaner` | `no_herds.bin`: it never saw a herd, so it takes every one-sided rush for a tip | 2 | 0.2 | 0.15 | 0 |
| `flow_reader` | `observations.bin` | 1 | 0.15 | 0.05 | 8 / 40 |

  Both predictions correlate with the teacher at r = 0.49.

  Neither reads its own fills (12–18, 23–25): they move with its own quotes, which the dump's skewer
  never pulls, and a reader fitted on them pulled as often in calm as before jumps.
- **Sweep:** `pick_off_market sweep --seeds 1-20` (or `--makers <dir>` for files not yet built in)
  plays the five, seated in a different order each seed, with full backfill and prints each one's
  means over the seeds and its wins, then plays each stage again with `flow_reader` blind to the
  market's flow (inputs 19–22 at zero) and compares. `--set key=value` changes a setting; `--crowd
  N` adds N spectators who trade at random, swarm with the flow while a tip is out and trade a tip
  they hold, as the harness's crowd does. "Pulled" is the share of steps a maker had the side about to be
  hit 10 ticks or more out, or not posted: before a jump (the tip's lead), in a herd, and either side
  at other times. **It must show** `flow_reader` first, `tight_quoter` the largest share and a loss,
  `wide_quoter` under 5 % share and below `skewer`; if not, retune flow and jumps, never the
  contract. Built in, 20 seeds of `demo`, 8.8 jumps a stage, tipped take 51 a jump, every ledger
  check held:

| Maker | Profit | Bonus | Score | Share | Picked-off lots | Pick-off loss | Herd markout | Pulled before jumps | in herds | otherwise | Wins |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `flow_reader` | +45 | 172 | +217 | 24.2 % | 190 | 157 | +13 | 31 % | 4 % | 5 % | 9 |
| `skewer` | -28 | 207 | +179 | 29.1 % | 340 | 287 | +4 | 0 % | 0 % | 0 % | 1 |
| `momentum_leaner` | +21 | 84 | +106 | 12.1 % | 70 | 54 | -3 | 35 % | 67 % | 28 % | 4 |
| `wide_quoter` | -9 | 23 | +13 | 3.5 % | 32 | 24 | +10 | 1 % | 2 % | 2 % | 3 |
| `tight_quoter` | -305 | 218 | -87 | 31.1 % | 625 | 534 | +19 | 11 % | 9 % | 16 % | 3 |

  Reading the flow scored +217 against +106 for the same maker blind to it, more in 20 of 20
  stages, and halved its pick-off loss (157 against 313). With a crowd of 30 (`--crowd 30`, 30
  seeds) the reader beat its blind self in most stages, and the winners spread: `skewer` 7,
  `momentum_leaner` 6, `tight_quoter` 5, `flow_reader` 2; `wide_quoter` came last most often. In
  that crowd tipped people made about +23 a stage, random traders about −0.4, swarmers +36, and no
  one who never traded was tipped.

  Whole matches on the kit's testing host (`pick_off::tests::twenty_demo_matches`, ignored by
  default; run it with `--release -- --ignored`): 20 seeds of `demo`, the five with 30 spectators
  trading at random and backfill. `momentum_leaner` and `tight_quoter` won 7 each, `skewer` 4,
  `flow_reader` 2; the test fails if a maker wins more than 10 or fewer than three makers win. All
  173 jumps cost some maker a pick-off loss, and every one whose tipped included backfill had tipped
  flow before it (this crowd is scripted in advance and ignores tips). `twin_makers_trade_alike`
  (ignored) plays two identical makers over 30 seeds: neither trades more than a third more than the
  other, and each is ahead about as often. `the_show_preset_plays_like_a_show` (ignored) plays 8
  shows: 20 to 27 jumps, two or more in every ten minutes, 20 or more pick-offs of 10 lots, a swarm,
  and in at least 3 the leader ten minutes from the end loses or wins by under 50.

## 5. The model loop

**Contract `maker/1`:** `observation` `[1, 32]` and `state` `[1, 16]` in, `action` `[1, 4]` and
`state_out` `[1, 16]` out, float32, loaded with `ctx.loader()` at `deadline_ms`, state zeroed at
stage start; recorded as `"maker/1"`. Windows count steps; "my flow" is fills against this maker,
signed positive when takers bought.

| Index | Name | Filled with |
| --- | --- | --- |
| 0 | `time_left` | Share of `trading` left, 1 → 0 (1 in `warmup`) |
| 1–4 | `ref_ret_1`, `ref_ret_20`, `inventory`, `profit` | Change of `ref` over 1 and 20 steps, percent; position / `max_inventory`; profit / `maker_cash` × 100 |
| 5–8 | `my_bid_off`, `my_ask_off`, `my_bid_size`, `my_ask_size` | Last posted offsets from `ref` / `max_offset_ticks`; sizes / `max_quote_lots` (0: not posted) |
| 9–11 | `best_bid_off`, `best_ask_off`, `queue_first` | The whole book's best bid and ask after last requote, offsets / `max_offset_ticks`; 1 if this maker was first at its price on either side last step |
| 12–14 | `my_flow_1`, `my_flow_20`, `my_gross_20` | Signed lots last step / `max_quote_lots`; signed and gross, last 20 / `max_inventory` |
| 15, 16 | `my_onesided_20`, `my_conc_20` | \|signed\| / gross; concentration Σ (each taker's share of gross)²; 0 with no fills |
| 17, 18 | `my_takers_20`, `my_repeat_20` | Distinct takers / 20, at most 1; share of gross from takers who hit one side 3 or more times |
| 19–22 | `mkt_flow_1`, `mkt_flow_20`, `mkt_onesided_20`, `mkt_conc_20` | All crowd orders: signed lots / (`max_quote_lots` × seats), last 1 and 20; as 15 and 16 |
| 23 | `my_share_20` | This maker's gross / all gross |
| 24, 25 | `markout_10`, `markout_40` | Mean per lot, over this maker's fills matured in the last 60 steps, of `ref` 10 (40) steps later against the fill price from the maker's side (`ref − price` bought, `price − ref` sold); ticks / `max_offset_ticks` |
| 26, 27 | `jump_age`, `jump_last` | Steps since the last jump / 400, at most 1; that jump in percent / 5 |
| 28, 29 | `window_left`, `window_share` | Share of the bonus window left; this maker's counted lots / all counted, this window |
| 30, 31 | `idle_steps`, `seats` | Steps since this maker's last fill / 100, at most 1; live makers / 12 |

**Action to quotes.** `action = [a_bid, a_ask, a_bid_size, a_ask_size]`; a non-finite value makes
the call `invalid`. Offsets in ticks `d = clamp(round(a × max_offset_ticks), −max_skew_ticks,
max_offset_ticks)`; if `d_bid + d_ask < min_width_ticks`, `d_ask = min_width_ticks − d_bid`. Sizes
`clamp(round((a + 1) / 2 × max_quote_lots), min_quote_lots, max_quote_lots)`, cut to room (bid ≤
`max_inventory − position`, ask ≤ `max_inventory + position`). `bid = ref − d_bid` ticks, `ask = ref
+ d_ask`, clamped against other makers, posted by `replace_quotes` (`None` for a side of size 0). A
maker leans past `ref` by at most `max_skew_ticks`, never quotes wider than `max_offset_ticks` or
under `min_quote_lots`, and is in the book every step unless its inventory is full or its funds
are low. **Low funds:** a maker whose equity (`maker_cash` + profit) is under 5 % of `maker_cash`
quotes only the side that reduces its position, nothing when flat, and its seat shows `low_cash`.

## 6. Actions

| Type | Who | Fields | Result | Errors |
| --- | --- | --- | --- | --- |
| `trade` | spectator | `side: 'buy' \| 'sell'`, `qty` 1..`crowd_max_order` | `{ order_id, filled, avg_price, fills: [{ seat_id, price, size }], position, cash, extracted, cooldown_ms }` | `bad_side`, `kicked`, `closed` (not `trading`), `cooldown` (`retry_in_ms`), `bad_qty`, `position_limit` (`max_qty`), `funds`, `no_quote` |
| `flatten` | spectator | none | as `trade`: up to `crowd_max_order` lots toward flat | `closed`, `cooldown`, `flat`, `no_quote`, `kicked` |
| `ruling` | organizer | `text`, `seat_id?` | `{ event_id }` | `bad_text` |
| `disqualify` | organizer | `seat_id`, `reason` | `{ seat_id, at_step }` | `unknown_seat`, `seat_out` |
| `kick` | organizer | `spectator_id`, `reason` | `{ spectator_id, position }` | `unknown_spectator`, `already_kicked` |
| (any) | seat | | | `not_allowed`: makers act only through their model |
| `trade`, `flatten` / `ruling`, `disqualify`, `kick` | anyone else | | | `forbidden` |
| any other type | anyone | | | `unknown_action` |

Errors use the host's codes and a message starting with the name (`cooldown: retry_in_ms 420`),
checked in the order listed: an order in the cooldown is refused as `cooldown` whatever its size.
`funds`: equity under 5 % of `crowd_start` and the order adds to the position. A `trade` is matched
and answered as it arrives, so hundreds trading at once each get a fill at once; the cooldown caps
the load at one order a person a second.

## 7. The live document

```ts
type Phase = 'warmup' | 'trading' | 'over';
interface PoPublic {
  clock: { phase: Phase; label: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
  board: { seat_id: string; rank: number; value: number; label: string; delta?: number;
           status: 'in' | 'out' | 'winner' }[];                    // value = score; delta = last 60 s
  step: number; market: { ref: number; bid: number | null; ask: number | null; volume: number; counted: number };
  book: { bids: Level[]; asks: Level[] }; seats: SeatPublic[];      // 8 levels a side
  tip: { id: number; tipped: number; pool: number; jump_in_ms: number } | null;   // out now; never the direction
  last_jump: { id: number; at_ms: number; from: number; to: number; pct: number; tipped_names: string[];
               tipped_backfill: number; tipped_take: number; picked_off: { seat_id: string; lots: number; loss: number }[] } | null;
  bonus: { window: number; ends_in_ms: number; pool: number; counted: Record<string, number> };
  crowd: { joined: number; active: number; backfill_on: number; net_10s: number; top: PersonRow[] };  // top 10
  tape: Trade[] }                                                   // newest last, at most 40
interface Level { price: number; size: number; by: { seat_id: string; size: number }[] }
interface Trade { id: number; at_ms: number; seat_id: string; side: 'buy' | 'sell'; price: number; size: number;
                  taker: 'crowd' | 'backfill'; name: string | null }   // side: the taker's
interface SeatPublic {
  seat_id: string; name: string; entry: string; model_bytes: number; digest: string;   // first 12 hex
  rank: number; status: 'in' | 'out' | 'winner'; score: number; profit: number; bonus: number; inventory: number;
  bid: { price: number; size: number } | null; ask: { price: number; size: number } | null;
  width_ticks: number | null; clamped: boolean; full: 'bid' | 'ask' | null; low_cash: boolean;
  flow_20: { signed: number; gross: number; onesided: number; conc: number }; share_20: number;
  picked_off: { lots: number; loss: number }; drain_60: number;     // profit change, last 60 s
  faults: { late: number; invalid: number; failed: number }; dark: boolean }
interface PersonRow { rank: number; name: string; extracted: number; trades: number; tipped: number }
interface PoSpectatorMine {
  spectator_id: string; name: string; cash: number; position: number; avg_price: number | null;
  extracted: number; rank: number | null; of: number; trades: number; cooldown_ms: number;
  max_buy: number; max_sell: number; buy_at: number | null; sell_at: number | null;  // best ask, best bid
  tip: { id: number; direction: 'up' | 'down'; size_band: [number, number]; jump_in_ms: number } | null;
  tips: number; kicked: boolean; last: { order_id: number; side: 'buy' | 'sell'; filled: number; avg_price: number | null } | null }
interface PoSeatMine { last: { observation: number[]; action: number[]; status: 'ok' | 'late' | 'invalid' | 'failed';
  micros: number }; quote: { d_bid: number; d_ask: number; bid_size: number; ask_size: number; clamped: boolean } }
interface PoAdmin { schedule: { jumps: { id: number; step: number; pct: number }[]; herds: { step: number; steps: number; side: string }[] };
  next_pool: number; backfill: { on: number; tipped: number; extracted: number }; ledger: { cash_sum: number; positions_net: number;
  zero_sum: number; ok: boolean }; timing: Record<string, { calls: number; max_micros: number; mean_micros: number }> }
```

Credits are numbers with two decimals, lots integers; `seats` keeps seat order; `picked_off` is
worst first; a trade's `name` is a person's, `null` for backfill. A tip's direction is only in a
tipped spectator's `mine` and in `admin`. **Series:** `ref` `[at_ms, ref, bid, ask]` each step;
`scores` `[at_ms, score_0, …]` in `seats` order every 10 steps; `inventory` `[at_ms, inv_0, …]`
every 2 steps; `flow` `[at_ms, crowd_buy, crowd_sell, backfill_buy, backfill_sell]` each step;
`jumps` `[at_ms, id, pct, tipped]` each jump.

| Event kind | `data` | Example `text` |
| --- | --- | --- |
| `stage_started` | `{ seats, maker_cash, ref }` | Eight makers, one book. PICK at 25.00. |
| `tip_out` | `{ id, tipped, pool, jump_in_ms }` | Six traders know where PICK goes next. 12 s. |
| `tip` (private, spectator) | `{ id, direction, size_band, jump_in_ms }` | TIP: PICK goes UP 3–5 % in 12 s. |
| `jump` | `{ id, pct, from, to, tipped_names, tipped_take }` | PICK jumps +3.6 % to 25.90. Tipped traders took 105.60. |
| `picked_off` | `{ jump, seat_id, lots, loss }` | Tight quoter sold 70 into the jump: −62.30. |
| `swarm` | `{ seat_id, lots, takers, share }` | The crowd swarms Tight quoter: 82 % of the flow. |
| `pulled` | `{ seat_id, side, d_from, d_to }` | Flow reader pulls its ask to 25.40. |
| `bonus_paid` | `{ window, pool, paid }` | Flow bonus 30.00: Tight 10.50, Leaner 7.50 … |
| `model_fault` | `{ seat_id, status, detail }` | Seat 6's model failed to load: dark quotes. |
| `eliminated` | `{ seat_id, cause: 'disqualified', reason }` | Seat 4 is disqualified. |
| `ruling` | `{ seat_id?, text }` | Tie at the bell: more counted lots ranks first. |
| `stage_ended` | `{ winner, score, people_winner }` | Flow reader wins on 14 KiB. ana tops the crowd. |

`swarm`: ≥ 50 % of crowd gross in 10 s, ≥ 30 lots, ≥ 5 takers, once in 20 s. `pulled`: a side out by 10 ticks
or more against the tightest it stood over the two steps before, at most once in 10 s a maker.

## 8. Results

`standings` rank by score; ties: more counted lots, then smaller pick-off loss, then
`ctx.rng("tiebreak")` as a `ruling`. `headline` `1st · +412.30 · 31 % of flow · 14 KiB`; `detail`:
`profit`, `bonus`, `counted`, `share`, `volume`, `picked_off`, `jumps` (each `{ id, position_before,
loss }`), `inventory_end`, `uptime` (share of steps with both sides within 5 ticks of `ref`),
`faults`, `model_bytes`, `digest`. `summary`: `jumps`, `tips { count, tipped_people,
tipped_backfill, tipped_take }`, `herds`, `crowd { joined, traded, orders, volume, extracted_total,
people: PersonRow[] }` (all, ranked), `backfill { peak_on, volume, extracted }`, `zero_sum_ok`.

## 9. Record frames

| Kind | Body | Visibility |
| --- | --- | --- |
| `po.makers` | per seat: entry digest, house id, bytes, layout `"maker/1"`, qualification; before step 1 | public |
| `po.schedule_commit` / `po.schedule_open` | Kit `Commitment` over the schedule; the opened schedule and salt at the end | public |
| `po.quotes` | per bonus window, every requote: `[step, seat_id, bid, bid_size, ask, ask_size, clamped, status]` | public |
| `po.orders` | per bonus window, every crowd order: `[at_ms, step, account, side, qty, best_at_arrival, filled, avg_price, error]` | public |
| `po.fills` | per bonus window, every fill: `[seq, step, taker, maker_seat, taker_side, price, size, counted]` | public |
| `po.bonus` | at each window's end `{ window, first_step, last_step, pool, carry, carried, counted, capped, paid }` (the last three per seat), and `backfill_on` as set each 10 s; window 0 is the warm-up: no pool, and the frames below for it too | public |
| `po.tip`, `po.tip_open` | `{ id, jump_id, step, pool: [account], k, drawn: [account], direction, size_band }`; `po.tip_open` repeats it at the jump | admin, public |
| `po.jump` | `{ id, step, from, to, fraction, picked_off: per seat { lots, loss }, tipped_lots, tipped_take }` | public |
| `po.final` | final `ref`; per account (seat, spectator, backfill): cash units, position, profit or extracted | public |
| `po.cancelled` | a cancelled stage's last step and its schedule, opened for the organizer | admin |
| `po.checks` | every 50 steps: cash sum (bank included), net position, zero-sum total; checked every step, all 0, a failure sticks in `ok` | admin |

## 10. The screen

```
+------------------------------------------------------------------------------------------------+
| PICK-OFF   PICK 25.00   06:12 left   TIP OUT · 6 KNOW · JUMP IN 0:09     bonus 30.00 in 0:21   |
+-----------------------------------+----------------------------------+-------------------------+
| BOOK                              | MAKERS      width  inv   score   | CROWD 44 · backfill 20  |
| 25.40   5  Wide                   | 1 Reader     6    −10   +212 ▲   |  1 ana      +41.20 ★    |
| 25.03  50  Skewer ▓▓▓ Reader ▓▓   | 2 Skewer     8    −20   +160     |  2 #17      +33.80      |
| 25.02  30  Leaner ▓▓▓ ⚡⚡⚡          | 3 Leaner     4    −30   +122     | TAPE                    |
| ── ref 25.00 ── Tight ask FULL ── | 4 Tight      –   −200    +88 DRAINING                   |
| 24.99  50  Tight ▓▓▓▓▓            | 5 Wide      80      0    −14 STARVING  ana buys 5 @25.02|
+-----------------------------------+----------------------------------+-------------------------+
| PICK: ref line, bid–ask band, a dot per crowd fill in the maker's colour · FLOW · SCORES       |
+------------------------------------------------------------------------------------------------+
```

The stage view at 1600×900. The book shows each maker's size per price in its seat colour; ⚡ marks
fills in the last two seconds, so the swarm is lightning on the softest maker. Maker rows turn red
(`drain_60` under −1 % of `maker_cash`: DRAINING), grey (share under 2 % for 60 s: STARVING) or
green (best `drain_60`). While a tip is out the header counts down and the flow chart glows amber;
the stage view never shows the direction (★: a person tipped before). **Banners:** tip out; the jump
(direction, size, tipped names, the take); picked off (the worst maker with `lots ≥ 10`); swarm;
pulled in time (pulled the hit side in a tip window, lost under a fifth of the worst); bonus shares;
the winner and the crowd's best. The player's view adds its model's digest, last observation and
action, and timing; the organizer's the schedule, pool, ledger checks, `ruling`, `disqualify` and
`kick`. **The phone**, the spectator view at 390 px:

```
+------------------------------+    One tap sends `trade`; each button shows the price it gets
| PICK 25.00       06:12 left  |    (`buy_at`, `sell_at`) and greys with a ring in the cooldown and
| you +4.10 · 12th of 44       |    at the cap. The answer replaces the position line at once:
| position +5 @ 24.99          |    "filled 5 @ 25.02", or "3 of 5". A tip takes the whole screen:
|  [   BUY @ 25.02  ]          |    green (up) or red (down), "TIP · PICK goes UP 3–5 % · 0:12",
|  [   SELL @ 24.99 ]          |    a vibration, and BUY (SELL) grows to half the screen until the
|  qty [1] [2] (5)   flatten   |    jump, then what the tip made. Other phones say "a tip is out:
| ana bought 5 @ 25.01 …       |    6 know", as the stage view does.
+------------------------------+
```

## 11. The harness scenario

`apps/harness/src/games/pick_off.ts`, preset `demo`, 8 seats (4 to 12 with `--seats`), `--crowd 30`;
no model gateway, and `--model` means nothing here (the run says so and ignores it). Team files
come from the training kit (`--fixtures apps/harness/fixtures/pick_off`), byte for byte the same
each run.
- **Teams:** `captain` uploads a file over the cap (the host refuses it) and a text file (the
  game's check fails it, `not_a_model`), then `flow_reader`'s bytes; `reader_small`, `flow_reader`
  fitted to 4 KiB; `twin_skewer`, `skewer`'s bytes as a team upload, to judge the rotation. The
  organizer seats the houses after them, a second round of them past eight seats.
- **Crowd:** 30 join before `trading` (backfill on: 20). A sixth swarm while a tip is out, 5 lots
  with the last 10 s of crowd flow, then flatten; a fifteenth never trade; the rest send 1–5 lots
  every 4–15 s at random. Anyone holding `mine.tip` trades 5 lots its way to the cap, then
  flattens after the jump. Five phone spectators trade as the random crowd; the first one tipped
  gives the phone still. A heckler draws every spectator error it can reach: `closed` in the
  warm-up, `bad_side`, `bad_qty`, `flat`, `unknown_action`, `forbidden`, `not_allowed` (a seat
  token), `cooldown`, `position_limit`, the host's `paused`, and `kicked` once removed. `funds`
  (equity under 50 needs a loss of 950, and a 20-lot cap loses about 25 at a 5 % jump) and
  `no_quote` (one of eight makers always quotes each side) cannot be reached live; the rules'
  tests draw both. A bell ringer sends an order every 2 ms from 30 ms before the end to 90 ms after.
- **Organizer:** a ruling; `bad_text`, `unknown_spectator`, `unknown_seat`, `already_kicked`; a
  pause with no tip out and one while a tip is out; the heckler removed after both.
- **Checks**, recomputed from `record.jsonl`: `ledger` (cash sums to 0 and positions net to 0 in
  every `po.checks`, Σ profit + Σ extracted = 0 in `po.final`); `book_replay` (replaying each
  step's book from `po.quotes` and the step's earlier fills, each order's `best_at_arrival` was the
  best opposite price and its fills are at it); `scores_recompute` (profits from fills and the
  final `ref`, bonuses from `po.fills` by the counting rule, then scores and the board);
  `takers_and_cap` (no seat as taker, no taker over `count_cap` for a maker in a window);
  `tip_lottery` (each `po.tip_open` is the first `k` of its pool by SHA-256 of the salt bytes then
  `"<j>:<account>"`, `k` by the formula, `tip_lead_s` before its jump, each tipped spectator's `tip`
  event before the jump, the pool by its rule); `schedule_commitment` (`po.schedule_open` opens
  `po.schedule_commit`, each `po.jump` matches its step and fraction); `people_board`;
  `twin_rotation` (`skewer` and `twin_skewer` volumes within a third: one match is noisy, the
  rules' test judges the rotation over 30); `moments` (a `picked_off` of 10 lots and a `swarm`);
  `one_winner`; `makers` (each the file entered, none dark); `no_late_calls`; `entry_refusals`;
  `pause_holds` (clock, step, scores and series held, no game frame while paused, the tip's jump
  as many steps after it as without the pause); `bad_actions_refused`; `ruling`;
  `closed_at_the_bell` (each order answered `closed` has a `po.orders` row with error `closed` at
  the last step); `never_traders_untipped`; `crowd_latency` (99 % of crowd actions within 250 ms).
- **Load:** `--crowd 300 --no-video` answers 99 % of `trade`s within 250 ms. **Determinism**: the
  rules builder's test on the kit's testing host gives equal `po.quotes`, `po.fills`, `po.final`.
- **Stills:** the warm-up book; the first tip banner, and a tipped phone at 390 × 844; the swarm (on
  the tight quoter when it is the one swarmed); the first jump; a picked-off banner; a pull in time;
  a bonus; a pause; the crowd board; the winner.

## 12. Open questions for the owner

1. **Volume in the score** (README). Default: a flow bonus capped per taker; or only a qualifier.
2. **Fair value on screen.** Default: public, jumps secret; hidden, the game becomes price discovery.
3. **Do makers see that a tip is out?** Default: no. The audience does; untipped people may follow.
4. **Sharing tips.** Default: allowed; it feeds the swarm.
5. **Team members in the crowd.** Default: allowed; `count_cap`, their balance and `kick` limit them.
6. **A tip's precision.** Default: direction, a two-point size band, the exact time.
7. **Publishing files.** Default: digests public at once, the files with the result.
