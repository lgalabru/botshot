// Drives the mock through whole matches over HTTP and the feed, so the fixture the end-to-end
// tests rely on is itself checked.

import { afterAll, describe, expect, test } from 'bun:test';
import type { FeedMessage, JoinResponse, MatchAdminView, Me } from '../src/lib/api/types.ts';
import { startMock } from './server.ts';

const KEY = 'test-key';
const server = startMock({ port: 0, adminKey: KEY, speed: 40 });
const base = `http://localhost:${server.port}`;
afterAll(() => server.stop(true));

async function call<T>(method: string, path: string, body?: unknown, token: string | null = KEY): Promise<{ status: number; data: T }> {
	const res = await fetch(base + path, {
		method,
		headers: { ...(token ? { authorization: `Bearer ${token}` } : {}), ...(body ? { 'content-type': 'application/json' } : {}) },
		body: body ? JSON.stringify(body) : undefined
	});
	const text = await res.text();
	return { status: res.status, data: (text ? JSON.parse(text) : null) as T };
}

/** Collects feed messages until `until` returns true. */
function watch(matchId: string, hello: object, until: (m: FeedMessage, all: FeedMessage[]) => boolean, timeoutMs = 20_000) {
	return new Promise<FeedMessage[]>((resolve, reject) => {
		const ws = new WebSocket(`ws://localhost:${server.port}/api/matches/${matchId}/feed`);
		const all: FeedMessage[] = [];
		const timer = setTimeout(() => {
			ws.close();
			reject(new Error(`timed out after ${all.length} messages`));
		}, timeoutMs);
		ws.onopen = () => ws.send(JSON.stringify(hello));
		ws.onmessage = (ev) => {
			const msg = JSON.parse(String(ev.data)) as FeedMessage;
			all.push(msg);
			if (until(msg, all)) {
				clearTimeout(timer);
				ws.close();
				resolve(all);
			}
		};
	});
}

describe('organizer access', () => {
	test('admin routes need the key', async () => {
		expect((await call('GET', '/api/admin/session', undefined, null)).status).toBe(401);
		expect((await call('GET', '/api/admin/session', undefined, 'wrong')).status).toBe(401);
		expect((await call('GET', '/api/admin/session')).data).toEqual({ via: 'key', identity: null });
	});
	test('status says a key is required', async () => {
		expect((await call<{ admin_auth: string }>('GET', '/api/status')).data.admin_auth).toBe('required');
	});
});

describe('Fine Print', () => {
	test('from draft to finished, with entries, a lock, ticks and results', async () => {
		const created = await call<MatchAdminView>('POST', '/api/admin/matches', {
			name: 'Unit FP',
			game: 'fine_print',
			settings: { heats: 2, scenarios: ['trend', 'range'], runs: 2, turns: 4, steps_per_turn: 3, step_seconds: 0.1 }
		});
		expect(created.status).toBe(200);
		const m = created.data;
		expect(m.phase).toBe('draft');
		expect(m.seats.filter((s) => s.kind === 'baseline').length).toBe(3);
		expect(m.allowed_actions).toEqual(['open_registration', 'cancel']);
		// A draft is invisible to the public.
		expect((await call('GET', `/api/matches/${m.id}`, undefined, null)).status).toBe(404);

		await call('POST', `/api/admin/matches/${m.id}/actions`, { action: 'open_registration' });
		const joined = await call<JoinResponse>('POST', '/api/join', { code: m.join_code, team_name: 'Kestrel' }, null);
		expect(joined.status).toBe(200);
		const token = joined.data.token;

		const tooBig = await call('PUT', '/api/me/entry', { kind: 'prompt', text: '🚀'.repeat(176) }, token);
		expect(tooBig.status).toBe(413);

		const mine = await call<Me>('PUT', '/api/me/entry', { kind: 'prompt', text: 'Buy dips, sell rips.' }, token);
		expect(mine.data.match.entries[0]).toMatchObject({ kind: 'prompt', bytes: 20, duplicate_of: null });

		let admin = (await call<MatchAdminView>('GET', `/api/admin/matches/${m.id}`)).data;
		expect(admin.blockers.join(' ')).toContain('at least two seats');
		expect((await call('POST', `/api/admin/matches/${m.id}/actions`, { action: 'lock' })).status).toBe(409);

		admin = (await call<MatchAdminView>('POST', `/api/admin/matches/${m.id}/seats`, { name: 'Heron', kind: 'player' })).data;
		const heron = admin.seats.find((s) => s.name === 'Heron')!;
		admin = (await call<MatchAdminView>('PUT', `/api/admin/matches/${m.id}/seats/${heron.id}/entry`, { kind: 'prompt', text: 'Buy dips, sell rips.' })).data;
		expect(admin.entries.find((e) => e.seat_id === heron.id)).toMatchObject({ duplicate_of: joined.data.seat_id });
		expect(admin.blockers).toEqual([]);

		await call('POST', `/api/admin/matches/${m.id}/actions`, { action: 'lock' });
		const started = await call<MatchAdminView>('POST', `/api/admin/matches/${m.id}/actions`, { action: 'start' });
		expect(started.data.phase).toBe('running');

		const seen = await watch(m.id, { type: 'hello', token }, (msg) => msg.type === 'snapshot' && msg.match.phase === 'intermission');
		const seqs = seen.filter((x) => x.type !== 'error').map((x) => (x as { seq: number }).seq);
		for (let i = 1; i < seqs.length; i++) expect(seqs[i]).toBe(seqs[i - 1] + 1);
		expect(seen[0]).toMatchObject({ type: 'snapshot', tier: 'seat', seat_id: joined.data.seat_id });
		expect(seen.some((x) => x.type === 'tick')).toBe(true);
		// Memos reach only their own seat.
		const decisions = seen.flatMap((x) => (x.type === 'event' && x.event.decision ? [x.event] : []));
		for (const e of decisions) expect('memo' in e.decision! ).toBe(e.seat_id === joined.data.seat_id);

		const after = (await call<MatchAdminView>('GET', `/api/admin/matches/${m.id}`)).data;
		expect(after.results.length).toBe(1);
		const rows = after.results[0].rows;
		expect(rows.find((r) => r.seat_id === heron.id)?.note).toContain('identical');
		expect(rows.filter((r) => r.ranked).length).toBe(1);
		expect(after.stage).toBe(1);

		await call('POST', `/api/admin/matches/${m.id}/actions`, { action: 'lock' });
		const carried = (await call<MatchAdminView>('GET', `/api/admin/matches/${m.id}`)).data.entries.filter((e) => e.stage === 1);
		expect(carried.every((e) => e.kind === 'prompt' && e.carried)).toBe(true);
		await call('POST', `/api/admin/matches/${m.id}/actions`, { action: 'start' });
		await watch(m.id, { type: 'hello', as: 'admin', token: KEY }, (msg) => msg.type === 'snapshot' && msg.match.phase === 'finished');
		const done = (await call<MatchAdminView>('GET', `/api/admin/matches/${m.id}`)).data;
		expect(done.results.length).toBe(2);
		expect(done.standings[0].rank).toBe(1);

		const record = await fetch(`${base}/api/admin/matches/${m.id}/record`, { headers: { authorization: `Bearer ${KEY}` } });
		const frames = (await record.text()).trim().split('\n').map((l) => JSON.parse(l));
		for (let i = 1; i < frames.length; i++) expect(frames[i].prev).toBe(frames[i - 1].hash);
		expect(frames.at(-1).hash).toBe(done.record_head!.hash);
	}, 30_000);
});

describe('Stop Hunt', () => {
	test('built-in traders play a bracket to a champion', async () => {
		const m = (
			await call<MatchAdminView>('POST', '/api/admin/matches', {
				name: 'Unit SH',
				game: 'stop_hunt',
				settings: { leg_steps: 20, step_seconds: 0.05, break_seconds: 0 }
			})
		).data;
		for (const [name, house_id] of [['A', 'steady'], ['B', 'nervous'], ['C', 'momentum']]) {
			await call('POST', `/api/admin/matches/${m.id}/seats`, { name, kind: 'house', house_id });
		}
		await call('POST', `/api/admin/matches/${m.id}/actions`, { action: 'open_registration' });
		const locked = (await call<MatchAdminView>('POST', `/api/admin/matches/${m.id}/actions`, { action: 'lock' })).data;
		expect(locked.bracket!.rounds.map((r) => r.label)).toEqual(['Semi-finals', 'Final']);
		expect(locked.bracket!.rounds[0].pairings.filter((p) => p.decided_by === 'bye').length).toBe(1);

		for (let round = 0; round < 2; round++) {
			await call('POST', `/api/admin/matches/${m.id}/actions`, { action: 'start' });
			const want = round === 0 ? 'intermission' : 'finished';
			const seen = await watch(m.id, { type: 'hello' }, (msg) => msg.type === 'snapshot' && msg.match.phase === want);
			expect(seen.some((x) => x.type === 'snapshot' && x.live?.segment === 'break')).toBe(true);
			if (round === 0) await call('POST', `/api/admin/matches/${m.id}/actions`, { action: 'lock' });
		}
		const done = (await call<MatchAdminView>('GET', `/api/admin/matches/${m.id}`)).data;
		expect(done.phase).toBe('finished');
		expect(done.bracket!.champion).not.toBeNull();
		expect(done.standings[0].seat_id).toBe(done.bracket!.champion!);
	}, 30_000);
});
