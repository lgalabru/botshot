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
  bracket in Chromium (`bunx playwright install chromium` once). Point it at a real server with
  `BOTSHOT_E2E_URL` and `BOTSHOT_E2E_ADMIN_KEY`; `BOTSHOT_E2E_STAGE_TIMEOUT_MS` bounds each stage
  and `BOTSHOT_E2E_SHOTS=<dir>` saves screenshots of each screen in both themes. Against a real
  server the matches run at the pace of its "Short rehearsal" preset, about four minutes in all;
  `BOTSHOT_E2E_PRESET` (a regular expression on the preset's name) picks another.
