import { afterEach, describe, expect, mock, test } from 'bun:test';
import { makeAct } from './act.ts';

const realFetch = globalThis.fetch;
afterEach(() => {
	globalThis.fetch = realFetch;
});

describe('act', () => {
	test('sends the action with the token and returns the result', async () => {
		const calls: { url: string; init: RequestInit }[] = [];
		globalThis.fetch = mock(async (url: string, init: RequestInit) => {
			calls.push({ url, init });
			return Response.json({ result: { ok: 1 } });
		}) as unknown as typeof fetch;
		const act = makeAct('m 1', 'tok', { notify: () => {} });
		expect(await act({ type: 'call', side: 'heads' })).toEqual({ ok: 1 });
		expect(calls[0].url).toBe('/api/matches/m%201/act');
		expect((calls[0].init.headers as Record<string, string>)['X-Botshot-Token']).toBe('tok');
		expect(JSON.parse(String(calls[0].init.body))).toEqual({ action: { type: 'call', side: 'heads' } });
	});
	test('a refusal is reported and resolves to null instead of rejecting', async () => {
		globalThis.fetch = mock(async () => Response.json({ error: { code: 'conflict', message: 'No stage is running.' } }, { status: 409 })) as unknown as typeof fetch;
		const seen: string[] = [];
		const act = makeAct('m', null, { notify: (t) => seen.push(t) });
		expect(await act({ type: 'x' })).toBeNull();
		expect(seen).toEqual(['No stage is running.']);
	});
	test('a refusal goes to the caller instead of the toast when it asks', async () => {
		globalThis.fetch = mock(async () => Response.json({ error: { code: 'conflict', message: 'treasury_short: Treasury short by 2,300' } }, { status: 409 })) as unknown as typeof fetch;
		const toasts: string[] = [];
		const inline: string[] = [];
		const act = makeAct('m', 't', { notify: (t) => toasts.push(t) });
		expect(await act({ type: 'hire' }, { onError: (t) => inline.push(t) })).toBeNull();
		expect(inline).toEqual(['treasury_short: Treasury short by 2,300']);
		expect(toasts).toEqual([]);
	});
	test('does nothing during a replay', async () => {
		let called = false;
		globalThis.fetch = mock(async () => {
			called = true;
			return Response.json({});
		}) as unknown as typeof fetch;
		expect(await makeAct('m', 't', { replay: true })({ type: 'x' })).toBeNull();
		expect(called).toBe(false);
	});
});
