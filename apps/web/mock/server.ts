// Starts the mock in this process. `main.ts` is the command; tests call `startMock` directly.

import { feedHandlers, setAdminKey, type SocketData } from './feed.ts';
import { handle } from './http.ts';
import { startStage } from './runner.ts';
import { setSpeed } from './speed.ts';
import { setStageHooks } from './store.ts';

export interface MockOptions {
	port: number;
	adminKey: string | null;
	speed: number;
}

export function startMock(options: MockOptions) {
	setAdminKey(options.adminKey);
	setSpeed(options.speed);
	setStageHooks({ start: startStage });
	return Bun.serve<SocketData>({
		port: options.port,
		fetch(req, server) {
			const url = new URL(req.url);
			const feed = /^\/api\/matches\/([^/]+)\/feed$/.exec(url.pathname);
			if (feed && req.headers.get('upgrade')?.toLowerCase() === 'websocket') {
				const ok = server.upgrade(req, {
					data: { matchId: decodeURIComponent(feed[1]), tier: 'public', seatId: null, spectatorId: null, seq: 0, ready: false }
				});
				return ok ? undefined : new Response('Upgrade failed', { status: 400 });
			}
			return handle(req, { adminKey: options.adminKey });
		},
		websocket: feedHandlers
	});
}
