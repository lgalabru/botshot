# botshot web

The browser app for organizers, players and spectators: SvelteKit (Svelte 5), built as a static
single-page app that `botshot-server` serves from `apps/web/build`. The HTTP and feed contract is
`src/lib/api/types.ts`, mirrored from `docs/api.md`.

- Needs Bun 1.3 and Node 22 or later. Bun installs packages, runs the scripts and the tests;
  Vite itself runs under Node, which is what `bun run` does when Node is installed. Without
  Node, Vite runs under Bun's own runtime, and Bun 1.3.14 often crashes at the end of the build.
- `bun install`, then `bun run dev` serves on :5173 and proxies `/api` (including the WebSocket)
  and `/health` to `BOTSHOT_API` (default `http://localhost:8080`).
- `bun run mock` runs an in-memory stand-in for the server on :8080 (anyone may organize unless
  `BOTSHOT_ADMIN_KEY` is set; also `BOTSHOT_MOCK_PORT`, `BOTSHOT_MOCK_SPEED`). Fixture data, not an engine.
- `bun run check` type-checks; `bun run build` writes `build/`; `bun run test` runs the unit tests.
- `bun run e2e` builds, starts the mock on :4180 and plays a full Fine Print match and a Stop Hunt
  bracket in Chromium (`bunx playwright install chromium` once). Chromium is pointed at the
  DejaVu fonts in `node_modules` (`e2e/fonts.ts`, shared with the harness), so it runs on a
  machine with no system fonts; `FONTCONFIG_FILE` overrides it. Point it at a real server with
  `BOTSHOT_E2E_URL` and `BOTSHOT_E2E_ADMIN_KEY`; `BOTSHOT_E2E_STAGE_TIMEOUT_MS` bounds each stage
  and `BOTSHOT_E2E_SHOTS=<dir>` saves screenshots of each screen in both themes. Against a real
  server the matches run at the pace of its "Short rehearsal" preset, about four minutes in all;
  `BOTSHOT_E2E_PRESET` (a regular expression on the preset's name) picks another.
- `bun run mock` also seeds demo data unless `BOTSHOT_MOCK_SEED=0`: three recorded runs (tagged
  `harness`, each with a replay, `poster.png` and `summary.json`), played fast at start-up, and a
  Coin Toss match open for registration. The end-to-end tests start it empty.

## Pages

| Route | What |
| --- | --- |
| `/` | Live and upcoming matches, recent recorded runs, and the slate: all twelve formats, lit where the server's catalog has the game (Create, Watch), "not built yet" otherwise |
| `/watch/<id>` | Live, Results, Replay (when `has_replay`), Recording or Files (when it has media), and "Join the crowd" for games with a crowd. `?replay=1&t=<s>&speed=<n>&autoplay=1` opens the replay at a moment; `&tier=admin` asks for the admin tier; `?tab=recording` opens the video; `?broadcast=1` draws only the stage at exactly 1600×900, for recording |
| `/play/<id>` | A seat's dashboard: its entry (the generic form, or the game's own), the live view with its actions, results |
| `/admin/matches/<id>` | The organizer console: seats and built-in seats, entries for any seat, phase actions, live view with organizer actions, results, replay, files, and Inspect (the admin-tier document as a tree) |
| `/runs` | Recorded runs by game, newest first, with poster, result, length, Replay and Recording |
| `/dev/show` | The show kit gallery: every component with fake data and buttons for the big moments |

## Adding a game's UI

A game that is in the server's catalog works with no web code at all: the generic live view draws
`doc.public.clock`, `doc.public.board`, chat, series and the event timeline; the entry form is
built from `GameInfo.entry`; the results table from `ModuleStageResult`. To give it a face:

1. Make `src/lib/games/<game_id>/` with an `index.ts` that default-exports a `GameUi`
   (`src/lib/games/types.ts`): `id`, `accent`, `Live`, and optionally `Entry`, `Results`, `Lobby`.
2. List it once in `src/lib/games/registry.ts`. If the format is new, add it to `meta.ts` too.
3. `Live` gets `LiveProps`: `match`, `doc`, `viewer` (`tier`, `seat_id`, `spectator_id`), `act`,
   `replay`, plus `seatName`, `rate` (a replay's speed, for countdowns) and `broadcast`. Draw no
   controls while `replay` or `broadcast` is true. `act` never rejects: a refusal is shown as a
   toast and resolves to null.

`src/lib/games/sandbox/` (Coin Toss, played by the mock) is the worked example: `view.ts` reads
its document with types, `Live.svelte` lays out board, chart, coin, calls, chat and crawl from the
show kit, and its control dock covers seats, the crowd and organizers.

## The show kit

`src/lib/show/` holds what game views share, built for a broadcast look in both themes:
`Countdown` (ring, urgency in the last ten seconds, runs at the replay's rate), `Board` (animated
reordering, deltas, busts, winner), `Ticker` (log or crawl), `ChatFeed`, `SeatAvatar` and
`SeatBadge`, `Banner` (a queue of moments; a winner is never dropped), `Stat`, `TickNumber`,
`Sparkline`, `PriceChart` and `DepthChart` (uPlot), `StageStrip`, `Reveal`, `Confetti`.
A seat's colour and glyph come from its id (`seats.ts`): twelve theme-tuned colours, `--seat-0`
to `--seat-11` in `app.css`, and the live view gives the seats of one match distinct ones.
Everything honours `prefers-reduced-motion`. `games/generic/Moments.svelte` turns new document
events (stage start, elimination, winner, ruling) into banners and confetti.

## Replay

`GET /api/matches/<id>/replay` is NDJSON: a header, then `{ t, msg }` lines of feed messages.
`src/lib/replay/replay.ts` plays it through the same feed reducer as the live view on a virtual
clock; seeking resets to the last snapshot before the target and fast-forwards. The player has
play and pause, 1 to 16×, a scrubber with markers for notable events, and keys: space or K,
arrows or J/L (5 s, Shift for 30 s), Home/End, 1–5 for speeds. Organizers can switch to the
admin-tier recording. Actions are disabled during a replay.
