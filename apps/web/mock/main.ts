// `bun run mock`: an in-memory stand-in for botshot-server, for developing and testing the web
// app. It implements docs/api.md well enough to drive every screen; it is not an engine.
//
//   BOTSHOT_MOCK_PORT   port to listen on (default 8080)
//   BOTSHOT_ADMIN_KEY   require this organizer key; unset, anyone is an organizer
//   BOTSHOT_MOCK_SPEED  run stage clocks this many times faster (default 1)
//   BOTSHOT_MOCK_SEED   0 starts empty; otherwise a few recorded runs and an open match are made
//
// When `build/` exists it also serves the built app, falling back to index.html, as the real
// server does.

import { seed } from './seed.ts';
import { startMock } from './server.ts';

const adminKey = process.env.BOTSHOT_ADMIN_KEY?.trim() || null;
const speed = Number(process.env.BOTSHOT_MOCK_SPEED ?? 1);
const server = startMock({ port: Number(process.env.BOTSHOT_MOCK_PORT ?? 8080), adminKey, speed });

console.log(
	`botshot mock on http://localhost:${server.port} · organizer ${adminKey ? 'key required' : 'open to anyone'}` +
		(speed !== 1 ? ` · clocks ×${speed}` : '')
);

if (process.env.BOTSHOT_MOCK_SEED !== '0') {
	seed().then(
		() => console.log('demo runs seeded'),
		(error) => console.warn(`seeding failed: ${error instanceof Error ? error.message : error}`)
	);
}
