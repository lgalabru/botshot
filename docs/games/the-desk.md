# The Desk

**Status: built.** The format is [Games.md](../../Games.md#8-the-desk), format 8, a module game on [the
platform contract](../platform.md), in `crates/botshot-games/src/the_desk/`. Numbers are tuned values (section
12 shows how they were checked); keys, fields, kinds and event names are fixed.

## 1. The format

Four desks share one simulated exchange of twelve markets. Each starts with the same treasury and hires from one
catalogue of *stock agents*, fixed strategies the organizer wrote, in four roles: maker, trend, arb and scout.
Each agent has its own exchange account, funded from the treasury, and draws a wage per minute. The *desk head*
gives orders (hire, fund, withdraw, move, recall), each for a fee, while the exchange changes on a committed
schedule: listings, halts, volatility shifts, trends that turn, pairs that come apart. A scout trades nothing;
it tells its desk about changes in one sector before they land. The richest desk at the bell wins. A desk head
is the *house desk head* (the host's agent loop, run from the seat's brief on the shared model) or a person at
the seat's console; both send the same orders and pay the same fees. Eight seats play two semis and a final.

| This version | Games.md | Why |
| --- | --- | --- |
| A seat enters a brief; the house desk head runs it, a person at the console overrides it while there | A human plays live; a variant drops the human | A match runs and is tested with nobody present; the person is still the headline |
| Stock agents are deterministic strategies, one per role, the same for every desk | "Identical models in fixed roles" | Dozens of agents cost nothing per step; a stage can be re-run |
| Tables of four, filled with house desks; 2 to 8 seats | Four desks; eight players, semis and a final | Every table is a full four |
| Changes drawn from the seed, committed at stage start, opened at the end | The sim changes the picture | Nobody can say the draw was rigged |
| Treasuries, wages and fees are play money on the exchange, mirrored in the kit's `Ledger` | Transfers anyone can follow | Owner decision: no chain |

## 2. Rules

**Money.** Credits, kept in hundredths. A desk's *treasury* is an exchange account that never trades. An agent's
*capital* is what its desk has put in, net; its *equity* is cash plus positions at the mark
(`Exchange::equity`). A desk's **worth** = treasury + Σ equity of its agents not `gone`. Wages go to a house
account `wages`, order fees to `order_fees`, taker fees to the exchange's fee account. The game moves cash with
`transfer` (checked) or `charge` (unchecked, may go below zero), mirrored in a `Ledger` minted at stage start:
`treasury:<desk>`, `agents:<desk>` (net cash put into its agents), `wages`, `order_fees`, each equal to its
exchange cash ÷ 10⁶.

**The exchange.** Twelve perpetual markets: tick 0.01, lot 0.01, initial margin `1 / leverage`, maintenance 0
(keeper off), taker fee `taker_fee_bps`, no maker fee. A *thick* book has house makers of 10 levels at 8,000 ×
(1 + 0.5i) notional, half-spread 0.1%, spacing 0.2%, refill 0.1, and noise of 4 orders a step at 1,000; a *thin*
book 6 levels at 3,000 × (1 + 0.5i), half-spread 0.4%, spacing 0.6%, refill 0.04, noise 1.5 a step at 600.
Refill and noise are × `tempo` (refill at most 1), so a faster clock does not leave the books empty.
Sectors (start fair, book): `energy`: `OIL` 100 thick, `GAS` 50 thick follows `OIL` × 0.5, `SUN` 20 thin
unlisted · `metals`: `ORE` 80 thick, `CUP` 40 thin, `TIN` 60 thin follows `CUP` × 1.5 · `farm`: `CRN` 30 thick,
`WHT` 25 thin, `SOY` 45 thin · `tech`: `CHP` 120 thick, `NET` 150 thick, `BOT` 10 thin unlisted.

**Characters.** At stage start `ctx.rng("characters")` deals the eight free markets
(`OIL ORE CUP CRN WHT SOY CHP NET`) four `trend` (drift ±`drift_bps` per step, sign drawn, volatility 0.05%),
three `range` (volatility 0.05%, reversion 0.02 to the start fair) and one `volatile` (volatility 0.3%): a
volatile market reads as a trend often enough to be a trap, and one is enough. Drift
and reversion are × `tempo`, volatility × √`tempo`; on a thin book drift and volatility are × 2.5, or its wide
spread would shelter a maker from every trend. **Pairs** `OIL/GAS` and `CUP/TIN`: the follower's regime is
`still()`; each step the game schedules for the next step `SetFair { ratio × peek_fair(leader, 1) × e^g }`, gap
`g ← k g + 0.005 √tempo z + d`, `k = max(1 − 0.05 tempo, 0.5)`, `z` from `ctx.rng("link/<pair>")`, `d` zero but
in a decouple. The gap's spread is about 1.6% at any tempo, so a follower is a jumpy market: makers and trend
agents lose there and an arb has room to work. **The schedule.**
`ctx.rng("schedule")` draws `round(changes_per_min × trading minutes)` changes over the first 90% of trading,
one uniform in each of that many equal slots so no stretch of a stage goes quiet, at least 20 s ÷ `tempo` apart, weighted halt 35, vol_shift 20, trend_turn 25, decouple 20, plus a
`listing` each for `SUN` and `BOT` in 15–60% of trading, all as exchange `schedule` events. Times marked ÷
`tempo` are divided by it.

| Kind | Target | What lands | `detail` |
| --- | --- | --- | --- |
| `listing` | `SUN`, `BOT` | `List` as a trend, sign drawn; drift and volatility × 2 for 60 s ÷ `tempo` | `{ dir }` |
| `halt` | any listed market | `Halt`; after `halt_s` ÷ `tempo`, `Resume` and a `Jump` of ±5–12% | `{ halt_s, gap_pct }` |
| `vol_shift` | a listed non-follower | volatility × 3, or back to base if already shifted | `{ factor }` |
| `trend_turn` | a listed non-follower | a trend flips sign; a range or volatile market starts trending | `{ from, to, dir }` |
| `decouple` | a pair | `d` adds ±U(4, 8)% over `decouple_s` ÷ `tempo`, then `d` = 0 | `{ gap_pct, decouple_s }` |

The kit's `Commitment` covers `{ stage, characters, changes, link_seeds, exchange_seed }` at stage start; it is opened at the
end. **Who sees what.** Everyone, desk heads included, sees the public document: marks, books, each market's
`look`, each change's kind and target `public_lead_s` before it lands (a listing `listing_notice_s` before), its
`detail` when it lands. A scout's desk sees its sector's changes with `detail` `scout_lead_s` ahead; the rest
(characters, fair values, the schedule) is admin only. `look`, a rule on public data: `halted`/`unlisted` by
status; else, with at least 10 steps of marks, `volatile` if `σ1s > 0.17% × √tempo`, `trending_up`/`_down` if
`|r5m| > 2 × σ × √n`, else `ranging` (volatile is tested first: a volatile market's big swings otherwise read
as a trend and draw trend agents onto it) (`r5m` the return over the last 5 minutes or `n` steps, whichever is
shorter; `σ` the per-step deviation estimated from 10-step returns over 60 s, which a wide bid–ask bounce does
not inflate; `σ1s` the same per second). `change_60s`, `change_5m` and `vol_60s` are in percent.

**The stock agents** act every step in an order that rotates each step, on the match's settings; scouts,
which trade nothing, are left out of the rotation, so hiring one does not reshuffle everyone's fills.
`cap = 0.9 × leverage × equity / mark` units (a full-cap order would be refused for margin); `inv` is the
position.

| Role | Target | Each step | Earns in | Loses in |
| --- | --- | --- | --- | --- |
| `maker` | a market | Cancels, then posts a post-only bid and ask at `mark × (1 ∓ s) − k`, `s = maker_spread_frac × the book's house half-spread`, `k = s × mark × inv / cap`, size `maker_size_frac × cap`; only the reducing side when `\|inv\| ≥ maker_max_inv × cap`; nothing while halted | A ranging, calm book it has to itself | Trends, halt gaps, vol shifts, other makers in the book |
| `trend` | a market | `sig = (ema_fast − ema_slow) / ema_slow` over `trend_fast_s`, `trend_slow_s` ÷ `tempo`; target `clamp(sig / trend_band_bps, −1, 1) × cap`, 0 when `\|sig\| < trend_band_bps / 4`; one IOC at `mark × (1 ± (0.2% + 3 × the book's half-spread))` when the gap is ≥ 5% of cap (a thin book's touch is often well outside its half-spread once noise has taken the inner levels) | Trends, listings, decoupling followers | Ranging and volatile markets, thin books, gaps, the lag at a turn |
| `arb` | a pair | `z`-score of `ln(follower / (leader × ratio))` over `arb_window_s` ÷ `tempo`; at `\|z\| ≥ arb_entry_z` sells the rich leg and buys the cheap, `cap / 2` notional each, by IOC at `mark × (1 ± (0.2% + the half-spread))`; flat at `\|z\| ≤ arb_exit_z`; flat at `\|z\| ≥ arb_stop_z`, then waits for `\|z\| ≤ arb_exit_z` | A linked pair | A decouple, a halted leg |
| `scout` | a sector | Trades nothing, holds no capital; reports changes (`scout_report`) | — | Its wage |

Trading results before wages, from the offline sweep (`cargo run --release -p botshot-games --example desk_sweep
-- 20`: each role alone in one condition for 20 seeds, and four of a role together). Each cell is the expected
sign, the mean profit a minute and the seeds in profit; ✓ when a + beats its wage and a − loses, ✗ when not;
± and · are not held to a sign.

Profit per minute before wages, mean over 20 seeds (seeds in profit); capital 20000 each, tempo 1.

| Condition | maker thick (20/min) | maker thin (20/min) | trend (20/min) | arb OIL/GAS (30/min) | arb CUP/TIN (30/min) |
| --- | --- | --- | --- | --- | --- |
| range | + +86 (20/20) ✓ | + +137 (20/20) ✓ | − -385 (0/20) ✓ | | |
| trend | − -102 (0/20) ✓ | − -350 (0/20) ✓ | + +600 (20/20) ✓ | | |
| volatile | − -398 (0/20) ✓ | − -891 (0/20) ✓ | − -617 (1/20) ✓ | | |
| after a trend_turn (60 s) | − -100 (2/20) ✓ | − -107 (11/20) ✓ | − -753 (0/20) ✓ | | |
| across a halt gap | − -318 (7/20) ✓ | − -168 (2/20) ✓ | ± -865 (2/20) | − -74 (7/20) ✓ | − -83 (10/20) ✓ |
| vol_shift up | − -158 (2/20) ✓ | − +4 (13/20) ✗ | ± -759 (0/20) | | |
| a listing's first 60 s | | − -832 (0/20) ✓ | + +167 (16/20) ✓ | | |
| pair linked (on the follower) | − -355 (0/20) ✓ | − -208 (0/20) ✓ | − -1369 (0/20) ✓ | + +65 (18/20) ✓ | − -2 (7/20) ✓ |
| decoupling (on the follower) | − -839 (1/20) ✓ | − -1182 (0/20) ✓ | ± -305 (12/20) | − -858 (1/20) ✓ | − -144 (3/20) ✓ |
| four in one range market, each | · -0 (13/20) | + +38 (20/20) ✓ | · -170 (0/20) | | |
| four in one trend market, each | · -205 (0/20) | · -444 (0/20) | · +534 (20/20) | | |
| four on one linked pair, each | | | | · +50 (18/20) | · -1 (6/20) |

What the table says. **Followers are jumpy.** The gap moves a follower about 1.6% either way, more than a
maker's spread or a trend agent's band, so makers lose on a linked follower and a trend agent on a decoupling
one is a coin toss. **The thin pair** (`CUP/TIN`) cannot beat its spreads: the pair trade crosses two 0.4%
half-spreads, so only `OIL/GAS` pays an arb, and the prompt and the offline heuristic say so. **An arb in a
whole match** does worse than this table: with trend agents pushing `OIL` around and a decouple or a halt on a
leg in most stages, the house desks' arbs lost about 360 a stage each before wages in the 20-seed `demo`
brackets (section 12), so the prompt says to run at most one and pull it at every warning on its pair.
**Crowding:** four makers in one thick range split its flow to about nothing each, as the prompt says; thin
books leave more to share. **A trend agent** is the big earner on a trend (+600 a minute at `drift_bps` 2, +534
each with four in one market) and on a listing's first minute, and loses in a range (−385) because it reaches
three half-spreads into the book, which is what lets it trade a thin trending market at all (agents size to 90%
of their cap: a full-cap order is refused for margin). Still ✗: **a thin maker in a volatility shift** made a
little (+4 a minute, 13 of 20), its wide spread paying for the wilder market for a while; it is still far below
its wage. At the `demo` tempo, 3, with its `drift_bps` 2.5 (`desk_sweep 20 tempo=3 drift_bps=2.5`), every cell keeps its sign and the minute packs three times the market: a trend agent makes about +3,770 a minute on a trend, a thick maker +347 in a range. The thin maker in a volatility shift is ✓ there (−284, 3 of 20); the two ✗ are the arbs across a halt gap, `OIL/GAS` +121 (10 of 20) and `CUP/TIN` +9 (9 of 20): half the seeds lose, and the mean rests on a few gaps that happened to close the spread, so the prompt still says to pull an arb at a warning on its pair.

**Orders to the swarm**, from desk head or console, apply at the next step's start in arrival order; a rejected
order charges nothing; one hire per target per desk per step (`same_step`).

| Order | Fields | Fee | What happens |
| --- | --- | --- | --- |
| `hire` | `role`, `target`, `capital` | `fee_hire` | Opens an account; `transfer` of `capital` from the treasury (0 for a scout, `min_capital`–`max_capital` for the rest); `working`. At most `max_agents` not gone, `max_per_role` per role, `max_scouts` scouts |
| `fund` | `agent_id`, `amount` | `fee_fund` | `transfer` treasury → agent; capital stays ≤ `max_capital` |
| `withdraw` | `agent_id`, `amount` | `fee_withdraw` | `transfer` agent → treasury, refused past the agent's free cash; fee taken after, so `amount > fee_withdraw` |
| `move` | `agent_id`, `target` | `fee_move` | `moving`: quotes cancelled, positions closed; when flat, `working` on the new target, same role |
| `recall` | `agent_id` | `fee_recall`, charged even into arrears | `closing`: positions closed; when flat, swept; `gone` |

*Closing:* each step one IOC per open position, whole size, at `mark × (1 ± close_slip_bps)`; the rest is
retried next step; in a halted market it waits for the resume. *Sweep:* positive cash is transferred to the
treasury, negative cash charged from the treasury to the agent; the agent ends at 0 and never sends another
order. **Wages** run from the later of the hire and the start of trading until the step its recall is ordered or
it is blown out, walks out or is disqualified (a `moving` agent is paid). Each step the treasury is charged to
`wages` so that the agent's total is `floor(wage_<role> × tempo × 100 × active_ms / 60000)` hundredths.
**Arrears.** Wages are charged past zero. A desk with a negative treasury is in arrears: `hire`, `fund`, `move`
are refused (`arrears`); after `arrears_grace_s` the host recalls its agents one per step, highest wage then
newest first, without fee, until the treasury is ≥ 0 (`walkout`). **Blow-out.** An agent whose equity falls
below `blowout_frac × capital` is recalled without fee (`blown_out`). **A step**, every `step_ms` in `trading`:
(1) collect finished house calls, desk order; (2) apply orders and console actions, arrival order; (3) publish
due announcements and scout reports; (4) schedule follower fairs; (5) agents act, closing ones first; (6)
`exchange.step()`, record landed changes; (7) wages, arrears, blow-outs, sweeps; (8) worth, series, call
triggers; publish. In `setup` only (1) and (2) run.

**Worked example** (`show`, tempo 1). Desk B, treasury 100,000. In setup it hires `trend NET 25,000`,
`maker ORE 20,000` and `scout tech 0`: fees 150, treasury 54,850. Wages from 0:30 are 20 + 20 + 10 = 50 a
minute; at 6:30 300 are paid, treasury 54,550. The trend agent holds +420 NET at 171.20 (71,904 of notional,
under 0.9 × 3 × its 26,900 equity), the maker has 20,450: worth 101,900. The scout reports a NET halt in 60 s, for
45 s, gap −6%. B recalls the trend agent (fee 25): it sells 420 at an average 171.05 (−63.00) with 14.37 of
taker fee, and 26,822.63 is swept back: treasury 81,347.63, worth 101,797.63. It was paid 6 × 20 = 120. The
public warning comes at 7:25; NET halts at 7:30 and reopens 6% lower at 8:15. Desk C's trend agent, as large
and not pulled at the warning, loses about 4,800. B paid 102.37.

**The bracket.** Tables of four desks, A–D. With 2–4 seats: one stage, a final, filled to four with house
fillers. With 5–8: seats are split by `ctx.rng("tables")` (recorded) as evenly as possible, the larger half in
semi-final A (stage 1), the other in semi-final B (stage 2), each filled to four; the top two seats of each
(fillers skipped) play the final (stage 3). A *house filler* is a desk run by a house option not seated at that
table; it is not a seat and cannot be taken. Every stage starts fresh: new exchange, schedule and treasuries.

**The bell.** Nothing more is applied; positions stay open; worth is at the mark (a halted market's last mark).
Ties to the hundredth: worth at the previous whole minute, less paid in fees, `ctx.rng("tiebreak")` (a
`ruling`). **Edge cases.** *Late or invalid house answer:* no orders; the turn is lost until the next paced
call. *Failed:* retried once at the next step. *An order that no longer fits* (its agent changed since the
observation): checked as things stand, rejected. *Pause:* the clock holds, no steps, wages or changes; the host
refuses actions; a house answer arriving during the pause is discarded (`ctx.pauses()`) and a fresh call starts
at resume. *Cancel:* `Flow::Stop` returns at once; the stage is `voided`, nobody advances from it, the schedule
is opened in the record. *Disqualify:* agents recalled without fee; the desk ranks last.

## 3. Settings

Money in credits; times in seconds of show clock unless named `_ms`. Rows with slashes are several keys.

| Key | Kind | Default | Range | show | demo | quick_test |
| --- | --- | --- | --- | --- | --- | --- |
| `model` / `seed` | choice (menu) / text | first menu model / the match's | menu ids, `test` / any | default | default | `test` |
| `semi_s` / `final_s` / `setup_s` | int | 1200 / 1200 / 30 | 10–3600; 0–120 | 1200 / 1200 / 30 | 150 / 180 / 15 | 12 / 12 / 2 |
| `step_ms` / `tempo` | int / float | 1000 / 1 | 250–1500 / 0.5–8 | 1000 / 1 | 1000 / 3 | 500 / 6 |
| `max_agents` / `max_per_role` / `max_scouts` | int | 8 / 4 / 2 | 1–16 | 8 / 4 / 2 | 6 / 3 / 1 | 4 / 2 / 1 |
| `start_treasury` / `min_capital` / `max_capital` | int | 100000 / 2000 / 40000 | 100–10⁷ | same | same | same |
| `leverage` / `blowout_frac` | float | 3 / 0.4 | 1–10 / 0–0.9 | same | same | same |
| `wage_maker` / `_trend` / `_arb` / `_scout` | int, per min at tempo 1 | 20 / 20 / 30 / 10 | 0–10000 | same | same | same |
| `fee_hire` / `_fund` / `_withdraw` / `_move` / `_recall` | int | 50 / 25 / 25 / 50 / 25 | 0–10000 | same | same | same |
| `taker_fee_bps` / `close_slip_bps` / `halt_s` / `decouple_s` | int | 2 / 100 / 45 / 60 | 0–50 / 10–500 / 5–300 | same | same | same |
| `arrears_grace_s` / `console_idle_s` / `drift_bps` (per step) / `changes_per_min` | int ×2 / float ×2 | 20 / 45 / 2 / 0.7 | 0–120 / 10–600 / 0–10 / 0–10 | 20 / 45 / 1.3 / 0.7 | 10 / 30 / 2.5 / 2.4 | 2 / 10 / 2.5 / 2 |
| `public_lead_s` / `scout_lead_s` / `listing_notice_s` | int | 5 / 60 / 90 | 0–600 | 5 / 60 / 90 | 3 / 25 / 30 | 1 / 3 / 3 |
| `maker_spread_frac` / `maker_size_frac` / `maker_max_inv` | float | 0.9 / 0.1 / 0.4 | 0.1–2 / 0.01–1 / 0.1–1 | same | same | same |
| `trend_fast_s` / `trend_slow_s` / `trend_band_bps` | int | 15 / 90 / 40 | 2–600 / 5–1800 / 5–500 | same | same | same |
| `arb_window_s` / `arb_entry_z` / `arb_exit_z` / `arb_stop_z` | int / float | 120 / 2 / 0.5 / 4 | 10–600 / 0.5–5 / 0–2 / 2–10 | same | same | same |
| `think_s` / `min_gap_s` / `answer_ms` / `max_orders_per_turn` | int | 15 / 5 / 6000 / 3 | 2–120 / 1–60 / 1000–20000 / 1–5 | 15 / 5 / 6000 / 3 | 8 / 4 / 6000 / 3 | 3 / 1 / 2000 / 3 |

`demo`, 8 seats: 150 + 150 + 180 s of trading, three 15 s setups, two 15 s intermissions: 9 min 15 s.
`quick_test`: 14 s with 4 seats, 42 s with 8. `show`, 8 seats: three 20.5-minute stages plus intermissions,
about 75 minutes. Its `drift_bps` is 1.3, below the default 2: over twenty minutes a trend at 2 runs so far that the desk head who chases trends won 10 of 20 offline brackets (section 12). Refused: `min_capital > max_capital`; `arb_exit_z < arb_entry_z < arb_stop_z` not holding;
`trend_fast_s ≥ trend_slow_s`; `answer_ms ≥ think_s × 1000`. `GameInfo`: `seats: { min: 2, max: 8 }`,
`stage_label: "Table"`, `stage_count` 1 for 2–4 seats, 3 for 5–8. Blocker: a seat with no passed entry.

## 4. The entry

```ts
EntrySpec = { text: { label: 'Brief', max_bytes: 800, placeholder: 'Run few agents with big capital…',
                      help: 'How your house desk head runs the desk when nobody is at the console.' },
  options: [ { key: 'pace', kind: 'choice', choices: ['slow', 'normal', 'fast'], default: 'normal' },
             { key: 'temperature', kind: 'float', min: 0.0, max: 1.2, default: 0.5 } ],
  files: [], rewrite_between_stages: true, public: false }
```

`pace` calls the house desk head every 2×, 1× or 0.5× `think_s`, never under `min_gap_s`. An empty brief is
valid (it plays as `balanced`); text must be UTF-8 within the cap. `summary`: `Brief, 412 bytes · fast · t 0.5`
or `House: Spymaster`. House options,
with the offline heuristic's parameters (briefs in `crates/botshot-games/src/the_desk/house.rs`):

| id | Label | Character | `agents` | `cap_frac` | `roles` maker/trend/arb/scout | `cut` | `heed` | `churn` |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `steady` | Steady hand | Three big agents, trend-led with one maker, rarely moves | 3 | 0.25 | 1/2/0/0 | 0.15 | 0.5 | 0.05 |
| `chaser` | Momentum chaser | Trend agents on the biggest movers, moved often (the one desk that churns on purpose) | 5 | 0.15 | 0/4/0/1 | 0.05 | 0.5 | 0.8 |
| `spymaster` | Spymaster | Scouts first, its agents where its scouts look, acts on every report | 5 | 0.15 | 1/2/0/2 | 0.10 | 1.0 | 0.2 |
| `quant` | Pair quant | One arb on OIL/GAS, a maker and two trend agents; pulls the arb at a decouple | 4 | 0.18 | 1/2/1/0 | 0.10 | 0.7 | 0.1 |
| `penny` | Penny pincher | Two trend agents, patient, no scout | 2 | 0.22 | 0/2/0/0 | 0.10 | 0.5 | 0.1 |
| `swarm` | Swarm | Every slot, small capital everywhere | 8 | 0.08 | 3/3/1/1 | 0.20 | 0.2 | 0.2 |
| `balanced` | (a team brief) | | 4 | 0.18 | 1/2/0/1 | 0.10 | 0.6 | 0.2 |

## 5. The agent loop: the house desk head

**Who has the desk.** Each desk's `control` is `house` or `console`; every stage starts `house`. A `take_desk`,
or any order action, from the seat's token sets `console`; a house call in flight is then `superseded` and its
answer discarded. The seat's `release_desk`, the organizer's `release_desk`, or `console_idle_s` with no action
from the seat (the console sends `hold_desk` every 10 s while open and visible) sets `house`, and a call starts
at the next step. Each change is a `control` event and a `desk.control` frame; the desk shows LIVE or HOUSE;
order frames carry `by` (and the house's `call_id`); fees, limits and checks ignore it.

**Calls.** At most one in flight per house-run desk: `purpose: 'desk'`, `max_tokens` 500, deadline `answer_ms`,
the entry's temperature, seed from `ctx.rng("call")`. One starts when `min_gap_s` has passed since the last and
either the pace's interval has passed or, since the last call, a scout report arrived, a change was announced or
landed where the desk has an agent, or an agent was blown out. **System prompt, in outline:** the rules in plain
words; the roles and where each earns (the tables above, in words); fees and wages; the answer format; that the
radio line is broadcast; that a look means something only after `ready` seconds of trading, that followers suit
neither makers nor trend agents, that makers crowding one book earn about nothing, that the trend agent is the
big earner on a trending market, that only `OIL/GAS` pays an arb and in a busy match an arb often loses even
there (at most one, pulled at every warning on its pair), that a scout pays only if its reports are acted on
and the desk's agents work in its sector (a halt's gap is 5–12% and the report says which way), and what a hire
and its recall cost together; "Your team's brief:" and the brief. Desks differ only in brief and knobs.

**Observation** (one JSON object, about 6 KB): `clock` (`phase`, `stage`, `left_s`, `traded_s`); `you` (`desk`, `treasury`,
`worth`, `rank`, `wages_per_min`, `arrears`, free `slots` per role and in all); `agents` (`agent_id`, `role`,
`target`, `status`, `capital`, `equity`, `pnl`, `pnl_60s`, `exposure` as a share of cap, `wage`, `age_s`);
`markets` (`sym`, `sector`, `book`, `pair`, `status`, `mark`, `change_60s`, `change_5m`, `vol_60s`,
`spread_bps`, `look`, `agents_here` as `desk:role`); `upcoming`; your `scout_reports` (`kind`, `target`,
`lands_in_s`, `detail`); `rivals` (`desk`, `worth`, `treasury`, agents as `role@target pnl`); `fees`; `wages`;
`limits`; your last three answers with each order's outcome. `wages` carries `tempo`, so a desk head can tell
what an agent costs a minute of show clock. Rivals are numbers only: no other desk's brief or radio line ever reaches
a prompt.

**Answer** (strict; `target`'s enum is the 12 symbols, `OIL/GAS`, `CUP/TIN`, the four sectors and null):

```json
{ "type": "object", "additionalProperties": false, "required": ["radio", "orders"], "properties": {
    "radio": { "type": "string" }, "orders": { "type": "array", "maxItems": 3, "items": { "type": "object",
      "additionalProperties": false, "required": ["op", "agent_id", "role", "target", "amount"], "properties": {
        "op": { "enum": ["hire", "fund", "withdraw", "move", "recall", null] },
        "agent_id": { "type": ["string", "null"] },
        "role": { "type": ["string", "null"], "enum": ["maker", "trend", "arb", "scout", null] },
        "target": { "type": ["string", "null"], "enum": ["OIL", "…", "tech", null] },
        "amount": { "type": ["integer", "null"], "minimum": 0, "maximum": 1000000 } } } } } }
```

An order with a null `op` (models pad the list with one) is skipped; fields an op does not use are ignored; orders apply in the order given and a rejected one does not stop the
rest. `radio` is cut to 160 bytes, cleaned with the `ChatRoom` filter and broadcast with the orders (or alone).
**Offline heuristic** for the `test` model (a seeded closure over the observation), up to `max_orders_per_turn`
orders, in this order: (1) in arrears or under 5% of start, recall the lowest `pnl`; (2) with probability
`heed`, per scout report or upcoming item touching an agent, recall it before a `halt`, move a maker off a
`vol_shift` or `trend_turn`, recall an arb before a `decouple`, hire a trend on a reported `listing` (or a
fresh one); (3) recall an agent older than 60 s with `pnl < −cut × capital`; (3b) once the desk is *ready*
(`traded_s ≥ max(60 ÷ tempo, 20)`), with probability `heed` move a maker whose market no longer looks
`ranging` to a calm one, or recall it if none is; with probability `churn` move a trend agent off a `ranging`
market to a trending one; (4) with probability `churn`, move the trend agent on the smallest `|change_5m|` to
the largest its desk is not in, if that is more than twice as large plus 0.3 points; (5) under `agents` and with treasury above
`cap_frac × start + fee`, hire `cap_frac × start` in the role furthest under its weight, counting hires already
planned this turn: a maker on the `ranging` market with fewest makers, thick first; a trend on a market that
looks trending, largest `|change_5m| / vol_60s` first; an arb on `OIL/GAS` only (the thin pair cannot beat its spreads) if it has none yet; a scout on the
sector holding most of its capital. Makers and trend agents are hired only once the desk is ready, when the
looks mean something; followers are never chosen for either. An empty brief plays as `balanced`. `radio` from
templates: "Pulling NET before the halt."

## 6. Actions

Errors come back with the host's general code and a message starting with the error name. Order actions take an
optional `note` (≤ 80 bytes, else `bad_note`) used as the radio line, and are answered when applied at the next
step. All are refused in phase `over` (`stage_over`). House orders pass the same checks.

| Type | Who | Fields | Result | Errors |
| --- | --- | --- | --- | --- |
| `take_desk` / `hold_desk` / `release_desk` | seat | none | `{ control }` | `no_desk` (not at this table, or out) |
| `hire` | seat | `role`, `target`, `capital` | `{ agent_id, fee, treasury }` | `bad_role`, `bad_target` (wrong kind for the role), `not_listed`, `bad_capital`, `treasury_short`, `too_many_agents`, `role_full`, `same_step`, `arrears` |
| `fund` | seat | `agent_id`, `amount` | `{ capital, fee, treasury }` | `unknown_agent`, `agent_gone`, `agent_busy` (moving or closing), `bad_amount`, `scout` (a scout holds no capital), `over_max_capital`, `treasury_short`, `arrears` |
| `withdraw` | seat | `agent_id`, `amount` | `{ capital, fee, treasury }` | `unknown_agent`, `agent_gone`, `agent_busy`, `bad_amount`, `scout`, `insufficient_free` (with `max`) |
| `move` | seat | `agent_id`, `target` | `{ status, fee }` | `unknown_agent`, `agent_gone`, `agent_busy`, `bad_target`, `not_listed`, `same_target`, `treasury_short`, `arrears` |
| `recall` | seat | `agent_id` | `{ status, fee }` | `unknown_agent`, `agent_gone`, `agent_busy` (already closing; a moving agent can be recalled) |
| `ruling` | organizer | `text`, `seat_id?` | `{ event_id }` | `bad_text`; from a seat, the host's `forbidden` |
| `release_desk` / `disqualify` | organizer | `seat_id`; `reason` for disqualify | `{ control }` / `{ seat_id }` | `unknown_seat`, `no_desk` |

## 7. The live document

```ts
type Desk = 'A' | 'B' | 'C' | 'D'; type Role = 'maker' | 'trend' | 'arb' | 'scout';
type Look = 'trending_up' | 'trending_down' | 'ranging' | 'volatile' | 'halted' | 'unlisted';
interface DeskPublic {
  clock: { phase: 'setup' | 'trading' | 'over'; label: string; ends_in_ms: number | null; stage_ends_in_ms: number | null };
  board: { seat_id: string; rank: number; value: number; label: string; delta?: number; status: 'in' | 'out' | 'winner' }[];  // seats; worth
  stage: { n: number; kind: 'semi' | 'final'; table: 'A' | 'B' | 'F'; advance: number };
  desks: DeskView[]; markets: MarketView[];              // desks A..D; markets in section 2's order
  upcoming: { id: number; kind: string; target: string; lands_in_ms: number }[];
  radio: { at_ms: number; desk: Desk; by: 'house' | 'console'; text: string; orders: string[] }[];  // last 12
  fees: Record<'hire' | 'fund' | 'withdraw' | 'move' | 'recall', number>; wages: Record<Role, number>;
  leader: { desk: Desk; since_ms: number; why: string } | null }   // the desk ranked first at every publish, the bell included; null while all are level
interface DeskView {
  desk: Desk; seat_id: string | null; name: string; entry: string;   // seat_id null: a house filler
  control: 'house' | 'console'; thinking: boolean; rank: number; arrears: boolean; orders: number;
  worth: number; treasury: number; trading_pnl: number; wages_paid: number; fees_paid: number; agents: AgentView[] }  // gone: last 4
interface AgentView {
  agent_id: string; role: Role; target: string;          // agent_id: desk letter + count, "B3"
  status: 'working' | 'moving' | 'closing' | 'gone'; capital: number; equity: number; pnl: number;
  pnl_60s: number; exposure: number; wage: number; wages_paid: number; hired_ms: number;
  gone_ms: number | null; gone_why: 'recall' | 'blown_out' | 'walkout' | 'disqualified' | null }
interface MarketView {
  sym: string; name: string; sector: string; book: 'thick' | 'thin'; pair: string | null;
  status: 'trading' | 'halted' | 'unlisted'; look: Look; mark: number | null; change_60s: number;
  change_5m: number; vol_60s: number; spread_bps: number | null; agents: { agent_id: string; desk: Desk; role: Role }[];
  last_change: { kind: string; detail: Json; at_ms: number } | null }
interface DeskMine { desk: Desk | null; control: 'house' | 'console'; free: Record<string, number>;   // withdrawable
  scout_reports: { id: number; kind: string; target: string; lands_at_ms: number; detail: Json }[];
  last_call: LastCall | null }
interface LastCall { call_id: string; status: 'ok' | 'invalid' | 'late' | 'failed' | 'superseded'; latency_ms: number;
  answer: Json | null; at_ms: number }   // at_ms: show clock when it ended
interface DeskAdmin { characters: Record<string, string>; fair: Record<string, number>; gaps: Record<string, number>;
  schedule: { id: number; kind: string; target: string; at_ms: number; detail: Json; landed: boolean }[];
  ledger: { treasuries: number; agents: number; wages: number; order_fees: number; total: number; exchange_cash_zero: boolean;
            positions_net_zero: boolean; mirrors: boolean; ok: boolean }; last_prompts: Record<string, string>;
  usage: Record<Desk, { calls: number; ok: number; late: number; invalid: number; failed: number; superseded: number;
                        discarded: number; prompt_tokens: number; completion_tokens: number; cost_usd: number }>;   // this stage
  last_calls: Record<Desk, LastCall | null> }
```
`leader` and each desk's `rank` are worked out at every step, setup included, a disqualified desk last; once
the bell has rung both are the order of finish, ties settled as section 2 says. A `lead_change` fires whenever
the first desk changes, and its `why` says in a few words what puts it ahead of the next desk: its best agent
when trading does (`trend NET +4,100`), else what it has not spent (`75 less in fees than Desk C`, `40 less in
wages than Desk B`), or `level with Desk B, first by desk order`. `desk_empty` fires once each time a desk that
had agents is left with none. Series: every 2 s `worth:<desk>` `[t_ms, worth]` and `mark:<sym>` `[t_ms, mark]`; every 5 s `agent:<agent_id>`
`[t_ms, equity, pnl]`; per order `orders` `[t_ms, desk, op, fee]`.

| Event kind | `data` | Example `text` |
| --- | --- | --- |
| `stage_started` / `stage_ended` | `{ stage, kind, desks, commitment }` / `{ ranks, advance, worths }` | Semi-final A: four desks, 100,000 each. / Desk B wins the semi; B and D go through. |
| `hired` / `funded` / `withdrawn` | `{ desk, agent_id, role, target, amount, fee, by }` | Desk B hires a trend agent on NET with 25,000. |
| `moved` / `recalled` | `{ desk, agent_id, from, to, fee, by }` (`to` null on recall) | Desk C moves its trend agent from CRN to NET. |
| `agent_gone` | `{ desk, agent_id, why, swept, pnl, wages_paid }` | B1 is off the desk: +1,813 traded, 240 in wages. |
| `blown_out` / `walkout` / `arrears` | `{ desk, agent_id, equity, capital, treasury }` | Desk D can't make payroll: its SOY maker walks out. |
| `desk_empty` | `{ desk, why, treasury, worth }`: `why` how the last agent left (`recall`, `blown_out`, `walkout`) | Desk C has no agents left: its last agent was recalled. It sits on 98,400 in cash. |
| `announced`; `listed` / `halted` / `resumed` / `vol_shift` / `trend_turn` / `decoupled` | `{ id, kind, target, lands_in_ms }`; `{ id, target, detail }` | Halt coming on NET in 15 s. NET reopens 6.1% lower. |
| `scout_report` (private, seat) | `{ id, kind, target, lands_in_ms, detail }` | Scout: NET halts in 60 s for 45 s, gap −6%. |
| `radio` | `{ desk, by, orders, from, text }`: `from`, `text` for the shared chat treatment | B: "Pulling NET before the halt." |
| `control` / `lead_change` | `{ desk, control, cause }` / `{ desk, worth, why }` | A person takes Desk B. / Desk C leads: trend NET +4,100. / Desk A leads: 75 less in fees than Desk C. |
| `rejected` (private, seat) / `ruling` | `{ op, reason, max? }` / `{ seat_id?, text, cause? }` | Hire refused: treasury short by 2,300. / Tie at the bell: A wins on fees. |

## 8. Results

One `ModuleStageResult` per stage, rows for that table's seats (fillers in `summary.fillers`). `score` = worth;
`headline` `Wins · 112,400`, `Through · 2nd · 103,950` or `Out · 3rd · 98,200`; `eliminated` if not advancing.
`detail`: `{ worth, treasury, agents_equity, trading_pnl, wages, fees, exchange_fees, hires, funds, withdraws,
moves, recalls, blown_out, walkouts, rejected, peak_worth, console_ms, house_calls, late, invalid, failed,
superseded, discarded, prompt_tokens, completion_tokens, cost_usd, scout_reports, gone, scouts }` (`discarded`:
answers that arrived during a pause). `summary`: `{ kind, table, ranks, advance, fillers, schedule_opened,
changes, by_role: Record<Role, { agents, pnl, wages }>, house_calls, cost_usd }`. **Standings:** the final's 1–4, then semi thirds by worth, then fourths; ties as at the bell.

## 9. Record frames

All `public` (the kit's `Visibility::Public`); the host records events and model calls itself. `desk.tables`
`{ stage, tables: { A, B }, fillers }`; `desk.briefs` per desk: entry digest, house id, knobs, prompt digest;
`desk.schedule_commit` `{ stage, commitment }` and `desk.schedule_open` `{ stage, value, salt }`; `desk.change`
`{ id, kind, target, at_ms, step, detail }` when it lands; `desk.order` `{ at_ms, step, desk, by, call_id, op,
fields, accepted, reason, fee, treasury_after }`; `desk.agent` `{ agent_id, desk, account, role, target, status,
at_ms, step, capital }` at every status change; `desk.fills` per step with agent trades, rows
`[agent_id, market, side, price, size, fee, closing]`; `desk.wages` per desk each minute and at each `gone`,
rows `{ agent_id, active_ms, paid }`; `desk.control` `{ desk, seat_id, control, cause, at_ms }`; `desk.ledger`
every 10 s and at the end, as in `DeskAdmin`; `desk.result` per desk: treasury, each agent's cash, positions and
marks, worth, ranks, advance.

## 10. The screen

```
+------------------------------------------------------------------------------------------------+
| THE DESK · Semi-final A · 12:40 left    B 112,400 ▲ | A 104,900 | D 99,100 | C 96,300           |
| LEADER B since 9:12: trend NET +4,100  [worth chart]  UPCOMING  HALT ORE 0:12 · VOL CHP 0:09    |
+------------------------+------------------------+------------------------+----------------------+
| A Steady hand    HOUSE | B Spymaster   ● LIVE   | C Momentum chaser HOUSE| D Swarm        HOUSE |
| 104,900 · tsy 41,200   | 112,400 · tsy 52,900   | 96,300 · tsy 30,100    | 99,100 · tsy 8,200   |
| ├ MK ORE 20k  +840 ▲   | ├ TR NET 25k +4,100 ▲  | ├ TR NET 25k −3,900 ▼  | ├ MK SOY 8k   −310   |
| └ AR OIL/GAS 30k +95   | └ SC tech    −600      | └ C4 pulled (grey)     | └ … 7 more · ARREARS |
+------------------------+------------------------+------------------------+----------------------+
| MARKETS  12 tiles: sym, mark, 60 s spark, look, desk dots; NET ‖ HALTED 0:31; SUN listing 1:10   |
| RADIO  B [live] "Pulling NET before the halt." · C [house] "Riding NET, it's the mover." · …   |
+------------------------------------------------------------------------------------------------+
```

The audience view, 1600×900: the worth race on top tells a newcomer who leads and why. Agent rows show live
`pnl` with a 60 s arrow; hires slide in, a recall greys its row, which leaves with its final P&L. A tile flashes
on `announced` with a countdown, then shows the change land. Banners: a lead change; a gap moving a desk's worth
2% or more; `blown_out`; `walkout`; a desk left with no agents; a person taking or releasing a desk; the stage
result. The organizer's view adds each desk's house calls this stage (calls, late, invalid, failed, set aside,
tokens, cost) and its last call (status, latency, when, its orders and radio line). **The console**, the
seat's own screen, from `public` and `mine`:

```
+------------------------------------------------------------------------------------------------+
| DESK B · LIVE [release]   worth 112,400 · 1st · treasury 52,900 · wages 250/min · 12:40 left    |
+----------------------------------------------+-------------------------------------------------+
| [OIL▲][GAS~][SUN·][ORE~][CUP~][TIN~][CRN~]   | B1 TR NET 25k +4,100 [+fund][-wd][move][✕ 100]  |
| [WHT▼][SOY≈][CHP≈][NET‖][BOT▲] [OIL/GAS]     | B2 MK ORE 20k  +450  [+fund][-wd][move][✕ 100]  |
| [CUP/TIN] [energy][metals][farm][tech]       | B3 SC tech     −600               [move][✕ 100] |
| capital [10k][20k*][40k]                     | SCOUT  NET halts in 0:58 for 45 s, gap −6%      |
| NET: [Maker 200] [Trend 200]                 | UPCOMING  HALT ORE 0:12                         |
+----------------------------------------------+-------------------------------------------------+
| RIVALS  A 104,900 (3) · C 96,300 (4) · D 99,100 (8)         radio note [_______________]       |
+------------------------------------------------------------------------------------------------+
```

Hiring is two clicks: a market, pair or sector, then a role button, which shows its fee and hires at once at the
selected capital. ✕ recalls in one click. A button whose order would fail is disabled, titled with the error.

## 11. The harness scenario

`apps/harness/src/games/the_desk.ts`, preset `demo`, 8 seats. `--model test` plays the offline desk heads;
otherwise the menu's `fast` model when the server offers it. It is the first module game where a seat acts in
more than one stage: Console's person plays every stage its desk is in.

- **Teams:** the six house options; a team brief, `pace: fast` ("Only pairs and makers; pull everything before a
  halt."); *Console*, whose scripted person takes the desk 5 s into its semi-final, keeps it with `hold_desk`
  every 5 s, and once the looks mean something hires a maker alone on a calm book and a trend agent on the
  clearest mover (keeping any scout the house hired in setup, or hiring one). It then sends five orders that must
  be refused, each with its error: an unaffordable hire (`treasury_short`), an oversized withdraw
  (`insufficient_free`), a recall of an agent it never hired (`unknown_agent`), a maker on a pair
  (`bad_target`) and money for the scout (`scout`). It recalls any agent of its desk that a pending scout report
  will hit, stops holding at 60 s (the house takes the desk back after `console_idle_s`) and takes it again at
  100 s. In the final it plays the same without the mistakes. A person waits out a pause rather than clicking
  into it.
- **The organizer** posts a ruling, and in the semi-final that seats Console (A or B, by the seeded draw), once
  the person has made its mistakes and holds the desk, pauses for 4 s: the clock, every desk's wages and worth and
  the ledger's wages must hold, the desk must stay the person's, and the clock must run again after the resume.
- **Checks, recomputed from the record** (segmented by stage at each `desk.tables`): the `Ledger` parts sum to 4 ×
  `start_treasury` at every `desk.ledger`, with exchange cash and positions netting to zero; every agent's
  positions at the bell replay from its `desk.fills`; every accepted `desk.order` was charged its fee and no
  rejected one was, and the stage's fees equal the ledger's `order_fees`; each agent's wages equal the formula
  from its `desk.agent` frames (`pay_from_ms`, `pay_to_ms`) and the last `desk.wages`; no fill for an agent after
  it is `gone`, only `closing` fills while it closes or moves; each worth in `desk.result` recomputes from
  treasury, cash, positions and marks; `desk.schedule_open` hashes to its commitment (SHA-256 of the salt and the
  canonical value, hashed from the record's text because the seeds are 64-bit) and every `desk.change` is one of
  the opened changes; the top two seats of each semi advance and the final's richest seat is the champion;
  `by: console` orders only while `desk.control` says console, and no house order then; Console's mistakes got
  their errors and its desk changed hands on the script; the pause held; the ruling is in the record; chain and
  feed intact.
- **Stills:** empty desks in setup; the first hire; an `announced` halt; a gap (a `resumed` market); a takeover;
  the pause; a blow-out; a desk left with no agents; results. With `--pov seat` and `--phone` each still is also
  taken of Console's own page and of the spectator page at phone width. The run's `summary.json` carries every desk's worth, wages, fees, hires,
  recalls and moves per stage.

## 12. How the numbers were checked

**Whole games, 20 seeds each** (`cargo run --release -p botshot-games --example desk_games -- <scenario> 20
<preset>`, on the kit's test host with the offline desk heads; a *placing* desk is a scripted console that
puts at most four agents of 24,000 where each market's character suits the role and reacts to public warnings).
*Before* is the code as it stood before this round of tuning; *after* is the code as it is now.

| Check | demo before | demo after | show before | show after |
| --- | --- | --- | --- | --- |
| A desk that hires nothing loses to a placing desk | placing 101,971, ahead in 15/20 | 103,955, ahead in 15/20 | 110,185, 16/20 | 108,645, 17/20 |
| A desk that hires every slot everywhere loses to wages | 94,398, below start in 20/20 | 98,807 (wages 1,080, trading +187), below start in 13/20 | 89,878, 19/20 | 96,245, 16/20 |
| An agent deployed just before a change, left, loses; pulled at the warning, it does not | left 98,840, below start in 17/20; pulled ahead in 17/20 | 98,672, 15/20; 15/20 | 97,567, 16/20; 15/20 | 99,331, 14/20; 13/20 |
| A scout pays when its desk acts on its reports (no scout / ignored / acted on, ahead of no scout) | 102,658 / 102,288 / 102,369, 4/20 | 103,798 / 103,658 / 105,419, **10/20** | 111,572 / 110,808 / 112,403, 8/20 | 111,503 / 111,253 / 111,911, **9/20** |
| House desk heads: mean worth, lowest to highest | 96,526 to 99,059: every one below start | 99,997 to 101,121 | 92,599 to 104,625 | 99,389 to 108,921 |
| Wins over 20 eight-seat brackets | Penny 6, Chaser 4, Quant 4, Steady 3, fast team 2, Swarm 1, Spymaster 0, normal team 0 | Fast team 4, Spymaster 4, Steady 4, Penny 3, Chaser 2, normal team 2, Swarm 1, Quant 0 | Chaser 8, Penny 4, normal team 3, Spymaster 2, Steady 2, Swarm 1, fast team 0, Quant 0 | Chaser 6, Spymaster 4, Penny 3, normal team 3, Quant 2, Steady 1, Swarm 1, fast team 0 |

`demo` after, house desk heads (per stage played; `desk_games houses 20 demo`):

| Desk head | wins | stages | mean worth | min | max | hires | recalls | wages | fees | trading |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Chaser | 2 | 31 | 100,077 | 74,972 | 107,134 | 4.5 | 0.6 | 475 | 324 | +876 |
| Fast team | 4 | 31 | 100,354 | 91,282 | 110,633 | 5.5 | 1.0 | 570 | 433 | +1,357 |
| Penny | 3 | 30 | 100,769 | 93,684 | 106,530 | 3.1 | 0.3 | 359 | 202 | +1,331 |
| Quant | 0 | 27 | 99,997 | 93,372 | 106,565 | 5.6 | 1.1 | 685 | 376 | +1,057 |
| Spymaster | 4 | 33 | 101,121 | 95,117 | 107,034 | 5.7 | 1.0 | 576 | 417 | +2,115 |
| Steady | 4 | 32 | 100,305 | 86,402 | 108,751 | 3.3 | 0.5 | 395 | 245 | +946 |
| Swarm | 1 | 26 | 100,140 | 96,845 | 106,353 | 7.0 | 1.1 | 806 | 496 | +1,443 |
| Normal team | 2 | 30 | 100,339 | 76,503 | 109,980 | 5.4 | 0.8 | 561 | 392 | +1,292 |

What moved the numbers: wages down to 20 / 20 / 30 / 10 and fees to 50 / 25 / 25 / 50 / 25, so a desk that
places a few agents well clears its costs; a deal of four trend, three range and one volatile market; a trend's
`drift_bps` of 2.5 in `demo` and 1.3 in `show`; halts gapping 5% to 12%; makers carrying at most 0.4 of their
capital in stock; and house briefs that keep to one arb, on `OIL/GAS`. In `show` at the old drift of 2 a trend
ran so far over twenty minutes that Chaser won 10 of 20 brackets; at 1.3 it wins 6.

**Still not met: the scout.** Acting on its reports beats having no scout in 10 of 20 `demo` seeds and 9 of 20
`show` seeds, not 14. When it pays it pays well (the mean is 1,600 above no scout in `demo`), but in about a
quarter of the seeds no change touches an agent in the scouted sector, and the scout costs its wage for nothing.
Pre-positioning a trend agent on a reported turn was tried and lost money. The levers left are `public_lead_s`
(a shorter public warning makes the scout's lead worth more) and a free first scout.

**Rehearsals of `demo` on a real model** (`fast`, eight seats: the six house desk heads, a team brief at `pace:
fast` that pulls everything before a halt, and the scripted person at the console). Each bracket took about
545 s and cost $0.053 to $0.068 in house calls: $0.369 and 5.06 million tokens for all six. Worth at the bell, trading, wages and fees, hires and recalls:

| Run | Semi A winner | Semi B winner | Final: worth (trading · wages · fees · hires/recalls) | Console | House calls |
| --- | --- | --- | --- | --- | --- |
| 1 | Steady hand 109,520 | Penny pincher 101,316 | **Penny pincher** 104,179 (+4,477 · 173 · 125 · 2/1); Steady 101,647; Chaser 100,496; Pair Shop 96,394 (9 recalls in its semi) | semi B, 4th, 98,063 | 282 calls, 4 late, 1 invalid, $0.068 |
| 2 | Pair quant 102,271 | Steady hand 100,665 | **Steady hand** 104,952 (+5,640 · 313 · 375 · 6/3); Spymaster 99,522; Chaser 97,936; Pair quant 92,867 (13/11) | semi A, 3rd, 99,659 | 275 calls, $0.067 |
| 3 | Console 108,652 | Penny pincher 99,407 | **Steady hand** 103,089 (+3,661 · 397 · 175 · 3/1); Penny 101,678; Console 98,343; Pair Shop 97,633 (11/10) | won semi A; 3rd in the final | 257 calls, 1 late, $0.058 |
| 4 | Swarm 101,350 | Pair quant 97,107 | **Penny pincher** 107,150 (+7,546 · 296 · 100 · 2/0); Steady 105,076; Swarm 102,732; Pair quant 100,643 | semi A, 3rd, 99,346 | 268 calls, $0.062 |
| 5 | Penny pincher 99,931 | Momentum chaser 104,075 | **Steady hand** 106,419 (+7,039 · 394 · 225 · 4/1); Penny 99,915; Pair quant 98,832 (9/8); Chaser 97,255 | semi A, 4th, 85,557 (a 35,000 trend agent on a market that turned) | 266 calls, 2 late, $0.060 |
| 6 | Steady hand 102,132 | Momentum chaser 103,595 | **Penny pincher** 99,744 (+152 · 133 · 275 · 4/3); Steady 99,405; Console 96,301; Chaser 90,536 | through from semi B (2nd, 97,992); 3rd in the final | 239 calls, $0.053 |

What they show: the console won no bracket, and the restrained desk heads won all six (Steady hand three,
Penny pincher three): on the real model the busier briefs recall and rehire (Pair quant, which pulls its arb at
every warning on its pair, and the pair-trading team brief recall 6 to 11 agents a stage) and those desks finish
last, so churn reads as the mistake it is. Swarm recalled an `OIL` trend agent 7 s before the `GAS` halt its scout
had reported, so the model does use the reports. **Not met on the real model:** only 23 of the 64 house and team
desk-stages ended above their start; a desk that hired nothing would have won 4 of the 18 stages (run 6's final
among them, so the whole bracket) and gone through from 8 of the 12 semi-finals; and Steady hand and Penny
pincher won three in six each, more than two in five. Offline the same
desk heads spread evenly (above), so the gap is in how the model plays them, not the market: the levers are the
briefs of the busy characters (fewer recalls) and `think_s`.

## 13. Open questions for the owner

1. **Public warning.** Every change announced to all `public_lead_s` ahead, scouts `scout_lead_s`? Default: yes.
2. **Catalogue.** Unlimited stock capped per desk (default), or a shared pool desks compete for?
3. **Scout detail.** Full, a gap's direction included? Default: yes.
4. **The bell.** Worth at the mark with positions open, a halted market at its last mark? Default: yes.
5. **Bracket.** At most 8 seats (default); 9 to 16 would add quarter-finals.
6. **A person and the big screen.** Allowed (default): it shows only what the public document gives every desk.
