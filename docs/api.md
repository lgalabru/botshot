# HTTP API and live feed

What `botshot-server` serves and what the web app in `apps/web` calls. Every JSON shape named
here is defined once, in [`apps/web/src/lib/api/types.ts`](../apps/web/src/lib/api/types.ts).
This page lists the routes that carry them and the rules behind them.

This is the control plane and feed described in
[architecture.md](architecture.md#5-components). It covers the two arena games (Fine Print and
the first stage of Stop Hunt: Trader models against a scripted market, no Hunters) and module
games, whose contract is [platform.md](platform.md): entries with files, a crowd, actions, a live
document, per-stage results, a replay and media. The reference module game is `sandbox` (Coin
Toss), compiled in only with the server's `sandbox` feature. There is no on-chain part and no
wallet sign-in.

## Who is calling

| Caller | Credential | May |
| --- | --- | --- |
| Organizer | See below | Everything under `/api/admin` |
| Player | A seat token: `X-Botshot-Token: <token>` | Read and write its own seat under `/api/me`; act in its match |
| Crowd member | A spectator token, the same way | Read `/api/crowd/me`; act in its match; its own part of the feed |
| Anyone | None | Read public match state, the public feed, the public replay and media |

A player gets a seat token once, when joining; a crowd member when joining the crowd. Each token
names one seat or one spectator in one match.

Tokens and the organizer key travel in `X-Botshot-Token`. `Authorization: Bearer <token>` is
accepted too, for scripts, but the web app does not use it: behind Google's sign-in proxy that
header belongs to the proxy.

An organizer is recognised in one of three ways, set when the server starts:

- **A key.** `BOTSHOT_ADMIN_KEY` is set; the caller sends it as `X-Botshot-Token: <key>`.
- **An identity.** `BOTSHOT_ADMIN_EMAILS` lists addresses; the caller's address arrives in the
  `X-Goog-Authenticated-User-Email` header set by Google's sign-in proxy. Only safe when the
  server can be reached through that proxy and no other way.
- **Open.** Neither is set: everyone who can reach the server is an organizer. For local
  development. `GET /api/status` reports it as `admin_auth: "open"`.

## Routes

Errors are `ApiError` with the status in the table in `types.ts`.

### Public

| Route | Returns | Notes |
| --- | --- | --- |
| `GET /health` | `ok` | Liveness only |
| `GET /api/status` | `Status` | `mtx_revision` is the MTX commit the build is pinned to, whether or not MTX is linked in; `Catalog.markets` says whether the MTX market can be used. `models` is the model gateway's menu, the default first: `id`, `label`, `available`, `note`, `default`, and `input_price` / `output_price` in US dollars per million tokens when the endpoint publishes them. Never the endpoint's URL or a key |
| `GET /api/catalog` | `Catalog` | Games, settings forms, presets, markets, scenarios, models. `models` is Fine Print's two; `gateway_models` is the model gateway's menu for module games, in the same shape as `Status.models`. A module game that takes a model offers the menu as a `model` choice in its settings form, with the gateway's default as the default |
| `GET /api/matches` | `MatchSummary[]` | Every match that is not a draft, newest first |
| `GET /api/matches/:id` | `MatchView` | Drafts are `not_found` here |
| `POST /api/join` | `JoinResponse` | Body `JoinRequest`. Needs the match in `registration` with a free seat |
| `WS /api/matches/:id/feed` | `FeedMessage` stream | See [The feed](#the-feed) |
| `GET /api/samples/:name` | A sample Stop Hunt model file | The names in `Catalog.stop_hunt.samples` |
| `POST /api/matches/:id/crowd` | `CrowdJoinResponse` | Body `{ name }`. Module games whose `crowd` is not null; `not_found` for a draft, `conflict` once finished or cancelled, `forbidden` for a game without a crowd |
| `GET /api/crowd/me` | `CrowdMe` | With a spectator token |
| `POST /api/matches/:id/act` | `{ result }` | Body `{ action }`. See [Actions](#actions) |
| `GET /api/matches/:id/replay` | NDJSON | See [Replay and media](#replay-and-media). Drafts are `not_found` |
| `GET /api/matches/:id/media` | `MediaInfo[]` | |
| `GET /api/matches/:id/media/:name` | The file | With its stored content type; range requests work |

### Player (seat token)

| Route | Returns | Notes |
| --- | --- | --- |
| `GET /api/me` | `Me` | The seat sees its own module entry in full |
| `PUT /api/me/entry` | `Me`, or `ModuleEntry` in a module game | Body `EntryRequest`, or a model file as the raw body. Allowed in `registration`, and also in `intermission` in Fine Print and in module games whose `EntrySpec.rewrite_between_stages` is true; `conflict` otherwise |
| `PUT /api/me/entry/files/:slot?filename=…` | `ModuleEntry` | The file's bytes as the body, at most the slot's `max_bytes` |
| `DELETE /api/me/entry/files/:slot` | `ModuleEntry` | |

### Organizer

| Route | Returns | Notes |
| --- | --- | --- |
| `GET /api/admin/session` | `AdminSession` | `unauthorized` when the caller is not an organizer |
| `GET /api/admin/matches` | `MatchSummary[]` | Includes drafts |
| `POST /api/admin/matches` | `MatchAdminView` | Body `CreateMatchRequest`, with optional `tags` (at most 10, each at most 40 bytes). Starts in `draft` |
| `GET /api/admin/matches/:id` | `MatchAdminView` | |
| `PATCH /api/admin/matches/:id` | `MatchAdminView` | Body `UpdateMatchRequest`. `draft` and `registration` only |
| `DELETE /api/admin/matches/:id` | 204 | Not while a stage is live |
| `POST /api/admin/matches/:id/seats` | `MatchAdminView` | Body `AddSeatRequest`. Up to the first lock |
| `DELETE /api/admin/matches/:id/seats/:seat` | `MatchAdminView` | Up to the first lock |
| `PUT /api/admin/matches/:id/seats/:seat/entry` | `MatchAdminView`, or `ModuleEntry` in a module game | Same body as `PUT /api/me/entry`: an organizer writing an entry for a seat. Also allowed in `draft` |
| `PUT`, `DELETE /api/admin/matches/:id/seats/:seat/entry/files/:slot` | `ModuleEntry` | As the seat's own file routes |
| `POST /api/admin/matches/:id/actions` | `MatchAdminView` | Body `ActionRequest`. `conflict` when the phase does not allow it |
| `GET /api/admin/matches/:id/record` | The match record | JSON Lines (`application/x-ndjson`), one frame per line, as a download |
| `GET /api/admin/matches/:id/replay` | NDJSON | The replay at the `admin` tier |
| `PUT /api/admin/matches/:id/media/:name` | `MediaInfo` | The file as the body; see [Replay and media](#replay-and-media) |

Anything else that is not under `/api` or `/health` is the web app: the server answers with the
app's files, and with its `index.html` for paths it does not know, so the app's own routes work
on reload.

## A match, phase by phase

```mermaid
stateDiagram-v2
    [*] --> draft
    draft --> registration: open_registration
    registration --> locked: lock
    locked --> registration: unlock (before the first stage)
    locked --> running: start
    running --> paused: pause
    paused --> running: resume
    running --> locked: cancel_stage
    paused --> locked: cancel_stage
    running --> intermission: stage ends, more to come
    running --> finished: last stage ends
    intermission --> locked: lock
    locked --> intermission: unlock (after the first stage)
    finished --> [*]
```

`cancel` moves any phase but `finished` to `cancelled`.

- **`draft`.** The organizer names the match, changes settings and adds seats. Nobody can join.
- **`registration`.** Players join with the join code and write entries. The organizer can still
  add and remove seats and change settings.
- **`lock`.** Freezes the entries for the stage about to run. It is refused, with the reasons in
  `blockers`, when the match cannot run: fewer than two seats that can play, a prompt model that
  is not configured, a market that is not available, a scenario the market does not offer or
  cannot run at the match's length, or more arenas than the market can run at once here. For
  Stop Hunt the first lock also draws the bracket and checks every uploaded model. A seat with
  no entry sits the stage out in Fine Print and is dropped from the bracket in Stop Hunt.
- **`start`.** Starts every arena for the stage and runs the clock.
- **`pause` / `resume`.** Holds and releases the clock. Only the practice market supports this
  today; on MTX a pause has to stop and replay
  ([architecture.md](architecture.md#7-pause-recovery-replay-and-verification)), which is not
  built, so `pause` is not in `allowed_actions` for an MTX match.
- **`cancel_stage`.** Voids the stage in progress and returns to `locked`. Its results are
  discarded; a ruling is written to the record.
- **`intermission`.** The stage's results are in. In Fine Print this is the rewrite window:
  players may post a new prompt for the next heat. In Stop Hunt nothing can change.

A server restart while a stage is live voids that stage: the match comes back `locked`, with a
ruling in the record.

### Markets and scenarios

A match runs on one market (`Catalog.markets`): the practice market, which is botshot's own
synthetic one, or MTX, when the server was built with it and found its data.

- A practice scenario runs for whatever length the match's clock asks for.
- An MTX scenario is a recorded script with one length (`fixed_steps`). A Fine Print heat on it
  must be exactly that long: turns × steps per turn, plus the stagger for each run after the
  first.
- Every MTX arena is its own copy of the simulated chain, about 1 GiB of memory. The server
  runs at most `BOTSHOT_MTX_MAX_ARENAS` at once (4 unless set); a Fine Print heat needs one per
  run of every seat, baselines included.
- MTX scenarios have no liquidation, so they are offered to Fine Print only. Stop Hunt runs on
  the practice market.

## Entries

**Fine Print.** `{ "kind": "prompt", "text": "..." }`. The text must be valid UTF-8, at most the
match's `prompt_cap_bytes` (bytes, not characters) and not empty. A seat may overwrite its prompt
as often as it likes while entries are open; each version is recorded and the last one before the
lock counts. Prompts are public from the moment they are submitted. A seat that writes nothing
for a later heat keeps its previous prompt (`carried`). A prompt byte-identical to one another
seat posted earlier in the match is marked `duplicate_of` and earns no points.

**Stop Hunt.** A model file as the raw request body (`Content-Type: application/octet-stream`,
`X-Filename: <name>`), at most `Catalog.stop_hunt.max_model_bytes`. It must be a single-file
ONNX graph with the tensors in `Catalog.stop_hunt.tensors`. The server stores it, records its
SHA-256 and checks it on upload: `Qualification` says whether it loaded, matched the contract
and answered inside the deadline. A seat may instead choose a built-in trader with
`{ "kind": "house", "house_id": "..." }` when the match's `house_choice` setting is on;
otherwise the request is `forbidden`. An organizer can always give a seat a built-in trader.

**Module games.** `{ "kind": "module", "text"?: "...", "options"?: {...} }` and files by slot,
as the game's `EntrySpec` allows; or `{ "kind": "house", "house_id": "..." }` for one of the game's
`house` options. Every change is checked by the game off the request thread; the route waits up
to ten seconds for the check and otherwise answers with `check.status: "pending"`, and the
`match` message carries the outcome. A stage does not lock while an entry's check has not
passed. Files are stored by their SHA-256 beside the match. Outside the seat's own view and the
organizer's, `text`, `options` and file names are left out unless `EntrySpec.public` is true.

## Actions

`POST /api/matches/:id/act` with `{ "action": { "type": "...", ... } }`. The sender is the token:
a seat token, a spectator token or the organizer key; without a token an organizer recognised by
identity (or an open server). Any other token is `unauthorized` in every mode, an open server
included: a token that matches no seat and no spectator of this match and is not the key is never
taken for the organizer. No token, from someone who is not an organizer, is `unauthorized` too. The host hands the
action to the running stage and waits up to two seconds for the game's answer, `{ "result": ... }`
or the game's error. `conflict` when no stage runs or it is paused (and for arena games),
`unavailable` when the game did not answer in time. Every action and its answer are recorded.
Each game's page in `docs/games/` lists its actions.

## The feed

`WS /api/matches/:id/feed`. The client's first message is a `FeedHello`. The server answers with
a `snapshot` and then streams.

The hello's `token` is a seat token, a spectator token or the organizer key; each is enough on
its own. An organizer the server knows another way (by identity, or because the server is open)
sends `as: "admin"` with no token. No token and no `as` watches at the `public` tier. A token
that is none of these is refused with an `unauthorized` error, with or without `as: "admin"`
and on an open server too.

| Message | When | What the client does |
| --- | --- | --- |
| `snapshot` | On connect, when a segment starts, when a stage ends | Replace everything it holds for this match |
| `match` | Whenever the match changes outside a tick: a seat joined, an entry was written, a phase changed | Replace its copy of the match |
| `tick` | Once per step of a live stage | Append each `ArenaTick` to that arena's series; replace the leaderboard |
| `event` | As they happen (arena games) | Append to the event list |
| `doc` | When a module game publishes, at most ten times a second | Replace `public`, `mine`, `admin` when present; append `append` to the series and `events` to the timeline |
| `error` | Before the server closes the socket | Show it |

Messages carry `seq`, rising by one per connection. A `doc` update with nothing for a
connection's tier is not sent and takes no number. A client that sees a gap reconnects and takes
the new snapshot. In a module game the snapshot carries the stage's `doc` as that tier sees it;
the document of the last stage stays until the next one starts.

Four tiers decide what a connection is sent:

| Tier | Who | Sees |
| --- | --- | --- |
| `public` | No token | Everything except the fields below |
| `seat` | A seat token | Also its own decisions' `memo` and `raw`; its own `mine` and private events |
| `spectator` | A spectator token | Its own `mine` and private events |
| `admin` | An organizer | Every seat's `memo` and `raw`; the document's `admin`; every event; the match as `MatchAdminView` |

Nothing from a scenario's future is ever sent: a price reaches the feed at the step it happens.

`Live.step` and `ArenaTick.step` are the number of the latest step, from 0: the first tick of a
segment is step 0, and a segment of N steps ends after the tick for step N − 1. An event's `text` is one line about
what happened; what a Fine Print model said for spectators is in `decision.say`, not repeated in
`text`.

## Replay and media

Every match, arena or module, keeps `replay.jsonl` beside its record: each feed message the
`public` and `admin` tiers were sent, with the server's time. The replay routes give one tier:
line 1 is `{ match_id, game, tier, duration_ms, messages }`, then `{ t, msg }` per message, `t`
being milliseconds since the first. `has_replay` in a match is true once a stage has started.

Media are files an organizer stores with a match: a run's video, a summary. A name is letters,
digits, `.`, `_` and `-`, at most 100 bytes, and its extension sets the content type: `.webm`,
`.mp4`, `.png`, `.jpg`/`.jpeg`, `.json`, `.jsonl`/`.ndjson`, `.txt`/`.log`/`.md`, `.html`. At most
300 MB each; a file with the same name is replaced. Uploads are written to disk as they arrive
and recorded with their SHA-256.

## What is recorded

Every match has a record: an append-only file of frames, each carrying the SHA-256 of the one
before ([architecture.md](architecture.md#53-match-record)). Entries, locks, every model request
and answer, every decision, every step and every result are frames. In module games so are
crowd joins, every action and its answer, the game's own frames and every document event (at
the visibility it was sent with; spectator-private ones at the organizer's), and stored media. `record_head` in a match is
the number and hash of the last one. The organizer can download the whole record.

## Where matches are kept

Under `BOTSHOT_DATA_DIR`, one directory per match: its state, its record, its replay, its
uploaded models (`models/`), module entry files (`files/`, by digest) and media (`media/`). When `BOTSHOT_ARCHIVE_DIR` is set, each match is also copied there shortly after every
change, and a server that starts with a match missing from its data directory copies it back,
all but its media, which stays in the archive and is served from there (a run's video is large).
That is how matches survive on a host whose disk does not, such as Cloud Run with a bucket
mounted as the archive. One server per archive: it is a backup, not shared storage.
