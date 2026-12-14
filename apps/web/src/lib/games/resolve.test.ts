import { describe, expect, test } from 'bun:test';
import { GAME_IDS } from '../api/types.ts';
import { GAMES, gameMeta, isArenaGame, nameOf, SLATE } from './meta.ts';
import { resolveUi } from './resolve.ts';

const fallback = { Live: 'GenericLive', Entry: 'GenericEntry', Results: 'GenericResults', Lobby: 'GenericLobby' };

describe('resolveUi', () => {
	test('a game with nothing of its own gets every generic part', () => {
		const r = resolveUi<string>(undefined, fallback, '#123456');
		expect(r).toMatchObject({ ...fallback, accent: '#123456' });
		expect(Object.values(r.custom).every((v) => !v)).toBe(true);
	});
	test('a game keeps what it wrote and falls back for the rest', () => {
		const r = resolveUi<string>({ accent: '#fff', Live: 'CoinLive', Results: 'CoinResults' }, fallback, '#000');
		expect(r.Live).toBe('CoinLive');
		expect(r.Results).toBe('CoinResults');
		expect(r.Entry).toBe('GenericEntry');
		expect(r.Lobby).toBe('GenericLobby');
		expect(r.accent).toBe('#fff');
		expect(r.custom).toEqual({ Live: true, Entry: false, Results: true, Lobby: false });
	});
	test('an accent comes from the slate when the game has none', () => {
		expect(resolveUi<string>({ Live: 'X' }, fallback, '#abc').accent).toBe('#abc');
	});
});

describe('the slate', () => {
	test('has all twelve formats in Games.md order, plus the sandbox', () => {
		expect(SLATE.map((g) => g.number)).toEqual([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
		expect(GAMES.map((g) => g.id).sort()).toEqual([...GAME_IDS].sort());
	});
	test('knows which games are arena games', () => {
		expect(isArenaGame('fine_print')).toBe(true);
		expect(isArenaGame('stop_hunt')).toBe(true);
		expect(GAMES.filter((g) => g.engine === 'arena').length).toBe(2);
		expect(SLATE.filter((g) => g.engine === 'arena').length).toBe(0);
		expect(isArenaGame('stop_hunt_full')).toBe(false);
		expect(isArenaGame('sandbox')).toBe(false);
	});
	test('a retired version leaves the slate but keeps its name, so its matches still read', () => {
		expect(SLATE.some((g) => g.id === 'fine_print')).toBe(false);
		expect(SLATE.find((g) => g.number === 7)?.id).toBe('fine_print_shared');
		expect(nameOf('fine_print')).toBe('Fine Print');
		expect(gameMeta('fine_print')?.retired).toBe(true);
		expect(SLATE.map((g) => g.id)).toContain('stop_hunt_full');
		expect(SLATE.map((g) => g.id)).not.toContain('stop_hunt');
		expect(nameOf('stop_hunt')).toBe('Stop Hunt (first stage)');
	});
	test('names unknown ids as themselves', () => {
		expect(nameOf('table_stakes')).toBe('Table Stakes');
		expect(nameOf('mystery')).toBe('mystery');
		expect(gameMeta('mystery')).toBeNull();
	});
	test('every glyph is plain SVG markup with no script', () => {
		for (const g of GAMES) {
			expect(g.glyph).not.toMatch(/script|on\w+=/i);
			expect(g.accent).toMatch(/^#[0-9a-f]{6}$/i);
		}
	});
});
