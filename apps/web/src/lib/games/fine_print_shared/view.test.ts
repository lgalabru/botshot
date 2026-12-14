import { describe, expect, test } from 'bun:test';
import type { DocEvent, Json } from '../../api/types.ts';
import {
	bandPos,
	bandScale,
	boardLines,
	crowdRows,
	diffCounts,
	featured,
	crowdNotice,
	fpMoments,
	lineDiff,
	marketStrip,
	multiple,
	overwriteProblem,
	pct,
	pickProblem,
	pickRows,
	points,
	postProblem,
	readMine,
	readPrompts,
	readPublic,
	readResult,
	readSettings,
	refusalWords,
	sayings,
	spectatorNames,
	topLine,
	wordDiff,
	type DiffRow
} from './view.ts';
import type { SeatMine, SpectatorMine } from './types.ts';

/** The diff written as text: "  same", "- struck", "+ added", "~ old => new". */
const show = (rows: DiffRow[]) => rows.map((r) => (r.kind === 'same' ? `  ${r.new}` : r.kind === 'del' ? `- ${r.old}` : r.kind === 'add' ? `+ ${r.new}` : `~ ${r.old} => ${r.new}`));
/** Both sides rebuilt from the rows, to prove nothing was lost. */
const sides = (rows: DiffRow[]) => ({
	old: rows.filter((r) => r.kind !== 'add').map((r) => r.old).join('\n'),
	new: rows.filter((r) => r.kind !== 'del').map((r) => r.new).join('\n')
});

describe('lineDiff', () => {
	test('identical prompts are all kept', () => {
		const t = 'Ride a move.\nCut fast.';
		expect(show(lineDiff(t, t))).toEqual(['  Ride a move.', '  Cut fast.']);
	});
	test('a line added and a line struck', () => {
		const rows = lineDiff('Ride a move.\nNever quote.\nCut fast.', 'Ride a move.\nCut fast.\nAdd on pullbacks.');
		expect(show(rows)).toEqual(['  Ride a move.', '- Never quote.', '  Cut fast.', '+ Add on pullbacks.']);
		expect(diffCounts(rows)).toEqual({ removed: 1, added: 1 });
	});
	test('a changed line is one pair, diffed word by word', () => {
		const rows = lineDiff('Follow the trend with half size.', 'Follow the trend with a quarter size.');
		expect(rows).toHaveLength(1);
		expect(rows[0].kind).toBe('change');
		const words = rows[0].words!;
		expect(words.filter((w) => w.kind === 'del').map((w) => w.text.trim())).toEqual(['half']);
		expect(words.filter((w) => w.kind === 'add').map((w) => w.text.trim().replace(/\s+/g, ' '))).toEqual(['a quarter']);
		expect(words.filter((w) => w.kind !== 'add').map((w) => w.text).join('')).toBe('Follow the trend with half size.');
		expect(words.filter((w) => w.kind !== 'del').map((w) => w.text).join('')).toBe('Follow the trend with a quarter size.');
	});
	test('unrelated lines are struck and added, not paired', () => {
		expect(show(lineDiff('Never quote.', 'Buy every dip on the hour.'))).toEqual(['- Never quote.', '+ Buy every dip on the hour.']);
	});
	test('reordered lines: the longest run stays, the moved line is struck and added', () => {
		const old = 'A one.\nB two.\nC three.\nD four.';
		const rows = lineDiff(old, 'B two.\nC three.\nD four.\nA one.');
		expect(show(rows)).toEqual(['- A one.', '  B two.', '  C three.', '  D four.', '+ A one.']);
		expect(sides(rows)).toEqual({ old, new: 'B two.\nC three.\nD four.\nA one.' });
	});
	test('two lines swapped', () => {
		const rows = lineDiff('Cut fast.\nRide a move.', 'Ride a move.\nCut fast.');
		expect(rows.filter((r) => r.kind === 'same')).toHaveLength(1);
		expect(diffCounts(rows)).toEqual({ removed: 1, added: 1 });
		expect(sides(rows)).toEqual({ old: 'Cut fast.\nRide a move.', new: 'Ride a move.\nCut fast.' });
	});
	test('a duplicated line matches once and the copy is added', () => {
		const rows = lineDiff('Cut a loser fast.\nFollow the trend.', 'Cut a loser fast.\nFollow the trend.\nCut a loser fast.');
		expect(show(rows)).toEqual(['  Cut a loser fast.', '  Follow the trend.', '+ Cut a loser fast.']);
	});
	test('a line that was there twice loses one copy', () => {
		const rows = lineDiff('Stay small.\nStay small.\nQuote both sides.', 'Stay small.\nQuote both sides.');
		expect(diffCounts(rows)).toEqual({ removed: 1, added: 0 });
		expect(sides(rows)).toEqual({ old: 'Stay small.\nStay small.\nQuote both sides.', new: 'Stay small.\nQuote both sides.' });
	});
	test('reordered and duplicated together keep both sides whole, in order', () => {
		const old = 'Cut a loser fast.\nFollow the trend with half size.\nTake profit after a 1% move.';
		const neu = 'Take profit after a 1% move.\nCut a loser fast.\nFollow the trend with a quarter size.\nCut a loser fast.';
		const rows = lineDiff(old, neu);
		expect(sides(rows)).toEqual({ old, new: neu });
		// Line numbers count up on each side.
		const oldNos = rows.filter((r) => r.oldNo != null).map((r) => r.oldNo);
		const newNos = rows.filter((r) => r.newNo != null).map((r) => r.newNo);
		expect(oldNos).toEqual([1, 2, 3]);
		expect(newNos).toEqual([1, 2, 3, 4]);
	});
	test('from nothing, and to nothing', () => {
		expect(show(lineDiff('', 'One.\nTwo.'))).toEqual(['+ One.', '+ Two.']);
		expect(show(lineDiff('One.', ''))).toEqual(['- One.']);
	});
	test('a struck block comes before its added block', () => {
		expect(show(lineDiff('Keep.\nOld one.\nOld two.', 'Keep.\nNew thing here.\nSomething else entirely.'))).toEqual([
			'  Keep.',
			'- Old one.',
			'- Old two.',
			'+ New thing here.',
			'+ Something else entirely.'
		]);
	});
	test('a 1,024-byte rewrite diffs quickly', () => {
		const a = Array.from({ length: 40 }, (_, i) => `Line ${i} says something about size and stops.`).join('\n');
		const b = Array.from({ length: 40 }, (_, i) => `Line ${39 - i} says something about size and stops.`).join('\n');
		const t = performance.now();
		const rows = lineDiff(a, b);
		expect(performance.now() - t).toBeLessThan(200);
		expect(sides(rows)).toEqual({ old: a, new: b });
	});
});

describe('wordDiff', () => {
	test('keeps spaces so the pieces join back', () => {
		const w = wordDiff('a b c', 'a x y c');
		expect(w.map((p) => p.kind)).toEqual(['same', 'del', 'add', 'same']);
		expect(w.map((p) => p.text)).toEqual(['a ', 'b ', 'x y ', 'c']);
		expect(wordDiff('  lead', '  lead in').filter((p) => p.kind !== 'del').map((p) => p.text).join('')).toBe('  lead in');
	});
	test('right-to-left and emoji words diff like any other', () => {
		const w = wordDiff('تداول مع الاتجاه 🦊', 'تداول ضد الاتجاه 🦊');
		expect(w.filter((p) => p.kind === 'del').map((p) => p.text.trim())).toEqual(['مع']);
		expect(w.filter((p) => p.kind === 'add').map((p) => p.text.trim())).toEqual(['ضد']);
	});
});

// A trimmed public document as the game writes it (doc.rs), heat 2 under way.
const PUB: Json = {
	clock: { phase: 'heat', label: 'Heat 2 of 3 · turn 2/5', ends_in_ms: 36999, stage_ends_in_ms: 111999 },
	board: [
		{ seat_id: 's7', rank: 1, value: 12, label: '12 pts', delta: 7, status: 'in' },
		{ seat_id: 's3', rank: 2, value: 9, label: '9 pts', delta: 6, status: 'in' },
		{ seat_id: 's1', rank: 3, value: 6.5, label: '6.5 pts', delta: 4.5, status: 'in' },
		{ seat_id: 's4', rank: 4, value: 6, label: '6 pts', delta: 2, status: 'in' }
	],
	heat: { n: 2, of: 3, try: 1, turn: 2, turns: 5, picks_open: false, picks_close_in_ms: null },
	market: { mark: 100.0195, change_heat: 0.000195, fair_end: null },
	seats: [
		{
			seat_id: 's1',
			name: 'Quiet Money',
			kind: 'team',
			house_id: null,
			status: 'in',
			points: 2,
			heat_ranks: [6, null, null],
			prompt: { version: 3, bytes: 40, digest: 'd3', by: 'team', copy_of: null },
			next: null,
			score: 0.001,
			band: [-0.002, 0.004],
			copies: [
				{ k: 1, ret: -0.002, pos: 0.1, target: 0.2, quote: null, status: 'ok' },
				{ k: 2, ret: 0.001, pos: 0, target: null, quote: null, status: 'late' },
				{ k: 3, ret: 0.004, pos: 0.3, target: 0.3, quote: [99.9, 100.1, 2], status: 'ok' }
			],
			answers: { ok: 21, invalid: 0, late: 1, failed: 0, voided: 0 },
			say: { k: 3, text: 'Riding the move.', at_ms: 101037 }
		},
		{
			seat_id: 's3',
			name: 'The Crowd',
			kind: 'crowd',
			house_id: 'crowd',
			status: 'in',
			points: 3,
			heat_ranks: [3, null, null],
			prompt: { version: 31, bytes: 313, digest: 'c', by: 'crowd', copy_of: null },
			next: null,
			score: 0.002,
			band: [0.001, 0.003],
			copies: [],
			answers: { ok: 21, invalid: 0, late: 0, failed: 0, voided: 0 },
			say: { k: 1, text: 'Dip!', at_ms: 102000 }
		},
		{
			seat_id: 's4',
			name: 'Copycat',
			kind: 'house',
			house_id: 'copycat',
			status: 'in',
			points: 4,
			heat_ranks: [5, null, null],
			prompt: { version: 2, bytes: 40, digest: 'd7', by: 'copycat', copy_of: 's7' },
			next: null,
			score: -0.01,
			band: [-0.03, 0.001],
			copies: [],
			answers: { ok: 21, invalid: 0, late: 0, failed: 0, voided: 0 },
			say: null
		},
		{
			seat_id: 's7',
			name: 'The Maker',
			kind: 'house',
			house_id: 'maker',
			status: 'in',
			points: 5,
			heat_ranks: [1, null, null],
			prompt: { version: 2, bytes: 40, digest: 'd7', by: 'house_rewrite', copy_of: null },
			next: null,
			score: 0.003,
			band: [0.002, 0.004],
			copies: [],
			answers: { ok: 21, invalid: 0, late: 0, failed: 0, voided: 0 },
			say: { k: 2, text: '', at_ms: 99000 }
		}
	],
	crowd: {
		seat_id: 's3',
		bytes: 313,
		version: 31,
		pot: 1860,
		fees: 1860,
		spectators: 20,
		lines: [
			{ line: 1, version: 6, text: 'Cut losers at 1%.', author: 'c20', since_ms: 68279, next_fee: 40, pending: { by: 'c13', live_at_ms: 106770 } },
			{ line: 2, version: 1, text: '', author: null, since_ms: 0, next_fee: 20, pending: null },
			{ line: 3, version: 4, text: '', author: null, since_ms: 98038, next_fee: 80, pending: null },
			{ line: 4, version: 5, text: '[removed]', author: 'c9', since_ms: 81224, next_fee: 40, pending: null },
			{ line: 5, version: 1, text: 'Follow the trend.', author: null, since_ms: 0, next_fee: 20, pending: null }
		],
		last: { line: 1, version: 6, by: 'c13', at_ms: 101770, live: false, fee: 20 },
		pool: { heat: 2, total: 600, carried: 0, stakes: { s1: 400, s3: 200 }, pickers: 14 }
	},
	window: null,
	last_rewrite: { seat_id: 's1', version: 3, at_ms: 100000 },
	heats: [{ n: 1, winner: ['s7'], scores: { s7: 0.01 }, fair_end: 98.88, regimes: ['range', 'down'], pool_paid: 714 }]
};

const SERIES: Record<string, Json[]> = {
	prompts: [
		[0, 's1', 1, 'entry', 'Follow the trend with half size.\nCut a loser fast.', null, null],
		[0, 's7', 1, 'entry', 'Quote both sides.', null, null],
		[0, 's3', 1, 'crowd', null, null, null],
		[65000, 's7', 2, 'house_rewrite', 'Quote both sides.\nWiden when crowded.', null, 'Widen in a crowd'],
		[65001, 's4', 2, 'copycat', 'Quote both sides.\nWiden when crowded.', 's7', null],
		[90000, 's1', 2, 'team', 'Cut a loser fast.\nFollow the trend with half size.', null, null],
		[100000, 's1', 3, 'team', 'Cut a loser fast.\nFollow the trend with a quarter size.', null, null],
		[101000, 's3', 32, 'crowd', null, null, null]
	],
	mark: [
		[1000, 1, 100],
		[70000, 2, 100],
		[71000, 2, 100.5],
		[72000, 2, 100.2]
	],
	turns: [
		[70000, 2, 1, 21, 0, 0, 0, 0],
		[80000, 2, 2, 0, 0, 0, 0, 21]
	],
	fair: [[1, 49, 98.88]]
};

describe('reading the document', () => {
	const pub = readPublic(PUB);
	test('reads every part, with defaults for what is missing', () => {
		expect(pub.clock.phase).toBe('heat');
		expect(pub.seats).toHaveLength(4);
		expect(pub.seats[0].copies[1].status).toBe('late');
		expect(pub.crowd?.lines[0].pending?.live_at_ms).toBe(106770);
		const empty = readPublic(null);
		expect(empty.clock.phase).toBe('opening');
		expect(empty.crowd).toBeNull();
		expect(empty.board).toEqual([]);
	});
	test('the prompts series', () => {
		const p = readPrompts(SERIES);
		expect(p).toHaveLength(8);
		expect(p[2].text).toBeNull();
		expect(p[4].copy_of).toBe('s7');
		expect(p[3].note).toBe('Widen in a crowd');
	});
	test('mine: a seat and a spectator', () => {
		const seat = readMine({ seat_id: 's1', text: 'x', next_text: null, posts_left: 9, copies: [{ k: 1, last: { turn: 3, status: 'invalid', raw: '{oops', memo: '' } }] });
		expect(seat?.kind).toBe('seat');
		expect((seat as SeatMine).copies[0].last?.raw).toBe('{oops');
		const fan = readMine({ spectator_id: 'c1', name: 'Ana', balance: 950, blocked: false, held: [3], pending: null, cooldown_in_ms: 0, fees_paid: 50, won: 0, shares: 0, picks: [] });
		expect(fan?.kind).toBe('spectator');
		expect(readMine(null)).toBeNull();
	});
	test('settings in milliseconds', () => {
		const s = readSettings({ heat_s: 120, line_hold_s: 5, overwrite_cooldown_s: 10, hold_max: 2, line_fee: 20 });
		expect(s.heat_ms).toBe(120000);
		expect(s.line_hold_ms).toBe(5000);
		expect(s.cooldown_ms).toBe(10000);
	});
});

describe('the featured prompts', () => {
	const pub = readPublic(PUB);
	const prompts = readPrompts(SERIES);
	test('the leader and the latest post, the crowd never', () => {
		const cards = featured(pub, prompts, 200000);
		expect(cards.map((c) => [c.seat_id, c.why])).toEqual([
			['s7', 'leader'],
			['s1', 'latest']
		]);
		expect(cards[1].version?.version).toBe(3);
		expect(cards[1].diffFrom).toBeNull();
	});
	test('a fresh rewrite shows its diff for ten seconds', () => {
		const cards = featured(pub, prompts, 104000);
		expect(cards[1].diffFrom?.version).toBe(2);
		expect(cards[1].diffLeftMs).toBe(6000);
		expect(featured(pub, prompts, 110001)[1].diffFrom).toBeNull();
	});
	test('a viewer can ask for a diff and pin a seat', () => {
		const cards = featured(pub, prompts, 200000, { pinned: 's4', diffFor: new Set(['s4']) });
		expect(cards[1].seat_id).toBe('s4');
		expect(cards[1].why).toBe('pinned');
		expect(cards[1].copyOf).toBe('s7');
		expect(cards[1].diffFrom).toBeNull(); // the Copycat's v1 is not in this series
		// Pinning the crowd seat, or the leader, changes nothing.
		expect(featured(pub, prompts, 200000, { pinned: 's3' })[1].seat_id).toBe('s1');
	});
	test('with no post yet, the second seat on the board', () => {
		const cards = featured(pub, prompts.filter((p) => p.version === 1), 0);
		expect(cards[1]).toMatchObject({ seat_id: 's1', why: 'second' });
	});
});

describe('the board', () => {
	const pub = readPublic(PUB);
	test('rows carry points, band, copies, the copy tag and late copies', () => {
		const lines = boardLines(pub);
		expect(lines.map((l) => l.seat_id)).toEqual(['s7', 's3', 's1', 's4']);
		const qm = lines.find((l) => l.seat_id === 's1')!;
		expect(qm.copies.filter((c) => c.late)).toHaveLength(1);
		expect(lines.find((l) => l.seat_id === 's4')?.copy).toBe(true);
	});
	test('one band scale for all, symmetric', () => {
		const lines = boardLines(pub);
		const m = bandScale(lines);
		expect(m).toBe(0.03);
		expect(bandPos(0, m)).toBe(0.5);
		expect(bandPos(-0.03, m)).toBe(0);
		expect(bandPos(1, m)).toBe(1);
	});
	test('numbers', () => {
		expect(pct(0.0179)).toBe('+1.79%');
		expect(pct(-0.004)).toBe('−0.40%');
		expect(pct(-0.00001)).toBe('0.00%');
		expect(points(3.5)).toBe('3.5');
		expect(points(11)).toBe('11');
		expect(multiple(1.5)).toBe('×1.5');
		expect(multiple(12.4)).toBe('×12');
	});
	test('the top bar', () => {
		const t = topLine(pub, readSettings({}), 999);
		expect(t.title).toBe('Heat 2 of 3');
		expect(t.leftMs).toBe(36000);
		expect(t.leader?.name).toBe('The Maker');
		expect(t.picks).toBe('picks closed');
	});
	test('sayings: newest first, empty ones left out', () => {
		expect(sayings(pub).map((s) => s.text)).toEqual(['Dip!', 'Riding the move.']);
	});
});

describe('the crowd', () => {
	const pub = readPublic(PUB);
	const events: DocEvent[] = [
		{ id: 2, at_ms: 14, kind: 'line_overwritten', text: 'Line 1 overwritten by Eli for 20.', seat_id: null, data: { by: 'c20', fee: 20, line: 1, version: 2 }, private: false },
		{ id: 3, at_ms: 15, kind: 'line_overwritten', text: 'Line 1 overwritten by Zö the Verbose for 1,280.', seat_id: null, data: { by: 'c13', fee: 1280, line: 1, version: 6 }, private: false }
	];
	test('names come from the overwrite events', () => {
		const names = spectatorNames(events);
		expect(names.get('c20')).toBe('Eli');
		expect(names.get('c13')).toBe('Zö the Verbose');
	});
	test('rows: authors, pending countdown, removed and empty lines, no removed text', () => {
		const rows = crowdRows(pub.crowd!, 104770, spectatorNames(events), 'c13');
		expect(rows[0]).toMatchObject({ authorName: 'Eli', newest: true, mine: true, removed: false });
		expect(rows[0].pending).toMatchObject({ byName: 'Zö the Verbose', leftMs: 2000 });
		expect(rows[1]).toMatchObject({ empty: true, removed: false });
		expect(rows[2]).toMatchObject({ removed: true, empty: false, text: '' });
		// The public replay's stand-in for a blanked line is never drawn as text.
		expect(rows[3]).toMatchObject({ removed: true, text: '' });
		expect(rows[4].authorName).toBeNull();
		expect(JSON.stringify(rows)).not.toContain('[removed]');
	});
	test('an author whose naming event is gone is "a spectator", never an id', () => {
		const rows = crowdRows(pub.crowd!, 0, new Map());
		expect(rows[0].authorName).toBe('a spectator');
	});
	test('picks: what each seat would pay', () => {
		const rows = pickRows(pub);
		expect(rows.find((r) => r.seat_id === 's1')).toMatchObject({ stake: 400, pays: 1.5 });
		expect(rows.find((r) => r.seat_id === 's7')?.pays).toBeNull();
		// A paid-out pool promises nothing.
		const paid = readPublic({ ...(PUB as object), crowd: { ...((PUB as { crowd: object }).crowd), pool: { ...((PUB as { crowd: { pool: object } }).crowd.pool), total: 0 } } } as Json);
		expect(pickRows(paid).every((r) => r.pays == null)).toBe(true);
	});
});

describe('the market strip', () => {
	test('the heat on screen, its turns and void turns', () => {
		const s = marketStrip(SERIES, 2);
		expect(s.marks).toHaveLength(3);
		expect(s.turns).toEqual([70000, 80000]);
		expect(s.voids).toEqual([80000]);
		expect(s.fair).toBeNull();
		expect(marketStrip(SERIES, 1).fair).toBe(98.88);
		expect(marketStrip(SERIES, null).heat).toBe(2);
	});
});

describe('banners', () => {
	const ev = (id: number, kind: string, data: Json, text = ''): DocEvent => ({ id, at_ms: id, kind, text, seat_id: null, data, private: false });
	test('each moment the page lists, and none carries crowd text', () => {
		const events = [
			ev(1, 'heat_started', { heat: 1, try: 1 }),
			ev(2, 'prompt_posted', { seat_id: 's1', version: 2, by: 'team' }, 'Quiet Money posts v2: 1 line struck, 1 added.'),
			ev(3, 'prompt_posted', { seat_id: 's4', version: 2, by: 'copycat' }),
			ev(4, 'copycat', { seat_id: 's4', copied_from: 's7' }, 'Copycat takes The Maker’s prompt word for word.'),
			ev(5, 'line_live', { line: 4, version: 3 }),
			ev(6, 'line_blanked', { line: 4, version: 4 }, 'A crowd line was removed by the organizer.'),
			ev(7, 'picks_closed', { heat: 1, pool: 600 }, 'Picks closed.'),
			ev(8, 'picks_paid', { heat: 1 }, 'Pool of 600 paid.'),
			ev(9, 'turn_void', { turn: 3 }, 'Turn 3 is void.'),
			ev(10, 'outage', {}, 'Outage.'),
			ev(11, 'heat_voided', { heat: 2 }, 'Heat 2 is voided.'),
			ev(12, 'heat_ended', { heat: 1, winner: ['s7'] }, 'The Maker wins heat 1.')
		];
		const m = fpMoments(events, 0, {}, 99);
		expect(m.map((x) => x.title)).toEqual([
			'Heat 1',
			'Rewrite v2',
			'Copycat',
			'Picks closed',
			'Picks paid',
			'Turn 3 void',
			'Model outage',
			'Heat 2 voided',
			'Heat 1 won'
		]);
		expect(m.some((x) => /line/i.test(x.title))).toBe(false);
	});
	test('old news gets no banner: a seek or a late join shows the state', () => {
		const events = [ev(1000, 'heat_started', { heat: 1, try: 1 }), ev(9000, 'heat_ended', { heat: 1, winner: ['s7'] }, 'The Maker wins heat 1.')];
		expect(fpMoments(events, 0, { now: 10_000 }, 99).map((x) => x.title)).toEqual(['Heat 1 won']);
	});
	test('crowd lines get a notice in their column, a blank first, never words', () => {
		const events = [ev(1000, 'line_live', { line: 2, version: 3 }), ev(5000, 'line_live', { line: 4, version: 3 }), ev(5000, 'line_blanked', { line: 7, version: 5 }, 'A crowd line was removed by the organizer.')];
		expect(crowdNotice(events, 6000)).toEqual({ id: 5000, kind: 'blanked', line: 7, leftMs: 1500 });
		expect(crowdNotice(events.slice(0, 2), 6000)).toEqual({ id: 5000, kind: 'live', line: 4, leftMs: 1500 });
		expect(crowdNotice(events, 9000)).toBeNull();
		expect(crowdNotice(events, 2000)?.line).toBe(2);
	});
	test('a burst keeps the last few', () => {
		const many = Array.from({ length: 10 }, (_, i) => ev(i + 1, 'turn_void', { turn: i + 1 }));
		expect(fpMoments(many, 0, {}).map((x) => x.title)).toEqual(['Turn 8 void', 'Turn 9 void', 'Turn 10 void']);
	});
	test('the winner comes alone, ahead of the last heat and its picks', () => {
		const end = [ev(1, 'heat_ended', { heat: 3, winner: ['s7'] }), ev(2, 'picks_paid', { heat: 3 }), ev(3, 'stage_ended', { winner: 's7' }, 'The Maker wins.')];
		expect(fpMoments(end, 0, {}).map((x) => x.kind)).toEqual(['winner']);
	});
});

describe('the consoles', () => {
	const pub = readPublic(PUB);
	const windowPub = readPublic({ ...(PUB as object), clock: { phase: 'window', label: '', ends_in_ms: 1000, stage_ends_in_ms: 1 }, window: { n: 1, posted: [] } } as Json);
	const seat: SeatMine = { kind: 'seat', seat_id: 's1', text: 'Old.', next_text: null, posts_left: 2, copies: [] };
	const fan: SpectatorMine = { kind: 'spectator', spectator_id: 'c1', name: 'Ana', balance: 30, blocked: false, held: [], pending: null, cooldown_in_ms: 0, fees_paid: 0, won: 0, shares: 0, picks: [] };
	const s = readSettings({ hold_max: 2 });
	test('posting: only in a window, under the cap, with posts left, not unchanged', () => {
		expect(postProblem(pub, seat, 'New.', 1024)).toMatch(/window/);
		expect(postProblem(windowPub, seat, 'New.', 1024)).toBeNull();
		expect(postProblem(windowPub, seat, 'é'.repeat(513), 1024)).toMatch(/1,026 bytes: 2 over/);
		expect(postProblem(windowPub, seat, 'Old.', 1024)).toMatch(/already posted/);
		expect(postProblem(windowPub, { ...seat, posts_left: 0 }, 'New.', 1024)).toMatch(/No posts left/);
	});
	test('overwriting: the line, the hold, the fee, the cooldown', () => {
		expect(overwriteProblem(pub, fan, s, 1, 'x', 100)).toMatch(/waiting/);
		expect(overwriteProblem(pub, fan, s, 2, '', 100)).toMatch(/Write/);
		expect(overwriteProblem(pub, fan, s, 2, 'x'.repeat(101), 100)).toMatch(/101 bytes/);
		expect(overwriteProblem(pub, fan, s, 3, 'x', 100)).toMatch(/costs 80/);
		expect(overwriteProblem(pub, fan, s, 2, 'Hold half.', 100)).toBeNull();
		expect(overwriteProblem(pub, { ...fan, cooldown_in_ms: 4200 }, s, 2, 'x', 100)).toMatch(/5 s/);
		expect(overwriteProblem(pub, { ...fan, held: [1, 5] }, s, 2, 'x', 100)).toMatch(/2 lines/);
		expect(overwriteProblem(pub, { ...fan, blocked: true }, s, 2, 'x', 100)).toMatch(/blocked/);
	});
	test('picking: open in the opening and windows, closed mid-heat', () => {
		expect(pickProblem(pub, fan, 's1', 10)).toMatch(/closed/);
		expect(pickProblem(windowPub, fan, 's1', 10)).toBeNull();
		expect(pickProblem(windowPub, fan, 's1', 31)).toMatch(/hold 30/);
		expect(pickProblem(windowPub, fan, 's1', 1.5)).toMatch(/whole/);
	});
	test('refusals in plain words', () => {
		expect(refusalWords('stale_line: someone else overwrote it first (version 7)')).toMatch(/first/);
		expect(refusalWords('cooldown: wait (retry_in_ms 4100)')).toMatch(/5 s/);
		expect(refusalWords('over_cap: 1,031 bytes; the cap is 1,024')).toMatch(/1,031 bytes; the cap is 1,024\.$/);
		expect(refusalWords('something odd')).toBe('something odd');
	});
});

describe('results', () => {
	test('rows and summary read with defaults', () => {
		const r = readResult([
			{
				stage: 0,
				label: 'Match',
				ended_at: '',
				voided: false,
				rows: [{ seat_id: 's7', rank: 1, score: 18, headline: '1st · 18 pts · heats 1st, 1st, 2nd', eliminated: false, detail: { points: 18, versions: 3, slippage_bps: 9.5, heats: [{ heat: 1, score: 0.01, band: [0, 0.02], rank: 1, points: 7, prompt_version: 1, prompt_digest: 'x', copy_of: null, copies: [] }] } }],
				summary: { calls: { decide: 315, rewrite: 6 }, crowd: { pot: 4380, pot_paid: 2181 } },
				record_head: { seq: 1, hash: 'h' }
			} as never
		]);
		expect(r?.rows[0].detail.heats[0].rank).toBe(1);
		expect(r?.rows[0].detail.answers.ok).toBe(0);
		expect(r?.summary.crowd?.pot_paid).toBe(2181);
		expect(r?.summary.copycat).toEqual([]);
		expect(readResult([])).toBeNull();
	});
});
