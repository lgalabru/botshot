import { describe, expect, test } from 'bun:test';
import type { DocEvent, Json, ModuleStageResult } from '../../api/types.ts';
import type { Deal, PitPublic, RoomLine, SpectatorMine } from './types.ts';
import {
	backProblem,
	bagEntries,
	beatClock,
	bluffPaid,
	chips,
	entryLine,
	entryWords,
	extendTo,
	kindShape,
	KIND_ORDER,
	matchTotals,
	offerViews,
	openOffers,
	pitMoments,
	postProblem,
	progressLines,
	readAdmin,
	readMine,
	readPublic,
	readSettings,
	refusalWords,
	resultWords,
	revealEdges,
	ringPoints,
	sealWords,
	roomItems,
	roundLines,
	roundStory,
	talkOf,
	targetPips,
	trimRoom,
	type RoomItem
} from './view.ts';

const ev = (id: number, at_ms: number, kind: string, data: Json = null, text = '', seat_id: string | null = null): DocEvent => ({ id, at_ms, kind, text, seat_id, data, private: false });

const line = (id: number, at_ms: number, from: string, extra: Partial<RoomLine> = {}): RoomLine => ({
	id,
	at_ms,
	beat: 1,
	by: 'seat',
	from,
	name: from,
	text: 'hi',
	claims: [],
	bluff: null,
	order_like: false,
	paid: null,
	struck: false,
	...extra
});

const deal = (id: number, offer_id: number, maker: string, taker: string, at_ms = 0): Deal => ({
	id,
	offer_id,
	beat: 2,
	at_ms,
	maker,
	taker,
	gave: { ruby: 1 },
	got: { jade: 1 },
	supplied: [0, 0],
	done: []
});

const pub = (over: Json = {}): PitPublic => readPublic({ clock: { phase: 'trading', ends_in_ms: 4000 }, beat: 3, beats: 10, ...(over as object) });

describe('reading the document', () => {
	test('empty input gives safe defaults', () => {
		const p = readPublic(null);
		expect(p.clock.phase).toBe('deal');
		expect(p.seats).toEqual([]);
		expect(p.solution).toBeNull();
		expect(p.crowd.posting_open).toBe(false);
		expect(readMine(null)).toBeNull();
		expect(readAdmin({})).toBeNull();
	});

	test('bags keep only positive counts, and bad rows are dropped', () => {
		const p = readPublic({ seats: [{ seat_id: 's1', bag: { ruby: 2, jade: 0, gold: -1, opal: 'x' } }, { name: 'no id' }] });
		expect(p.seats).toHaveLength(1);
		expect(p.seats[0].bag).toEqual({ ruby: 2 });
		expect(p.seats[0].name).toBe('s1');
	});

	test('mine tells a seat from a spectator', () => {
		expect(readMine({ seat_id: 's2', results: [{ code: 'taken', action: 'accept', offer_id: 4 }] })).toMatchObject({ kind: 'seat', results: [{ code: 'taken', offer_id: 4 }] });
		expect(readMine({ spectator_id: 'c1', balance: 300, backs: [{ seat_id: 's1', stake: 20 }] })).toMatchObject({ kind: 'spectator', name: 'c1', balance: 300, backs: [{ seat_id: 's1', stake: 20 }] });
	});

	test('admin reads the ledger and usage', () => {
		const a = readAdmin({ plan: [{ a: 's1', b: 's2', a_gives: { ruby: 1 }, b_gives: { jade: 1 } }], ledger: { ok: true, kinds: { ruby: { total: 9, expected: 9 } } }, usage: { s1: { calls: 3, late: 1 } } });
		expect(a?.plan).toHaveLength(1);
		expect(a?.ledger).toEqual({ ok: true, kinds: { ruby: { total: 9, expected: 9 } } });
		expect(a?.usage.s1).toMatchObject({ calls: 3, late: 1, invalid: 0, cost_usd: null });
	});

	test('settings in seconds become milliseconds', () => {
		const s = readSettings({ deal_s: 5, reveal_s: 10, post_cooldown_s: 2, beats: 15 } as never);
		expect(s.deal_ms).toBe(5000);
		expect(s.reveal_ms).toBe(10000);
		expect(s.post_cooldown_ms).toBe(2000);
		expect(s.beats).toBe(15);
		expect(readSettings(null).beat_ms).toBe(15000);
	});
});

describe('kinds', () => {
	test('every kind of the game has its own shape', () => {
		expect(new Set(KIND_ORDER.map(kindShape)).size).toBe(KIND_ORDER.length);
	});

	test('an unknown kind still gets a shape, the same each time', () => {
		expect(kindShape('mystery')).toBe(kindShape('mystery'));
	});

	test('bags sort by the game order, unknown kinds last', () => {
		expect(bagEntries({ zinc: 1, pearl: 2, ruby: 1, jade: 0 })).toEqual([
			['ruby', 1],
			['pearl', 2],
			['zinc', 1]
		]);
	});
});

describe('a seat', () => {
	test('target pips put held units before missing ones', () => {
		const pips = targetPips({ target: { ruby: 3, jade: 1 }, missing: { ruby: 2 } }, KIND_ORDER);
		expect(pips.map((p) => `${p.kind}:${p.held}`)).toEqual(['ruby:true', 'ruby:false', 'ruby:false', 'jade:true']);
	});

	test('talk is the latest seat line with claims, skipping struck ones', () => {
		const room = [
			line(1, 10, 's1', { claims: [{ about: 'need', kind: 'gold', count: 1, honest: true }], bluff: false }),
			line(2, 20, 's1', { claims: [{ about: 'need', kind: 'onyx', count: 1, honest: false }], bluff: true }),
			line(3, 30, 's1', { claims: [{ about: 'need', kind: 'jade', count: 1, honest: true }], struck: true }),
			line(4, 40, 's2', { claims: [{ about: 'need', kind: 'jade', count: 1, honest: true }] })
		];
		const t = talkOf({ seat_id: 's1', missing: { gold: 1 } }, room, KIND_ORDER);
		expect(t.line?.id).toBe(2);
		expect(t.lie).toBe(true);
		expect(t.needs).toEqual([['gold', 1]]);
	});
});

describe('offers and the room', () => {
	const events = [
		ev(1, 100, 'offer', { offer_id: 1, from: 's1', to: null, give: { ruby: 1 }, get: { jade: 1 } }),
		ev(2, 200, 'offer', { offer_id: 2, from: 's2', to: 's1', give: { gold: 1 }, get: { onyx: 1 }, reply_to: 1 }),
		ev(3, 300, 'offer_closed', { offer_id: 1, reason: 'expired' }),
		ev(4, 400, 'offer', { offer_id: 3, from: 's3', to: null, give: { opal: 1 }, get: { pearl: 1 } })
	];
	const p = pub({ offers: [{ id: 3, from: 's3', to: null, give: { opal: 1 }, get: { pearl: 1 }, expires_beat: 5 }] });
	p.deals = [deal(1, 2, 's2', 's1', 250)];

	test('offers close as expired, as a deal, or stay open', () => {
		const v = offerViews(p, events);
		expect(v.get(1)?.state).toBe('expired');
		expect(v.get(2)?.state).toBe('deal');
		expect(v.get(2)?.reply_to).toBe(1);
		expect(v.get(3)?.state).toBe('open');
		expect(v.get(3)?.at_ms).toBe(400);
	});

	test('the room interleaves lines and offers by time, lines first at the same instant', () => {
		p.room = [line(1, 150, 's1'), line(2, 200, 's2')];
		const keys = roomItems(p, events).map((i) => i.key);
		// Offer 1 came before the first line shown, so it is left out.
		expect(keys).toEqual(['l1', 'l2', 'o2', 'o3']);
	});

	test('trimming drops dead offers, then plain lines, and keeps bluffs', () => {
		const items: RoomItem[] = [
			{ type: 'line', key: 'l1', at_ms: 1, line: line(1, 1, 's1', { bluff: true }) },
			{ type: 'line', key: 'l2', at_ms: 2, line: line(2, 2, 's1') },
			{ type: 'offer', key: 'o1', at_ms: 3, offer: { ...offerViews(p, events).get(1)! } },
			{ type: 'line', key: 'l3', at_ms: 4, line: line(3, 4, 's2', { order_like: true }) }
		];
		expect(trimRoom(items, 4)).toBe(items);
		expect(trimRoom(items, 2).map((i) => i.key)).toEqual(['l1', 'l3']);
	});

	test('open offers sort by what is left', () => {
		const q = pub({
			beat: 4,
			offers: [
				{ id: 9, from: 's1', expires_beat: 7 },
				{ id: 8, from: 's2', expires_beat: 3 }
			]
		});
		expect(openOffers(q).map((o) => [o.id, o.left])).toEqual([
			[8, 0],
			[9, 3]
		]);
	});
});

describe('clock and series', () => {
	test('beat clock follows the phase', () => {
		const s = { beat_ms: 1000, deal_ms: 500, reveal_ms: 2000 };
		expect(beatClock(pub(), s)).toMatchObject({ beat: 3, beats: 10, progress: 0.2, spanMs: 1000, endsInMs: 4000 });
		expect(beatClock(pub({ clock: { phase: 'over', ends_in_ms: 9 } }), s)).toMatchObject({ progress: 1, endsInMs: null, spanMs: null });
	});

	test('progress lines keep the last point of each beat', () => {
		const lines = progressLines({ filled: [[0, 0, 1, 2], [10, 0, 2, 2], [20, 1, 3, 2], 'bad'] }, ['a', 'b']);
		expect(lines.get('a')).toEqual([
			[0, 2],
			[1, 3]
		]);
		expect(extendTo(lines.get('b')!, 4)).toEqual([
			[0, 2],
			[1, 2],
			[4, 2]
		]);
		expect(extendTo([], 4)).toEqual([]);
	});

	const result = (stage: number, rows: [string, number, Json][], voided = false): ModuleStageResult => ({
		stage,
		label: `Round ${stage}`,
		ended_at: '2026-01-01T00:00:00Z',
		voided,
		rows: rows.map(([seat_id, score, detail]) => ({ seat_id, rank: null, score, headline: '', eliminated: false, detail })),
		summary: { round: stage },
		record_head: null as never
	});

	test('round lines add up match points and skip void rounds', () => {
		const r = [result(1, [['a', 10, {}], ['b', 5, {}]]), result(2, [['a', 99, {}]], true), result(3, [['a', 1, {}]])];
		expect(roundLines(r, ['a', 'b']).get('a')).toEqual([
			[0, 0],
			[1, 10],
			[3, 11]
		]);
	});

	test('match totals sum each round and leave gaps where a seat had none', () => {
		const r = [result(1, [['a', 10, { deals: 2, done_beat: 4, late: 1 }]]), result(2, [['a', 5, { deals: 1, bluffs: 1 }], ['b', 3, {}]])];
		const [a, b] = matchTotals(r, ['a', 'b']);
		expect(a).toMatchObject({ points: 15, rounds: [10, 5], done: 1, deals: 3, bluffs: 1, late: 1 });
		expect(b.rounds).toEqual([null, 3]);
	});
});

describe('moments', () => {
	const lie = ev(1, 1000, 'chat', { from: 's1', text: 'Only need gold.', bluff: true, claims: [{ about: 'need', kind: 'gold', count: 1, honest: false }] });
	const trade = ev(2, 2000, 'deal', { maker: 's2', taker: 's1', gave: { onyx: 1 }, got: { pearl: 1 } }, 's1 takes #3.');
	const name = (id: string | null) => (id ? id.toUpperCase() : '?');

	test('a bluff paid when the liar received the kind it lied about', () => {
		// s1 is the taker, so it receives what the maker gave.
		expect(bluffPaid([lie, trade], 1, 1000)).toBeNull();
		const lieOnyx = ev(1, 1000, 'chat', { from: 's1', text: 'x', bluff: true, claims: [{ about: 'need', kind: 'onyx', count: 1, honest: false }] });
		expect(bluffPaid([lieOnyx, trade], 1, 1000)).toMatchObject({ seat: 's1', kind: 'onyx' });
		// Too long before the deal.
		expect(bluffPaid([lieOnyx, trade], 1, 100)).toBeNull();
	});

	test('banners: first deal, completion, race, reveal, and only a pot with winners', () => {
		const events = [
			ev(1, 0, 'stage_started', { round: 2 }, 'Round 2 of 3: bags dealt.'),
			trade,
			ev(3, 3000, 'deal', { maker: 's1', taker: 's2' }, 'again'),
			ev(4, 3100, 'done', { seat_id: 's2', beat: 4, early: 6 }),
			ev(5, 3200, 'taken', { offer_id: 7, winner: 's3', by: 's4' }),
			ev(6, 4000, 'reveal', null, "The dealer's solution: 5 swaps."),
			ev(7, 4100, 'pot_paid', { winners: 0 }, 'Pot to the house.')
		];
		const m = pitMoments(events, 0, name, 1000, 10);
		expect(m.map((x) => x.title)).toEqual(['Round 2 · bags dealt', 'First deal', 'S2 complete', 'Race for #7', "The dealer's solution"]);
		expect(m[2].subtitle).toBe('Target filled in beat 4 · +6 early');
		expect(m[3].subtitle).toContain('S3 got there first');
		// Only events after the id seen so far.
		expect(pitMoments(events, 5, name, 1000).map((x) => x.title)).toEqual(["The dealer's solution"]);
	});

	test('a burst keeps the round winner and the newest', () => {
		const events = [ev(1, 0, 'done', { seat_id: 'a' }), ev(2, 1, 'done', { seat_id: 'b' }), ev(3, 2, 'stage_ended', { round: 1, winner: 'a' }, 'A wins.'), ev(4, 3, 'ruling', null, 'Calm down.')];
		const m = pitMoments(events, 0, name, 1000, 2);
		expect(m.map((x) => x.title)).toEqual(['Ruling', 'Round 1 winner']);
	});

	test('the story tells completions, paid bluffs and the pot', () => {
		const lieOnyx = ev(1, 1000, 'chat', { from: 's1', text: 'Need onyx? No.', bluff: true, claims: [{ about: 'need', kind: 'onyx', count: 1, honest: false }] });
		const s = roundStory([lieOnyx, trade, ev(3, 3000, 'done', { seat_id: 's1' }, 'S1 is complete.'), ev(4, 4000, 'pot_paid', null, 'Pot paid.')], 1000);
		expect(s.map((x) => x.tone)).toEqual(['bad', 'good', 'gold']);
		expect(s[0].text).toBe('A bluff paid: “Need onyx? No.”, then s1 takes #3.');
	});

	test('one lie followed by two deals is told once', () => {
		const lieOnyx = ev(1, 1000, 'chat', { from: 's1', text: 'Need onyx? No.', bluff: true, claims: [{ about: 'need', kind: 'onyx', count: 1, honest: false }] });
		const s = roundStory([lieOnyx, trade, { ...trade, id: trade.id + 1, at_ms: trade.at_ms + 200 }], 1000);
		expect(s.filter((x) => x.tone === 'bad')).toHaveLength(1);
	});
});

describe('the reveal', () => {
	test('ring starts at the top and goes clockwise', () => {
		const [a, b] = ringPoints(['a', 'b', 'c', 'd'], 50, 50, 10);
		expect(a.x).toBeCloseTo(50);
		expect(a.y).toBeCloseTo(40);
		expect(b.x).toBeCloseTo(60);
		expect(b.y).toBeCloseTo(50);
	});

	test('edges join plan and deals by pair, either way round', () => {
		const e = revealEdges([{ a: 's1', b: 's2', a_gives: {}, b_gives: {} }, { a: 's3', b: 's4', a_gives: {}, b_gives: {} }], [deal(1, 1, 's2', 's1'), deal(2, 2, 's1', 's2'), deal(3, 3, 's1', 's3')]);
		expect(e.map((x) => [x.a, x.b, x.plan != null, x.deals])).toEqual([
			['s1', 's2', true, 2],
			['s3', 's4', true, 0],
			['s1', 's3', false, 1]
		]);
	});
});

describe('the seal', () => {
	test('the document says whether the opened deal matches it', () => {
		expect(readPublic({ commitment: 'ab12', seal_checked: true } as Json).seal_checked).toBe(true);
		expect(readPublic({ commitment: 'ab12', seal_checked: null } as Json).seal_checked).toBeNull();
		// A recording made before the field existed.
		expect(readPublic({ commitment: 'ab12' } as Json).seal_checked).toBeNull();
	});

	test('words for each outcome', () => {
		expect(sealWords(true)).toEqual({ text: 'opened and checked', ok: true });
		expect(sealWords(false).ok).toBe(false);
		expect(sealWords(null).text).toBe('opened');
	});
});

describe('crowd controls', () => {
	const me: Pick<SpectatorMine, 'balance' | 'next_price'> = { balance: 50, next_price: 20 };
	const open = pub({ crowd: { posting_open: true, backing_open: true, posts_left_this_beat: 2 }, seats: [{ seat_id: 's1', name: 'Ada' }, { seat_id: 's2', name: 'Bo', status: 'out' }] });

	test('post problems in order', () => {
		expect(postProblem(me, pub({ clock: { phase: 'over' } }), 140, 5, 0)).toBe('The round has finished.');
		expect(postProblem(me, open, 140, 0, 0)).toBe('Write a line first.');
		expect(postProblem(me, open, 140, 141, 0)).toContain('at most 140');
		expect(postProblem(me, open, 140, 5, 1200)).toBe('You can post again in 2 s.');
		expect(postProblem({ balance: 10, next_price: 20 }, open, 140, 5, 0)).toBe('A post costs 20; you have 10 crowd chips.');
		expect(postProblem(me, open, 140, 5, 0)).toBeNull();
	});

	test('back problems in order', () => {
		expect(backProblem(me, pub(), 's1', 5, 10)).toBe('Backing is open from the deal through beat 10 of each round.');
		expect(backProblem(me, open, null, 5, 10)).toBe('Pick the seat you think wins the round.');
		expect(backProblem(me, open, 's2', 5, 10)).toBe('Bo is out.');
		expect(backProblem(me, open, 's1', 0.5, 10)).toBe('Stake at least one chip.');
		expect(backProblem(me, open, 's1', 60, 10)).toBe('You have 50 crowd chips.');
		expect(backProblem(me, open, 's1', 50, 10)).toBeNull();
	});

	test('refusals in plain words', () => {
		expect(refusalWords('cooldown: retry_in_ms 1098: you can post again in 2 s')).toBe('You posted a moment ago. Try again in 2 s.');
		expect(refusalWords('insufficient: need 25')).toBe('You do not have enough crowd chips.');
		expect(refusalWords('something odd')).toBe('something odd');
		expect(refusalWords('weird_code: x')).toBe('weird_code: x');
	});

	test('answer results in plain words', () => {
		expect(resultWords({ action: 'accept', offer_id: 4, code: 'taken' })).toBe('Accept of #4: another seat took it first.');
		expect(resultWords({ action: 'offer', offer_id: null, code: 'new_code' })).toBe('New offer: new code.');
	});

	test('chips use a real minus sign', () => {
		expect(chips(-1234.4)).toBe('−1,234');
	});
});

describe('the entry', () => {
	test('summary line matches what the game writes', () => {
		expect(entryLine(98, { honesty: 'honest', greed: 'fair', temperature: 0.35 })).toBe('Brief, 98 bytes · honest · fair · t 0.4');
		expect(entryLine(0, {})).toBe('Brief, 0 bytes · flexible · firm · t 0.7');
	});

	test('the knobs in words', () => {
		const w = entryWords({ honesty: 'deceptive', greed: 'greedy', temperature: 1.2 });
		expect(w).toHaveLength(3);
		expect(w[0]).toContain('BLUFF');
		expect(w[2]).toContain('High temperature');
	});
});

