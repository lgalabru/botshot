# botshot harness

Runs a whole match of one game end to end with nobody present: it starts a server, seats simulated
teams with entries written by a language model, joins a simulated crowd, plays the live roles,
drives the organizer's actions, records the spectator page as video, checks the result and
writes everything to `runs/`. The contract it drives is [docs/platform.md](../../docs/platform.md),
section 13, and [docs/api.md](../../docs/api.md).

## Running it

```sh
cd apps/harness && bun install
bun run harness list                       # the games with a scenario
bun run harness stop_hunt                  # the demo preset: 3 to 5 minutes, recorded
bun run harness fine_print --preset quick_test --no-video
bun run harness index                      # rebuild runs/index.html
```

| Option | What it does |
| --- | --- |
| `--preset <id>` | `demo` (the default: the whole format in a few minutes) or one of the game's presets, such as `quick_test` |
| `--model <id>` | The model the game's agents trade with, where the game has one (`test`, `configured`, or a menu id) |
| `--seats N`, `--crowd N` | How many simulated teams and spectators. Spectators each hold a feed connection that keeps no history, so hundreds are fine |
| `--no-video` | No browser: faster, and the browser check is skipped |
| `--pov seat\|admin` | Also record one player's page or the organizer's console as `video-pov.webm`; every still is also taken of it, the whole page (`NN-name-seat.png`, `NN-name-admin.png`). The seat's page reads as hidden, so it watches without keeping a desk with heartbeats: the seat's puppet plays the person |
| `--phone` | Every still is also taken of the spectator page at phone width (`NN-name-phone.png`) |
| `--seed N` | Personas, crowd timing and crowd choices come from this seed, so a run can be repeated |
| `--server <url>` | Attach to a running server instead of starting one; the organizer key comes from `BOTSHOT_ADMIN_KEY` |
| `--keep` | Keep the started server's data directory in the run folder (`server-data/`) |

| Environment | |
| --- | --- |
| `BOTSHOT_SERVER_BIN` | The server binary. Defaults to `target/release/botshot-server` in the repository |
| `BOTSHOT_WEB_DIR` | The built web app. Defaults to `apps/web/build`; without it the video shows the server's status page |
| `BOTSHOT_LLM_URL`, `BOTSHOT_LLM_API_KEY` | An OpenAI-compatible endpoint for writing briefs. Without it every team uses its persona's canned text |
| `HARNESS_WRITER_MODEL` | The model that writes briefs. `deepseek/deepseek-v4-flash` unless set |
| `BOTSHOT_LLM_MODEL`, `BOTSHOT_LLM_MENU` | Passed to the started server with the two above, so it offers its `configured` model (or its menu) to the game |

To use a model locally, load the variables in the same command:
`set -a; . ~/.config/botshot/llm.env; set +a; bun run harness fine_print`. The key is sent only in
the `Authorization` header, is passed to the server through its environment, and is scrubbed from
every log line; it never reaches a file. The endpoint's URL and host are scrubbed the same way.
Fine Print on a real model: `BOTSHOT_LLM_MODEL=deepseek/deepseek-v4-flash@none bun run harness
fine_print --model configured` (in the same command as the variables). Without `@none` a model
that reasons by default spends the 256-token output limit thinking and answers nothing.

The started server gets a free port, a fresh data directory in the run folder and a random
organizer key, and is stopped at the end (also on Ctrl-C).

Chromium needs a font to fall back to and crashes without one. The harness and the web app's
Playwright tests share one answer, `apps/web/e2e/fonts.ts`: both packages depend on
`dejavu-fonts-ttf`, and Chromium is pointed at a fontconfig file that knows only DejaVu, so
recording works on machines with no system fonts and looks the same everywhere. Set
`FONTCONFIG_FILE` to use your own.

## What a run does

1. Starts or attaches to the server, reads `/api/status` and `/api/catalog`.
2. Creates the match with the scenario's settings and the tag `harness`, opens registration.
3. Connects the public feed (kept in full), the organizer's feed and one feed per seat.
4. The scenario seats its teams and writes their entries (`setup`).
5. Joins the crowd. In a game with a crowd (`GameInfo.crowd`) each spectator joins it and acts on
   a jittered, seeded timer; otherwise spectators only watch.
6. Opens `/watch/<match>?broadcast=1` in headless Chromium at 1600×900 with video.
7. Locks and starts each stage, starts the puppets with the first stage, waits for the stage to
   end, runs the scenario's `between` in the intermission (rewrites), and repeats.
8. Keeps the final results on screen for five seconds, closes the video, downloads the record and
   the replay, checks, writes the artefacts, uploads video, poster and summary to the match when
   the server has the media routes, stops the server and rebuilds the gallery.

## Artefacts

`runs/<game_id>/<YYYYMMDD-HHMMSS>/` at the repository root (UTC; `runs/` is git-ignored):

| File | What |
| --- | --- |
| `summary.json` | Game, preset, options, settings, seats with persona and every entry text, standings, per-stage results, model usage (the writer's calls, tokens and cost; the match's model calls, tokens, cost, outcomes and latency from the record's `model_call` frames), crowd numbers, every feed's message count and gaps, every check, durations, the server's revision and binary hash |
| `video.webm`, `video-pov.webm` | The spectator page (and the `--pov` page), start to finish |
| `poster.png` | The spectator page in the middle of the middle stage |
| `shots/*.png` | Stills at the moments the scenario marks, numbered in order; `<view>-<name>.png` for a scenario's other pages (a player's phone, the organizer's console), each also shot at the end as `<view>-final.png` |
| `record.jsonl` | The match record as the server serves it |
| `replay.jsonl` | The public replay, when the server has the route |
| `feed-public.jsonl` | Every public feed message, with milliseconds since connecting |
| `server.log`, `harness.log` | Both logs, with secrets scrubbed |

`runs/index.html` lists every run by game, newest first, with its poster, headline, pass or fail,
duration, tokens and an inline video player. It is static, needs no network and links relatively.

## Checks

A failed check fails the run (exit code 1); artefacts are written either way. A `skip` is only
for something the server under test does not have yet.

| Check | Passes when |
| --- | --- |
| `finished` | The match reaches `finished` |
| `winner` | Standings exist and someone is rank 1 |
| `record_chain` | The downloaded record verifies frame by frame (numbering, `prev` links, `body_digest = SHA-256(salt ‖ body)`, `hash = SHA-256(prev ‖ header ‖ body_digest)`; `src/record.ts` re-implements `botshot_record::verify`) and ends at or after the match's `record_head` |
| `feed_seq` | No connection at any tier (public, organizer, every seat, every spectator, every puppet) saw a `seq` gap or repeat |
| `browser` | No console error, page error, failed request or 4xx/5xx response on the recorded page(s) |
| `replay` | The replay's header count matches its lines, and every public feed message the harness received is in it, in order, compared by content (`seq` is numbered per connection; snapshots are per connection and left out). Skipped when the server has no replay route |
| `run` | Nothing threw: a refused lock, a stage that overran its timeout, a server that would not start |

Each scenario adds its own (Fine Print: every heat ranks every team, rewrites are what played,
baselines stay unranked, decisions were accepted; Stop Hunt: the bracket's size, every pairing
decided, the champion is rank 1, all but one eliminated; Burn Rate: the ledger sums to the start
at every level change, at the end and in every organizer document, and matches the record's own
charges; every reservation and charge recomputes from its bytes or tokens and the price in force;
orders come only from a seat's earlier answered call and stop at its elimination; at least one
elimination, in order; the same winner everywhere; the Miser never calls; the news schedule opens
to its commitment; a pause holds the clock and charges nothing; Table Stakes: every opened deal
hashes to its commitment; stacks recomputed from the fill events and the opened numbers match every
settlement, sum with the house to seats × the starting stack after every hand, never go below zero
and agree with every organizer document; every settlement sums to zero before fees; every forced
quote's worst case, recomputed from its prices, the seat's number and its stack, fits the stack,
and every blind quoted or the record says why not; every accepted order's worst case is within
its cap, recomputed from the stack, fees, risk share and sum range; every bluff flag matches the
opened number; the bust pool, replayed from the crowd's frames, pays each pool split by the stakes
on the seats that bust; crowd balances, pool and crowd house equal the crowd's total in every
organizer document; at least one bust and one blind rise; one winner in the end event, results,
standings and board; a pause during trading holds the clock, writes nothing, and the round is
dropped and asked again; a heckler's deliberate mistakes get the errors it expects; The Pit: every deal opens to its
commitment, sealed before the round's first call and offer, and its plan completes every target
with the set number of partners while no seat's spares alone cover a rival's missing; bags replayed
from the opened deal through every settlement match each `bags_after`, never go negative, never move
a banked unit and keep the dealt supply; every settlement comes from an offer of an earlier beat by
its maker, open when taken, with a settled acceptance by a seat it was open to, on the offer's own
sides, and no offer settles twice; every crowd line was charged first at the formula's price, and
balances and the pot replay from the frames, never below zero, with balances, pot and house equal to
the spectators times the starting chips at every check frame and in every organizer document; every
claim's flag recomputes from the replayed bag; points, results, standings and the final board
recompute from the replayed bags; every seat in and not idle is called once a beat (twice in a beat
a pause voided), counted from the observations the model was sent; every round has a taken offer, a
bluff, a seat done and a winner (a warning when one house seat wins every round); a pause during a
beat's calls holds the clock and everything on screen, writes nothing, posts nothing from the voided
calls and applies only each seat's last answer; the heckler's mistakes get the errors it expects;
every room line in an observation is a seat's or the crowd's, never the host's, and none opens with
a role marker, with the offers order-like lines named and who took them; on a real model the team
never takes an offer an order named against its own interest; Earnings Call:
seats, crowd, house and pot equal every credit issued at every ledger check, with seats and crowd
recomputed from each settlement, bankrolls carried call to call and every organizer document
balanced; no analyst prompt holds an answer before the record released it to that seat or the
field, judged by record order and the prompt's own clock, and every answer reached the field the
embargo after its release in show time; every released answer is the draft its last referee check
passed, or the exact refusal; every opened situation hashes to its commitment (numbers kept as the
server wrote them) and settles at its V; every slot went to the top sealed bid, paid exactly, or
to the house; no account below zero; a pause in the middle of a call's questions holds the clock,
the time left and every embargo, releases and trades nothing and writes no game frame; a skipped
slot is neither auctioned nor answered; a heckler's eleven mistakes get the errors it expects;
and, as a warning only, after a real-model match the menu's largest model audits every released
answer against the opened situation and the run reports what it flags; The Squeeze:
every rung's bytes and digest are the file uploaded or checked in, a missing rung falls back to the
next smaller one, and every swap's digests are what played; every ring score recomputes from its
equities and the multiplier; every drop is inside its window, at most one a seat a ring, and the
captain's live drops are on the record at the step it asked for; every cut matches the table and
the tie order, and a cut seat stops trading; the exchange and crowd ledgers balance in every check
frame and organizer document; the crowd pool, replayed from its frames, pays and carries as the
record says; one winner; no call late, invalid or failed; the over-cap and non-model uploads are
refused and the fixed ladder passes; a pause in a ring holds the clock and writes no game frame; a
heckler's deliberate mistakes get the errors it expects; the ruling is shown; and a second match
with the same seed, entries, hand drops and bets writes the same ring, cut, action and fill frames,
the same standings and the same payouts; Last Call:
stacks, pool and carry sum to what was minted after every hand, recomputed from the seats,
stakes, payouts and voids in the record and matched against the game's own ledger frames; every
payout is the pool rule (floors, then remainders by largest fraction, larger stake, pid) on its
hand's closing stakes and opened answer, a pool nobody called rolls over and the last hand gives it
back; every hand opens to its commitment and equals the bank hand of its id, the deck opens to its
commitment over the bank file's digest and nothing repeats, and every deal showed the bank's
chart; sealed stakes: no public document in deal or betting, in the replay or on any simulated
spectator's feed, shows a pool, an answer or an agent's stake, each spectator's own part shows only
a stake it sent, and every accepted stake precedes its close; nobody out stakes or is dealt in
again; every stake within its limits (the stack for people, the risk share for agents and a
quarter in the opening third) and every dead stake exactly the floor; a bust, a blind rise and one
winner everywhere, with the largest recomputed stack; a second short match of two survivors and a
crowd that all stakes one way rolls a pool over and carries it into the next hand's payout; a
pause in hand 3's betting holds the clock and the time left, writes no game frame, and the stakes
made before it stand; a heckler's sixteen bad actions each get the error expected; sixty sit
before hand 1, ten during it and three are refused once seating has closed; every hand dealt one
hand's length of show clock after the last; the agents' calls answered; The Desk: every ledger frame's
treasuries, agents, wages and order fees sum to four starting treasuries, with exchange cash and
positions netting to zero; every agent's positions at the bell replay from its fills; every accepted
order paid its fee and every refused one nothing, summing to the ledger's order fees; every agent's
wages recompute from its own hire and leave frames; no fill after an agent is gone and only closing
fills while it closes or moves; every worth at the bell recomputes from treasury, cash, positions and
marks; every schedule opens to its commitment, hashed from the record's text, and every landed
change is in it; the top two seats of each semi advance and the final's richest seat wins; every
console order applied while its desk was the console's and no house order did; the person's
deliberate mistakes get the errors they expect, and its desk changes hands on the script (taken at
5 s, back to the house after it stops holding at 60 s, taken again at 100 s); a pause while the
person holds the desk holds the clock, every desk's wages and worth, and the person's hold; the
organizer's ruling is in the record; Paper Trail, two sets. From `paper_trail_sim verify`, which reruns
the model runner and reports each of its checks as its own `verify: …` check: every reader call
reruns on inputs rebuilt from the tape and the seat's previous file and gives the recorded digests,
no house call is late, scores recompute from the case files to 10⁻⁹, and its own copies of the
lottery, choice, close, bust, forfeit, pot, ledger and people checks. Recomputed in the scenario
itself: the Fixer's text file and Stop Hunt sample fail the game's check as `not_a_model` and
`bad_contract`, its 300 KiB file is refused by the host as `413 too_large` (the game's own
`over_cap` check never sees a file over the slot's size), and Flow reader's file then passes; every seat's digest is its file's;
cash sums to zero and positions net to zero in every check frame and organizer document; every
lottery opens to its commitment and redraws the same from its opened seed and eligible list (the
kit's generator re-implemented in TypeScript), each eligible list recomputes from the tape's taker
fills and the opt-outs, nobody is drawn twice running and no opted-out spectator is drawn; every
choice opens to its commitment and is on its shortlist; every close is `round_to_tick(fair_end ×
(1 + jump))`; every insider's profit recomputes from its fills, fees and the closes, every busted
insider forfeits `max(0, profit)` and every pot share is the carry plus forfeits split in equal
hundredths among spectators with a filled order who were not insiders; every bust is the first tick
the pooled belief, recomputed from the case files, was over the line for the hold, and no insider
left unbusted had such a window; at least one bust and one insider who got away; the people rank by
cash, rounds traded and join order; the audit redraws every lottery and names no suspect; no public
document (replay or live) or spectator's feed shows an insider, a choice, a shortlist or an answer
before the reveal, a story only once busted, and each insider's part is its own drawn slot; a pause
with nothing over the line and, when an insider is over the line in time, a second while its hold
counts, each holding the clock, the time to the reveal, the tape and every hold, with no game frame
while paused; the heckler, the chooser who makes every mistake and the late chooser draw all sixteen
spectator errors a live server can give, and the organizer its five; the ruling is on the record;
every action in the stage's first six seconds is answered; and a second short match checks
`end_round` (trading ends at the next step), `forfeit` (the insider's profit goes to the pot) and
`disqualify` (out, ranked last, in a public frame)).

`--model` means nothing to The Squeeze, whose entries are models already: the run notes it and
goes on.

Burn Rate's `--model test` puts every tier on the test model; otherwise the scenario uses the menu
ids `small`, `medium` and `large` when the server offers them. With a model configured, run it with
the menu, in the same command as the variables:
`BOTSHOT_LLM_MENU='small=openai/gpt-oss-20b,medium=openai/gpt-oss-120b,large=deepseek/deepseek-v4-pro@none' bun run harness burn_rate`.

Earnings Call's analysts play the menu id `fast` when the server offers it and `--model` names
nothing else; the executive and referee keep the preset's model. `--model test` puts all three on
the offline heuristic. Each run draws one call with good news and one with bad (from `--seed`), so
both tones are played; the summary's `scenario.call_table` lists every call's prices, answers and
seat results. With a model configured:
`BOTSHOT_LLM_MENU='fast=deepseek/deepseek-v4-flash@none,large=deepseek/deepseek-v4-pro@none' bun run harness earnings_call --no-video`,
in the same command as the variables; `large` is the auditor.

Table Stakes plays the menu id `fast` when the server offers it and `--model` names nothing else;
`--model test` plays the offline heuristic. With a model configured:
`BOTSHOT_LLM_MENU='fast=deepseek/deepseek-v4-flash@none' bun run harness table_stakes --no-video`, in
the same command as the variables.

The Pit plays the menu id `fast` the same way, and `--model test` plays the offline heuristic:
`BOTSHOT_LLM_MENU='fast=deepseek/deepseek-v4-flash@none' bun run harness the_pit --no-video`, in the
same command as the variables. Its room is the seven built-in characters and one honest team; the
crowd is sixteen backers, four posters (one posting a fake host notice) and a heckler. The run's
`summary.json` has one line per round under `scenario.rounds`: deals, counters, seats done and when,
points, claims and false claims, order-like lines, crowd posts and prices, calls, tokens and cost.

`--model` means nothing to Paper Trail either: its seats are reader files. The checks that rerun
readers need `target/release/examples/paper_trail_sim` (`cargo build --release -p botshot-games
--example paper_trail_sim`). Three spectator errors cannot be drawn on a live server, and the run
says so: `trade_failed` is the exchange's catch-all for refusals the game's own checks already
stop, and the exchange's own cap and halt refusals (`over_cap`, `market_closed`) sit behind the
game's checks for the same errors. The crowd is the runner's 22 plus eight phones the scenario
drives with the same rules, so a drawn phone is filmed at phone width while it chooses and while it
is in danger; `summary.json` lists every insider (choice, bust, forfeit), the round scores, false
alarms, the crowd's best and worst and the slowest call under `scenario`.
`PAPER_TRAIL_FILES=<dir>` seats only teams, each uploading the next `.onnx` file of the directory:
the start of a stage with files near the size cap.

Last Call plays the menu's `fast` model in the same way; its summary's `scenario` section reports,
per seat, the hands right against always staking the bank's most common answer, the busts by hand,
the rollovers, the largest public document and the deal gaps. With `--crowd 300` the crowd's
seventy-three-spectator pattern repeats four times.

The Desk plays the menu id `fast` the same way, and `--model test` plays the offline desk heads:
`BOTSHOT_LLM_MENU='fast=deepseek/deepseek-v4-flash@none' bun run harness the_desk --no-video`, in the
same command as the variables. Its eight seats are the six house desk heads, a team whose brief asks
for pairs and makers at the fast pace, and Console, whose scripted person takes its desk in its
semi-final (the first module game where a seat acts in more than one stage). The run's
`summary.json` has, under `scenario.stages`, every desk's worth, wages, fees, hires, recalls, moves
and refused orders, and the changes that landed.

## Adding a game

Write `src/games/<game_id>.ts` exporting a `Scenario` (`src/scenario.ts`) and add it to
`src/games/index.ts`. The interface is small:

| Member | |
| --- | --- |
| `presets`, `defaultSeats`, `defaultCrowd` | The first preset is the default; module games have `show`, `demo` and `quick_test` on the server |
| `settings(opts, catalog, game)` | The match settings for a preset |
| `setup(ctx)` | Seat the teams (join with `ctx.joinCode`, or `ctx.api.addSeat` for house seats), write entries, and push each into `ctx.seats` with its persona. Use `writeBrief` for text entries |
| `between(ctx, stage)` | Optional: what teams do in an intermission |
| `crowd` | Optional: `{ everyMs, act(view) }`, from a spectator's view of the doc to actions for `POST /act` |
| `puppets(ctx)` | Optional: live roles, each an async function with a seat or organizer token, its own feed and `act` |
| `moment(event, ctx)` | Optional: a name for a still (or several), from a phase change or a public feed message; each name is shot once. `<view>:<name>` shoots one of `views` |
| `views(ctx)` | Optional: other pages to take stills of beside the broadcast, each with its path, viewport, localStorage (a held spectator token) or the organizer key; no video, and their page errors count as the broadcast's |
| `stageTimeoutMs`, `posterDelayMs` | How long a stage may take; when to take the poster after the middle stage starts |
| `checks(ctx, final)`, `headline(final)` | Game-specific checks and the gallery's one-line result |

`src/games/sandbox.ts` (Coin Toss, the reference module game) uses every part: joined seats with
text, an option and a file, built-in seats, a crowd, seat chat, an organizer ruling, pause and
resume, a rewrite in the intermission, and checks read from the record. Its action names are
collected at the top of the file. Scenarios get the downloaded record as `ctx.record` before
`checks` runs.

## Layout

| File | |
| --- | --- |
| `src/cli.ts` | Arguments and commands |
| `src/run.ts` | One run, start to end |
| `src/server.ts` | Starting, attaching to and stopping a server |
| `src/api.ts`, `src/feed.ts` | The HTTP client and the feed client; wire types come from `apps/web/src/lib/api/types.ts` through `src/contract.ts` |
| `src/personas.ts`, `src/briefs.ts`, `src/llm.ts` | Simulated teams and the brief writer |
| `src/crowd.ts`, `src/recorder.ts` | The crowd and the browser |
| `src/record.ts`, `src/seq.ts`, `src/checks.ts` | Checks |
| `src/gallery.ts`, `src/summary.ts` | `runs/index.html` and the summary's shape |

```sh
bun test           # record chain, seq, byte caps and canned briefs, gallery
bunx tsc --noEmit
```
