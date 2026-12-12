// Demo data for `bun run mock`: a few recorded runs played at high speed the moment the mock
// starts (tagged `harness`, each with a replay, a poster.png and a summary.json, as the harness
// stores them), and a Coin Toss match open for registration. Off with BOTSHOT_MOCK_SEED=0; the
// end-to-end tests turn it off so they start from an empty server.

import { deflateSync } from 'node:zlib';
import type { AdminAction } from '../src/lib/api/types.ts';
import { act, addSeat, allMatches, createMatch, putMedia, view, writeModuleEntry, type MockMatch } from './store.ts';

const RUN_SPEED = 30;

interface Plan {
	game: 'sandbox' | 'stop_hunt';
	name: string;
	settings: Record<string, unknown>;
	seats: (m: MockMatch) => void;
	accent: [number, number, number];
}

const SANDBOX_HOUSE = ['heads_hunter', 'contrarian', 'martingale'];
const PLAYERS = [
	{ name: 'Night Owls', text: 'Patient. Calls tails after two heads.', risk: 'cautious', bias: 'alternate' },
	{ name: 'Quant Pandas', text: 'Bold when ahead, careful when behind.', risk: 'bold', bias: 'random' },
	{ name: 'Gamma Ray', text: 'Always heads. Always.', risk: 'balanced', bias: 'heads' }
];

function sandboxSeats(m: MockMatch, players = PLAYERS.length) {
	SANDBOX_HOUSE.forEach((house_id, i) => addSeat(m, { kind: 'house', house_id, name: ['Heads Hunter', 'The Contrarian', 'Martingale Mike'][i]! }));
	for (const p of PLAYERS.slice(0, players)) {
		addSeat(m, { kind: 'player', name: p.name });
		const seat = m.seats.find((s) => s.name === p.name)!;
		writeModuleEntry(m, seat.id, { kind: 'module', text: p.text, options: { risk: p.risk, bias: p.bias } });
	}
}

const PLANS: Plan[] = [
	{ game: 'stop_hunt', name: 'Stop Hunt · rehearsal run', settings: { market: 'practice', leg_steps: 60, step_seconds: 0.15, break_seconds: 5 }, accent: [80, 160, 230], seats: (m) => {
		for (const [i, id] of ['steady', 'nervous', 'momentum', 'momentum'].entries()) addSeat(m, { kind: 'house', house_id: id, name: ['Steady Eddie', 'Jittery', 'Trend Rider', 'Fast Hands'][i]! });
	} },
	{ game: 'sandbox', name: 'Coin Toss · demo run', settings: { rounds: 6, round_seconds: 5 }, accent: [240, 180, 60], seats: (m) => sandboxSeats(m) },
	{ game: 'sandbox', name: 'Coin Toss · quick test', settings: { rounds: 3, round_seconds: 1.5, chatty: false }, accent: [240, 180, 60], seats: (m) => sandboxSeats(m, 1) }
];

/** Drives one match like an organizer would until it finishes, then stores its run files. */
function drive(m: MockMatch, accent: [number, number, number], started: number): Promise<void> {
	return new Promise((resolve) => {
		const timer = setInterval(() => {
			try {
				const next: AdminAction | null =
					m.phase === 'draft' ? 'open_registration' : m.phase === 'registration' || m.phase === 'intermission' ? 'lock' : m.phase === 'locked' ? 'start' : null;
				if (next) act(m, next);
			} catch {
				// Entries still being checked: try again on the next beat.
			}
			if (m.phase === 'finished' || m.phase === 'cancelled' || Date.now() - started > 120_000) {
				clearInterval(timer);
				finishRun(m, accent);
				resolve();
			}
		}, 150);
	});
}

function finishRun(m: MockMatch, accent: [number, number, number]) {
	// Played fast, listed as if recorded in real time: the run's length is what its replay plays.
	const elapsed = Date.parse(m.updated_at) - Date.parse(m.created_at);
	m.created_at = new Date(Date.parse(m.updated_at) - elapsed * RUN_SPEED).toISOString();
	const v = view(m, { admin: true });
	putMedia(m, 'poster.png', poster(accent, m.id), 'image/png');
	const summary = {
		game: m.game,
		match_id: m.id,
		settings: m.settings,
		seats: v.seats.map((s) => ({ id: s.id, name: s.name, kind: s.kind })),
		standings: v.standings,
		checks: { passed: ['winner exists', 'no feed gaps'], failed: [] }
	};
	putMedia(m, 'summary.json', new TextEncoder().encode(JSON.stringify(summary, null, 2)), 'application/json');
	m.speed = null;
}

export async function seed(): Promise<void> {
	if (allMatches().length) return;
	const open = createMatch({ name: 'Friday night Coin Toss', game: 'sandbox', settings: { rounds: 10, round_seconds: 8 } });
	act(open, 'open_registration');
	SANDBOX_HOUSE.slice(0, 2).forEach((house_id, i) => addSeat(open, { kind: 'house', house_id, name: ['Heads Hunter', 'The Contrarian'][i]! }));

	const runs: Promise<void>[] = [];
	for (const plan of PLANS) {
		try {
			const m = createMatch({ name: plan.name, game: plan.game, settings: plan.settings as never, tags: ['harness', 'demo'] });
			m.speed = RUN_SPEED;
			plan.seats(m);
			runs.push(drive(m, plan.accent, Date.now()));
		} catch (error) {
			console.warn(`seed: ${plan.name}: ${error instanceof Error ? error.message : error}`);
		}
	}
	await Promise.all(runs);
}

// --- A poster still: a dark stage with the game's colour, drawn as a PNG by hand -------------

const CRC = new Uint32Array(256).map((_, n) => {
	let c = n;
	for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
	return c >>> 0;
});
function crc32(bytes: Uint8Array): number {
	let c = 0xffffffff;
	for (const b of bytes) c = CRC[(c ^ b) & 0xff]! ^ (c >>> 8);
	return (c ^ 0xffffffff) >>> 0;
}
function chunk(type: string, data: Uint8Array): Uint8Array {
	const out = new Uint8Array(12 + data.length);
	const dv = new DataView(out.buffer);
	dv.setUint32(0, data.length);
	out.set(new TextEncoder().encode(type), 4);
	out.set(data, 8);
	dv.setUint32(8 + data.length, crc32(out.subarray(4, 8 + data.length)));
	return out;
}

export function poster([r, g, b]: [number, number, number], seedText: string, width = 480, height = 270): Uint8Array {
	let h = 2166136261;
	for (const ch of seedText) h = Math.imul(h ^ ch.charCodeAt(0), 16777619) >>> 0;
	const random = () => ((h = Math.imul(h ^ (h >>> 15), 2246822519) >>> 0) / 2 ** 32);
	// A rising line of bars, like a leaderboard or a price, across a vignette.
	const bars = Array.from({ length: 12 }, (_, i) => 0.25 + 0.6 * ((i / 11) * 0.6 + random() * 0.4));
	const raw = new Uint8Array((width * 3 + 1) * height);
	for (let y = 0; y < height; y++) {
		const row = y * (width * 3 + 1);
		raw[row] = 0;
		for (let x = 0; x < width; x++) {
			const dx = x / width - 0.25;
			const dy = y / height - 0.1;
			const glow = Math.max(0, 1 - Math.sqrt(dx * dx + dy * dy) * 1.6);
			let cr = 11 + r * 0.32 * glow;
			let cg = 14 + g * 0.32 * glow;
			let cb = 22 + b * 0.32 * glow;
			const bar = Math.floor(((x - width * 0.08) / (width * 0.84)) * 12);
			const inBar = bar >= 0 && bar < 12 && ((x - width * 0.08) / (width * 0.84)) * 12 - bar < 0.72;
			if (inBar && y > height * (1 - bars[bar]! * 0.75) - 10 && y < height - 24) {
				const t = bar / 11;
				cr = r * (0.45 + 0.55 * t);
				cg = g * (0.45 + 0.55 * t);
				cb = b * (0.45 + 0.55 * t);
			}
			if (y >= height - 24 && y < height - 21) (cr = r), (cg = g), (cb = b);
			const i = row + 1 + x * 3;
			raw[i] = Math.min(255, cr);
			raw[i + 1] = Math.min(255, cg);
			raw[i + 2] = Math.min(255, cb);
		}
	}
	const header = new Uint8Array(13);
	const dv = new DataView(header.buffer);
	dv.setUint32(0, width);
	dv.setUint32(4, height);
	header.set([8, 2, 0, 0, 0], 8);
	const parts = [new Uint8Array([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', header), chunk('IDAT', deflateSync(raw)), chunk('IEND', new Uint8Array())];
	const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
	let at = 0;
	for (const p of parts) out.set(p, (at += p.length) - p.length);
	return out;
}
