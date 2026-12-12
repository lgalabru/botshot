// Coin Toss's document, typed (the shape is documented at the top of
// crates/botshot-games/src/sandbox/mod.rs). A game's folder starts here: read the doc the Rust
// module (or the mock, for the sandbox) publishes into typed shapes with safe defaults, so the components never
// have to guard against a missing field. The shared conventions (`clock`, `board`) are read by
// the generic helpers; only this game's own fields are read here.

import type { Json } from '../../api/types.ts';

export type Side = 'heads' | 'tails';

export interface Call {
	seat_id: string;
	called: boolean;
	side: Side | null;
	stake: number | null;
	result: 'won' | 'lost' | null;
}

export interface CoinPublic {
	round: { n: number; of: number; phase: string; commitment: string | null; coin: Side | null; salt: string | null; history: Side[]; calls: Call[] };
	crowd: { members: number; backing: Record<string, number>; pot: number };
	stage: { n: number; of: number; rule: string };
}

export interface SeatMine {
	kind: 'seat';
	stack: number;
	call: { side: Side; stake: number } | null;
	right: number;
	wrong: number;
	out: boolean;
}

export interface SpectatorMine {
	kind: 'spectator';
	balance: number;
	backing: { seat_id: string; amount: number } | null;
	won: number;
}

const obj = (v: unknown): Record<string, unknown> => (v != null && typeof v === 'object' && !Array.isArray(v) ? (v as Record<string, unknown>) : {});
const num = (v: unknown, d = 0) => (typeof v === 'number' && Number.isFinite(v) ? v : d);
const side = (v: unknown): Side | null => (v === 'heads' || v === 'tails' ? v : null);

export function readPublic(pub: Json): CoinPublic {
	const p = obj(pub);
	const r = obj(p.round);
	const c = obj(p.crowd);
	const s = obj(p.stage);
	return {
		round: {
			n: num(r.n, 1),
			of: num(r.of, 1),
			phase: typeof r.phase === 'string' ? r.phase : 'intro',
			commitment: typeof r.commitment === 'string' ? r.commitment : null,
			coin: side(r.coin),
			salt: typeof r.salt === 'string' ? r.salt : null,
			history: Array.isArray(r.history) ? r.history.map(side).filter((x): x is Side => x != null) : [],
			calls: (Array.isArray(r.calls) ? r.calls : []).map((x) => {
				const o = obj(x);
				return {
					seat_id: String(o.seat_id ?? ''),
					called: o.called === true,
					side: side(o.side),
					stake: typeof o.stake === 'number' ? o.stake : null,
					result: o.result === 'won' || o.result === 'lost' ? o.result : null
				};
			})
		},
		crowd: {
			members: num(c.members),
			backing: Object.fromEntries(Object.entries(obj(c.backing)).map(([k, v]) => [k, num(v)])),
			pot: num(c.pot)
		},
		stage: { n: num(s.n, 1), of: num(s.of, 2), rule: typeof s.rule === 'string' ? s.rule : '' }
	};
}

export function readMine(mine: Json | null): SeatMine | SpectatorMine | null {
	const m = obj(mine);
	if (typeof m.stack === 'number') {
		const c = obj(m.call);
		return {
			kind: 'seat',
			stack: m.stack,
			call: side(c.side) ? { side: side(c.side)!, stake: num(c.stake) } : null,
			right: num(m.right),
			wrong: num(m.wrong),
			out: m.out === true
		};
	}
	// The game sends `chips` (and `backing.chips`); the mock calls them `balance` and `amount`.
	const balance = typeof m.chips === 'number' ? m.chips : m.balance;
	if (typeof balance === 'number') {
		const b = obj(m.backing);
		return { kind: 'spectator', balance, backing: typeof b.seat_id === 'string' ? { seat_id: b.seat_id, amount: num(b.chips ?? b.amount) } : null, won: num(m.won) };
	}
	return null;
}
