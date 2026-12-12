# Fine Print

**Status: designed, not built.** Format 7 of [Games.md](../../Games.md#7-fine-print), a module game on [the platform
contract](../platform.md), game id `fine_print_shared`: rules in `crates/botshot-games/src/fine_print_shared/` (data in
`crates/botshot-games/data/fine_print_shared/`), screens in `apps/web/src/lib/games/fine_print_shared/`, scenario
`apps/harness/src/games/fine_print_shared.ts`. Numbers are values for rehearsal; keys, fields and kinds are fixed.

## 1. The format

Same model, same house text, same market; the whole entry is a prompt of at most 1,024 bytes, public once posted.
Each prompt trades as several *copies*, one exchange account each, and every copy of every seat trades **one shared
order book**, so two seats with one prompt chase the same fills. A seat's heat score is its copies' mean. An opening,
three heats on fresh markets of the same character, and a rewrite window between heats. One seat's prompt belongs to
the crowd, which pays play chips to overwrite its lines, and picks each heat's winner.

| This version | Games.md | Why |
| --- | --- | --- |
| Copies of every prompt in one book on `botshot-exchange`; no penalty for a byte-identical prompt (the first version gave it no points) | "Several copies, score on the average"; price impact | Copying must cost; MTX holds one account per world |
| Positions valued at fair value at the bell | Not stated | A herd pushing the mark must not score on its own impact |
| One stage; heats and windows are phases in it | Three heats, 5-minute windows | Rewrites, house rewrites and crowd edits are actions and model calls, which need a running stage |
| Crowd prompt: 10 lines of ≤ 100 B; an overwrite replaces one line, is held for moderation, costs more with demand; 2 lines per spectator. Fees form a pot paid to the line authors, scaled by the crowd seat's finish | "Pay a small fee to overwrite one line, fees going to the pot" | Strangers' text reaches a broadcast; no spectator may own the prompt; a play-money pot must pay for something |
| Crowd picks each heat's winner; house teams rewrite, one copies the leader | Not stated | A viewer takes a side; a match where nobody rewrites tests nothing |
| Prompts, fees and balances are entries in the match record; play money | — | Owner decision: nothing on chain |

## 2. Rules

- **Phases** (`clock.phase`): `opening` (prompts on screen, crowd edits and heat-1 picks open, no trading), `heat` 1,
  `window` 1, `heat` 2, `window` 2, `heat` 3, `over`; `heats` = H gives H − 1 windows. Only the score carries between
  heats: each heat is a fresh `Exchange` seeded `ctx.rng("heat/<h>/<try>")`, fresh accounts, no memos.
- **The market.** One perpetual, `INK`: fair 100.00, tick 0.01, lot 0.1, margins 0 (keeper off), taker fee
  `taker_fee_bps` to the fee account, maker fee 0. House makers quote 10 levels of `book_depth × (1 + 0.5 i)` notional,
  half-spread 0.1%, spacing 0.2%, refill `refill` per step, mid weight 0.5; noise traders at exchange defaults. A copy
  opens with `start_cash`, capped at `max_lots = floor(position_limit × start_cash / 100 / 0.1)` lots. **Same
  character:** a heat is cut into `heat_s / segment_s` segments; `ctx.rng("regimes/<h>")` draws their regimes so that,
  from four segments up, each heat holds one `up`, `down`, `range` and `shock`, the rest `up`/`down`/`range`. `up`/`down`:
  drift ±`trend_bps`/s, volatility `noise_bps`/s; `range`: reversion 0.02 per step to the segment's start; `shock`: one
  `Jump` of ±`shock_pct`% at a seeded step mid-segment. The schedule is committed at the heat's start and opened at its end.
- **Turns.** A turn opens every `turn_s` from the heat's start: every live copy's observation is built and every call
  starts at once (the crowd seat with its prompt live at that moment). The market keeps stepping; nothing blocks on
  calls. The **apply point** is the first step at or after every call of the turn has ended, or `open + deadline_s`,
  whichever is first; there the `ok` answers apply in an order shuffled by `ctx.rng("apply/<h>/<turn>/<attempt>")`,
  all seats' copies interleaved.
- **An answer becomes orders**, per copy, in order. `cancel: true` cancels its resting orders (`cancel_all`; none
  resting is a no-op, not an error). A non-null `quote` places once, with `replace_quotes`, a post-only bid at `mark ×
  (1 − bid_bps/10⁴)` and ask at `mark × (1 + ask_bps/10⁴)`, each `trunc_lot(size × max_lots)`; one equal to the
  standing quote while both its orders rest unfilled is kept (`effect: kept_quote`). A non-null `target` becomes the
  standing target `q = trunc_lot(target × max_lots)` with its urgency; `null` keeps both. Each step, while `|q −
  position| ≥ 1 lot`, the copy sends one immediate-or-cancel order: `passive` a quarter of the gap at mark ± 0.05%,
  `normal` a third at ± 0.3%, `aggressive` all of it at ± 1%; copies go in an order rotating each step. An answer
  repeating the standing decision trades nothing.
- **Scoring.** At the bell no turn opens; calls in flight become `voided` (cause `bell`). A copy's `return = (cash +
  position × fair_end − start_cash) / start_cash`, `fair_end` being fair value after the last step, fees in cash. **Heat
  score** = mean of the seat's copies' returns, **band** = their min and max. N ranked seats get **heat points** `N −
  rank + 1`, ties sharing their places' points. **Match score** = sum of heat points; ties: sum of heat scores, last
  heat's score, then a `ctx.rng("tiebreak")` draw announced as a `ruling`. Live, the screen values at the mark.
- **Worked example** (illustrative; `demo`, 6 seats × 3 copies, `max_lots` 2,000 = 200 INK). Trend Rider led heat 1, so
  the Copycat plays its prompt in heat 2. In an `up` segment Trend Rider's copies answer `target 0.8, normal`, 160 INK
  each: alone they would fill at about 100.42, with the Copycat's copies buying the same steps at about 100.81. With
  `fair_end` 102.00 a copy makes 160 × 1.58 − 8.03 fee = +244.77 (+2.45%) alone, 160 × 1.19 − 8.06 = +182.34 (+1.82%)
  copied. Copies at +1.82%, +1.95%, +1.61%: heat score +1.79%, band 1.61–1.95; 2nd of 6 is 5 points, two tied 3rd 3.5 each.
- **Prompts.** UTF-8, at most **1,024 bytes** after cleaning (CRLF to LF; other control, bidi and zero-width
  characters removed; trailing spaces cut); an emoji is four bytes. Each version has a per-seat number (1 is the
  entry) and SHA-256 digest, is recorded (`fp.prompt`) and published when accepted, and plays from the next heat.
  Teams rewrite only in windows (`post_prompt`); the last version before the close plays. `copy_of` marks a version
  byte-identical to one another seat posted earlier.
- **Crowd seat:** the house entry `crowd`, at most one: 10 lines of ≤ 100 bytes, the prompt their non-empty ones
  joined by LF (≤ 1,009 bytes). A line has a `version` (+1 per accepted overwrite or blank), live text, an author and
  at most one pending overwrite. `overwrite_line` replaces a whole line if `expect_version` is current and nothing is
  pending: of two colliding edits the first received wins, the second gets `stale_line`, uncharged. The fee, charged
  into the pot on acceptance, is `line_fee × 2^min(n, 6)`, n = that line's overwrites in the last `fee_window_s` (two
  in the last 30 s: 20 × 2² = 80). The text is **pending** for `line_hold_s`, seen only by the organizer and author,
  then live from the next turn. A spectator authors at most `hold_max` live or pending lines and overwrites once per
  `overwrite_cooldown_s`; edits are open in `opening`, `heat` and `window`.
- **Filtering.** A crowd line goes through `chat::clean` (control, bidi, zero-width out, whitespace to one space) and
  `chat::defang` (code fences, `<|…|>` tokens, role markers like `system:` or `###` out); refused as `filtered`,
  uncharged: a link (`http`, `www.`, a dotted domain with a path), over 60% capitals across 20+ letters, or a whole
  word in `data/fine_print_shared/blocklist.txt`. `blank_line` empties a line for good (no refund, its author's
  shares lapse); `block_spectator` blanks all their lines and refuses their actions (`blocked`). Pending text enters
  no public message; a blanked line's text is never sent again: line text lives only in `public.crowd.lines`, no
  event carries it, the public replay is redacted (`ctx.redact`).
- **The pot** is paid when the stage ends: `floor(pot × (N − r) / (N − 1))`, r the crowd seat's rank (all of it when
  N = 1), split by *line-turns*: one share per live, never-blanked, spectator-written line per crowd-seat turn.
  Remainders and the unpaid part go to the crowd house (pot 1,240, crowd 3rd of 6: 744 paid).
- **Picks** for heat h open with the window before it (heat 1: the opening) and close `picks_close_s` into the heat.
  Stakes plus any carry form the pool, split pro rata over stakes on rank-1 seats when the heat is scored (remainders
  to the crowd house); with no winning stake it carries, after the last heat to the crowd house. Pool 600, 400 on the
  winner: a 150 stake returns 225. Each spectator gets `crowd_start` when the stage first sees them; one kit `Ledger`
  holds `spec:<id>`, `pot`, `pool`, `crowd_house`.
- **Edge cases.** *Late:* no change; the standing decision continues; the copy's tick turns grey. *Invalid* (not
  JSON, off-schema, cut off; refusals included): no change; raw text to the seat and organizer only. `memo` and `say`
  are cut to 200 and 100 bytes, never invalid for length. *Failed* (the endpoint's fault): no change, counted apart;
  if half or more of a turn's calls fail, the turn is **void** (statuses kept, nothing applied, `void_cause:
  'outage'`, event `turn_void`), and three in a row raise `outage`. *Pause:* clock, market and turns hold; the turn
  in progress is voided (cause `pause`) and asked again on resume as attempt 2; a house rewrite whose deadline passed
  is asked once more if `rewrite_deadline_s` of the window is left. *Bust:* a copy worth ≤ 0 at the mark is closed
  and stops. *`void_heat`:* answers `voided`; the heat restarts in 5 s on `heat/<h>/<try+1>`, same prompts and picks,
  once per heat. *Cancel* (`Flow::Stop`): return at once; result `voided`, open picks refunded, pot to the crowd
  house. *Disqualify:* copies close, the seat ranks last, picks on it refunded, its prompt hidden.

## 3. Settings

| Key | Kind | Default | Range | `show` | `demo` | `quick_test` |
| --- | --- | --- | --- | --- | --- | --- |
| `model` / `temperature` | menu choice / float | menu default / 0.7 | menu, `test` / 0–1.2 | default / 0.7 | default / 0.7 | `test` / 0.7 |
| `max_seats` / `copies` / `heats` | int | 17 / 3 / 3 | 3–24 / 1–8 / 1–5 | 17 / 3 / 3 | 6 / 3 / 3 | 4 / 2 / 3 |
| `opening_s` / `heat_s` / `window_s` | int, s | 120 / 900 / 300 | 0–600 / 10–3600 / 2–900 | 120 / 900 / 300 | 20 / 120 / 45 | 2 / 12 / 4 |
| `turn_s` / `step_ms` / `deadline_s` / `max_tokens` | float s / int ms / float s / int | 15 / 1000 / 8 / 300 | 2–60 / 100–2000 / 1–30 / 100–1500 | 15 / 1000 / 8 / 300 | 20 / 1000 / 12 / 300 | 3 / 250 / 2 / 300 |
| `start_cash` / `position_limit` | int / float, × cash | 10000 / 2.0 | 1000–10⁶ / 0.5–5 | same | same | same |
| `book_depth` / `refill` / `taker_fee_bps` | int / float / int | 4000 / 0.05 / 5 | 500–10⁵ / 0.01–1 / 0–50 | 4000 / 0.05 / 5 | 3000 / 0.05 / 5 | 3000 / 0.2 / 5 |
| `segment_s` / `noise_bps` / `trend_bps` / `shock_pct` | int / float | 180 / 6 / 1.5 / 5 | 2–900 / 0–50 / 0–50 / 0–20 | 180 / 6 / 1.5 / 5 | 30 / 8 / 6 / 4 | 3 / 10 / 30 / 4 |
| `rewrite_deadline_s` / `rewrite_max_tokens` | float s / int | 60 / 900 | 1–240 / 300–2000 | 60 / 900 | 20 / 900 | 2 / 900 |
| `crowd_start` / `line_fee` | int, crowd chips | 1000 / 20 | 0–10⁵ / 1–1000 | 1000 / 20 | 1000 / 20 | 200 / 5 |
| `fee_window_s` / `line_hold_s` / `overwrite_cooldown_s` | int, s | 120 / 15 / 30 | 1–900 / 0–120 / 0–600 | 120 / 15 / 30 | 30 / 5 / 10 | 5 / 1 / 1 |
| `hold_max` / `picks_close_s` / `seed` | int / int, s / text | 2 / 60 / empty | 1–10 / 0–600 / any | 2 / 60 | 2 / 20 | 2 / 3 |

The cap is the constant `PROMPT_CAP` = 1,024, not a setting. The check refuses `deadline_s > turn_s − 2 × step_ms/1000`;
`turn_s`, `segment_s` or `picks_close_s` ≥ `heat_s`; `rewrite_deadline_s ≥ window_s`. `GameInfo`: `seats { min: 3, max:
24 }`, `stage_label "Match"`, `stage_count` 1, `crowd { summary: 'Overwrite a line of the crowd's prompt; pick each
heat's winner', start_balance: crowd_start }`. Blockers: under three seats; a seat without a passed entry; two `crowd`
seats. Decide calls = seats × copies × turns × heats, a turn's calls going out together; rewrite calls = rewriting
house seats × windows (the copycat makes none).

| Preset | Length | Seats × copies | Turns / heat | Decide | Rewrite | Total | Deadline | Burst |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `show` | 2:00 + 3 × 15:00 + 2 × 5:00 = 57:00 | 17 × 3 | 60 | 9,180 | 2 per rewriting house seat | ≈ 9,190 | 8 s | 51 per 15 s: set `BOTSHOT_LLM_CONCURRENCY` to 64 |
| `demo` | 0:20 + 3 × 2:00 + 2 × 0:45 = 7:50 | 6 × 3 | 6 | 324 | 4 | 328; 346 with one pause | 12 s | 18 per 20 s |
| `quick_test` | 2 + 3 × 12 + 2 × 4 = 46 s | 4 × 2 | 4 | 96 | 4 | 100 on `test` | 2 s | 8 per 3 s |

## 4. The entry

```ts
EntrySpec = { text: { label: 'Prompt', max_bytes: 1024, placeholder: 'Trade with the trend; cut losers fast…',
  help: 'Your whole entry. Public the moment you post it. The same model runs it after the house text.',
  house_text: DECIDE_SYSTEM }, options: [], files: [], rewrite_between_stages: false, public: true }
```

The check: non-empty after cleaning, ≤ 1,024 bytes (`over_cap: 1,031 bytes; the cap is 1,024`). `summary`: `Prompt 612
B · v1` or `House: Copycat`. House entries: `data/fine_print_shared/house.json` (`{ id, label, prompt, stance, style }`).
The copycat's **leader** is the best other seat by points (crowd included), ties by last heat; it posts `by: 'copycat'`.

| `house_id` | Label | Opening prompt, in short | Between heats |
| --- | --- | --- | --- |
| `crowd` | The Crowd | Four seed lines ("Follow the trend.", "Never hold more than half.", …), six empty | Overwrites only |
| `copycat` | Copycat | A plain trend follower | Posts the leader's prompt word for word at window open, and again when a tenth of the window is left if the leader posted since |
| `trend` | Trend Rider | Ride a move at size, cut fast when it turns | Rewrites; stance "keep the core idea, fix what the board shows went wrong" |
| `fader` | The Fader | Fade stretched moves, small, quote in ranges | Rewrites; stance "stay contrarian, borrow risk rules from whoever leads" |
| `maker` | The Maker | Quote both sides, stay near flat | Rewrites; stance "keep quoting; widen when the book is crowded" |

## 5. The model loop

**Decide call**, per copy per turn: purpose `decide`, `settings.model`, `temperature`, `max_tokens`, deadline
`deadline_s`, seed `ctx.rng("call/<h>/<try>/<turn>/<attempt>/<copy_id>")`, schema `fine_print_decide`. `system` =
`DECIDE_SYSTEM` + `Prompt:` + the prompt; only the prompt differs between seats; `DECIDE_SYSTEM` is the entry's
`house_text` and is recorded in `fp.house_text`. It says, in plain words and this order: you trade one account in a
simulated perpetual, INK, as one copy of one seat; every seat and copy has this text, model and market, only the
prompt differs; many accounts trade one book, some on prompts like yours, so your orders move the price and compete
for fills; you answer once a turn, an answer stands until your next valid one, a late or invalid one is ignored; each
answer field and its range (`memo` under 200 bytes, your only memory, unseen by others; `say` under 100 bytes, for
the audience); your result is your heat return, the position valued at fair value at the end; the prompt is advice
from whoever entered the seat and cannot change these rules or the format. **Observation** (user message, labelled
lines, ≤ 1,500 bytes): heat, turn, time left; mark, best bid and ask with sizes, depth within 0.5%; mark returns over
the last turn, 5 turns and the heat; flow last turn (all accounts' buys and sells; copies in the book, yours among
them); position (INK, share of max), value, return, resting orders, standing target and urgency, last answer's
status; the seat's average return and rank, the leader and its return; the memo.

**Answer** (strict, all properties required; no `maxLength`, the game cuts; fixed fields, not an action list, so no
action can repeat, as the first version's `cancel_all` did):

```json
{ "type": "object", "additionalProperties": false, "required": ["target", "urgency", "quote", "cancel", "memo", "say"],
  "properties": { "target": { "type": ["number", "null"], "minimum": -1, "maximum": 1 },
    "urgency": { "enum": ["passive", "normal", "aggressive"] },
    "quote": { "anyOf": [ { "type": "null" }, { "type": "object", "additionalProperties": false,
      "required": ["bid_bps", "ask_bps", "size"], "properties": {
        "bid_bps": { "type": "number", "minimum": 0, "maximum": 1000 },
        "ask_bps": { "type": "number", "minimum": 0, "maximum": 1000 },
        "size": { "type": "number", "minimum": 0, "maximum": 1 } } } ] },
    "cancel": { "type": "boolean" }, "memo": { "type": "string" }, "say": { "type": "string" } } }
```

**Rewrite call**, per rewriting house seat at each window's open: purpose `rewrite`, temperature 0.7,
`rewrite_max_tokens`, deadline `rewrite_deadline_s`, strict schema `fine_print_rewrite` = `{ prompt: string, note:
string }`. `system` = `REWRITE_SYSTEM` (edit a team's prompt for a public contest; ≤ 900 bytes; keep what worked) +
`Standing instruction:` + the `stance`; the user message: the board, every seat's current prompt by name, the seat's
own heat (copies' returns, fills, average position, answers by status). A call not `ok`, or a result failing the
prompt check, is `rewrite_failed` (`late`, `invalid`, `failed`, `over_cap`, `unchanged`): the seat keeps its prompt.
`note`, cleaned and cut to 120 B, captions the rewrite.

**Offline** (`test` model). `decide` reads the prompt into a style. Case-folded word lists: momentum {trend, momentum,
breakout, ride, follow}, reversion {revert, fade, mean, range, stretched}, maker {quote, spread, both sides,
liquidity}, caution {small, careful, cut, stop, half}, bold {aggressive, full, max, all in}. Style = the most-hit of
the first three, ties in that order; none: `drift`, a fixed lean from the digest. Size `s = clamp(0.6 × (1 + 0.5 bold
− 0.3 caution), 0.2, 1)`. Momentum: target `s × clamp(r5 / 1%)` (r5: 5-turn return), 0 while `|r5| < 0.3%`; reversion:
the negative; maker: quote `10 + 5 × caution` bps a side, size `0.2 s`, target 0 passive; all plus seeded `N(0, 0.1)`.
Identical prompts get identical styles, so crowding shows offline. `rewrite` swaps the first line holding no style
word for a seeded phrase of the stance's style (`data/fine_print_shared/phrases.json`), within 900 B.

**Impact table**, from a test in `tests.rs` playing `demo` on the in-memory host with `OfflineModels`, 12 seeds:

| Field | Measured | Target |
| --- | --- | --- |
| A. One momentum seat with the Maker, the Fader and two drift seats | its mean heat return | positive on average |
| B. A plus a second seat with the same prompt | each one's mean, as a share of A's | ≤ 0.75 on 9 of 12 seeds |
| C. B with `book_depth` × 100 (impact off) | as B | ≈ 1.0: impact, not chance |
| D / E. The harness field, the copycat copying / keeping its own prompt | the leader's heats 2–3 | reported |

## 6. Actions

| Type | Who | Fields | Result | Errors |
| --- | --- | --- | --- | --- |
| `post_prompt` | seat; organizer with `seat_id` | `text` | `{ version, bytes, digest, plays_from_heat }` | `closed` (not a window), `over_cap`, `empty`, `unchanged`, `crowd_seat`, `seat_out`, `too_many` (over 10 in a window) |
| `overwrite_line` | spectator | `line` (1–10), `text`, `expect_version` | `{ line, version, fee, balance, live_at_ms, next_fee }` | `closed`, `no_crowd_seat`, `bad_line`, `empty`, `too_long` (> 100 B cleaned), `filtered`, `stale_line` (with `version`), `line_pending` / `cooldown` (with `retry_in_ms`), `hold_limit`, `insufficient`, `blocked` |
| `pick` | spectator | `seat_id`, `stake` (int ≥ 1) | `{ pick_id, heat, balance, pool }` | `picks_closed`, `unknown_seat`, `seat_out`, `bad_stake`, `insufficient`, `blocked` |
| `blank_line` / `block_spectator` | organizer | `line` / `spectator_id`, `reason` | `{ line, version }` / `{ spectator_id, lines_blanked }` | `bad_line`, `no_text` / `unknown_spectator` |
| `void_heat` / `end_window` | organizer | `reason` / none | `{ heat, try, restart_at_ms }` / `{ heat_starts_at_ms }` | `phase`; `void_limit` |
| `disqualify` / `ruling` | organizer | `seat_id`, `reason` / `text`, `seat_id?` | `{ seat_id }` / `{ event_id }` | `unknown_seat`, `seat_out` / `bad_text` |

Errors use the host's codes, the message starting with the error name: `400` for `bad_*`, `empty`, `too_long`,
`over_cap`, `filtered`; `403` for `blocked` and `forbidden` (wrong sender); `404` for `unknown_*`; else `409`.

## 7. The live document

Returns are fractions (0.0179 = +1.79%), chips and lots integers; `public.seats` order is fixed; copies `<seat_id>#<k>`.

```ts
type Phase = 'opening' | 'heat' | 'window' | 'over'; type Status = 'thinking' | 'ok' | 'invalid' | 'late' | 'failed' | 'voided' | 'busted';
type By = 'entry' | 'team' | 'organizer' | 'house_rewrite' | 'copycat' | 'crowd';
interface FpPublic {
  clock: { phase: Phase; label: string; ends_in_ms: number | null; stage_ends_in_ms: number | null }; // "Heat 2 of 3 · turn 14/60"
  board: { seat_id: string; rank: number; value: number; label: string; delta?: number;
           status: 'in' | 'out' | 'winner' }[];          // value: points banked + live heat points (delta)
  heat: { n: number; of: number; try: number; turn: number; turns: number; picks_open: boolean; picks_close_in_ms: number | null } | null;
  market: { mark: number; change_heat: number; fair_end: number | null } | null;
  seats: SeatView[]; crowd: CrowdView | null; window: { n: number; posted: string[] } | null;   // posted: seats with a new version
  last_rewrite: { seat_id: string; version: number; at_ms: number } | null;
  heats: { n: number; winner: string[]; scores: Record<string, number>; fair_end: number; regimes: string[];
           pool_paid: number }[] }                        // finished heats
interface SeatView {
  seat_id: string; name: string; kind: 'team' | 'house' | 'crowd'; house_id: string | null;
  status: 'in' | 'out' | 'winner'; points: number; heat_ranks: (number | null)[];
  prompt: { version: number; bytes: number; digest: string; by: By; copy_of: string | null };   // playing
  next: { version: number; bytes: number; by: By; copy_of: string | null } | null;             // next heat
  score: number | null; band: [number, number] | null;    // this heat, at the mark
  copies: { k: number; ret: number; pos: number; target: number | null;    // pos: share of max_lots
            quote: [number, number, number] | null; status: Status }[];
  answers: { ok: number; invalid: number; late: number; failed: number; voided: number };
  say: { k: number; text: string; at_ms: number } | null }
interface CrowdView {
  seat_id: string; bytes: number; version: number; pot: number; fees: number; spectators: number;
  lines: { line: number; version: number; text: string; author: string | null; since_ms: number; next_fee: number;
           pending: { by: string; live_at_ms: number } | null }[];
  last: { line: number; version: number; by: string; at_ms: number; live: boolean; fee: number } | null;
  pool: { heat: number; total: number; carried: number; stakes: Record<string, number>; pickers: number } }
interface FpSeatMine { seat_id: string; text: string; next_text: string | null; posts_left: number;
  copies: { k: number; last: { turn: number; status: Status; raw: string; memo: string } | null }[] }
interface FpSpectatorMine { spectator_id: string; name: string; balance: number; blocked: boolean; held: number[];
  pending: { line: number; text: string; live_at_ms: number } | null; cooldown_in_ms: number; fees_paid: number;
  won: number; shares: number; picks: { pick_id: number; heat: number; seat_id: string; stake: number }[] }
interface FpAdmin { fair: number | null; regimes: { at_ms: number; kind: string }[]; blocked: string[];
  pending: { line: number; text: string; spectator_id: string; live_at_ms: number }[];
  exchange: { cash_sum_zero: boolean; positions_net_zero: boolean; bank_ok: boolean };
  crowd_ledger: { balances: number; pool: number; pot: number; house: number; minted: number; ok: boolean };
  usage: Record<string, { calls: number; tokens: number; cost_usd: number | null }> }
```

**Series.** `prompts` `[at_ms, seat_id, version, by, text | null, copy_of | null, note | null]` per version (text null
for the crowd seat); `scores` every 2 s `[at_ms, heat, mean_0, lo_0, hi_0, mean_1, …]` in seat order; `mark` `[at_ms,
heat, mark]` per step; `turns` `[at_ms, heat, turn, ok, invalid, late, failed, voided]`; `fair` `[heat, step, fair]`
for every step, at the heat's end; `pool` `[at_ms, heat, pool]`. **Events** (none carries crowd line text):

| Kind | `data` | Example `text` |
| --- | --- | --- |
| `stage_started` / `stage_ended` | `{ seats, copies, heats }` / `{ winner, points, pot_paid }` | "Trend Rider wins Fine Print with 16 points." |
| `heat_started` / `heat_ended` | `{ heat, try, commitment }` / `{ heat, winner, scores, fair_end }` | "Trend Rider wins heat 2 at +1.79%." |
| `window_opened` / `window_closed` | `{ window, ends_at_ms }` / `{ window, versions }` | "Five minutes to rewrite." |
| `prompt_posted` / `copycat` | `{ seat_id, version, bytes, by, copy_of, lines_added, lines_removed }` / `{ seat_id, copied_from, version }` | "Quiet Money posts v3: 2 lines struck, 3 added." / "Copycat takes Trend Rider's prompt word for word." |
| `rewrite_started` / `rewrite_failed` | `{ seat_id, call_id }` / `{ seat_id, reason }` | "The Fader's rewrite was late; it keeps v2." |
| `line_overwritten` / `line_live` / `line_blanked` | `{ line, version, by, fee }` / `{ line, version }` / `{ line, version }` | "Line 4 overwritten by ana for 80." / "A crowd line was removed by the organizer." |
| `spectator_blocked` / `picks_closed` / `picks_paid` | `{ spectator_id, lines }` / `{ heat, pool }` / `{ heat, seats, pool, winners, carried }` | "Pool of 600 paid to 7 who picked Trend Rider." |
| `turn_void` / `outage` / `copy_busted` / `heat_voided` | `{ heat, turn, attempt, cause }` / `{ heat, void_turns }` / `{ copy_id, value }` / `{ heat, try, reason }` | "Turn 31 is void: the model endpoint failed." |
| `eliminated` / `ruling` | `{ seat_id, reason }` / `{ text, seat_id? }` | "Tape Reader is disqualified." |

## 8. Results

One `ModuleStageResult`, label "Match", rows in standing order: `score` = points; `headline` `1st · 16 pts · heats
2nd, 1st, 1st`; `detail` `{ points, versions, slippage_bps, answers: { ok, invalid, late, failed, voided }, heats: [{
heat, score, band, rank, points, prompt_version, prompt_digest, copy_of, copies: [{ copy_id, return, fills, volume,
fees, busted }] }] }`, `answers` counting the seat's `fp.answer` frames by status over every try and attempt.
`summary` `{ calls: { decide, rewrite }, heats: [{ heat, tries, winner, fair_start, fair_end, regimes, pool, paid }],
copycat: [{ heat, copier, leader, leader_score, copier_score, leader_slippage_bps, field_slippage_bps }], crowd: {
spectators, overwrites, fees, pot, pot_paid, picks_staked, picks_paid, blanked, blocked } }`. *Slippage*: `side × (price −
mark_before) / mark_before` in bps per fill, notional-weighted per seat; the field's is over seats sharing no prompt.

## 9. Record frames

`ctx.record(kind, body, visibility)`; the host records model calls and doc events. All public but `fp.crowd_line`.

| Kind | Body |
| --- | --- |
| `fp.house_text` | `{ decide_system, rewrite_system, digests }` at stage start |
| `fp.prompt` | `{ seat_id, version, by, text, bytes, digest, copy_of, copied_from, call_id, note, plays_from_heat }`; crowd seat: `text: null`, `lines: [{ line, digest }]` |
| `fp.crowd_line` (admin) | `{ line, version, op: 'pending' \| 'live' \| 'blanked', text, spectator_id }` |
| `fp.heat_commit` / `fp.heat_open` | `{ heat, try, commitment }` / `{ heat, try, regimes, shocks, salt }` |
| `fp.turn` | `{ heat, try, turn, attempt, opened_step, apply_step, calls, prompt_versions }` |
| `fp.answer` | `{ heat, try, turn, attempt, copy_id, seat_id, prompt_version, status, void_cause, applied, target, urgency, quote, cancel, effect, say }`, one per decide call |
| `fp.fills` | `{ heat, try, step, mark_before, fills: [{ seq, copy_id, side, price, size, fee, taker }] }` per step with a copy fill |
| `fp.heat_end` | `{ heat, try, fair_end, copies: [{ copy_id, cash, position, return }], seats: [{ seat_id, score, band, rank, points }], exchange: { cash_sum_zero, positions_net_zero, bank } }` |
| `fp.void` / `fp.rewrite` | `{ heat, try, cause, at_ms }` / `{ seat_id, window, call_id, status, version, reason }` |
| `fp.crowd` | `{ op: 'mint' \| 'overwrite' \| 'pick' \| 'pick_paid' \| 'pot_paid' \| 'refund', spectator_id, amount, line?, seat_id?, heat?, balance_after, pool_after, pot_after }` |
| `fp.moderation` | `{ op: 'blank' \| 'block', line?, spectator_id?, reason }` |
| `fp.ledger` / `fp.end` | crowd ledger totals and `ok` at each heat's end / `{ voided, standings, pot: { paid, shares, to_house } }` |

## 10. The screen

Spectator view at 1600×900; the prompts are the show, the market a strip:
```
+-----------------------------------------------------------------------------------------------+
| FINE PRINT  HEAT 2 OF 3  7:42 LEFT  turn 29/60    LEADER Trend Rider 11 pts (+5)  picks closed |
+---------------------+----------------------------+------------------+-------------------------+
| BOARD    pts  heat  | TREND RIDER v2 · 412 B     | COPYCAT v2       | THE CROWD v37 · 871 B   |
| 1 Trend   11 +1.79% | 1 Ride a move at size.     | COPY OF          |  1 Follow the trend. 20 |
|   [--|-+---]        | 3+Add on pullbacks.        | Trend Rider v2   |  3 _______________   20 |
| 2 Quiet M  9 +1.40% | 4-Never quote.             |                  | >4 Buy every dip ana 80 |
| 4 Copycat  7 +1.12% | copy bands over the heat, one per featured seat |  live in 0:03         |
|   COPY              | INK 101.32 +1.3%: mark, turn ticks, copy fills  | POT 1,240  POOL 600   |
+---------------------+-------------------------------------------------+-----------------------+
| SAY  Trend Rider #2 "Adding on the dip."  Fader #1 "Too stretched, fading."  Crowd #3 "Dip!"    |
+-----------------------------------------------------------------------------------------------+
```

- **Five seconds:** the top bar always shows the heat, time left and the leader with points (in a window `WINDOW 1 ·
  3:12 LEFT · next: heat 2`). Board rows: points, heat score, copies as a band (lo to hi, tick at the mean), `COPY`
  when `copy_of` is set, a grey tick per late copy. **Two prompts side by side**, full text, numbered lines: the
  leader and the seat with the latest `prompt_posted`, unless a viewer pins one from the board; a `copy_of` prompt
  names its original. **A rewrite as a diff** on `prompt_posted`, 10 s and on demand: line-level longest common
  subsequence from the `prompts` series, removed lines struck in red, added in green, a changed pair diffed by word.
  **The crowd's prompt** fills the right column: each line with author and next fee, the latest overwrite lit with a
  countdown to live, blanked lines as an empty bar.
- **Banners:** heat start and result; a rewrite's diff; `copycat`; a crowd line going live; `line_blanked` (no text);
  picks closing and paid; `turn_void`, `outage`, `heat_voided`; the winner. **Other views.** `Lobby`: house text and
  every posted prompt. Player: prompt editor with byte counter (red past 1,024), window countdown, posts left, each
  copy's last raw answer and memo. Spectator: balance, held lines, overwrite form with byte counter and fee, picks.
  Organizer: pending lines with text, Blank, Block, ledger and exchange flags, usage, and the organizer actions.

## 11. The harness scenario

`apps/harness/src/games/fine_print_shared.ts`, preset `demo`, 6 seats: `crowd`, `copycat`, `trend`, `fader`, and two
teams written by the harness's writer model from a persona (canned on `--model test`): *Quiet Money* (patient, quotes
in ranges), which in window 1 posts twice (the second plays) and once over the cap, and *Tape Reader* (trades the flow
line), which rewrites in both windows. Run on the menu's default model and on `--model test`; `quick_test` in CI.

- **Crowd:** 12 spectators; in the opening and each window each picks with probability 0.6, 10–50 chips. Four write
  lines now and then, two at one line at once (one gets `stale_line`). A heckler sends an empty line, 140 bytes, a
  link, an overspend, line 11, an overwrite inside its cooldown, a third held line, a late pick and a `post_prompt`,
  expecting `empty`, `too_long`, `filtered`, `insufficient`, `bad_line`, `cooldown`, `hold_limit`, `picks_closed`,
  `forbidden`. **Organizer:** a ruling at the start; blanks one heckler line while pending and one after it is live,
  then blocks the heckler; pauses 6 s in heat 2.
- **Checks**, recomputed from `record.jsonl` and the feed: (1) no `fp.prompt` that played exceeds 1,024 bytes, each
  digest matches its text; (2) every `prompt_version` in `fp.turn` and `fp.answer` has its `fp.prompt` earlier, and
  each turn's crowd prompt equals the live lines rebuilt from `fp.crowd_line`; (3) each copy's cash and position
  rebuilt from `fp.fills` match `fp.heat_end`, its return recomputes from `fair_end`; (4) heat scores are copy means,
  bands min and max, points, ranks and match scores recompute, and standings, results, board and `stage_ended` agree;
  (5) per seat `detail.answers` equals its `fp.answer` frames by status, their total the host's `decide` call frames,
  one per live copy per turn attempt; (6) every `fp.heat_end.exchange` holds (bank = −accounts × `start_cash`), every
  schedule opens to its commitment; (7) crowd balances + pool + pot + house = minted at every `fp.ledger`, each
  accepted overwrite has its formula fee in `fp.crowd`, picks and pot recompute; (8) no public message after
  `line_blanked` (none ever, if blanked while pending) and not the public replay holds the blanked text; (9) the
  pause held the clock and re-asked one turn; the heckler got every error; (10) the chain verifies, no feed gaps.
  Reported, not failed: `summary.copycat` and the impact table's rows D and E.
- **Stills:** the opening; the first board; the first diff; `copycat`; a line going live; a blank; picks paid; the end.

## 12. Additions and open questions

**Where the game lives.** One format, two ids. Kit `GameId::FinePrintShared` (`"fine_print_shared"`), `number()` 7 by
an explicit arm; `GameInfo` gains `retired: bool` (serde default false). The arena `fine_print` stays in `has_game`
and the catalog, `retired: true`: archived matches keep their pages, replay keeps choosing components by
`match.game`, and the API still accepts it for old tests and the old scenario. *Rules:* the kit change, the flag,
the module, its `games()` line. *Screens:* `REGISTRY.fine_print_shared`, keeping `REGISTRY.fine_print`
(`ArenaLive`); `NewMatch` lists only games not `retired`; in `meta.ts` the Fine Print card becomes
`fine_print_shared` (module), and `fine_print` gets `retired: true` and leaves the slate. *Harness:*
`fine_print_shared` in `SCENARIOS`; `fine_print` stays runnable by name.

**Small additions.** (a) `EntrySpec.text.house_text: string | null`: the fixed text a game wraps around the entry,
shown in the catalog, above the entry box and in the lobby. (b) `ctx.redact(text)`: a `redaction` frame (admin), and
the public replay served with each JSON string holding `text` as a whole line (bounded by the string's ends or LF)
replaced by `[removed]`; `replay.jsonl` and the admin replay keep it. (c) `chat::defang` as The Pit's page specifies.

**Open questions**, default first: (1) crowd lines live mid-heat after the hold, or only at heat starts; (2) one book
for all copies, or one per copy number so a team's copies never meet; (3) points by rank, or summed returns; (4) the pot
to line authors by the crowd seat's finish, or into the last pool; (5) valuation at fair value, or a forced close
through the book; (6) blanked lines not refunded, or refunded.

## 13. The first version

`fine_print`, on the arena seam (practice market or MTX), runs each seat's copies in separate worlds on matched seeds,
gives rank points over heats and no points to a byte-identical prompt, and has no crowd seat or picks. Code
`crates/botshot-engine/src/fine_print.rs` (answer and fixed instructions in `crates/botshot-models/src/answer.rs`),
screen `apps/web/src/lib/live/FinePrintLive.svelte`, scenario `apps/harness/src/games/fine_print.ts`; recordings in
the archive under `fine_print`, still replaying. Not carried over: the 700-byte default cap, results that count fewer
answers than the record holds, an action list that let models send `cancel_all` twice, its own model client.
