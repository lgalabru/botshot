# Secret Ingredient

**Status: the rules are built** (`crates/botshot-games/src/secret_ingredient/`, with the training
kit in `apps/harness/kit/secret_ingredient/`); the screens and the harness scenario are not.
[Games.md](../../Games.md#5-secret-ingredient) format 5, a module game on [the platform
contract](../platform.md), the second whose entry is a trained model; it follows [The
Squeeze](the-squeeze.md) for model files. Numbers are tuned by the sweep and the whole matches in
section 4; keys, fields, kinds and event names are fixed.

## 1. The format

The training is the show. The **reveal** publishes a market nobody has seen: rules in words, ten
**feeds** (outside numbers that move beside the price) and a **dataset**. In **training** teams
train on their own machines and **upload** model files within a rate limit. Every minute a
**tasting** opens one more slice of a hidden **validation stream**; uploads and current models are
scored on the open slices, so the board moves while teams cook. At the **buzzer** each seat's latest
passing upload is **locked**, its digest recorded. In **service** the locked models trade one shared
market on botshot's exchange for profit. Once a match a team may call a **pit stop**: dark for a few
minutes, the service so far published, a retrained file may take over. A hidden **twist** partway
through service is what makes a stop pay. Spectators back a team. No language model is called.

| This version | Games.md | Why |
| --- | --- | --- |
| Teams train on their own machines and upload ONNX files; the weight class is the file size cap and the clock | Every team gets the same GPU | Owner decisions: no GPUs, no team code on the host. What this gives up is below |
| The validation score is for the show and the odds; only service profit decides | Scores update every minute | Teams can probe a score by uploading; it must not reward overfitting the hidden stream |
| One more validation slice opens every minute and current models are re-scored | Scores update every minute | The board moves without uploads, and each slice is data nobody has probed |
| The market is drawn per match from a published family, with a hidden twist in service | Rules nobody has seen | Fresh every event yet fair: the family is public, the draw is not |
| A pit stop flattens the seat and costs idle fees; one per seat | Offline for a few minutes | Time out of the market must have a price |
| Ingredient, files, slices and service path committed before the reveal, opened at the end | Weights hashed at the buzzer | Owner decision: no chain; the record is the proof |

**What training off-site gives up.** Equal hardware is not enforced: a large machine searches more
recipes in 40 minutes, help off camera is invisible, and nothing proves a model was trained in the
window rather than by a pipeline built beforehand (the fresh market makes the pipeline, not the
model, what is brought). The cap bounds the model, never the search. Enforcing it needs host-run
training: a workspace per team with identical CPU and clock, no network but the dataset, team code
in the sandbox of [architecture](../architecture.md) 5.4, or a menu of learners the host trains.

## 2. Rules

**Phases**, one stage: `reveal` (card and files out, uploads refused) → `training` (`training_s`;
tasting `k`, 1 to `K = training_s / tasting_s`, falls `k × tasting_s` in, the last at the buzzer) →
`buzzer` (`lock_s`: the lock, then 20 exchange steps without seats to fill the return history) →
`service` (`service_steps = service_s × 1000 / step_ms`) → `over` (the commitment opens).

**The ingredient**, drawn at stage start by `ctx.rng("ingredient")`. Ten feeds `A`–`J`, each AR(1)
`f(t) = φ f(t−1) + √(1−φ²) η`, `φ` ∈ U(0.80, 0.98), with cover names from a list of 24 ("freight
orders", …). Fair value moves by a scripted return, `r_t = σ (μ_t + v_t ε_t)`, `σ` 0.10 %, `ε`
standard normal clipped to ±4; `μ_t` and `v_t` (1 unless a `storm`) come from `structures`
structures scaled by `signal_strength` `s`: one `lead`, the others distinct kinds from the rest.

| Kind | Hidden parameters | Contribution, from values up to `t − 1` |
| --- | --- | --- |
| `lead` | feed `i`, lag `L` ∈ 1..4, sign, `a` ∈ U(0.30, 0.50) | `μ += ± s a f_i(t − L)` |
| `pair` | feeds `i ≠ j`, `θ` ∈ U(0.6, 1.2), `b` ∈ U(0.70, 1.05) | `μ += s b sign(f_i(t−1))` while `abs(f_j(t−1)) > θ`: one feed points, another says when |
| `regime` | feed `g`, switch chance 1/U(150, 400) a step, `c` ∈ U(0.50, 0.80) | Hidden `z` ∈ {0, 1}; `f_g = 0.7(2z − 1) + 0.7 η`; `μ += s c (2z − 1) clip(r_{t−1}/σ, ±2)`: momentum in one state, reversal in the other |
| `fade` | `k` ∈ U(1.8, 2.5), `d` ∈ U(0.45, 0.75) | `μ −= s d clip(r_{t−1}/σ, ±4)` while `abs(r_{t−1}) > kσ`: big moves give some back |
| `storm` | feed `h`, `m` ∈ U(1, 2) | `v_t = 1 + m` while `f_h(t−1) > 1`: no edge, but size must shrink |

Two unused feeds are **decoys**, correlated 0.6 with a used one; the rest are noise. The **twist**
(when `twist`): at step `b` = round(U(0.30, 0.55) × `service_steps`), one of `flip` (the lead's sign
reverses), `move` (the lead moves to an unused feed, same lag) or `vanish` (the strongest other
structure stops and a second lead starts on an unused feed). Dataset and validation never contain it.
**It must take skill:** at `s` 1.0 over 40 seeds the sweep (section 4) must show `forager` above
`line_cook` where a `pair` or `regime` is drawn, `old_recipe` below a flat seat on 70 % of seeds, a
model trained before the twist losing half its edge after it, and a retrain on the pit tape winning
back half. The ranges above are the ones that do (section 4, "The sweep"); at the first draft's
strengths, about a third of these, no learner beat a straight line after costs.

**Public and hidden.** The family is this page. The reveal publishes the card (feed names,
`structures`, whether a twist comes, the layout) and the dataset; hidden until `over` are what was
drawn, the twist, the validation stream and the service path, all made before the reveal (`ctx.rng`
labels `ingredient`, `data`, `validation/<k>`, `service`) and committed in `si.commit`.

**Dataset and validation** come from the same generator on a scratch exchange with house makers,
noise and no seats, so spread and imbalance are real. `si-dataset.csv`: `data_episodes` ×
`episode_steps` rows (show 48,000, about 6 MB). Validation: `K` slices of `slice_steps` steps plus
16 of history, each its own episode. Columns: `episode, step, ret, spread, imbalance, vol16, A … J,
fair_ret, mark`, as section 5 defines them; `fair_ret` is `r_t` in percent. Card: `si-card.json`.

**Tasting**, paper trading on a slice (urgency ignored). Per row `t`: observation from the slice and
the paper account; `desired = round(target × max_position)` (an erring call keeps the last target);
pay `abs(desired − pos) × mark_t × (spread_t / 200 + taker_fee_bps / 10⁴)`; `pos = desired`; earn
`pos × (mark_{t+1} − mark_t)`. A slice's **profit** is the paper equity change in credits; **val**
is the mean over open slices ("+12.0 a slice on the hidden tape"), `null` before tasting 1.
Lateness is not applied (wall time would make scores irreproducible); the check bounds speed.

**Uploads.** Each gets an `upload_id` (arrival order), is checked on a scorer thread (section 4)
and, if it passes, tasted on every open slice. A seat's **current model** is its latest received
upload that passed, whatever its val (to revert, upload the old file again). Each tasting tastes the
new slice for every current model. Thread timing changes only when a score appears, never its value.

**The buzzer.** Uploads received before `training` ends count; the lock waits (within `lock_s`) for
their checks, then fixes each seat's current model (`si.lock`). A seat with none is **dark** for the
service. After the buzzer, uploads are refused except in the seat's own pit stop.

**Service.** One perpetual `SI` on `botshot-exchange`: fair 100.00, regime `still`, the game
scheduling `Jump { fraction: r_t }` at every step of the committed path; tick 0.01, lot 1, keeper
off, taker fee `taker_fee_bps`, default noise, and house makers quoting around fair value 0.04 %
wide, levels 0.04 % apart, 32 times the exchange's default depth (640 lots at the touch), every
level refilled in full each step. With a thinner book that refilled a tenth a step, seats that
trade together paid several times what a tasting charges and a dark seat won most matches. Accounts open with `start_equity`, position
cap `max_position`. **A step**, seats in an order rotating by one: (1) start or end pit stops due;
(2) call each trading seat's model (late, invalid or failed: last action stands); (3) replace each
trading seat's working order (section 5), and send `pit_flatten` orders for seats in a stop; (4)
`exchange.step()`; (5) `Exchange::charge` `idle_fee × step_ms / 60,000` to the `idle` account from
each seat with `abs(position) < min_exposure × max_position`, dark or in a stop included; (6) mark
equity, update the board, apply actions, append series, publish. **Score:** `profit = equity −
start_equity` at the mark after the last step, fees inside, in 10⁻⁸ units (`equity_units`).

**The pit stop.** By `pit_stop`, at most `pit_stops` per seat, while the elapsed share of service is
in [`pit_open`, `pit_close`) (a call before the window may book a step inside it with `at_step`). From the next step (or `at_step`): the working order is cancelled, the
position closed by IOC `pit_flatten` orders at the touch (the host's, retried until flat), and the
model not called for `pit_steps = pit_s × 1000 / step_ms` steps. At the call the host publishes
`si-tape-<step>.csv`, every service row so far in the dataset's columns, public. The seat may upload
during the stop (same cap, check and rate limit); at its end the latest passing stop upload takes
over with zero state, else the locked model resumes; `pit_return` ends it early once one has passed.
**Why it is a decision:** a stop costs `pit_s` of trading, the spread and idle fees; before the twist
it learns nothing new, soon after it the tape has few new rows, late it has bled. Nobody is told when.

**Worked example.** Show, 8 seats, `K` 40, 400-step slices. *Training:* Ridge & Co's #17 (9,412
bytes) arrives at 06:10 and passes in 0.4 s; slices 1–6 give +12.4, −3.0, +20.1, +8.8, +1.5, +14.2:
val 54.0 / 6 = 9.00; at 07:00 slice 7 gives +30.0: val 84.0 / 7 = 12.00. A paper row: pos 0, target
0.5, desired 200, mark 100.00, spread 0.04 %: cost 200 × 100 × (0.0002 + 0.0005) = 14.00; next mark
100.12: +24.00; row +10.00. *Service* (2,100 steps, `flip` at 840): Ridge & Co is +410 at step 840,
+230 at 1,000; it calls `pit_stop`, flattens in two steps for 9.20, retrains on the tape's last 160
rows ×5, uploads #44 at +150 s; #44 trades from step 1,241. Idle fees in the stop 40 × 4 = 160. It
ends +520; a rival that stayed went from +390 at step 840 to −610.

**Edge cases.** *Failed upload:* recorded with its code; the current model stands. *Pause:* clock,
tastings and phases hold; the host refuses uploads and actions (`409`, "paused"); checks in flight apply
on resume. *Locked model
fails to load:* the previous passing upload, else dark; `model_fault`. *Cancel* (`Flow::Stop`):
voided, backing refunded, commitment opened. *`end_training`:* buzzer now; the next slice opens at
once as the last. *Disqualify:* out, flattened by the host, ranked last, backing refunded. *`pit_return` before
the stop's first step* (the step after the call): `not_in_pit`.

## 3. Settings

| Key | Kind | Default | Range | show | demo | quick_test |
| --- | --- | --- | --- | --- | --- | --- |
| `reveal_s` / `lock_s` / `over_s` | int, s | 60 / 20 / 30 | 2–300 / 2–60 / 2–120 | 60 / 20 / 30 | 20 / 10 / 10 | 3 / 2 / 2 |
| `training_s` / `tasting_s` | int, s | 2400 / 60 | `K` whole, 3–60 | 2400 / 60 | 180 / 20 | 18 / 3 |
| `service_s` / `step_ms` | int, s / ms | 2100 / 1000 | 15–3600 / 50–2000, ≥ 100 steps | 2100 / 1000 | 180 / 250 | 18 / 100 |
| `data_episodes` / `episode_steps` / `slice_steps` | int | 24 / 2000 / 400 | 1–64 / 200–5000 / 100–2000 | 24 / 2000 / 400 | 8 / 1000 / 300 | 2 / 400 / 150 |
| `structures` / `signal_strength` / `twist` | int / float / bool | 3 / 1.0 / true | 1–4 / 0–3 / | 3 / 1.0 / true | 3 / 1.2 / true | 2 / 1.5 / true |
| `max_model_bytes` / `deadline_ms` | int | 131072 / 20 | 4096–1048576 / 5–200 | 131072 / 20 | 131072 / 20 | 32768 / 20 |
| `upload_gap_s` / `max_uploads` | int | 30 / 40 | 1–300 / 1–100 | 30 / 40 | 10 / 15 | 1 / 6 |
| `start_equity` / `max_position` | int | 10000 / 400 | 1000–10⁶ / 10–10⁴ | 10000 / 400 | 10000 / 400 | 10000 / 400 |
| `taker_fee_bps` / `idle_fee` / `min_exposure` | int / credits a min / float | 3 / 40 / 0.1 | 0–50 / 0–1000 / 0–0.5 | 3 / 40 / 0.1 | 3 / 160 / 0.1 | 3 / 40 / 0.1 |
| `pit_stops` / `pit_s` / `pit_open` / `pit_close` | int / s / share of service | 1 / 240 / 0.2 / 0.75 | 0–3 / 2–600, under half of service / 0–1, open < close | 1 / 240 / 0.2 / 0.75 | 1 / 45 / 0.2 / 0.75 | 1 / 4 / 0.2 / 0.75 |
| `house_sync` / `crowd_start` | bool / crowd chips | false / 1000 | / 0–10⁵ | false / 1000 | false / 1000 | true / 200 |
| `seed` | text | empty | any | | | |

Lengths: show ≈ 77 min; demo 400 s (720 steps); quick_test 43 s (180 steps). The demo's idle fee is
the show's per step (its steps are a quarter as long). At 5 bps a learner's turnover cost more
than its edge once the twist came, and doing nothing won a third of the demo matches. Seats 3–12, one stage
"Match". Blockers: under three seats; a seat without an entry; no `Env.loader`.

## 4. The entry

```ts
EntrySpec = { rewrite_between_stages: false, public: false,      // files public when the match ends
  text: { label: 'Menu note', max_bytes: 160, placeholder: 'Ridge on feeds, then a pit stop',
          help: 'One line for the commentators. Public at once.' }, options: [],
  files: [{ slot: 'model', label: 'Model', accept: '.onnx', max_bytes: 1048576, required: false,
            live: true, help: 'ONNX, si/1 layout. Upload as often as you like during training.' }] }
```

An entry may be empty. A file put before the lock is upload 0, received at 0 ms: a pre-baked model,
allowed and tasted like any other. The note is public at once (the file is not). `summary`: `Menu
note · no model`, `#17 · 9.2 KiB · val +12.0`, or `House: Line cook`.

**The check**, on a scorer thread: at most `max_model_bytes` (`over_cap`); loads with `Env.loader`
(`not_a_model`, the runner's message); the runner's 300-call qualification, every call under
`deadline_ms / 5` (`slow`); then the **shape**: `params` (float weights in initializers), `ops`
(count by op type), `depth` (MatMul, Gemm and Conv nodes), `stateful` (`state_out` is neither an
`Identity` of `state` nor a constant). Size and shape are public at once: they are the commentary.

**House entries** train in the host, a thread each, uploading by the same path. Checkpoint `k` is a
pure function of dataset, recipe and `k` (budgets in rows and units, not time), submitted at the
first tasting boundary after it is ready; with `house_sync` the stage waits for it there (and for a
stop upload at its due step), so `quick_test` is fixed by its seed. One graph, by `write_mlp`:
scaled inputs, `MatMul → Add → Tanh` (one or two layers), `Concat` with a constant urgency,
`state_out = Identity(state)`; target `tanh(S₄ / (0.5 σ₄))`, `S₄` the next four `fair_ret` summed;
readout by ridge in float64 (λ = 10⁻³ × rows).

| id | Label | Learner | Checkpoints | Urgency |
| --- | --- | --- | --- | --- |
| `line_cook` | Line cook | Linear on the 22 market inputs | Each tasting, on `min(1, 4(k+1)/K)` of the rows: quick, then flat | 0.5 |
| `forager` | Forager | Tanh features: 22 near-straight ones, the rest in fours over a random pair of feeds; width `32 × 2^⌊4(k+1)/K⌋`, at most 256, halved until within 0.9 × cap | Every 4th tasting: slow, then better | 0.5 |
| `taster` | Taster | Draws 8 tanh units a tasting, keeps those that raise fit on held-out episodes | Each tasting: grows in steps | 0.6 |
| `old_recipe` | Last year's recipe | The kit's `rff`, 128 units, on the dataset of ingredient seed `last-year` at the show's sizes, in the repository (13,726 bytes) | Once, at the start | 0.5 |
| `sous_chef` | Sous-chef | `forager`; in the pit window, when its profit falls 150 over the last 10 % of service, it stops and retrains on the tape: the forager's units and readout kept, a correction on its straight units fitted to the tape, the last quarter weighted ×5 | As `forager`; one stop upload at half the stop | 0.5 |

**The training kit** (harness builder): `apps/harness/kit/secret_ingredient/chef.py`, `numpy` and
`onnx` only, pinned, run with `OPENBLAS_NUM_THREADS=1`; it knows no ingredient, so it is public. `chef.py train --data <csv…> --recipe
linear|rff|select --budget <n> [--weight-tail <rows>:<w>] --out <file>` writes an `si/1` file, same
bytes every run; `chef.py taste --model <file> --data <csv>` paper-trades each episode by section 2's
rule and prints the profits and val as JSON. Budgets: `linear` reads the first `n` rows (0: all),
`rff` has `n` units, `select` draws `n` candidates. Its test checks both promises against the
example's `taste` mode, which tastes a file through the runner as a tasting does.
It builds `old_recipe.onnx`, kept in `crates/botshot-games/src/secret_ingredient/house/` with its
digest. The rules builder adds the example `secret_ingredient_market`: `dump --seed <s> --out <dir>`
writes a reveal's files; `sweep --seeds 1-40` runs section 2's skill checks for the table here.

### The sweep

`secret_ingredient_market sweep --seeds 1-40` at `s` 1.0 and the show's sizes, with the settings
above. Per seed: what was drawn, the twist and its step, the val of `line_cook` and `forager` at the
buzzer, the service profit of `old_recipe` against a seat that never trades (both pay the idle fee),
`forager`'s profit a step before and after the twist, and, from the stop on, a step's profit of the
model left alone against one retrained on the pit tape.

| seed | drawn | twist | val line | val forager | old / flat | before / after a step | rest stale / retrained a step |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | lead+regime+pair | move@923 | +3475.6 | +4283.1 | +786 / -1399 | +11.384 / +1.207 | +4.563 / +6.311 |
| 2 | lead+fade+pair | flip@1043 | +1120.4 | +1405.7 | -11234 / -1399 | +3.318 / -2.230 | -2.171 / +1.490 |
| 3 | lead+storm+pair | move@864 | +1737.1 | +1874.7 | +141 / -1399 | +5.340 / +2.960 | +4.543 / +5.781 |
| 4 | lead+regime+storm | move@808 | +2125.3 | +2251.9 | -1726 / -1399 | +3.770 / -1.340 | -1.047 / +2.134 |
| 5 | lead+regime+pair | vanish@806 | +2370.1 | +2898.2 | -1160 / -1399 | +8.063 / +10.387 | +20.651 / +26.755 |
| 6 | lead+storm+pair | move@683 | +437.8 | +736.0 | -2916 / -1399 | +1.414 / +0.284 | +1.049 / +1.922 |
| 7 | lead+pair+fade | vanish@1039 | +587.5 | +1017.0 | -12388 / -1399 | +2.989 / -1.167 | -1.706 / +0.788 |
| 8 | lead+fade+pair | vanish@1065 | +1173.7 | +1414.0 | -6205 / -1399 | +2.318 / +4.137 | +5.549 / +6.841 |
| 9 | lead+fade+pair | move@800 | +647.0 | +1096.2 | -5039 / -1399 | +0.941 / +0.361 | +0.963 / +1.341 |
| 10 | lead+fade+storm | vanish@1089 | -138.6 | -124.7 | -11416 / -1399 | -0.069 / -1.369 | -1.895 / -0.721 |
| 11 | lead+fade+storm | move@693 | +709.8 | +701.4 | -8614 / -1399 | +1.763 / -1.346 | -1.005 / -0.813 |
| 12 | lead+storm+pair | move@827 | +342.9 | +631.4 | -12650 / -1399 | +1.549 / -1.779 | -2.443 / +0.384 |
| 13 | lead+fade+pair | move@1098 | +1871.5 | +2125.3 | -8503 / -1399 | +2.459 / -0.024 | -2.211 / +2.898 |
| 14 | lead+storm+pair | vanish@658 | +1844.7 | +2113.3 | +1807 / -1399 | +5.843 / +1.636 | +0.535 / +2.453 |
| 15 | lead+storm+pair | move@1062 | +1806.1 | +1899.4 | +677 / -1399 | +4.601 / -2.297 | -2.486 / +1.353 |
| 16 | lead+fade+storm | move@655 | +496.6 | +540.1 | -8192 / -1399 | +1.829 / -1.024 | -1.288 / -0.359 |
| 17 | lead+regime+storm | flip@823 | +2509.9 | +2900.8 | +6183 / -1399 | +13.427 / -0.314 | +1.293 / +10.778 |
| 18 | lead+fade+pair | flip@923 | +204.9 | +387.0 | -6534 / -1399 | +0.280 / -4.032 | -4.299 / -0.616 |
| 19 | lead+regime+pair | flip@955 | +2787.3 | +3386.5 | +5254 / -1399 | +19.954 / +5.885 | -0.266 / -0.485 |
| 20 | lead+regime+fade | flip@825 | +533.0 | +907.1 | -4189 / -1399 | +2.596 / -1.726 | -0.962 / +2.883 |
| 21 | lead+pair+fade | vanish@890 | +1130.3 | +1485.8 | -13314 / -1399 | +3.298 / -0.113 | -1.159 / +1.055 |
| 22 | lead+storm+fade | vanish@801 | +684.3 | +661.2 | -6111 / -1399 | +0.353 / +0.397 | +0.460 / +2.242 |
| 23 | lead+storm+pair | flip@973 | +283.9 | +605.6 | -6200 / -1399 | +0.180 / -2.066 | -1.020 / +3.174 |
| 24 | lead+storm+fade | flip@1054 | -137.8 | -171.2 | -8255 / -1399 | -0.407 / -5.229 | -5.057 / -3.954 |
| 25 | lead+fade+storm | flip@1016 | +1533.4 | +1466.4 | -6364 / -1399 | +3.438 / -6.179 | -4.726 / -2.087 |
| 26 | lead+regime+fade | flip@928 | +2514.4 | +2829.4 | +3023 / -1399 | +5.352 / -4.791 | -6.890 / +1.487 |
| 27 | lead+regime+storm | flip@763 | +1406.3 | +1941.5 | +1668 / -1399 | +5.052 / -2.801 | -2.347 / +6.194 |
| 28 | lead+pair+storm | move@852 | +2000.8 | +2004.2 | -4467 / -1399 | +5.594 / -1.092 | +0.002 / +1.039 |
| 29 | lead+pair+storm | move@1061 | +95.0 | +329.6 | -6936 / -1399 | -1.103 / +0.244 | -0.242 / +0.769 |
| 30 | lead+regime+storm | move@982 | +1387.7 | +1421.1 | -9972 / -1399 | +5.090 / -2.937 | -4.519 / -4.856 |
| 31 | lead+regime+fade | move@778 | +1228.1 | +1441.3 | -5710 / -1399 | +4.937 / -2.038 | -1.671 / +0.657 |
| 32 | lead+storm+regime | flip@927 | +2732.3 | +3216.9 | +2730 / -1399 | +6.682 / -8.347 | -9.780 / +7.757 |
| 33 | lead+regime+pair | flip@930 | +2240.1 | +2471.5 | +689 / -1399 | +2.841 / -0.656 | -0.880 / +4.600 |
| 34 | lead+fade+pair | vanish@743 | +1076.7 | +1218.6 | -4903 / -1399 | +2.328 / +1.783 | +1.544 / +2.366 |
| 35 | lead+pair+fade | move@1036 | +582.8 | +633.1 | -5344 / -1399 | +1.277 / -2.257 | -1.598 / -1.006 |
| 36 | lead+pair+fade | move@1031 | +537.1 | +501.6 | -2697 / -1399 | +1.507 / -3.254 | -4.200 / -0.562 |
| 37 | lead+fade+storm | move@1039 | +536.9 | +580.3 | -6403 / -1399 | +0.389 / -1.487 | -0.451 / -0.053 |
| 38 | lead+pair+storm | vanish@1132 | +344.5 | +499.2 | -11554 / -1399 | +1.464 / +1.004 | +6.845 / +9.558 |
| 39 | lead+pair+storm | move@683 | +1749.9 | +2063.9 | -3344 / -1399 | +3.775 / +2.006 | +1.477 / +1.180 |
| 40 | lead+fade+regime | vanish@1057 | +2520.8 | +2918.9 | -8264 / -1399 | +11.215 / +2.410 | +7.252 / +8.755 |

- forager above line_cook where a pair or regime is drawn: 32 of 33 by val, 32 of 33 by service before the twist
- old_recipe below a flat seat (both paying the idle fee): 29 of 40 (72 %)
- forager's edge a step: +3.926 before the twist, -0.680 after (-17 % kept)
- after a pit stop: stale -0.240 a step, retrained on the tape +2.736: 71 % of the lost edge won back

Twenty whole `demo` matches (the study `twenty_demo_matches` in the rules' tests: training cut to
36 s, the five house seats and one dark seat) back the rest of section 2's demands: the winner was
`forager` 6 times, `sous_chef` 5, `taster` 4, `line_cook` 3, `old_recipe` 1 and the dark seat 1;
val at the buzzer ranked with profit before the twist at a mean Spearman of +0.56; of the
sous-chef's stops, 5 of 9 made after the twist paid against `forager` and 9 of 11 made before it
cost; every trading seat that made money ranked above the dark seat (57 of 57). The dark seat's one
win came on a seed where every kitchen lost more than its idle fee.

## 5. The model loop

**Contract `si/1`.** The Trader tensors unchanged (`observation` `[1, 24]`, `state` `[1, 16]` in;
`action` `[1, 2]` = target, urgency, `state_out` `[1, 16]` out; float32), so the runner loads it as it
is; only the observation's meaning differs, recorded as `"si/1"`. State is zeroed at each slice, at
the buzzer and when a stop upload takes over.

| Index | Name | Filled with |
| --- | --- | --- |
| 0 | `time_left` | Share of the slice or of service still to run, 1.0 → 0.0 |
| 1–8 | `returns` | One-step log returns of the mark in percent, newest first |
| 9 | `spread` | (ask − bid) / mark × 100; the last value when a side is empty |
| 10 | `imbalance` | (bid size − ask size) / (bid size + ask size) at the touch |
| 11 / 12 | `position` / `equity` | position / `max_position`; equity / `start_equity` (paper in a tasting) |
| 13–22 | `feeds` | `A` … `J` at this step, unit variance |
| 23 | `vol16` | Standard deviation of the last 16 returns, in percent |

**Action to orders** (service), as The Squeeze: `desired = round(target × max_position)`, `gap =
desired − position`; `abs(gap) < 1` cancels the working order; else one GTC limit for `abs(gap)`
lots, a buy at `bid + urgency × (ask × 1.003 − bid)` rounded down to the tick, a sell at `ask −
urgency × (ask − bid × 0.997)` rounded up. One working order per seat, replaced each step.

**Named additions**, all small. *Loader:* `qualify` and the typed call error (The Squeeze's).
*Runner:* `describe(bytes) -> Shape`; `write_mlp(layers, urgency) -> Vec<u8>` on `tract_onnx::pb`
(opset 13, IR 7). *Exchange:* `equity_units` (The Squeeze's). *Platform, kit:* section 6.

## 6. Actions and uploads

**Live uploads** (platform addition). `FileSlot` gains `live: boolean`. `PUT
/api/matches/{id}/uploads/{slot}?filename=…`, seat token (organizers: `PUT
/api/admin/matches/{id}/seats/{seat}/uploads/{slot}`), bytes as body up to `max_bytes` (`413`), `409`
with no stage running. The host stores the file and hands the stage an `Incoming` of kind `upload`,
JSON `{ type: 'upload', slot, filename, bytes, digest }`, `Incoming::file() -> FileData`; the game
replies. **Published files** (kit): `ctx.publish_file(name, bytes, content_type, Now | AtEnd)`
stores a match media file, served by the existing `/api/matches/{id}/media` routes.

| Type | Who | Fields | Result | Errors |
| --- | --- | --- | --- | --- |
| `upload` | seat; organizer for a seat | the file | `{ upload_id, digest, bytes, status: 'pending' }` | `not_open` (not `training` or the seat's stop), `too_soon` (with `retry_in_ms`), `upload_limit`, `seat_out`; while paused the host refuses it (`409`) before the game sees it |
| `pit_stop` | seat; organizer with `seat_id` | `at_step?` (ahead, in the window) | `{ start_step, end_step, tape }` | `not_service`, `pit_closed` (closed, or not yet open without `at_step`), `no_stops_left`, `in_pit`, `dark`, `bad_step` |
| `pit_return` | seat; organizer with `seat_id` | none | `{ upload_id, at_step }` | `not_in_pit`, `no_upload` |
| `back` | spectator | `seat_id`, `stake` (int ≥ 1) | `{ backing_id, balance, pool }` | `betting_closed`, `unknown_seat`, `seat_out`, `bad_stake`, `insufficient` |
| `end_training` | organizer | none | `{ at_ms }` | `not_training` |
| `ruling` | organizer | `text`, `seat_id?` | `{ event_id }` | `bad_text` |
| `disqualify` | organizer | `seat_id`, `reason` | `{ seat_id }` | `unknown_seat`, `seat_out` |

`too_soon`: under `upload_gap_s` since the seat's last accepted upload (failed ones count, and count
toward `max_uploads`). Check failures (`over_cap`, `not_a_model`, `slow`) arrive as `upload_failed`.
**Backing** opens at the reveal and closes at the buzzer: one pool; at the end stakes on the winner
share it pro rata (integer division; remainder, or the whole pool if nobody backed the winner, to the
crowd house). Odds shown: `pool / stakes on the seat`. Crowd chips have their own `Ledger`.

## 7. The live document

```ts
type Phase = 'reveal' | 'training' | 'buzzer' | 'service' | 'over'; type Status = 'cooking' | 'locked' | 'trading' | 'pit' | 'dark' | 'out' | 'winner';
interface Shape { params: number; ops: Record<string, number>; depth: number; stateful: boolean }
interface Upload { upload_id: number; seat_id: string; at_ms: number; bytes: number; digest: string;
  by: 'seat' | 'house' | 'organizer'; in_pit: boolean; status: 'pending' | 'passed' | 'failed';
  code: string | null; shape: Shape | null; val: number | null }       // val once scored
interface SiPublic {
  clock: { phase: Phase; label: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
  board: { seat_id: string; rank: number; value: number; label: string; delta?: number;
           status: 'in' | 'out' | 'winner' }[];  // training: val (null: 0, label '—', last); service: profit
  card: { feeds: { id: string; name: string }[]; structures: number; twist: boolean; commit: string;
          files: { name: string; bytes: number; digest: string }[] } | null;    // null before the reveal
  tasting: { k: number; of: number; next_in_ms: number | null; slice_steps: number };
  seats: SeatPublic[]; uploads: Upload[];   // last 30, newest first
  market: { step: number; steps: number; mark: number; fair: number; bid: number | null;
            ask: number | null; volume: number; feeds: number[] } | null;      // service and over
  pit: { open: boolean; opens_in_ms: number | null; closes_in_ms: number | null; tapes: { name: string; step: number }[] };
  crowd: { open: boolean; pool: number; stakes: Record<string, number>; backers: number };
  opened: { kinds: Json[]; twist: { kind: 'flip' | 'move' | 'vanish'; step: number } | null } | null }  // over
interface SeatPublic {
  seat_id: string; name: string; entry: string; note: string; house_id: string | null; status: Status;
  rank: number; uploads: number; failed: number; last_upload_ms: number | null; best_val: number | null;
  current: { upload_id: number; bytes: number; digest: string; shape: Shape; val: number | null } | null;
  locked: { upload_id: number; digest: string; bytes: number; val: number | null } | null;
  running: { upload_id: number; digest: string } | null;      // differs from locked after a stop upload
  profit: number; equity: number; position: number; target: number; urgency: number; idle_paid: number;
  pit: { start_step: number; end_step: number; stop_uploads: number[] } | null; stops_left: number;
  faults: { late: number; invalid: number; failed: number } }
interface SiSeatMine { next_upload_in_ms: number; uploads_left: number; uploads: (Upload & { filename: string; detail: string | null; slices: number[] })[];
  orders: { id: number; side: 'buy' | 'sell'; price: number; size: number }[];
  last: { observation: number[]; action: [number, number]; status: 'ok' | 'late' | 'invalid' | 'failed' } | null }
interface SiSpectatorMine { spectator_id: string; name: string; balance: number; won: number; backing: { backing_id: number; seat_id: string; stake: number }[] }
interface SiAdmin { ingredient: Json; twist: { kind: string; step: number } | null; scorer: { queued: number; busy: number; mean_ms: number };
  ledger: { cash_sum: number; positions_net: number; idle: number; fees: number; ok: boolean };
  crowd_ledger: { balances: number; pool: number; house: number; total: number; ok: boolean } }
```

Credits are numbers with two decimals; crowd chips integers; `seats` in seat order. **Series:**
`val:<seat_id>` `[at_ms, upload_id, val]` when the seat's current val changes; `val_board` `[at_ms,
k, val_0, …, val_n]` each tasting, `seats` order; `mark` `[at_ms, mark, fair]` each step; `profit`
`[at_ms, p_0, …, p_n]` every 10 steps; `pool` `[at_ms, pool]` on change.

| Event kind | `data` | Example `text` |
| --- | --- | --- |
| `stage_started` | `{ seats, commit }` | Eight kitchens. The ingredient is sealed: 3f9a…. |
| `reveal` | `{ feeds, structures, twist, files }` | Ten feeds, three structures, a twist in service. |
| `upload_received` | `{ seat_id, upload_id, bytes, in_pit }` | Ridge & Co uploads #17, 9.2 KiB. |
| `upload_failed` | `{ seat_id, upload_id, code, detail }` | Burnt Toast's upload is not a model. |
| `upload_scored` | `{ seat_id, upload_id, val, prev_val, shape }` | Ridge & Co: +12.0 a slice, up from +4.1. 2 layers, 2,310 weights. |
| `tasting` | `{ k, of, leader, moves }` | Tasting 7 of 40: Forager takes the lead. |
| `buzzer` | `{ locks: [{ seat_id, upload_id, digest, bytes, val }] }` | Buzzer. Seven models locked; one kitchen is dark. |
| `pit_called` | `{ seat_id, start_step, end_step, tape, profit }` | Ridge & Co calls a pit stop at +230. |
| `pit_ended` | `{ seat_id, at_step, upload_id, digest, retrained }` | Ridge & Co is back on #44. |
| `model_fault` | `{ seat_id, upload_id, status, detail }` | Taster's locked model failed to load: running #12. |
| `ingredient_opened` | `{ kinds, twist }` | A lead on Freight at lag 2 and a regime on Search; the lead flipped at step 840. |
| `backing_paid` | `{ pool, winners, paid }` | 2,400 paid to 9 who backed Forager. |
| `ruling` | `{ seat_id?, text }` | Upload #31 came after the buzzer; refused. |
| `stage_ended` | `{ winner, profit, bytes, uploads }` | Forager wins, +1,120, on 41 KiB. |

## 8. Results

`standings` by profit; ties: higher locked val, fewer uploads, `ctx.rng("tiebreak")`. Row: `score`
profit; `headline` `+1,120 · 41 KiB · 23 uploads · 1 pit stop`; `detail` `{ profit, equity, fees,
idle_paid, volume, uploads, failed, locked { upload_id, digest, bytes, val }, pit { start_step,
end_step, upload_id, profit_before, profit_after } | null, faults }`. `summary` `{ ingredient, twist,
uploads { total, failed, by_seat }, val_vs_profit, pits { called, paid_off }, crowd { backers, staked,
paid_out } }`: `val_vs_profit` the Spearman of locked val against profit; `paid_off` the stops after
which profit per step beat the rate before.

## 9. Record frames

| Kind | Body | Visibility |
| --- | --- | --- |
| `si.commit` | Kit `Commitment` over ingredient, twist and `service` seed; plain digests of each reveal file, each slice and the service path. Before the reveal | public |
| `si.reveal` | The card and each file `{ name, bytes, digest }` | public |
| `si.upload` | `{ upload_id, seat_id, at_ms, phase, in_pit, by, digest, bytes, result }`, refusals too | public |
| `si.check` | `{ upload_id, status, code, detail, shape, qualify { calls, slowest_us }, ms }`, `ms` the check's wall time (commentary only) | public |
| `si.taste` | `{ upload_id, digest, slice, profit, trades, turnover }`, per model and slice | public |
| `si.tasting` | `{ k, slice_digest, current: [{ seat_id, upload_id, val }] }` | public |
| `si.lock` | per seat `{ upload_id, digest, bytes, val, received_ms }` or `null`; layout `"si/1"` | public |
| `si.pit` | `{ seat_id, by, called_step, start_step, end_step, tape, tape_digest, uploads, resumed_with, digest }` | public |
| `si.fills` | every 100 steps, each fill with a seat's account: `[step, taker, maker, side, price, size, pit_flatten]`, `step` the service step it came in (0 in the warm-up) | public |
| `si.actions` | per seat per running model: SHA-256 over the float32 bytes of every action; call counts | public |
| `si.result` | per seat `{ E0, E1, profit, fees, idle_paid }`, 10⁻⁸ units | public |
| `si.open` | the opening, at `over` | public |
| `si.crowd` | each backing and the payout | public |
| `si.checks` | every 100 steps: exchange cash sum, net position, crowd totals | admin |

**Published at the end** (`AtEnd`): each upload as `upload-<digest>.onnx`, `si-validation.csv`,
`si-service.csv`. With the reveal files, everything after an upload re-scores: `si.taste` from file
and slice; `si.lock` from `si.upload`, `si.check` and the buzzer; service from the opened seed, the
locks, `si.pit` and the actions, step for step.
**Conservation**, every step: exchange cash sums to 0, positions net to 0, crowd chips balance.

## 10. The screen

```
+------------------------------------------------------------------------------------------------+
| SECRET INGREDIENT  TRAINING 23:41 LEFT   TASTING 17/40 IN 0:12   sealed 3f9a…   POOL 2,400     |
| THE CARD             | VAL ON THE HIDDEN TAPE, credits a slice                 | BACK A KITCHEN|
| A Freight orders     |  +20 ┤          Forager ─────╮___    a dot per upload,  | Forager  3.1× |
| … J Port congestion  |    0 ┼──── Ridge ___/‾‾‾‾‾\__/        ✕ per failed one  | Ridge    2.4× |
| 3 structures · twist |      Last year's recipe ───────────────────             | [back]        |
| 1 Forager   +18.2  #9   41.0K  2 layers 10,240 w   9 uploads  last 0:40  ▲                     |
| 8 Burnt Toast  —   no passing model                3 failed                                    |
+------------------------------------------------------------------------------------------------+
| SECRET INGREDIENT  SERVICE  STEP 1,104/2,100   PIT WINDOW CLOSES 0:12:40                       |
| SI 101.42  mark and fair; seat trades; pit stops as bands    | PROFIT            locked val    |
| PROFIT  a line per seat, dashed in a pit stop                | 1 Forager   +880   +18.2        |
| FEEDS  A–J as sparklines, named from the card                | 3 Ridge  +230 PIT 3:05 #44 ✓    |
+------------------------------------------------------------------------------------------------+
```

Spectator view at 1600×900, training then service. `reveal` fills the screen with the card, file
sizes and seal; `buzzer` turns each row into a locked tag. Banners: reveal; new leader; big jump (val
up 50 %); failed upload; buzzer; pit stop and return; `model_fault`; the ingredient (twist marked on
the profit chart); the winner. The player's view adds its uploads with profit per slice, the upload
countdown, **Pit stop** and its last observation; the organizer's, the ingredient, scorer, ledgers
and a button per organizer action.

## 11. The harness scenario

`apps/harness/src/games/secret_ingredient.ts`, `demo`, 8 seats, 20 spectators, no gateway. Script
teams fetch the reveal files from `/media`, run `chef.py` and upload over HTTP with seat tokens.
- **Teams:** house `line_cook`, `forager`, `old_recipe`, `sous_chef`. `sprinter`: `linear`, growing
  budget, uploads every 12 s from tasting 1, never stops. `slow_cook`: `select`, three uploads, the
  last 5 s before the buzzer. `burnt_toast`: a text file (`not_a_model`), a 200 KiB file
  (`over_cap`), one inside the gap (`too_soon`), a passing model, then one after the buzzer
  (`not_open`). `pitter`: `rff`; `pit_stop` at half of service, retrains on the tape with
  `--weight-tail 120:5`, uploads, sends `pit_return` once it passes.
- **Crowd:** each backs 10–100 chips on one of the top three by val with probability 0.6; one sends
  bad actions (backing after the buzzer or beyond its balance, `pit_stop` with a spectator token).
- **Checks**, from `record.jsonl` and the published files: each `si.lock` is the latest passing
  `si.upload` received before the buzzer; each file's SHA-256 equals its frames' digest; each
  `si.taste` recomputes with `chef.py taste` on the opened slice to the credit, and each val in
  `si.tasting` is the mean of its rows; no upload after the buzzer passed outside its seat's
  `si.pit`, and a seat's running digest changes only at a `si.pit` end; in a stop, every fill of the
  seat carries `pit_flatten` and `si.actions` counts no call; stops lie in the window, at most
  `pit_stops` each; `si.open` matches `si.commit` and the dataset, slices and service path hash to
  their digests; cash 0 and positions net 0 in every `si.checks`; the crowd payout recomputes;
  standings recompute from `si.result`; one winner; the chain verifies; no feed gaps.
- **Determinism:** `quick_test`, the five house seats, twice with one seed, `--no-video`: `si.upload`,
  `si.taste`, `si.lock`, `si.pit`, `si.fills`, `si.actions` and the standings byte-identical.
- **Stills:** the card; val a third in; a failed upload; the lock; a pit stop and return; the opening.

## 12. Open questions for the owner

1. **Training off-site** (the first version). Default: keep; host training needs a sandbox or a menu.
2. **What rivals see.** Default: size, shape and val of each upload at once; files at the end.
3. **Val in the score.** Default: none; it ranks the training board and moves the odds.
4. **What the card says.** Default: feed names, structure count, twist or not; never the kinds.
5. **Position in a pit stop.** Default: flattened; the alternative is held untouched.
6. **House seats.** Default: ranked like teams; a show may seat them only as benchmarks.
7. **Upload storage.** Default: every upload kept and published (up to 40 × 128 KiB a seat).
