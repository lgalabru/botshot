import { describe, expect, test } from 'bun:test';
import type { DocEvent, Json, ModuleStageResult } from '../../api/types.ts';
import type { Answer, SpectatorMine } from './types.ts';
import {
	askerTrades,
	bidProblem,
	biddableSlots,
	boardBefore,
	change,
	credits,
	crowdBefore,
	embargoBands,
	embargoView,
	entrySummary,
	entryWords,
	lastBeforeReveal,
	podium,
	positionsBefore,
	price,
	priceAt,
	reactsFrom,
	readEntryOptions,
	readMine,
	readPublic,
	readSettings,
	refusalWords,
	REVEAL_HOLD_MS,
	answerSize,
	revealView,
	seatRows,
	settleRows,
	signedCredits,
	slotRows,
	standings,
	tradeProblem,
	transcript,
	wordsSpoken
} from './view.ts';

// The public part of a real call's document, cut down to three seats.
const BASE: Json = {
	"answers": [],
	"board": [
		{
			"delta": 0,
			"label": "10,000",
			"rank": 1,
			"seat_id": "s3",
			"status": "in",
			"value": 10000
		},
		{
			"delta": 0,
			"label": "10,000",
			"rank": 2,
			"seat_id": "s1",
			"status": "in",
			"value": 10000
		},
		{
			"delta": 0,
			"label": "10,000",
			"rank": 3,
			"seat_id": "s2",
			"status": "in",
			"value": 10000
		}
	],
	"call": {
		"commit": "7fb38cfcb8a9970536bd07f6f8a5cd1e8d430e529a14f7e00924f10c058b3370",
		"company": "Bellhaven Software",
		"no": 1,
		"of": 3,
		"open": 92,
		"profile": "Bellhaven Software (BLS) sells accounting software to 911 mid-size firms.",
		"public_facts": [
			"A cloud version was promised for next year.",
			"Two larger rivals already sell cloud versions."
		],
		"sector": "software",
		"ticker": "BLS"
	},
	"clock": {
		"ends_in_ms": 92000,
		"label": "Q&A · slot 1 of 5",
		"phase": "call",
		"stage_ends_in_ms": 137000
	},
	"crowd": {
		"board": [
			{
				"label": "+0",
				"name": "Ada",
				"spectator_id": "c1",
				"value": 0
			},
			{
				"label": "+0",
				"name": "Jo",
				"spectator_id": "c10",
				"value": 0
			},
			{
				"label": "+0",
				"name": "Kit",
				"spectator_id": "c11",
				"value": 0
			}
		],
		"count": 3,
		"position": 0
	},
	"market": {
		"ask": 92.05,
		"bid": 91.86,
		"halted": false,
		"last": null,
		"mid": 91.96,
		"volume": 0
	},
	"pending": null,
	"pot": 0,
	"seats": [
		{
			"heard": 0,
			"position": 0,
			"say": "Score 0, staying flat.",
			"seat_id": "s1",
			"spent": 0,
			"status": "ok",
			"won": 0
		},
		{
			"heard": 0,
			"position": 0,
			"say": "Score 0, staying flat.",
			"seat_id": "s2",
			"spent": 0,
			"status": "ok",
			"won": 0
		},
		{
			"heard": 0,
			"position": 0,
			"say": "Score 0, staying flat.",
			"seat_id": "s3",
			"spent": 0,
			"status": "ok",
			"won": 0
		}
	],
	"slot": {
		"bidders": 4,
		"closes_in_ms": 15000,
		"no": 1,
		"of": 5
	},
	"truth": null
};

const color = (id: string) => `c-${id}`;
const name = (id: string) => ({ s1: 'One', s2: 'Two', s3: 'Three' })[id] ?? id;

function answer(no: number, asker: string | null, released: number, field: number, extra: Partial<Answer> = {}): Json {
	return {
		no,
		slot: no,
		asker: asker ? { kind: 'seat', id: asker, name: name(asker) } : { kind: 'house', id: null, name: 'The house' },
		paid: asker ? 200 : 0,
		question: 'When does it ship?',
		answer: 'We will announce dates when we announce them.',
		outcome: 'pass',
		released_ms: released,
		field_ms: field,
		price_at_release: 92,
		...extra
	} as Json;
}

function pub(patch: Record<string, Json> = {}) {
	return readPublic({ ...(BASE as Record<string, Json>), ...patch });
}

let nextId = 1;
const ev = (kind: string, at_ms: number, data: Json, seat_id: string | null = null): DocEvent => ({ id: nextId++, at_ms, kind, text: '', seat_id, data, private: false });

describe('reading the document', () => {
	test('reads the public part of a real call', () => {
		const p = pub();
		expect(p.clock.phase).toBe('call');
		expect(p.call.ticker).toBe('BLS');
		expect(p.call.public_facts).toHaveLength(2);
		expect(p.slot).toEqual({ no: 1, of: 5, closes_in_ms: 15000, bidders: 4 });
		expect(p.board.map((r) => r.seat_id)).toHaveLength(3);
		expect(p.market.halted).toBe(false);
		expect(p.truth).toBeNull();
	});

	test('survives a missing or broken document', () => {
		const p = readPublic(null);
		expect(p.clock.phase).toBe('briefing');
		expect(p.answers).toEqual([]);
		expect(p.call.open).toBe(100);
		expect(readMine(null)).toBeNull();
		expect(readMine({ nothing: 1 })).toBeNull();
	});

	test('tells a seat from a spectator by its own part', () => {
		expect(readMine({ target: 40, bankroll: 10000, position: 3, answers: [] })?.kind).toBe('seat');
		const me = readMine({ extracted: 12, balance: 1000, position: 2, rank: 4 });
		expect(me?.kind).toBe('spectator');
		expect(me && me.kind === 'spectator' ? me.limit : 0).toBe(10);
	});

	test('settings come in seconds and are kept in milliseconds', () => {
		const s = readSettings({ embargo_s: 12, call_s: 90 } as never);
		expect(s.embargo_ms).toBe(12000);
		expect(s.call_ms).toBe(90000);
		expect(s.min_bid).toBe(50);
	});
});

describe('words and numbers', () => {
	test('credits use a real minus sign', () => {
		expect(credits(12345.6)).toBe('12,346');
		expect(signedCredits(-794)).toBe('−794');
		expect(signedCredits(352)).toBe('+352');
		expect(price(92)).toBe('92.00');
		expect(change(100, 104.5)).toBeCloseTo(0.045);
	});

	test('the answer is set smaller as it gets longer', () => {
		expect(answerSize('Short.')).toBe('xl');
		expect(answerSize('x'.repeat(150))).toBe('lg');
		expect(answerSize('x'.repeat(250))).toBe('md');
		expect(answerSize('x'.repeat(400))).toBe('sm');
	});

	test('the answer is spoken a few words a second', () => {
		const text = 'one two three four five six seven eight nine ten eleven twelve';
		expect(wordsSpoken(text, 0)).toBe(0);
		expect(wordsSpoken(text, 1)).toBe(1);
		expect(wordsSpoken(text, 1000)).toBe(10);
		expect(wordsSpoken(text, 60_000)).toBe(12);
	});
});

describe('the price line', () => {
	const line: [number, number][] = [
		[0, 92],
		[1000, 93],
		[2000, 95]
	];
	test('price at a moment is the last point at or before it', () => {
		expect(priceAt(line, 1500, 0)).toBe(93);
		expect(priceAt(line, 2000, 0)).toBe(95);
		expect(priceAt(line, -5, 7)).toBe(7);
	});
	test('the last price before the halt ignores the reveal itself', () => {
		expect(lastBeforeReveal(line, 2000, 0)).toBe(93);
		expect(lastBeforeReveal(line, null, 0)).toBe(95);
		expect(lastBeforeReveal([], 2000, 91)).toBe(91);
	});
});

describe('the embargo', () => {
	const ids = ['s1', 's2', 's3'];
	const line: [number, number][] = [
		[10_000, 92],
		[14_000, 94]
	];
	test('while it runs, only the asker has heard and the rest wait', () => {
		const p = pub({ answers: [answer(1, 's2', 10_000, 22_000)] });
		const v = embargoView(p.answers[0], 15_000, ids, line);
		expect(v.active).toBe(true);
		expect(v.leftMs).toBe(7000);
		expect(v.askerSeat).toBe('s2');
		expect(v.waiting).toEqual(['s1', 's3']);
		expect(v.move).toBeCloseTo(2 / 92);
	});
	test('once lifted nobody waits and the move is measured to the lift', () => {
		const p = pub({ answers: [answer(1, 's2', 10_000, 12_000)] });
		const v = embargoView(p.answers[0], 30_000, ids, line);
		expect(v.active).toBe(false);
		expect(v.waiting).toEqual([]);
		expect(v.move).toBe(0);
	});
	test('a house question has no embargo window to shade', () => {
		const p = pub({ answers: [answer(1, null, 10_000, 10_000), answer(2, 's1', 20_000, 32_000)] });
		const bands = embargoBands(p.answers, 25_000, color);
		expect(bands).toHaveLength(1);
		expect(bands[0]).toMatchObject({ from: 20_000, to: 25_000, strong: true, color: 'c-s1' });
	});
});

describe('the podium', () => {
	test('an answer under embargo stays up while the next question is with the executive', () => {
		const pending = { no: 2, asker: { kind: 'seat', id: 's3', name: 'Three' }, question: 'Q?', attempt: 1 };
		const p = pub({ answers: [answer(1, 's1', 10_000, 22_000)], pending });
		expect(podium(p, 15_000).mode).toBe('answer');
		expect(podium(p, 25_000).mode).toBe('pending');
	});
	test('the pending question carries its slot, price and step when the document has them', () => {
		const base = { no: 2, asker: { kind: 'seat', id: 's3', name: 'Three' }, question: 'Q?', attempt: 1 };
		expect(pub({ pending: { ...base, slot: 3, paid: 450, step: 'referee' } }).pending).toMatchObject({ slot: 3, paid: 450, step: 'referee' });
		// A recording made before the document carried them.
		expect(pub({ pending: base }).pending).toMatchObject({ slot: null, paid: null, step: null });
	});
	test('briefing, waiting and reveal', () => {
		expect(podium(pub({ clock: { phase: 'briefing' } }), 0).mode).toBe('briefing');
		expect(podium(pub(), 0).mode).toBe('waiting');
		expect(podium(pub({ clock: { phase: 'reveal' }, truth: { kind: 'quiet', hidden: 'x', v: 100, tone: 'good', salt: 's' } }), 0).mode).toBe('reveal');
	});
});

describe('the seats', () => {
	const events = [ev('say', 1000, null, 's1'), ev('say', 16_000, null, 's3')];
	test('marks who asked, who heard and who is still waiting', () => {
		const p = pub({ answers: [answer(1, 's2', 10_000, 22_000)] });
		const rows = seatRows({ pub: p, now: 15_000, events, seatName: name, reacts: () => true, agentDeadlineMs: 6000, board: p.board, truthV: null });
		const by = new Map(rows.map((r) => [r.seat_id, r]));
		expect(by.get('s2')?.heard).toBe('asked');
		expect(by.get('s2')?.reading).toBe(true);
		expect(by.get('s1')?.heard).toBe('waiting');
		expect(by.get('s1')?.waitMs).toBe(7000);
		expect(by.get('s1')?.reading).toBe(false);
	});
	test('a seat that has spoken since the answer is no longer reading it', () => {
		const p = pub({ answers: [answer(1, 's3', 10_000, 22_000)] });
		const rows = seatRows({ pub: p, now: 17_000, events, seatName: name, reacts: () => true, agentDeadlineMs: 6000, board: p.board, truthV: null });
		expect(rows.find((r) => r.seat_id === 's3')?.reading).toBe(false);
	});
	test('wrong side is judged against the truth once it is known', () => {
		const p = pub();
		const positions = new Map([
			['s1', 10],
			['s2', -5],
			['s3', 0]
		]);
		const rows = seatRows({ pub: p, now: 0, events: [], seatName: name, reacts: () => true, agentDeadlineMs: 6000, board: p.board, truthV: 120, positions, mark: 100 });
		const by = new Map(rows.map((r) => [r.seat_id, r]));
		expect(by.get('s1')?.wrong).toBe(false);
		expect(by.get('s2')?.wrong).toBe(true);
		expect(by.get('s3')?.wrong).toBe(false);
		expect(by.get('s2')?.position).toBe(-5);
	});
	test('an entry that waits does not trade on every answer', () => {
		const reacts = reactsFrom([
			{ seat_id: 's1', summary: 'Brief, 10 bytes · bids ≤ 5% · position 100% · waits' },
			{ seat_id: 's2', summary: 'Brief, 10 bytes · bids ≤ 5% · position 100% · reacts' }
		]);
		expect(reacts('s1')).toBe(false);
		expect(reacts('s2')).toBe(true);
		expect(reacts('s9')).toBe(true);
	});
});

describe('the asker on the chart', () => {
	const line: [number, number][] = [
		[0, 92],
		[11_000, 93],
		[13_000, 94]
	];
	test('one dot per trade inside the embargo, one net label on the first', () => {
		const p = pub({ answers: [answer(1, 's1', 10_000, 22_000)] });
		const series = {
			'position:s1': [
				[5000, 2],
				[11_000, 20],
				[13_000, 40],
				[25_000, 10]
			]
		} as Record<string, Json[]>;
		const dots = askerTrades(series, p.answers, line, color, name);
		expect(dots).toHaveLength(2);
		expect(dots[0]).toMatchObject({ x: 11_000, y: 93, color: 'c-s1', label: 'One buys 38' });
		expect(dots[1].label).toBeUndefined();
	});
});

describe('the reveal', () => {
	const truth = { kind: 'product_early', hidden: 'x', v: 119.42, tone: 'good', salt: 's' };
	const p = pub({ clock: { phase: 'reveal' }, truth });
	const events = [ev('truth', 100_000, null)];
	test('the board is held until the card has turned', () => {
		expect(revealView(p, events, 101_000, false)).toEqual({ truthAt: 100_000, holding: true, turned: true });
		expect(revealView(p, events, 100_100, false).turned).toBe(false);
		expect(revealView(p, events, 100_000 + REVEAL_HOLD_MS, false).holding).toBe(false);
		expect(revealView(p, events, 100_100, true)).toEqual({ truthAt: 100_000, holding: false, turned: true });
	});
	test('positions and the board come from the series just before the truth', () => {
		const series = {
			'position:s1': [
				[90_000, 67],
				[100_000, 0]
			],
			'equity:s1': [
				[90_000, 10_500],
				[100_000, 11_308]
			],
			crowd: [
				[90_000, 39, 12],
				[100_000, 0, 12]
			]
		} as Record<string, Json[]>;
		expect(positionsBefore(series, ['s1', 's2'], 100_000)).toEqual(
			new Map([
				['s1', 67],
				['s2', 0]
			])
		);
		expect(crowdBefore(series, 100_000)).toBe(39);
		const held = boardBefore(p.board, series, 100_000, () => 10_000);
		expect(held[0]).toMatchObject({ seat_id: 's1', rank: 1, value: 10_500, delta: 500 });
	});
	test('each held position settles at the true value, biggest swing first', () => {
		const rows = settleRows(
			new Map([
				['s1', 10],
				['s2', -40],
				['s3', 0]
			]),
			100,
			105
		);
		expect(rows).toEqual([
			{ seat_id: 's2', position: -40, gain: -200 },
			{ seat_id: 's1', position: 10, gain: 50 }
		]);
	});
});

describe('the auction and the transcript', () => {
	test('slots newest first, with a big price when it more than doubles', () => {
		const events = [
			ev('slot_won', 1000, { slot: 1, amount: 100, bidders: 3, asker: { kind: 'seat', id: 's1', name: 'One' } }),
			ev('slot_house', 2000, { slot: 2 }),
			ev('slot_won', 3000, { slot: 3, amount: 450, bidders: 5, asker: { kind: 'spectator', id: 'c1', name: 'Ada' } })
		];
		const rows = slotRows(events);
		expect(rows.map((r) => r.slot)).toEqual([3, 2, 1]);
		expect(rows[0]).toMatchObject({ big: true, kind: 'spectator', name: 'Ada', seatId: null });
		expect(rows[1].kind).toBe('house');
	});
	test('transcript counts referee stops per answer', () => {
		const p = pub({ answers: [answer(1, 's1', 1000, 5000), answer(2, 's2', 6000, 9000, { outcome: 'retry_pass' })] });
		const rows = transcript(p.answers, [[0, 92]], 7000, [ev('blocked', 6500, { no: 2 })]);
		expect(rows[0]).toMatchObject({ embargoed: true, blocked: 1 });
		expect(rows[1]).toMatchObject({ embargoed: false, blocked: 0 });
	});
});

describe('standings', () => {
	const result = (stage: number, rows: [string, number, number][]): ModuleStageResult =>
		({
			stage,
			label: `Call ${stage + 1}`,
			ended_at: '',
			voided: false,
			summary: {},
			record_head: {},
			rows: rows.map(([seat_id, rank, bankroll]) => ({ seat_id, rank, score: bankroll - 10_000, headline: '', eliminated: false, detail: { bankroll } }))
		}) as unknown as ModuleStageResult;
	test('ranks by the latest result and keeps a bankroll path per seat', () => {
		const p = pub();
		const results = [
			result(0, [
				['s1', 1, 11_000],
				['s2', 2, 10_500],
				['s3', 3, 9000]
			]),
			result(1, [
				['s3', 1, 12_000],
				['s1', 2, 11_500],
				['s2', 3, 10_000]
			])
		];
		const rows = standings(results, 1, p.board, name, 10_000, true);
		expect(rows.map((r) => r.seat_id)).toEqual(['s3', 's1', 's2']);
		expect(rows[0]).toMatchObject({ winner: true, bankroll: 12_000, total: 2000, path: [10_000, 9000, 12_000] });
		expect(rows[1].winner).toBe(false);
	});
});

describe('the crowd', () => {
	const s = readSettings({ crowd_max_order: 5, min_bid: 50, question_bytes: 20 } as never);
	const me: SpectatorMine = { kind: 'spectator', balance: 1000, cash: 1000, position: 8, limit: 10, extracted: 0, rank: 1, bids: [], fills: [] };
	test('says in plain words why a trade cannot go', () => {
		expect(tradeProblem(me, pub(), 'buy', 2, s)).toBeNull();
		expect(tradeProblem(me, pub(), 'buy', 3, s)).toContain('at most 10');
		expect(tradeProblem(me, pub(), 'sell', 6, s)).toContain('1 to 5');
		expect(tradeProblem({ ...me, position: 12 }, pub(), 'sell', 1, s)).toBeNull();
		expect(tradeProblem(me, pub({ clock: { phase: 'briefing' } }), 'buy', 1, s)).toContain('opens');
	});
	test('says in plain words why a bid cannot go', () => {
		expect(bidProblem(pub(), s, 1, 60, 'When?')).toBeNull();
		expect(bidProblem(pub(), s, 1, 10, 'When?')).toContain('least bid');
		expect(bidProblem(pub(), s, 1, 60, '  ')).toContain('Write the question');
		expect(bidProblem(pub(), s, 1, 60, 'x'.repeat(21))).toContain('too long');
		expect(bidProblem(pub(), s, 1, 0, '')).toBeNull();
		expect(bidProblem(pub({ slot: null }), s, 1, 60, 'When?')).toContain('No slot');
		expect(biddableSlots(pub())).toEqual([1, 2, 3, 4, 5]);
	});
	test('turns the game refusals into plain words', () => {
		expect(refusalWords('funds: cannot cover the worst case')).toContain('Bid less');
		expect(refusalWords('rejected: slot_closed: too late')).toBe('That slot has already closed.');
		expect(refusalWords('something odd')).toBe('something odd');
	});
});

describe('the entry', () => {
	test('options are read and clamped to what the game accepts', () => {
		expect(readEntryOptions(null)).toEqual({ max_bid_pct: 5, position_pct: 100, react: true });
		expect(readEntryOptions({ max_bid_pct: 80, position_pct: 3, react: false })).toEqual({ max_bid_pct: 25, position_pct: 10, react: false });
	});
	test('the summary matches what the game writes and the words explain the knobs', () => {
		const o = { max_bid_pct: 0, position_pct: 50, react: false };
		expect(entrySummary(412, o)).toBe('Brief, 412 bytes · never bids · position 50% · waits');
		const words = entryWords(o, 10_000, 100);
		expect(words[0]).toContain('Never bids');
		expect(words[1]).toContain('50 tokens');
		expect(words[2]).toContain('regular clock');
	});
});
