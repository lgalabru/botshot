// The mock's HTTP routes (docs/api.md, "Routes").

import { existsSync, statSync } from 'node:fs';
import { join, normalize, resolve } from 'node:path';
import type { Status } from '../src/lib/api/types.ts';
import type { GameAction } from '../src/lib/api/types.ts';
import { catalog, gatewayModels } from './catalog.ts';
import { replayFile } from './feed.ts';
import * as store from './store.ts';
import { fail, MockError } from './util.ts';

const startedAt = Math.floor(Date.now() / 1000);
const BUILD_DIR = resolve(import.meta.dir, '../build');

export interface HttpConfig {
	adminKey: string | null;
}

const json = (body: unknown, status = 200) => Response.json(body, { status });

function bearer(req: Request): string | null {
	const own = req.headers.get('x-botshot-token')?.trim();
	if (own) return own;
	const header = req.headers.get('authorization') ?? '';
	const match = /^Bearer\s+(.+)$/i.exec(header);
	return match ? match[1].trim() : null;
}

async function body<T>(req: Request): Promise<T> {
	try {
		return (await req.json()) as T;
	} catch {
		throw fail.badRequest('The body is not valid JSON.');
	}
}

function requireAdmin(req: Request, config: HttpConfig): void {
	if (config.adminKey == null) return;
	const token = bearer(req);
	if (!token) throw fail.unauthorized('Organizer key required.');
	if (token !== config.adminKey) throw fail.unauthorized('That organizer key is not right.');
}

function requireSeat(req: Request) {
	const token = bearer(req);
	if (!token) throw fail.unauthorized('Seat token required.');
	const found = store.findByToken(token);
	if (!found) throw fail.unauthorized('That seat token is not known.');
	return found;
}

async function writeEntryFrom(req: Request, m: store.MockMatch, seatId: string): Promise<void> {
	const type = req.headers.get('content-type') ?? '';
	if (type.startsWith('application/octet-stream')) {
		const bytes = new Uint8Array(await req.arrayBuffer());
		store.writeModel(m, seatId, req.headers.get('x-filename') ?? 'model.onnx', bytes);
	} else {
		store.writeEntry(m, seatId, await body(req));
	}
}

function serveApp(path: string): Response {
	if (!existsSync(BUILD_DIR)) {
		return new Response('The mock serves only the API. Run `bun run dev` for the app, or `bun run build` first.', { status: 404 });
	}
	const file = normalize(join(BUILD_DIR, decodeURIComponent(path)));
	if (file.startsWith(BUILD_DIR) && existsSync(file) && statSync(file).isFile()) return new Response(Bun.file(file));
	return new Response(Bun.file(join(BUILD_DIR, 'index.html')), { headers: { 'content-type': 'text/html; charset=utf-8' } });
}

type Handler = (req: Request, params: string[], config: HttpConfig) => Promise<Response> | Response;
const routes: [string, RegExp, Handler][] = [];
const route = (method: string, pattern: string, handler: Handler) =>
	routes.push([method, new RegExp(`^${pattern.replace(/:\w+/g, '([^/]+)')}$`), handler]);

route('GET', '/health', () => new Response('ok'));
route('GET', '/api/status', (_req, _p, config) =>
	json({
		service: 'botshot',
		stage: 'mock',
		version: '0.0.0-mock',
		revision: null,
		mtx_revision: 'none (mock server)',
		started_at_unix: startedAt,
		uptime_seconds: Math.floor(Date.now() / 1000) - startedAt,
		runs_matches: true,
		admin_auth: config.adminKey == null ? 'open' : 'required',
		models: gatewayModels,
		runtime: { cloud_run_service: null, cloud_run_revision: null, memory_limit_bytes: null }
	} satisfies Status)
);
route('GET', '/api/catalog', () => json(catalog));
route('GET', '/api/matches', () => json(store.allMatches().filter((m) => m.phase !== 'draft').map(store.summary)));
route('GET', '/api/matches/:id', (_req, [id]) => {
	const m = store.getMatch(id);
	if (m.phase === 'draft') throw fail.notFound('No match with that id.');
	return json(store.view(m));
});
route('POST', '/api/join', async (req) => {
	const { code, team_name } = await body<{ code: string; team_name: string }>(req);
	const { m, seat, token } = store.join(code, team_name);
	return json({ match_id: m.id, seat_id: seat.id, token });
});
route('GET', '/api/samples/:name', (_req, [name]) => {
	const sample = catalog.stop_hunt.samples.find((s) => s.name === name);
	if (!sample) throw fail.notFound('No such sample.');
	const bytes = new TextEncoder().encode(`botshot mock placeholder: ${name}. This is not an ONNX model.\n`);
	return new Response(bytes, {
		headers: { 'content-type': 'application/octet-stream', 'content-disposition': `attachment; filename="${name}"` }
	});
});

route('GET', '/api/me', (req) => {
	const { m, seatId } = requireSeat(req);
	return json({ seat_id: seatId, match: store.view(m, { seatId }) });
});
route('PUT', '/api/me/entry', async (req) => {
	const { m, seatId } = requireSeat(req);
	if (store.isModule(m)) return json(store.writeModuleEntry(m, seatId, await body(req)));
	await writeEntryFrom(req, m, seatId);
	return json({ seat_id: seatId, match: store.view(m, { seatId }) });
});
route('PUT', '/api/me/entry/files/:slot', async (req, [slot]) => {
	const { m, seatId } = requireSeat(req);
	if (!store.isModule(m)) throw fail.badRequest('This game has no entry files.');
	const filename = new URL(req.url).searchParams.get('filename') ?? slot;
	return json(store.writeModuleFile(m, seatId, slot, filename, new Uint8Array(await req.arrayBuffer())));
});
route('DELETE', '/api/me/entry/files/:slot', (req, [slot]) => {
	const { m, seatId } = requireSeat(req);
	return json(store.removeModuleFile(m, seatId, slot));
});

// --- The crowd, actions, replay and media (docs/platform.md, sections 4, 5 and 8) ---

route('POST', '/api/matches/:id/crowd', async (req, [id]) => {
	const m = store.getMatch(id);
	const { name } = await body<{ name: unknown }>(req);
	const s = store.joinCrowd(m, name);
	return json({ match_id: m.id, spectator_id: s.id, token: s.token, name: s.name });
});
route('GET', '/api/crowd/me', (req) => {
	const token = bearer(req);
	const found = token ? store.findSpectator(token) : null;
	if (!found) throw fail.unauthorized('That spectator token is not known.');
	return json({ spectator_id: found.spectator.id, name: found.spectator.name, match: store.view(found.m) });
});
route('POST', '/api/matches/:id/act', async (req, [id], config) => {
	const m = store.getMatch(id);
	const token = bearer(req);
	let actor: store.Actor;
	const seat = token ? store.findByToken(token) : null;
	const spectator = token && !seat ? store.findSpectator(token) : null;
	if (seat) {
		if (seat.m !== m) throw fail.forbidden('That seat belongs to another match.');
		actor = { kind: 'seat', seatId: seat.seatId };
	} else if (spectator) {
		if (spectator.m !== m) throw fail.forbidden('That spectator belongs to another match.');
		actor = { kind: 'spectator', spectatorId: spectator.spectator.id };
	} else if ((config.adminKey == null && !token) || (token != null && token === config.adminKey)) {
		actor = { kind: 'organizer' };
	} else {
		throw fail.unauthorized(token ? 'That token is not known.' : 'Join the match or the crowd to act.');
	}
	const { action } = await body<{ action: GameAction }>(req);
	if (!action || typeof action.type !== 'string') throw fail.badRequest('An action needs a type.');
	if (!m.module || (m.phase !== 'running' && m.phase !== 'paused')) throw fail.conflict('No stage is running.');
	return json({ result: m.module.act(actor, action) });
});
route('GET', '/api/matches/:id/replay', (_req, [id]) => {
	const m = store.getMatch(id);
	const text = m.phase === 'draft' ? null : replayFile(m, 'public');
	if (!text) throw fail.notFound('This match has no replay yet.');
	return new Response(text, { headers: { 'content-type': 'application/x-ndjson' } });
});
route('GET', '/api/admin/matches/:id/replay', (req, [id], config) => {
	requireAdmin(req, config);
	const text = replayFile(store.getMatch(id), 'admin');
	if (!text) throw fail.notFound('This match has no replay yet.');
	return new Response(text, { headers: { 'content-type': 'application/x-ndjson' } });
});
route('GET', '/api/matches/:id/media', (_req, [id]) => json(store.view(store.getMatch(id)).media));
route('GET', '/api/matches/:id/media/:name', (req, [id, name]) => {
	const file = store.getMatch(id).media.get(name);
	if (!file) throw fail.notFound('No such file.');
	const total = file.bytes.length;
	const headers: Record<string, string> = { 'content-type': file.content_type, 'accept-ranges': 'bytes' };
	// Video players seek with range requests.
	const range = /^bytes=(\d*)-(\d*)$/.exec(req.headers.get('range') ?? '');
	if (range && total > 0) {
		const start = range[1] ? Number(range[1]) : Math.max(0, total - Number(range[2]));
		const end = range[1] && range[2] ? Math.min(total - 1, Number(range[2])) : total - 1;
		if (start >= total || start > end) return new Response(null, { status: 416, headers: { 'content-range': `bytes */${total}` } });
		return new Response(new Blob([file.bytes.slice(start, end + 1) as Uint8Array<ArrayBuffer>]), {
			status: 206,
			headers: { ...headers, 'content-range': `bytes ${start}-${end}/${total}`, 'content-length': String(end - start + 1) }
		});
	}
	return new Response(new Blob([file.bytes as Uint8Array<ArrayBuffer>]), { headers: { ...headers, 'content-length': String(total) } });
});
route('PUT', '/api/admin/matches/:id/media/:name', async (req, [id, name], config) => {
	requireAdmin(req, config);
	const m = store.getMatch(id);
	return json(store.putMedia(m, name, new Uint8Array(await req.arrayBuffer()), req.headers.get('content-type') ?? 'application/octet-stream'));
});

route('GET', '/api/admin/session', (req, _p, config) => {
	requireAdmin(req, config);
	return json({ via: config.adminKey == null ? 'open' : 'key', identity: null });
});
route('GET', '/api/admin/matches', (req, _p, config) => {
	requireAdmin(req, config);
	return json(store.allMatches().map(store.summary));
});
route('POST', '/api/admin/matches', async (req, _p, config) => {
	requireAdmin(req, config);
	return json(store.adminView(store.createMatch(await body(req))));
});
route('GET', '/api/admin/matches/:id', (req, [id], config) => {
	requireAdmin(req, config);
	return json(store.adminView(store.getMatch(id)));
});
route('PATCH', '/api/admin/matches/:id', async (req, [id], config) => {
	requireAdmin(req, config);
	const m = store.getMatch(id);
	store.updateMatch(m, await body(req));
	return json(store.adminView(m));
});
route('DELETE', '/api/admin/matches/:id', (req, [id], config) => {
	requireAdmin(req, config);
	store.deleteMatch(store.getMatch(id));
	return new Response(null, { status: 204 });
});
route('POST', '/api/admin/matches/:id/seats', async (req, [id], config) => {
	requireAdmin(req, config);
	const m = store.getMatch(id);
	store.addSeat(m, await body(req));
	return json(store.adminView(m));
});
route('DELETE', '/api/admin/matches/:id/seats/:seat', (req, [id, seat], config) => {
	requireAdmin(req, config);
	const m = store.getMatch(id);
	store.removeSeat(m, seat);
	return json(store.adminView(m));
});
route('PUT', '/api/admin/matches/:id/seats/:seat/entry', async (req, [id, seat], config) => {
	requireAdmin(req, config);
	const m = store.getMatch(id);
	if (store.isModule(m)) return json(store.writeModuleEntry(m, seat, await body(req)));
	await writeEntryFrom(req, m, seat);
	return json(store.adminView(m));
});
route('PUT', '/api/admin/matches/:id/seats/:seat/entry/files/:slot', async (req, [id, seat, slot], config) => {
	requireAdmin(req, config);
	const m = store.getMatch(id);
	const filename = new URL(req.url).searchParams.get('filename') ?? slot;
	return json(store.writeModuleFile(m, seat, slot, filename, new Uint8Array(await req.arrayBuffer())));
});
route('DELETE', '/api/admin/matches/:id/seats/:seat/entry/files/:slot', (req, [id, seat, slot], config) => {
	requireAdmin(req, config);
	return json(store.removeModuleFile(store.getMatch(id), seat, slot));
});
route('POST', '/api/admin/matches/:id/actions', async (req, [id], config) => {
	requireAdmin(req, config);
	const m = store.getMatch(id);
	const { action } = await body<{ action: Parameters<typeof store.act>[1] }>(req);
	store.act(m, action);
	return json(store.adminView(m));
});
route('GET', '/api/admin/matches/:id/record', (req, [id], config) => {
	requireAdmin(req, config);
	const m = store.getMatch(id);
	const lines = m.frames.map((f) => JSON.stringify(f)).join('\n') + '\n';
	return new Response(lines, {
		headers: {
			'content-type': 'application/x-ndjson',
			'content-disposition': `attachment; filename="${m.id}.record.jsonl"`
		}
	});
});

export async function handle(req: Request, config: HttpConfig): Promise<Response> {
	const url = new URL(req.url);
	const path = url.pathname.length > 1 ? url.pathname.replace(/\/$/, '') : url.pathname;
	try {
		let pathMatched = false;
		for (const [method, pattern, handler] of routes) {
			const found = pattern.exec(path);
			if (!found) continue;
			pathMatched = true;
			if (method !== req.method) continue;
			return await handler(req, found.slice(1).map(decodeURIComponent), config);
		}
		if (pathMatched) return json({ error: { code: 'bad_request', message: `${req.method} is not allowed here.` } }, 405);
		if (path.startsWith('/api')) throw fail.notFound('No such route.');
		return serveApp(path);
	} catch (error) {
		if (error instanceof MockError) return json({ error: { code: error.code, message: error.message } }, error.status);
		console.error(error);
		return json({ error: { code: 'internal', message: 'The mock failed; see its console.' } }, 500);
	}
}
