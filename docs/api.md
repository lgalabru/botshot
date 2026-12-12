# HTTP API and live feed

What `botshot-server` serves and what the web app in `apps/web` calls. Every JSON shape named
here is defined once, in [`apps/web/src/lib/api/types.ts`](../apps/web/src/lib/api/types.ts).
This page lists the routes that carry them and the rules behind them.

This is the first version of the control plane and feed described in
[architecture.md](architecture.md#5-components). It covers Fine Print and the first stage of Stop
Hunt (Trader models against a scripted market, no Hunters). It has no on-chain part, no crowd
features and no wallet sign-in yet.

## Who is calling

| Caller | Credential | May |
| --- | --- | --- |
| Organizer | See below | Everything under `/api/admin` |
| Player | A seat token: `X-Botshot-Token: <token>` | Read and write its own seat under `/api/me` |
| Spectator | None | Read public match state and the public feed |

A player gets a seat token once, when joining. The token names one seat in one match.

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
| `GET /api/status` | `Status` | `mtx_revision` is the MTX commit the build is pinned to, whether or not MTX is linked in; `Catalog.markets` says whether the MTX market can be used |
| `GET /api/catalog` | `Catalog` | Games, settings forms, presets, markets, scenarios, models |
| `GET /api/matches` | `MatchSummary[]` | Every match that is not a draft, newest first |
| `GET /api/matches/:id` | `MatchView` | Drafts are `not_found` here |
| `POST /api/join` | `JoinResponse` | Body `JoinRequest`. Needs the match in `registration` with a free seat |
| `WS /api/matches/:id/feed` | `FeedMessage` stream | See [The feed](#the-feed) |
| `GET /api/samples/:name` | A sample Stop Hunt model file | The names in `Catalog.stop_hunt.samples` |

### Player (seat token)

| Route | Returns | Notes |
| --- | --- | --- |
| `GET /api/me` | `Me` | |
| `PUT /api/me/entry` | `Me` | Body `EntryRequest`, or a model file as the raw body. Allowed in `registration`, and in Fine Print also in `intermission`; `conflict` otherwise |

### Organizer

| Route | Returns | Notes |
| --- | --- | --- |
| `GET /api/admin/session` | `AdminSession` | `unauthorized` when the caller is not an organizer |
| `GET /api/admin/matches` | `MatchSummary[]` | Includes drafts |
| `POST /api/admin/matches` | `MatchAdminView` | Body `CreateMatchRequest`. Starts in `draft` |
| `GET /api/admin/matches/:id` | `MatchAdminView` | |
| `PATCH /api/admin/matches/:id` | `MatchAdminView` | Body `UpdateMatchRequest`. `draft` and `registration` only |
| `DELETE /api/admin/matches/:id` | 204 | Not while a stage is live |
| `POST /api/admin/matches/:id/seats` | `MatchAdminView` | Body `AddSeatRequest`. Up to the first lock |
| `DELETE /api/admin/matches/:id/seats/:seat` | `MatchAdminView` | Up to the first lock |
| `PUT /api/admin/matches/:id/seats/:seat/entry` | `MatchAdminView` | Same body as `PUT /api/me/entry`: an organizer writing an entry for a seat. Also allowed in `draft` |
| `POST /api/admin/matches/:id/actions` | `MatchAdminView` | Body `ActionRequest`. `conflict` when the phase does not allow it |
| `GET /api/admin/matches/:id/record` | The match record | JSON Lines (`application/x-ndjson`), one frame per line, as a download |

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

## The feed

`WS /api/matches/:id/feed`. The client's first message is a `FeedHello`. The server answers with
a `snapshot` and then streams.

The hello's `token` is a seat token or the organizer key; either is enough on its own. An
organizer the server knows another way (by identity, or because the server is open) sends
`as: "admin"` with no token. No token and no `as` watches as a spectator.

| Message | When | What the client does |
| --- | --- | --- |
| `snapshot` | On connect, when a segment starts, when a stage ends | Replace everything it holds for this match |
| `match` | Whenever the match changes outside a tick: a seat joined, an entry was written, a phase changed | Replace its copy of the match |
| `tick` | Once per step of a live stage | Append each `ArenaTick` to that arena's series; replace the leaderboard |
| `event` | As they happen | Append to the event list |
| `error` | Before the server closes the socket | Show it |

Messages carry `seq`, rising by one. A client that sees a gap reconnects and takes the new
snapshot.

Three tiers decide what a connection is sent:

| Tier | Who | Sees |
| --- | --- | --- |
| `public` | No token | Everything except the fields below |
| `seat` | A seat token | Also its own decisions' `memo` and `raw` |
| `admin` | An organizer | Every seat's `memo` and `raw`; the match as `MatchAdminView` |

Nothing from a scenario's future is ever sent: a price reaches the feed at the step it happens.

`Live.step` and `ArenaTick.step` are the number of the latest step, from 0: the first tick of a
segment is step 0, and a segment of N steps ends after the tick for step N − 1. An event's `text` is one line about
what happened; what a Fine Print model said for spectators is in `decision.say`, not repeated in
`text`.

## What is recorded

Every match has a record: an append-only file of frames, each carrying the SHA-256 of the one
before ([architecture.md](architecture.md#53-match-record)). Entries, locks, every model request
and answer, every decision, every step and every result are frames. `record_head` in a match is
the number and hash of the last one. The organizer can download the whole record.

## Where matches are kept

Under `BOTSHOT_DATA_DIR`, one directory per match: its state, its record and its uploaded
models. When `BOTSHOT_ARCHIVE_DIR` is set, each match is also copied there shortly after every
change, and a server that starts with a match missing from its data directory copies it back.
That is how matches survive on a host whose disk does not, such as Cloud Run with a bucket
mounted as the archive. One server per archive: it is a backup, not shared storage.
