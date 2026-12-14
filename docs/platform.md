# How a game plugs in

The first two games, Fine Print and Stop Hunt, are *arena games*: every seat trades alone in its
own simulated world, and the engine's segment runner steps those worlds on one clock
([architecture](architecture.md), sections 5.2 and 6). The other ten formats in
[Games.md](../Games.md) do not fit that shape. They have shared markets, chat rooms, card deals,
auctions, a crowd that acts, and people who act live.

Those are *module games*. A module game is one Rust module that runs a stage from start to end
and publishes a live document, and one folder of Svelte components that draws that document. This
page is the contract between the pieces. It is written to be built against: where it gives a
type or a route, that is the shape.

Nothing here uses Solana. Balances are play money, and commitments, fees and settlement are
entries in the match record.

## 1. The pieces and who owns them

| Piece | Where | What it is |
| --- | --- | --- |
| The seam | `crates/botshot-kit` | The `Game` trait, the stage context a game is handed, the live document, and the tools games share: chip ledger, blind clock, commitments, chat room |
| The model gateway | `crates/botshot-models` | Implements `botshot_kit::models::Models`: a menu of language models behind one OpenAI-compatible endpoint, schema-checked answers, a test model, usage and cost on every call |
| The exchange | `crates/botshot-exchange` | A deterministic multi-market, multi-account order book. No dependency on the other crates |
| The games | `crates/botshot-games` | One module per game: `src/<game_id>/`. Depends on the kit and the exchange |
| The host | `crates/botshot-server` | Runs module games beside arena games: entries, actions, the crowd, the `doc` feed, replay, media |
| The web app | `apps/web` | `src/lib/games/<game_id>/` per game, a registry, the shared show kit in `src/lib/show/`, the replay player |
| The harness | `apps/harness` | Simulated teams, people and crowd; runs a match end to end, checks it, records it |

A match keeps its lifecycle whatever the game: `draft → registration → locked → running ⇄ paused
→ intermission → … → finished | cancelled`, the same organizer actions, the same join code and
seat tokens, the same hash-chained record.

## 2. Game ids

All twelve are known, so the id is a closed set:

```
the_squeeze  stop_hunt  pick_off  the_pit  secret_ingredient  paper_trail
fine_print   the_desk   burn_rate earnings_call  table_stakes  last_call
fine_print_shared  stop_hunt_full
```

A format can have two ids: a later version is added under a new id with the same number, and
the first one is marked `retired` (Fine Print's arena game `fine_print` and its module game
`fine_print_shared` are both 7; Stop Hunt's first stage `stop_hunt` and its full game
`stop_hunt_full` are both 2). A retired game stays in the catalog, its matches still load
and replay, and the API still creates matches of it; it is only left out of the menu an
organizer creates a match from and off the home page.

`GET /api/catalog` lists only the games the server has. Each `GameInfo` gains:

```ts
interface GameInfo {
  // existing: id, name, summary, stage_label, entry_kind, settings, presets
  engine: 'arena' | 'module';
  number: number;              // its number in Games.md, 1 to 12
  tagline: string;             // one line, for cards
  seats: { min: number; max: number };
  entry: EntrySpec | null;     // module games; null when a seat brings nothing (none does yet: The Desk takes a brief)
  crowd: CrowdSpec | null;     // null when spectators only watch
  house: HouseOption[];        // built-in entries an organizer can seat
  retired: boolean;            // kept for its recorded matches; not offered for new ones. Missing means false
}
type EntryKind = 'prompt' | 'model' | 'module' | 'none';   // 'prompt' and 'model' are the arena games'

interface EntrySpec {
  text: { label: string; help: string; max_bytes: number; placeholder: string;
          house_text: string | null } | null;   // house_text: the fixed text the game wraps around every entry; missing means null
  options: SettingField[];     // knobs sent with the entry; same field type as match settings
  files: FileSlot[];
  rewrite_between_stages: boolean;
  public: boolean;             // true: every posted entry is public at once. false: public when the match ends
}
interface FileSlot { slot: string; label: string; help: string; max_bytes: number; required: boolean; accept: string;
                   live: boolean }      // true: also sent while a stage runs (section 5)
interface CrowdSpec { summary: string; start_balance: number | null }
interface HouseOption { id: string; label: string; description: string }
```

Every module game has three presets with these ids:

| Preset | Meaning | Used by |
| --- | --- | --- |
| `show` | The format as Games.md describes it | A real event |
| `demo` | The whole format compressed into 5 to 10 minutes | The harness's recorded runs |
| `quick_test` | Under a minute, sized for the test model | Automated tests |

## 3. Entries

A module game's entry is text, options and files, in any combination the game's `EntrySpec`
allows.

```ts
interface ModuleEntry {
  kind: 'module';
  seat_id: string; stage: number; submitted_at: Iso; locked: boolean;
  digest: string;              // SHA-256 over text, options and file digests
  summary: string;             // one line the game writes: "Brief, 412 bytes · thinks every 3rd step"
  text: string | null;
  options: Record<string, SettingValue>;
  files: EntryFile[];
  house_id: string | null;
  check: { status: 'pending' | 'passed' | 'failed'; detail: string | null };
}
interface EntryFile { slot: string; filename: string; bytes: number; digest: string }
```

| Route | Body | Returns |
| --- | --- | --- |
| `PUT /api/me/entry` | `{ kind: 'module', text?: string, options?: {...} }` or `{ kind: 'house', house_id }` | `ModuleEntry` |
| `PUT /api/me/entry/files/{slot}?filename=…` | the file's bytes | `ModuleEntry` |
| `DELETE /api/me/entry/files/{slot}` | | `ModuleEntry` |
| `PUT /api/admin/matches/{id}/seats/{seat}/entry` and `…/entry/files/{slot}` | as above | `ModuleEntry` |

The game checks an entry every time it changes and sets `check`. A stage does not lock while a
seat that has an entry has `check.status` other than `passed`. In views other than the seat's own
and the organizer's, `text`, `options` and file names are left out unless `EntrySpec.public` is
true or the match is finished.

## 4. The crowd

A spectator who wants to act joins the crowd of one match. No account, no wallet: a name.

| Route | Body | Returns |
| --- | --- | --- |
| `POST /api/matches/{id}/crowd` | `{ name }` | `{ match_id, spectator_id, token, name }` |
| `GET /api/crowd/me` with the token | | `{ spectator_id, name, match: MatchView }` |

Refused for a draft, a finished match and a game whose `crowd` is null. A spectator token is used
exactly like a seat token: `X-Botshot-Token` on requests, `token` in the feed hello. What a
spectator holds (a play balance, a position, a tip) is the game's state, shown in the spectator's
`mine` (section 6).

## 5. Actions

Anything a seat, a spectator or an organizer does while a stage runs is one action.

```
POST /api/matches/{id}/act     { "action": { "type": "<name>", … } }
  → 200 { "result": <json> }   or the usual error body
```

The sender is identified by the token (or by being the organizer), never by a field in the body.
A token that matches no seat and no spectator of the match and is not the organizer key is
refused with `401` in every mode, an open server included; only a request with no token at all
is checked as the organizer's. The feed's hello follows the same rule.
The host hands the action to the running stage and waits up to two seconds for the game's answer.
With no stage running it answers `409`. Each game's page in `docs/games/` lists its actions.

**Live uploads.** A file slot with `live: true` also takes a file while a stage runs, as often as
the game allows:

| Route | Body | Returns |
| --- | --- | --- |
| `PUT /api/matches/{id}/uploads/{slot}?filename=…` with a seat token | the file's bytes | `200 { "result": <json> }` |
| `PUT /api/admin/matches/{id}/seats/{seat}/uploads/{slot}?filename=…` | the file's bytes | the same |

The host refuses before reading the body when no stage is running or it is paused (`409`), the
slot is not live (`400`), or the slot or seat does not exist (`404`); a body over the slot's
`max_bytes` is `413`, an empty one `400`. Otherwise it stores the file by its digest beside the
match and hands the stage an action of type `upload`, `{ type: 'upload', slot, filename, bytes,
digest }` (an organizer's also names `seat_id`), whose `Incoming::file()` is the file. The game's
answer is the reply, and both are recorded like any action. The kit's test host scripts one with
`upload_at` (a seat's) or `upload_for` (an organizer's).

## 6. The live document and the `doc` feed

A module game publishes one document per stage. The host fans it out by tier.

```ts
type Json = null | boolean | number | string | Json[] | { [key: string]: Json };
type FeedTier = 'public' | 'seat' | 'spectator' | 'admin';

interface Doc {
  stage: number;
  clock_ms: number;                 // show clock: milliseconds of stage time, pauses excluded
  public: Json;                     // what everyone sees. Small: replaced whole on every change
  mine: Json | null;                // this seat's or spectator's private part
  admin: Json | null;               // organizers only: everything, including what is hidden
  series: Record<string, Json[]>;   // append-only streams, for charts: points are short arrays
  events: DocEvent[];               // the timeline, oldest first; a snapshot carries the last 500
}
interface DocEvent {
  id: number; at_ms: number;        // show clock
  kind: string;                     // the game's own vocabulary: "fill", "chat", "bust", …
  text: string;                     // a plain sentence, ready to show
  seat_id: string | null;
  data: Json | null;
  private: boolean;                 // true: only this viewer's tier received it
}
```

Feed messages for module games:

```ts
// The snapshot gains two fields. `live` stays null for module games; `doc` is null for arena games.
{ type: 'snapshot', seq, tier, seat_id, spectator_id: string | null, match, live, doc: Doc | null }

// Each present field replaces (public, mine, admin) or appends (append, events).
{ type: 'doc', seq, stage, clock_ms,
  public?: Json, mine?: Json, admin?: Json,
  append?: Record<string, Json[]>, events?: DocEvent[] }
```

`match`, `event` (arena games), `tick` (arena games) and `error` are unchanged. A game publishes
at most ten times a second.

**Conventions every game follows**, so the shared components work without game-specific code:

- `public.clock = { phase: string, label: string, ends_in_ms: number | null, stage_ends_in_ms: number | null }`.
- `public.board = [{ seat_id, rank, value, label, delta?, status }]`, best first. `status` is
  `'in' | 'out' | 'winner'`. `value` is the number ranked on; `label` is that number as text.
- Events with these kinds get the shared treatment: `stage_started`, `stage_ended`,
  `eliminated` (a seat is out), `chat` (`data: { from, text }`), `ruling`.
- Money and chips are numbers; a game says which in its page.

## 7. Results

```ts
interface ModuleStageResult {
  stage: number; label: string; ended_at: Iso; voided: boolean;
  rows: { seat_id: string; rank: number | null; score: number; headline: string; eliminated: boolean; detail: Json }[];
  summary: Json;
  record_head: RecordHead;
}
```

`MatchView.module_results: ModuleStageResult[]` (empty for arena games). `MatchView.standings`
keeps its shape; the game computes it.

## 8. Replay and media

The host writes every feed message of a match, with its tier and its time, to `replay.jsonl`
beside the record. Arena games are recorded the same way.

| Route | Returns |
| --- | --- |
| `GET /api/matches/{id}/replay` | `application/x-ndjson`. Line 1: `{ match_id, game, tier, duration_ms, messages }`. Then `{ t, msg }` per message: `t` is milliseconds since the first, `msg` a feed message as that tier received it |
| `GET /api/admin/matches/{id}/replay` | The same at the `admin` tier. The public one has every text a game redacted (`ctx.redact`) replaced by `[removed]`; this one keeps it |
| `GET /api/matches/{id}/media` | `[{ name, bytes, content_type, uploaded_at }]` |
| `GET /api/matches/{id}/media/{name}` | The file |
| `PUT /api/admin/matches/{id}/media/{name}` | Stores a file with the match: a run's video, its summary |

`MatchView` and `MatchSummary` gain `has_replay: boolean`, `media: MediaInfo[]` and
`tags: string[]`. `POST /api/admin/matches` accepts `tags`; the harness sets `["harness"]`.

## 9. The Rust seam (`botshot-kit`)

A game is a value that implements `Game`. The host runs `run_stage` on a thread of its own; the
game owns its state, loops on the show clock, and never blocks for long.

```rust
pub trait Game: Send + Sync + 'static {
    /// The game's id: one of `GameId`'s module games.
    fn id(&self) -> GameId;
    fn info(&self, env: &Env) -> GameInfo;
    /// Checks the organizer's settings and fills in defaults. `Err` is shown to the organizer.
    fn settings(&self, raw: &Settings, env: &Env) -> Result<Settings, String>;
    fn stage_count(&self, settings: &Settings, seats: usize) -> u32;
    /// Checks one seat's entry. Called on every change, off the stage thread.
    fn check_entry(&self, settings: &Settings, entry: &EntryDraft, env: &Env) -> EntryCheck;
    /// What stops the next stage from locking, in words.
    fn blockers(&self, settings: &Settings, seats: &[SeatBrief]) -> Vec<String>;
    /// Runs one stage to its end: rows for the stage's result, what each seat carries to the
    /// next stage, the seats it eliminated, and what the match carries (the crowd's balances).
    fn run_stage(&self, ctx: &mut StageCtx) -> StageEnd;
    fn standings(&self, settings: &Settings, seats: &[SeatBrief], results: &[StageResult]) -> Vec<Standing>;
}
```

`Env` carries what the server has: the model gateway (`Arc<dyn Models>`), the kit's `Loader`
for player models, the data directory. The server builds the gateway with
`botshot_models::Gateway::from_env(handle)`; a game tested on its own gets the kit's
`OfflineModels` (only the `test` model) from the `testing` host. `StageCtx` is one concrete
struct over a `Host` trait the server implements (the kit's `testing` feature has an in-memory
one with a fake clock and scripted actions); it gives a running stage:

| Need | Call |
| --- | --- |
| Who is playing | `ctx.seats()`: id, name, kind, entry (text, options, file bytes), what the game carried over from earlier stages |
| The show clock | `ctx.clock_ms()`; `ctx.sleep_until(ms) -> Flow`, and `ctx.wait_until(ms) -> Flow`, which also returns as soon as an action arrives. A pause holds the clock inside the call; actions are refused while paused. `Flow::Stop` means the stage was cancelled: return at once. `ctx.pauses()` counts the pauses so far: a model call's deadline is wall time, so a game compares it before and after a wait to learn that calls in flight ran out during a pause (the test host scripts one with `pause_at`) |
| What came before | `ctx.match_carry()`: what the last stage left in `StageEnd.match_carry`; `ctx.live_seats()`: the seats not eliminated |
| Randomness | `ctx.rng("label")`: seeded from the match seed, the stage and the label, so a stage can be re-run |
| What people did | `ctx.actions() -> Vec<Incoming>`: each has `actor` (seat, spectator or organizer), the action's JSON, and `reply(Ok(json) | Err((code, message)))` |
| The crowd | `ctx.spectators()`: id, name and `origin` of everyone who has joined, including during the stage. `origin` is a salted digest (16 hex digits) of the network address the host saw at join: the last hop in `X-Forwarded-For` behind a proxy, else the connection's. The salt is the match's own, so origins group one match's spectators and nothing more; the address itself is never stored, logged or recorded. Empty when no address was seen, and always on the testing host |
| Publishing | `ctx.doc()`: `set_public`, `set_seat`, `set_spectator`, `set_admin`, `append(series, point)`, `event(DocEventDraft)`; `ctx.publish()` sends what changed, at most every 100 ms of show clock (a call sooner leaves the changes for the next call; what is left when the stage ends is published then) |
| Published files | `ctx.publish_file(name, bytes, content_type, Release::Now \| Release::AtEnd)`: a file stored with the match's media and served by the media routes (section 8), at once or when the stage ends; a cancelled stage's held files are dropped with it. Names are 1 to 100 letters, digits, `.`, `_` or `-`; the same name replaces the file. The test host keeps them in `StageRun.files` |
| The record | `ctx.record(kind, body, visibility)`: a `game` frame. Every document event is recorded by the kit as a `doc_event` game frame; model calls by the host. Visibility `spectator` and `admin` are recorded at the record's `referee` visibility |
| Taking text back | `ctx.redact(text)`: a `redaction` frame for organizers; the public replay is served with every whole line equal to `text` in any string (bounded by the string's ends or a line feed) replaced by `[removed]`. The organizers' replay and the record keep it. For a spectator's line an organizer removed: the game stops sending it live, the replay stops showing it on a scrub back |
| Models | `ctx.models()`: the gateway below. Calls are recorded with their bytes, usage and cost |
| Player models | `ctx.loader()`: loads an ONNX file as a pure function, as the Stop Hunt runner does. `Loader::qualify(bytes, deadline)` runs the runner's fixed 300-call qualification and says what it measured or why the file fails, so an entry check can hold a file to a deadline. `Policy::call` fails with a `PolicyError`: `Late`, `Invalid` or `Failed`, which a game charges differently. A game whose models are not Traders names a `Layout` (a name and the observation, state and action lengths) and calls `Loader::load_layout(bytes, &layout, deadline)` and `qualify_layout`; `Layout::TRADER` (`trader/1`) is the default and what `load` and `qualify` use. A *reader* (contract `reader/1` in `botshot_proto::reader`: `tape` `[1, 128, 16]`, `context` `[1, 16]` and `case_file` `[1, 256]` in, `case_file_out` `[1, 256]` out, all float32, no state) has three inputs, so it is not a `Layout`: `Loader::load_reader(bytes, deadline) -> Box<dyn Reader>` loads it under the same file rules and refusals (a wrong tensor is named in `does not match the reader/1 contract: …`), `Reader::read(tape, context, file)` gives the next file or a `PolicyError` (the caller keeps the file it had), and `qualify_reader` runs 300 fixed calls, each file handed to the next, every one under the deadline and every tenth asked twice, refusing a file whose two answers differ (`not pure: …`). A loader without readers refuses both. The runner itself (`botshot-runner`) also reads a file's shape without running it, `describe(bytes) -> Shape` (float weights in initializers, nodes by operator, MatMul/Gemm/Conv layers, whether `state_out` is computed), and writes the one kind of file the host makes, `write_mlp(layers, urgency) -> Vec<u8>`: dense layers with optional `tanh` on the observation, a constant urgency, `state_out = Identity(state)`, ONNX opset 13 |

Shared tools in the kit, used by more than one game: `Ledger` (integer balances, named
transfers, a conservation check; `Ledger::batch` applies a list of transfers all or none, each
checked against balances as they would stand), `BlindClock` (a level that doubles on the show clock and can be
brought forward), `Commitment` (commit to a salted value, open it later, both recorded),
`ChatRoom` (length caps, rate limits, text cleaned for the screen; `chat::defang` strips code
fences, template tokens and role markers from a rival's or a spectator's text before it reaches a
prompt, run before `chat::clean`).

Where the host's behaviour is a choice the sections above leave open: the document of the last
stage stays in the snapshot until the next stage starts (a voided stage clears it); `has_replay`
is true once a stage has started; the replay keeps the `public` and `admin` tiers only; the
reference game `sandbox` has catalog number 0. The kit owns the wire types the server and the
games share (`GameId`, `ErrorCode`, `GameInfo` and its parts, the settings form builders);
`botshot-engine` re-exports them.

## 10. The model gateway

`crates/botshot-kit/src/models.rs` is the interface; `botshot-models` implements it as `Gateway`.
A game starts a call and collects it on a later tick. Every agent's answer is JSON checked
against a schema the game supplies.

- **Construction.** `Gateway::from_env(handle)` reads the environment and makes network calls on
  the tokio runtime `handle` belongs to; it never fails, and a broken setting makes the affected
  models unavailable and is logged. `Gateway::test_only()` has only the `test` model, and
  `Gateway::new(GatewayConfig, Option<Handle>)` takes explicit settings. The server logs the menu
  at start-up (ids, provider model names, availability, prices; never the URL or a key), lists it
  in `GET /api/status` as `models` and in the catalog as `gateway_models`.
- **The menu.** Model ids are strings. `test` is always there. The others come from the
  environment: `BOTSHOT_LLM_URL`, `BOTSHOT_LLM_API_KEY` (or `BOTSHOT_LLM_AUTH=gcp`), and
  `BOTSHOT_LLM_MENU`, a comma-separated list of `id=provider-model` pairs, each with an optional
  `@effort` suffix: the reasoning effort sent with every call (`low` when there is no suffix;
  `@none` asks for no reasoning; `@default` sends no reasoning setting at all). For example
  `fast=deepseek/deepseek-v4-flash@none,small=openai/gpt-oss-20b,medium=openai/gpt-oss-120b,large=deepseek/deepseek-v4-pro`.
  The first pair is the default model; with no menu, a single `BOTSHOT_LLM_MODEL` is listed as
  `configured`, and with neither, or no usable URL, the default is `test`. Prices per million
  tokens are read from the endpoint's `/models` list in the background when it has them (a model
  the list does not name is marked unavailable), and each response's own `usage.cost` is
  recorded. Every request carries the user agent `botshot/<version>`.
- **Limits.** `BOTSHOT_LLM_CONCURRENCY` (32 unless set) caps the calls in flight across every
  match; the rest queue, and their deadlines count from when the game started them.
- **The test model** answers without a network, with the same answer whether it comes from the
  gateway or from the kit's `OfflineModels` (`botshot_kit::offline::test_answer`): the call's
  `offline` function's answer when it has one, so a game can supply a sensible house heuristic;
  otherwise random JSON that satisfies the schema; otherwise, with no schema, a short free text.
  All are seeded by the call's `seed`. On the gateway it takes a seeded time to answer,
  `BOTSHOT_TEST_MODEL_LATENCY_MS` (a number of milliseconds or a range, `150-400` unless set; `0`
  answers at once), and is `late` when that passes the deadline; `OfflineModels` answers at once.
- **Schemas.** One implementation, `botshot_kit::schema` (`check_schema`, `validate`,
  `generate`), serves the gateway and the test model, so a game tested offline is held to exactly
  the rules a real call is. It accepts a small subset of JSON Schema (`type`, `properties`,
  `required`, `additionalProperties` as a boolean, `enum`, `const`, the numeric bounds,
  `minLength`/`maxLength`, `items`, `minItems`/`maxItems`, `anyOf`, `oneOf`, and the
  annotations); a schema using anything else makes the call `failed` at once, offline too.
  The gateway asks the endpoint for strict output (`"strict": true`), which OpenAI-style
  endpoints accept only when every object lists all its properties in `required` and sets
  `"additionalProperties": false`: write game schemas that way.
- **A call ends one way:** `ok` with JSON that satisfied the schema, `invalid`, `late` (the
  deadline passed and the connection was dropped), or `failed` (the endpoint's fault). There is
  one retry on a 429 or 5xx while the deadline allows it, a parameter the endpoint refuses
  (`reasoning`, `seed`, `temperature`) is dropped for that model and the call tried again once,
  and there is no repair call.
- **Keys** travel only in the `Authorization` header and are never recorded or logged.

## 11. The exchange

`botshot-exchange` is a small central limit order book that botshot owns, for the games MTX
cannot host because they need many accounts in one market.

- Markets are added with a tick size, a lot size and a kind: a spot token, a perpetual with
  margin, or a contract that settles at a value given later.
- Accounts hold cash and positions. Orders are limit or market, good-till-cancelled,
  immediate-or-cancel or post-only. An order is matched when it arrives, so a person gets a fill
  at once.
- `step()` moves time: each market's fair value follows a seeded process with scheduled events
  (jumps, news, halts, listings), house makers requote around fair value and refill what was
  taken at a set rate, and noise traders send random orders. Order flow moves the mid price and
  the mark; fair value pulls them back.
- Perpetuals have a maintenance margin and a keeper that liquidates at a step. Contracts settle
  with `settle(market, value)`. Cash moves between accounts with `transfer` (checked) or
  `charge` (unchecked: a fee owed whatever the payer holds, which may take it below zero).
- The tape is every trade with both account ids: the ledger that Paper Trail's models read.
- The same seed and the same actions in the same order give the same tape.
- `equity_units(account)` is equity as an exact integer of hundred-millionths (each position at
  its mark rounded to whole units per lot), for games whose scores must never drift.

## 12. The web seam

```ts
// apps/web/src/lib/games/registry.ts
interface GameUi {
  id: GameId;
  accent: string;                    // a CSS colour for the game's cards and headings
  Live: Component<LiveProps>;        // the stage, drawn from the doc
  Entry?: Component<EntryProps>;     // replaces the generic entry form
  Results?: Component<ResultsProps>; // replaces the generic results table
  Lobby?: Component<LobbyProps>;     // what a spectator sees before the first stage
}
interface LiveProps {
  match: MatchView; doc: Doc; viewer: Viewer;      // viewer: tier, seat_id, spectator_id
  act: (action: { type: string; [k: string]: Json }) => Promise<Json>;
  replay: boolean;                                  // true while a replay is playing: no actions
}
```

The generic parts handle everything else: the match page, the join and crowd-join forms, a
generic entry form built from `EntrySpec`, the feed, the replay player (play, pause, speed,
scrub) and the recorded-runs page. The show kit in `src/lib/show/` holds the components games
share: countdown, animated leaderboard, ticker, chat feed, seat badges with a stable colour per
seat, banners for eliminations and wins, price and depth charts. All of it respects
`prefers-reduced-motion`.

## 13. The harness

`apps/harness` runs a match the way an event would, with nobody present:

```
bun run harness <game_id> [--preset demo] [--model <id>] [--seats N] [--crowd N] [--no-video]
```

It starts a server on a free port with a data directory of its own, creates the match, joins
simulated teams with entries, joins a simulated crowd, plays every live role, and drives the
organizer's actions. A headless browser on the spectator page records video. When the match
ends it checks the result and writes `runs/<game_id>/<timestamp>/`:

| File | What |
| --- | --- |
| `summary.json` | Settings, seats, standings, model calls and tokens, checks passed and failed |
| `video.webm` | The spectator page, start to finish |
| `record.jsonl`, `replay.jsonl` | The match record and the feed, as the server wrote them |
| `shots/*.png` | Stills at the moments the scenario marks |

`runs/` is not committed. `runs/index.html` lists every run. Each game adds one scenario file,
`apps/harness/src/games/<game_id>.ts`: its settings, its teams, what its crowd does, the live
roles, and the checks that must hold (ledger conserved, record chain verifies, no feed gaps, a
winner exists).
