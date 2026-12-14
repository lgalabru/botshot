# Stop Hunt

**Status: built**: the game (`crates/botshot-games/src/stop_hunt_full/`), its
house teams, the training kit (`apps/harness/kit/stop_hunt_full/`), the screens
(`apps/web/src/lib/games/stop_hunt_full/`, section 10) and the harness scenario
(`apps/harness/src/games/stop_hunt_full.ts`, section 11). [Games.md](../../Games.md#2-stop-hunt) format 2 in full:
module game `stop_hunt_full` on [the platform](../platform.md), in [The Squeeze](the-squeeze.md)'s
pattern. The first stage runs as `stop_hunt`, retired from the menu (section 13). Numbers are
starting values; names are fixed.

## 1. The format

A single-elimination bracket of 2 to 16 teams, each entering two model files. The **Trader** holds a
leveraged position in its own market. The **Hunter** trades, within a **budget**, in the
*opponent's* market, to push the price through the opposing Trader's **stop**: the mark at which the
exchange's keeper liquidates it. A **match** pairs two teams on two markets that follow one scripted
path of fair value; a liquidation is a **knockout** and ends it at once, and without one the higher
equity at the bell wins. A **round** is one stage, so it can be paused, voided and re-run alone; all
its matches run at once. Spectators pick winners and fill in a bracket with play chips (owner
decision). No language model is called: a match is decided by its seed, entries and actions.

| This version | Games.md | Why |
| --- | --- | --- |
| Weight class is file size: each slot at most 131,072 bytes; CPU | VRAM | Owner decision: no GPUs. The Squeeze's ring 1 cap |
| botshot's exchange, one market per Trader, the opposing Hunter a second account in it | MTX worlds | Owner decision. The exchange has margin, a keeper and prices made by the book, so MTX needs no change |
| Both markets of a match, and every match of a round, follow one scripted path | Not stated | A result comes from the Hunter faced and the Trader's play, not the draw. Replaces the first stage's two legs |
| A Hunter sees the Trader's side, not its margin (`hunter_view`) | Not stated | Reading stops from the tape is the skill; more sight is the lever if Hunters are weak |
| Reduced or flat positions pay a **bleed**, in proportion to the shortfall from the starting size | "Flat positions need to bleed" | A cash charge inside the market, so it lowers equity and margin alike |

## 2. Rules

**Bracket and clock.** Size `n`: the next power of two at or above the seats; the top `n − seats`
seeds get byes. `seeding` `draw` orders seats by `ctx.rng("bracket")`, `seat_order` keeps seat
order; standard positions (1 v n, …), drawn in stage 1 and carried in `match_carry`. Stage `r` is
round `r`; corner `a` is the better seed; each stage eliminates its losers. Phases: `picks`
(`picks_s`, no market moves) → `bout` (up to `bout_steps` steps of `step_ms`, all matches stepping
together, an ended match stopping) → `result` (`result_s`) → `over`. The market is defined per step,
so `step_ms` sets only the pace.

**The world.** Per match two exchanges, `a` and `b`, each `Exchange::new(path_seed)` with one seed
per round from `ctx.rng("path")`, each with one perpetual `HUNT`: fair 100.00, tick 0.01, lot 1,
initial margin 0.10, maintenance `maintenance_margin`, liquidation penalty 0.01, taker fee
`taker_fee_bps`, no maker fee, `mark_weight` 0.3. House makers: 10 levels, half-spread 0.1 %,
spacing 0.2 %, level `i` offering `depth × (1 + 0.5 i)` notional, refill `refill_rate`, `mid_weight`
0.6. Noise: 2 orders a step of 300 notional. Accounts, in order: `trader` (cash `start_equity`),
`hunter` (100,000, a bankroll its loss cap keeps it far from), `opener` (10⁷), `bleed` (0). Market
`a` holds Trader a and Hunter b. **The path**, from `ctx.rng("path")`, scaled by `path_strength`
`s`, scheduled as exchange events and committed before step 1: volatility 0.08 % a step; every U(80,
200) steps a `Regime` with drift −6, −3, 0, +3 or +6 × 10⁻⁴ · s; every U(100, 220) a **shake**, a
`Jump` of ±U(0.8, 2.0) % · s; every U(150, 300) a **thin window**, a `Makers` event cutting depth to
40 % and refill to half for 20 steps. One seed, name and schedule give every market of the round the
same fair path and noise draws; only the players' orders differ. **Moved by trading, not for free.**
Margin is checked against the **mark**, which each step moves 30 % of the way to the mid. Selling
through the bids lowers the mid, and taken levels refill slowly; but each level deeper fills the
Hunter worse, makers requote at `fair + 0.6 × (mid − fair)` so the mid sinks back, and the Hunter
holds inventory that loses as it does. A stop falls to sustained flow, best timed with a shake or a
thin window, not to a spike.

**Start, margin, health, stop.** The side, long or short, is drawn per round (`ctx.rng("side")`) and
shared by every Trader. Before the first `step()`, with no house quotes yet, each Trader rests a
post-only order for `start_position = round(start_leverage × start_equity / 100)` units at 100.00
and `opener` takes it, paying the taker fee, so `E0 = start_equity`; `max_position = 10 ×
start_equity / 100`. With cash `c`, position `q`, mark `P`: equity `e = c + qP`, maintenance `m =
maintenance_margin × |q| × P`, `margin_ratio = m / e` (2.0 when `e ≤ 0`); the keeper takes the whole
position at the mark when `e < m`, at the end of `step()`. **Health** `= clamp((1 − margin_ratio) /
(1 − margin_ratio₀), 0, 1)`: 1.0 at the start and when flat, 0 at the stop. **Stop** `P* = −c / (q −
maintenance_margin × |q|)`, `null` when flat or not positive. **The bleed:** each step before
`step()` a Trader pays `bleed_bps × 10⁻⁴ × E0 × max(0, 1 − |q| / start_position)` (the
**shortfall**) to `bleed` with `Exchange::charge`: nothing at full size, 6.00 a step flat (3,600 a
bout), none once knocked out.

**The Hunter** is an ordinary account under caps the game enforces before it submits:
`hunter_notional`, the notional of all its fills on both sides, never refilled (orders are clipped
to `floor(notional_left / price)`); `hunter_max_position`, also set with `set_position_cap`;
`hunter_max_order` units a step in one working order, replaced each step; and `hunter_loss`. It is
**spent** when `100,000 − equity ≥ hunter_loss` after a step (`loss`), under one unit of notional is
left (`notional`), the keeper liquidates it (`liquidated`), 50 calls in a row fail or the round
benches it (`fault`, see *late call* below): its order is cancelled, it is not called again, its
position stays. Its profit is not scored. It can
only submit orders through the game: no fair value, clock, funding, or anything outside its
observation. Of the Trader it sees, by `hunter_view`: `none`, `side` (sign of its position),
`position` (and size) or `margin` (and margin ratio).

**A step**, each live match: (1) build the four observations; (2) call both Traders and live
Hunters; (3) per market submit orders, the Hunter first on odd steps, the Trader on even; (4) the
bleed; (5) `step()` both exchanges; (6) a Trader in `StepReport.liquidations` is knocked out (both
markets stop), a Hunter there is spent; (7) budgets, health, series, events; publish. **Deciding:**
one knockout: the other Trader (`knockout`); two in one step: the higher `equity / maintenance` of
the `Liquidation`, as `e_a × m_b` against `e_b × m_a` in 10⁻⁸ units (`double_knockout`); at the
bell, higher equity (`equity`); any tie left, the better seed (`tiebreak`, with a `ruling`).

**Worked example.** `show`, long. Trader a: 800 units at 100.00, cash −70,000, `margin_ratio₀` 0.40,
stop `70,000 / (800 − 40) = 92.11`. Step 300 brings a −1.9 % shake and a thin window: mark 96.10,
equity 6,880, maintenance 3,844, health `(1 − 0.559) / 0.6 = 0.74`. Hunter b (view `side`) sells 120
a step at urgency 1 for five steps: 600 units, 57,300 notional, its position cap. The mark goes
95.2, 94.3, 93.5 (health 0.37), 92.8, 92.0. After step 305 `e = 3,600 < m = 3,680`: the keeper
closes 800 at 92.00 and takes 736, leaving 2,864. Knockout, with 92,700 of Hunter b's notional
unused. Cut to 400 units at step 301, its stop would be near 83, at a bleed of 3.00 a step.

**Edge cases.** *Late, invalid or failed call:* a Trader's last action stands (start target, urgency
0, if none yet); a Hunter sends nothing, its order cancelled; a late call's state is discarded, an
invalid one's kept; all counted in `faults`. *A model that stalls:* each model runs on a thread of
its own, and the round waits at most ten deadlines (at least 0.5 s) for a call. With no answer by
then, or after three late calls in a row, the model is **benched** for the rest of the round: a
Trader's last action stands, a Hunter is spent (`fault`), and `model_fault` says so (`benched:
true`, `step`). So a file that computes for seconds, or never answers, costs the round one wait. *A Trader file that fails to load at stage start:*
`model_fault`, and the match is lost by `walkover` (both: the better seed, with a `ruling`). *A
Hunter that fails to load:* that market has none. *Pause:* the clock holds and no step runs; calls
are synchronous, so none is in flight. *Cancel* (`Flow::Stop`): return at once; the stage is voided
and the host drops what it would have carried, so the crowd's chips stand as the last finished round
left them: the round's match picks come back (a `hunt.crowd` frame of kind `void` lists them) and,
in round 1, so do bracket fees, the entries going with them. The bracket is kept, or in round 1
drawn again the same from the same seeds; a re-run replays the round. *`disqualify`:* the match ends, the opponent wins (`disqualified`), its picks are refunded.
*Bye:* decided `bye`, no markets. *An order the exchange refuses* (`InsufficientMargin`,
`PositionCap`): nothing that step, counted in `rejects`.

## 3. Settings

| Key | Kind | Default | Range | show | demo | quick_test |
| --- | --- | --- | --- | --- | --- | --- |
| `bout_steps` | int | 600 | 40–3000 | 600 | 600 | 60 |
| `step_ms` | int, ms | 700 | 50–2000 | 700 | 200 | 100 |
| `picks_s` / `result_s` | int, s | 45 / 20 | 0–300 | 45 / 20 | 15 / 8 | 2 / 1 |
| `seeding` | choice | `draw` | `draw`, `seat_order` | `draw` | `draw` | `seat_order` |
| `crowd_start` / `bracket_fee` | int, crowd chips | 1000 / 100 | 0–100000 | 1000 / 100 | 1000 / 100 | 200 / 20 |

The same in every preset, as `key` default (range): `start_equity` 10000 credits (1000–1000000);
`start_leverage` 8.0 (1–9.5); `maintenance_margin` 0.05 (0.01–0.09); `bleed_bps` 6.0, of `E0` a step
when flat (0–20); `depth` 600, notional of the nearest level (200–20000); `refill_rate` 0.05
(0.01–1); `path_strength` 0.5 (0–3); `hunter_notional` 150000 credits (0–2000000); `hunter_loss`
4000 credits (100–100000); `hunter_max_position` 600 units (1–5000); `hunter_max_order` 120 units
(1–1000); `hunter_reach_bps` 150 (10–500); `hunter_view` `side` (`none`, `side`, `position`,
`margin`); `taker_fee_bps` 2 (0–50); `deadline_ms` 50 (5–500); `picks_close` 0.2, share of the bout
(0–0.9); `seed`, text, empty (`path_strength` was 0.6 until the out-of-sample sweep, section 4).
Lengths: `show`, 16 seats, four stages of 45 + 420 + 20 s, 32 minutes
of play, 60 to 90 with the organizer's intermissions (commentary, knockout replays, bracket
leaders). `demo`, 8 seats, three stages of 15 + 120 + 8 s, under 7.5 minutes. `quick_test`, 4 seats,
two of 2 + 6 + 1 s. `GameInfo`: `seats` 2–16, `stage_label` "Round", `stage_count` `ceil(log2
seats)`. Blockers: under two seats; a seat without an entry. With no `Env.loader` every check fails
with `no_runner`.

## 4. The entry

```ts
EntrySpec = { text: null, options: [], rewrite_between_stages: false, public: false,  // digests public at once
  files: [{ slot: 'trader', label: 'Trader model', accept: '.onnx', max_bytes: 131072, required: true, help: 'ONNX, layout trader/1, at most 128 KiB.' },
          { slot: 'hunter', label: 'Hunter model', accept: '.onnx', max_bytes: 131072, required: true, help: 'ONNX, layout hunter/1, at most 128 KiB.' }] }
CrowdSpec = { summary: 'Pick each match and fill in the bracket with play chips.', start_balance: crowd_start }
```

**Check**, per file on every change: within 131,072 bytes (`over_cap`); loads as its slot's layout
(`not_a_model`, the runner's message); 300 qualification calls each under `deadline_ms / 5`
(`slow`), outputs finite (`invalid`); both slots filled (`missing_trader`, `missing_hunter`). Each
file is checked on a thread of its own: one whose calls have not finished after twice what 300 calls
at the limit take, plus 10 s, is refused `slow` and left behind.
`summary`: `Trader 14.2 KiB · Hunter 9.8 KiB` or `House: Fortress`. **Named additions**, as
Pick-Off's (branch `design/pick-off`): the runner and the kit's `Loader` take a `Layout` (name, the
three lengths, 300 qualification observations) in `load_layout(bytes, &Layout, deadline)` and
`qualify_layout`, `trader/1` the default; Stop Hunt adds `hunter/1`, qualified on
`src/stop_hunt_full/qualify_hunter.bin` (300 rows of 32 float32). From The Squeeze's branch:
`Loader::qualify`, typed `PolicyError`, `Exchange::equity_units`. The exchange needs nothing more.

**House teams**: `crates/botshot-games/src/stop_hunt_full/house/{traders,hunters}/<id>.onnx` and a
`manifest.json` of bytes and digests, built in with `include_bytes!`, under 1.5 MB together. `id`
Label (Trader + Hunter): `fortress` Fortress (`defender` + `grind`), `brawler` Brawler (`holder` +
`burst`), `counterpuncher` Counterpuncher (`flipper` + `sniper`), `rider` Rider (`rider` + `grind`),
`patient` Patient (`defender` + `sniper`), `sitter` Sitter (`sitter` + `idle`). Traders: `holder`
keeps the start position and never looks at its margin (careless); `defender` cuts to 0.53 of its
maximum, slowly, as `margin_ratio` passes 0.44 or the spread stays at twice its average, holds the
cut for 160 calm steps and rebuilds; `flipper` turns over after 8 steps of returns against it;
`rider` leans with returns, 0.6 to 1.0 of its maximum, and holds on; `sitter` goes flat (the
control). Hunters wait until the price has come some way toward the stop since the bout began,
then commit: 20 steps at full size and urgency toward the stop, then they buy or sell back a fifth
of their position a step and rest 60 steps from the push's start. What fires the push: `burst`, a
thin book on the stop's side (depth under 0.6) or a shake toward the stop, once the price has come
2 %; `grind`, the price alone, at 2.5 %; `sniper`, its fitted forecast of the next 20 returns, as
`k × forecast` toward the stop passes 0.9 (`k` = 2), once the price has come 2 %; `idle` never
trades (the control). A push of a third of the maximum, or one that starts in the first steps,
moves nothing: the house refills and noise erodes the Hunter's position.

**Training kit** (built with the rules): `apps/harness/kit/stop_hunt_full/make_house.py`, `numpy`
and `onnx` only, pinned in `requirements.txt`, run from a virtual environment outside the
repository with `OPENBLAS_NUM_THREADS=1`; twice run, the same bytes, any difference from
`manifest.json` reported. It also writes `qualify_hunter.bin` and
`apps/harness/fixtures/stop_hunt_full/`. Opset 13, IR 7. Its README says how to run it.
- **In:** `observations.bin` from `cargo run -p botshot-games --example stop_hunt_full_market --
  dump --seeds 1-40 --out <dir>`: per step of `holder` against `idle`, float32 little-endian, the 24
  Trader values, the 32 Hunter values, the next 20 one-step log returns of the mark.
- **Graphs:** all but `sniper` are `Greater`, `Where`, `Mul`, `Tanh` over named indexes, counters in
  `state`. `sniper`'s forecast is ridge regression (float64, λ = 10⁻³ × rows, cast to float32) of
  the next 20 returns summed on Hunter indexes 1–22 and 31; `|push| = clamp(k × forecast, 0, 1)`,
  kept for the whole push.
- **Sweep:** `stop_hunt_full_market sweep --house <dir> --seeds 1-40` plays each house Trader
  against each house Hunter on `show` settings and other markets than the dump's, printing
  knockout share, mean steps to a knockout and mean final equity. The rules builder retunes `depth`,
  `refill_rate`, `hunter_notional` and `path_strength` (never caps or contracts) until: (1) `burst`,
  `grind` and `sniper` knock out the four other Traders in 0.2 to 0.6 of matches; (2) `idle` knocks
  out `holder` in at most 0.15; (3) each of the three knocks out `holder` at least 0.3 and
  `defender` at most 0.5, and `defender` survives each 0.25 more often than `holder`; (4) `sitter`
  ends below `defender` in 0.75 of seeds with no knockout.

The sweep at the defaults above (`depth` 600, `refill_rate` 0.05, `hunter_notional` 150000,
`path_strength` 0.5, `bleed_bps` 6): knockout share · mean knockout step · mean final equity, Trader
by Hunter. Seeds 1–40, the training seeds; every check passes.

| Trader | burst | grind | sniper | idle |
| --- | --- | --- | --- | --- |
| holder | 0.55 · 289 · 7392 | 0.57 · 292 · 7316 | 0.53 · 305 · 7440 | 0.07 · 422 · 9473 |
| defender | 0.20 · 355 · 8053 | 0.20 · 343 · 8034 | 0.28 · 337 · 7766 | 0.00 · – · 9012 |
| flipper | 0.42 · 316 · 5097 | 0.35 · 304 · 5315 | 0.30 · 363 · 5768 | 0.20 · 363 · 5817 |
| rider | 0.42 · 281 · 7047 | 0.47 · 284 · 7127 | 0.50 · 267 · 6608 | 0.03 · 534 · 8810 |
| sitter | 0.00 · – · 5971 | 0.00 · – · 5971 | 0.00 · – · 5860 | 0.00 · – · 5971 |

Seeds 41–120, out of sample; every check passes.

| Trader | burst | grind | sniper | idle |
| --- | --- | --- | --- | --- |
| holder | 0.57 · 305 · 7599 | 0.56 · 320 · 7748 | 0.53 · 323 · 8024 | 0.15 · 448 · 9745 |
| defender | 0.24 · 398 · 8211 | 0.26 · 393 · 8197 | 0.25 · 380 · 8233 | 0.05 · 528 · 9073 |
| flipper | 0.45 · 283 · 5028 | 0.45 · 327 · 5245 | 0.29 · 349 · 5675 | 0.28 · 391 · 5673 |
| rider | 0.53 · 284 · 7023 | 0.46 · 292 · 7370 | 0.56 · 296 · 6667 | 0.10 · 481 · 9057 |
| sitter | 0.00 · – · 5969 | 0.00 · – · 5981 | 0.00 · – · 5854 | 0.00 · – · 5981 |

Hunters' budgets over seeds 1–40 (200 bouts each): `burst` uses 37,050 of its 150,000 on average
and is spent 7 times on notional and 33 on loss; `grind` 36,054, 10 and 25; `sniper` 37,991, 3 and
46. None is ever liquidated: 600 units at most against a bankroll of 100,000 and a loss cap of
4,000 keep it far from its maintenance, so `liquidated` is a cause only extreme settings reach.
With idle Hunters `sitter` ends below `defender` in 0.80 of the 40 seeds with no knockout (0.76
of 76 on seeds 41–120).

Several checks sit on their edges on both sets (`defender` knocked out 0.20 by `burst` and `grind`
on seeds 1–40; `idle` on `holder` 0.15 and the defender's edge over the holder 0.25 against
`sniper` on 41–120), and on a third set, seeds 121–280, the defender's edge falls to 0.19 against
`grind` and 0.21 against `sniper`. That is the checks, not the knobs: over all 280 seeds the
holder is knocked out about 0.5 of the time, so (1) and (3) together leave the defender a band of
0.20 to 0.25, narrower than the sampling noise of 40 seeds (about ±0.07). Path strength, depth,
refill, budget and the defender's and Hunters' own numbers were tried in about 40 combinations;
none held every check on all three sets. Widening (3) to 0.2, or judging it on 280 seeds, would
make it a stable test. What the sweep taught:
- At path strength 0.6 the tape alone knocked `holder` out in 0.25 of seeds 41–120 against 0.15
  on 1–40, and `defender`'s edge against `grind` fell to 0.17: the tuning had fit its 40 seeds.
  At 0.5 the tape's share is 0.07 to 0.15 on the three sets. The Hunters' budgets barely matter (a
  Hunter uses a quarter of its 150,000), so `hunter_notional` is no lever.
- The defender's band is set by how deep and how early it cuts. Cutting to 0.5 makes it too safe
  for (1); to 0.55, too exposed for (3). Holding the cut for 120 or 200 calm steps is worse either
  way than 160.
- `grind` waiting for 3 % let the path reach the holder's stop before it pushed; at 2.5 % it knocks
  `holder` out 0.03 more often and `defender` no more.
- Noise erodes a thin book: at depth × refill much under 600 × 0.05 the spread widens to 1–2 % and
  one side empties, so every Trader is liquidated by the tape alone and `idle` fails (2).
- Drift, not the Hunters, sets (4): a flat `sitter` beats a full-size `defender` whenever the path
  runs against the side, so `bleed_bps` is 6, not 1.5: 3,600 a bout flat, about a third of `E0`.
- A Trader that cuts late into a crash hurts itself: the mark lags the bid, so it sells below the
  mark it is judged at. `defender` cuts early and slowly instead.

**Whole brackets** (`twenty_demo_brackets`: the harness's field, `demo`, seeds 1–20, on the testing
host). Before the change above: 7 different champions (Fortress 4, Patient 4, Brawler 3, Rider 3,
Upload rider 3, Upload defender 2, Counterpuncher 1); a knockout in 36 of the 60 rounds and a bell
in 39; 67 matches by knockout, 62 on equity, 11 on the tiebreak. After: 6 different champions
(Fortress 6, Upload defender 5, Brawler 3, Patient 3, Counterpuncher 2, Rider 1); a knockout in 33
rounds and a bell in 44; 59 by knockout, 66 on equity, 14 on the tiebreak, 1 double knockout. The
sitter never wins. A round's matches share one path, so a path that runs away from every stop
leaves a round with no knockout (5 of 20 first rounds); the final, one match, ends in a knockout
about half the time. The defender, made stronger by the sweep's (3), wins more brackets: the
teams that play it took 14 of 20, against 10 before. The tiebreaks are mirror matches: two teams
with the same Trader and no Hunter pushing see the same market and end level to the unit.

## 5. The model loop

**Trader**: the runner's contract unchanged, layout `trader/1`: `observation` `[1, 24]`, `state`
`[1, 16]`, `action` `[1, 2]` (target, urgency), `state_out` `[1, 16]`, float32; state zeroed at each
stage start. Runner samples and Squeeze rungs are legal Traders. Indexes: 0 `time_left`, share of
the bout left, 1.0 → 0.0; 1–16 `returns`, one-step log returns of its mark in percent, newest first,
0.0 before there is history; 17 `spread`, (ask − bid) / mark × 100, the last value when a side is
empty; 18 `imbalance` at the touch; 19 `position`, q / `max_position` (±0.8 at the start); 20
`equity`, e / `E0`; 21 `margin_ratio`, m / e (1.0 is the stop, 2.0 when e ≤ 0); 22 `unrealized` /
`E0`; 23 `idle_charge`, this step's `shortfall` (1.0 flat). **Orders:** `desired = round(target ×
max_position)`, `gap = desired − q`; `|gap| < 1` cancels its working order; otherwise one
good-till-cancelled limit for `|gap|`, a buy at `bid + urgency × (ask × 1.003 − bid)` rounded down
to the tick, a sell at `ask − urgency × (ask − bid × 0.997)` rounded up (the mark for an empty
side), as in The Squeeze.

**Hunter**: layout `hunter/1`, version 1: `observation` `[1, 32]`, `state` `[1, 16]`, `action` `[1,
2]` (push, urgency), `state_out` `[1, 16]`, float32; the runner's file rules. Of the opponent's
market: 0–18 as the Trader's; 19, 20 `depth_bid`, `depth_ask`, notional resting within 1 % of the
mid on that side ÷ the same at full depth; 21 `mark_lag`, (mid − mark) / mark × 100; 22 `flow`,
others' signed taker size last step / `hunter_max_order`, clamped to ±4; 23 `position` /
`hunter_max_position`; 24 `notional_left`, share left; 25 `loss_room`, 1 − loss / `hunter_loss`,
clamped 0..1; 26 `unrealized` / `hunter_loss`; 27 `trader_side`, sign of q; 28 `trader_size`, |q| /
`max_position`; 29 `trader_margin`, its `margin_ratio` (27–29 are 0 unless `hunter_view` shows
them); 30 `last_fill`, share of its last order filled; 31 `vol_20`, deviation of the last 20 returns
in percent. **Orders:** `push` clamped to −1..1, `urgency` to 0..1. Size `floor(|push| ×
hunter_max_order)`, clipped to its position room on that side and its notional left; under 1 cancels
its order. Otherwise a limit on side `sign(push)` replaces it: a buy at `bid + urgency × (ask × (1 +
reach) − bid)`, a sell at `ask − urgency × (ask − bid × (1 − reach))`, `reach = hunter_reach_bps /
10⁴`, rounded as above.

## 6. Actions

| Type | Who | Fields | Result | Errors |
| --- | --- | --- | --- | --- |
| `pick_match` | spectator | `match` (int), `seat_id`, `stake` (int ≥ 1) | `{ pick_id, round, match, balance, pool }` | `picks_closed`, `unknown_match`, `match_over`, `unknown_seat`, `bad_stake`, `insufficient` |
| `pick_bracket` | spectator | `picks` (`n − 1` seat ids, match order, round by round) | `{ entry_id, paid, balance, pool }` | `bracket_closed`, `bad_bracket`, `insufficient` |
| `feature` | organizer | `match` (int) or `auto: true` | `{ match, by }` | `unknown_match` |
| `ruling` | organizer | `text`, `seat_id?` | `{ event_id }` | `bad_text` |
| `end_bout` | organizer | `match?` (all when absent) | `{ matches, at_step }` | `not_in_bout`, `unknown_match`, `match_over` |
| `disqualify` | organizer | `seat_id`, `reason` | `{ seat_id, match }` | `unknown_seat`, `seat_out` |

Seats have no actions; the models play. A wrong kind of token gets `forbidden`; errors use the
host's codes, the message starting with the error name. **Match picks** are parimutuel, open from
the stage's start to `picks_close` of the bout or the match's end; the pool is split pro rata among
stakes on the winner (integer division, remainder to the crowd house), all refunded when none is on
the winner or on a walkover, bye or disqualification. Odds: `pool / stakes on the seat`. **The
bracket:** one entry per spectator for `bracket_fee`, open in stage 1 until `picks_close`; a resend
replaces the picks free. `bad_bracket`: wrong length, unknown seat, or a round-`r` pick not among
its two feeders (a bye's seat feeds itself). A right round-`r` pick scores `2^(r−1)`; after the
final the pool goes to the top score, ties split, remainder to the crowd house. Crowd chips are a
kit `Ledger` in `match_carry`; a spectator gets `crowd_start` when first seen.

## 7. The live document

```ts
type Phase = 'picks' | 'bout' | 'result' | 'over'; type Corner = 'a' | 'b'; type Faults = { late: number; invalid: number; failed: number };
type DecidedBy = 'knockout' | 'double_knockout' | 'equity' | 'tiebreak' | 'walkover' | 'bye' | 'disqualified';
interface HuntPublic {
  clock: { phase: Phase; label: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
  board: { seat_id: string; rank: number; value: number; label: string; status: 'in' | 'out' | 'winner' }[]; // value: rounds won
  round: number; rounds: number; round_label: string; step: number; bout_steps: number; start_side: 'long' | 'short';
  bracket: { size: number; seeds: (string | null)[];                     // seat by seed; null a bye
             rounds: { round: number; matches: { match: number; a: string | null; b: string | null;
                       winner: string | null; by: DecidedBy | null }[] }[] };
  matches: MatchPublic[];                                                // this round's, bracket order
  featured: { match: number; by: 'auto' | 'organizer' }; path_last: { kind: 'shake' | 'thin' | 'regime'; at_ms: number; text: string } | null;
  crowd: { picks: { match: number; open: boolean; closes_in_ms: number | null; pool: number; stakes: Record<string, number> }[];
           bracket: { open: boolean; entries: number; pool: number;
                      leaders: { spectator_id: string; name: string; points: number; max: number }[] };  // top 10
           bettors: number } }
interface MatchPublic { match: number; status: 'waiting' | 'live' | 'over'; seats: Record<Corner, SeatBrief>;
  winner: string | null; by: DecidedBy | null; ended_step: number | null; danger: number;    // lower health
  markets: Record<Corner, MarketPublic> }                                // market a: Trader a, Hunter b
interface SeatBrief { seat_id: string; name: string; seed: number; entry: string; trader_digest: string; hunter_digest: string } // 12 hex
interface MarketPublic {
  mark: number; mid: number | null; bid: number | null; ask: number | null; fair: number;  // fair: viewers only
  depth_bid: number; depth_ask: number; thin: boolean;
  trader: { seat_id: string; equity: number; e0: number; position: number; start_position: number; health: number;
            margin_ratio: number; stop: number | null; bleed_paid: number; target: number; urgency: number; rejects: number;
            knocked_out: { step: number; at_ms: number; mark: number; equity: number; maintenance: number } | null; faults: Faults };
  hunter: { seat_id: string; notional_used: number; notional_cap: number; loss: number; loss_cap: number; position: number;
            position_cap: number; push: number; urgency: number; faults: Faults;
            spent: { step: number; cause: 'notional' | 'loss' | 'liquidated' | 'fault' } | null } | null }   // null: no Hunter
interface HuntSeatMine { last: { role: 'trader' | 'hunter'; observation: number[]; action: [number, number]; status: 'ok' | 'late' | 'invalid' | 'failed'; micros: number }[] }
interface HuntSpectatorMine { spectator_id: string; name: string; balance: number; won: number;
  picks: { pick_id: number; round: number; match: number; seat_id: string; stake: number }[];
  bracket: { entry_id: number; picks: string[]; points: number; max: number; rank: number } | null }
interface HuntAdmin { path: { step: number; kind: string; detail: Json }[];          // the round's schedule, ahead included
  ledgers: { match: number; market: Corner; cash_sum: number; positions_net: number; ok: boolean }[];
  crowd_ledger: { balances: number; pools: number; bracket_pool: number; house: number; total: number; ok: boolean };
  timing: Record<string, { calls: number; max_micros: number; mean_micros: number }> }  // key "<seat_id>/trader"
```

Credits show two decimals; crowd chips are integers. **Series** (`k` the match): `m<k>` `[at_ms,
step, mark_a, mark_b, stop_a, stop_b, health_a, health_b, used_a, used_b]` each step (`used_x`:
share of budget spent in market `x`); `fills<k>` `[at_ms, step, market (0 a, 1 b), who (0 Trader, 1
Hunter), side (±1), price, size]`; `pool` `[at_ms, match, pool]` on each change.

| Event kind | `data` | Example `text` |
| --- | --- | --- |
| `stage_started` | `{ round, matches, start_side }` | Quarter-finals: four matches. Everyone starts long. |
| `bracket_drawn` | `{ size, seeds, byes }` | Eight teams drawn. Fortress seeded first. |
| `picks_closed` | `{ match, pool, stakes }` | Picks closed on match 2: 640 in the pool. |
| `path` | `{ kind, sign, size_pct, steps }` | The book thins in every market. |
| `push` | `{ match, market, seat_id, side, notional, steps }` | Brawler's Hunter sells 31,000 in 4 s. |
| `danger` | `{ match, market, seat_id, health, stop }` | Rider at 22 %. Stop at 92.11. |
| `defence` | `{ match, market, seat_id, from, to }` | Fortress cuts from 800 to 420. |
| `hunter_spent` | `{ match, market, seat_id, cause }` | Counterpuncher's Hunter is out of budget. |
| `knockout` | `{ match, market, seat_id, by_seat, step, mark, equity, maintenance, notional_used }` | KNOCKOUT: Rider liquidated at 92.00 by Brawler's Hunter. |
| `match_ended` | `{ match, winner, by, step, equity_a, equity_b }` | Fortress beats Sitter on equity, 10,412 to 9,118. |
| `walkover` | `{ match, seat_id, reason }` | Copycat's Trader failed to load: walkover. |
| `eliminated` | `{ seat_id, round, cause: 'knockout' \| 'equity' \| 'walkover' \| 'disqualified' }` | Rider is out in the quarter-finals. |
| `model_fault` | `{ seat_id, role, status, detail, benched?, step? }` | Patient's Hunter failed to load. |
| `picks_paid` | `{ match, pool, winners, paid, refunded }` | 640 paid to 5 who picked Fortress. |
| `ruling` | `{ seat_id?, text }` | Equity tied to the credit: the better seed goes through. |
| `stage_ended` | `{ round, winners }` | Semi-finals set. |

`push`: a Hunter's fills over 10 steps pass 20 % of `hunter_notional`, at most once per 20 steps.
`danger`: health under 0.25, re-armed above 0.4. `defence`: a Trader under 0.5 health cuts 30 % of
its size within 10 steps. **Featured match** (auto): at bout start the largest pick pool; then the
match whose `danger` is under 0.35 and 0.15 below the featured one's, at most every 10 s; a knockout
holds it 4 s.

## 8. Results

Stage rows, one per seat that played: `rank` null; `score` final equity; `eliminated` for the loser;
`headline` `Beat Rider · KO at 3:51` or `Knocked out by Brawler at 2:10`; `detail`: `match`,
`opponent`, `by`, `step`, `equity`, `e0`, `min_health`, `bleed_paid`, `rejects`, `faults`, `hunter {
notional_used, max_position, loss, spent }`, `knockout`. `summary`: `round`, `matches`, `by` (count
per `DecidedBy`), `hunters_spent`, `mean_ko_step`, `crowd { pickers, staked, paid_out, refunded }`,
`champion` (after the final), `ledger_ok` (both ledgers balanced at every step). **Standings:** champion 1, finalist 2, then by round of exit, later first, ties sharing a rank.

## 9. Record frames

| Kind | Body | Visibility |
| --- | --- | --- |
| `hunt.entries` | per seat: entry digest, house id, per slot `{ slot, layout, bytes, digest, qualify }`. Stage 1 before the draw; later stages for live seats | public |
| `hunt.bracket` | `{ size, seeding, seeds, byes }`, stage 1 | public |
| `hunt.path_commit`, `hunt.path_open` | Kit `Commitment` over the round's path seed, side and schedule; opened at the stage end | public |
| `hunt.match_start` | `{ match, a, b, path_seed, start_side, start_position, e0, accounts, settings }`, before step 1 | public |
| `hunt.fills` | per match and market, every fill with the Trader or Hunter on a side, the opening and the keeper's included: `[step, seq, taker, maker, taker_side, price, size, liquidation]` | public |
| `hunt.steps` | per match and market: the mark after each step and the bleed charged in it | public |
| `hunt.knockout` | the `Liquidation`: `{ match, market, seat_id, step, equity, maintenance, closed, penalty, shortfall_covered }` | public |
| `hunt.actions` | per seat and role: SHA-256 over the float32 bytes of every action; calls; faults | public |
| `hunt.match_end` | `{ match, winner, by, step, equity_a, equity_b, tiebreak }` in 10⁻⁸ units, and per Hunter `{ notional_used, max_abs_position, max_loss, orders, clipped, spent }` | public |
| `hunt.crowd` | by `kind`: each `pick`, `bracket` entry, match `payout` or `refund`, the `bracket_payout`, and `void` with a cancelled round's refunds | public |
| `hunt.checks` | every 50 steps per exchange: cash sum, positions net; crowd totals | admin |

## 10. The screen

```
+------------------------------------------------------------------------------------------------+
| STOP HUNT · QUARTER-FINALS · MATCH 3 OF 4       BOUT 2:41 LEFT [■■■■■■□□□□]    ALL START LONG  |
| (1) FORTRESS        HEALTH ██████████▒▒ 81 %  | (8) RIDER         HEALTH ███▒▒▒▒▒▒▒▒▒ 22 % !!  |
| 420 long · equity 10,184 · bleed −96          | 1,000 long · equity 5,410                      |
| HUNTER (Rider's)    ████████░░░░ 62 % left    | HUNTER (Fortress's) ███░░░░░░░ 24 % left       |
|  97 ┤──╯╰──╮╭───  ▼▼ hunter sells             |  97 ┤─╯╰╯  ╰──╮▼▼▼▼ hunter sells               |
|  ─ ─ ─ ─ ─ STOP 83.20 ─ ─ ─ ─ ─ ─ ─ ─ ─       |      ─ ─ ─ ─ ─╰──── STOP 94.20 ─ ─ ─ ─ ─       |
| [1] Brawler ██▒ v Sitter ███ · [2] Patient ███ v Copycat ✕ KO · [4] …  | BRACKET · PICKS 640   |
+------------------------------------------------------------------------------------------------+
```

The spectator view at 1600×900, the featured match one market per half: the Trader's name, seed,
health bar (green over 0.5, amber, red under 0.25, pulsing under 0.1), position, equity, bleed; the
attacking Hunter's budget draining, notched at the loss cap; mark, fair (thin grey), the stop as a
dashed red line, Hunter fills as red triangles, the Trader's as dots. Who fights, who is hurt and
the time left read at once. The strip holds the other matches as mini bars (a knockout flashes), the
bracket and pools. Banners: **KNOCKOUT** (the Hunter's last 20 steps replayed from `fills<k>`),
**push**, **defence**, **hunter spent**, **the bell** (equities counting up), the round's results as
the bracket fills in, the champion. Players add their models' last calls; organizers the path ahead,
ledgers, timing and their four actions.

## 11. The harness scenario

`apps/harness/src/games/stop_hunt_full.ts`, preset `demo`, 8 seats, `seed` fixed; no gateway.
- **Teams:** the six house teams, plus `upload_defender` (`defender`, `grind`) and `upload_rider`
  (`rider`, `burst`) from `apps/harness/fixtures/stop_hunt_full/`. Before the lock `upload_rider`
  puts its Hunter file in `trader` (`not_a_model`) and 200 KiB in `hunter` (413), then fixes both.
- **Crowd:** 24 spectators; in stage 1, 16 enter brackets favouring better seeds; each stage each
  picks an open match with probability 0.6, 10–80 chips on the healthier corner (while health is
  level, the better seed six times in ten). One sends every error of section 6 once; a seat's
  `pick_match` expects `forbidden`. **Organizer:** `feature` then `auto` in round 1; voids round 1
  40 steps after its picks close and starts it again; a 3 s pause in round 2; one `ruling`; each
  stage 5 s after the last.
- **Checks**, from `record.jsonl`: each file within 131,072 bytes, its SHA-256 equal to
  `EntryFile.digest` and `hunt.entries`, written before any `hunt.match_start`; per market, cash and
  position replayed from `hunt.fills` and the bleed in `hunt.steps` give `e` and `m` at each mark,
  and the first step with `e < m` is the `hunt.knockout` step, with no other; no fill names a Trader
  after its knockout; no Hunter's fill notional passes `hunter_notional`, its position its cap, or
  any fill its `spent` step; each `hunt.match_end` follows section 2; `n − 1` matches, winners
  advance, one champion, standings as section 8; cash 0 and positions net 0 in every `hunt.checks`;
  the crowd ledger balances and payouts recompute from `hunt.crowd`; a knockout and an equity
  decision occur; no late calls; the chain verifies; no feed gaps; under 10 minutes. **The void:**
  the voided attempt's frames are the start of the re-run's, byte for byte; every spectator starts
  the re-run with `crowd_start` chips, no pick and no bracket, and the re-run's first document
  shows no pool, bracket pool or crowd house.
- **Determinism:** a second run, same seed and entries, `--no-video`, no pause: `hunt.match_start`,
  `hunt.fills`, `hunt.steps`, `hunt.knockout`, `hunt.actions`, `hunt.match_end` and standings equal
  run 1's byte for byte. Picks touch no market. **Stills:** the drawn bracket; the first `push`; a
  Trader under 25 %; each knockout; a bell on equity; the bracket after each round; the champion.

## 12. Open questions for the owner

1. **What a Hunter sees.** Default `side`; `margin` is the lever if Hunters are weak.
2. **Bleed or a required position.** Default the proportional bleed.
3. **A knockout ends the match.** Default yes; the alternative runs both markets to the bell.
4. **Later rounds in parallel.** Default yes; a lone final on screen means batching in `show`.
5. **The bracket pool of an event cancelled before the final.** Default unpaid; or refund fees.
6. **Publishing the files.** Default: digests public at once, files with the result.
7. **Retiring the first stage from the menu.** Done: `retired`, kept for replay (section 13).

## 13. The first stage, and how the full game sits beside it

The first stage: Trader models alone against a volatile scripted market, two legs with seeds
swapped, in a bracket on the arena seam: `crates/botshot-engine/src/stop_hunt.rs`, the runner
`crates/botshot-runner/`, the contract `crates/botshot-proto/src/policy.rs`, the screen
`apps/web/src/lib/live/StopHuntLive.svelte`, the scenario `apps/harness/src/games/stop_hunt.ts`. Its
matches are archived under `stop_hunt` as arena state (`Rules::StopHunt`) and must keep replaying,
so the full game takes a new id and the old code stays. **Built:** `GameId::StopHuntFull`
(`"stop_hunt_full"`), `number()` written out (both 2), and `stop_hunt`'s `GameInfo.retired` set
true: it stays in the catalog so its matches load and replay, and the API still creates matches of
it, for tests and old scenarios. **Screens builder:** `src/lib/games/stop_hunt_full/` beside the
kept `stop_hunt` entry (`ArenaLive`); in `meta.ts` the new id as 2 "Stop Hunt", the old one as
"Stop Hunt (first stage)"; the organizer's game menu hides retired games. **Harness:** sections 4
and 11.
