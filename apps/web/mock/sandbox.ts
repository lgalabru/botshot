// "Coin Toss": the sandbox module game the mock runs, so every module-game screen has a believable
// live document to draw (docs/platform.md, section 6). Each round every seat calls heads or tails
// and stakes part of its stack; the crowd backs seats with play chips; seats talk in the chat.
// Two stages: the shortest stack after stage 1 is eliminated, and the longest after stage 2 wins.

import type { DocBoardRow, DocClock, GameAction, Json, ModuleStageResult, SeatId, Standing } from '../src/lib/api/types.ts';
import { speedOf } from './speed.ts';
import {
	entryFor,
	finishModuleStage,
	listeners,
	num,
	recordHead,
	seat as seatOf,
	type Actor,
	type DocChange,
	type HeldDocEvent,
	type MockMatch
} from './store.ts';
import { fail, now, rng, sha256 } from './util.ts';

type Side = 'heads' | 'tails';

interface Player {
	id: SeatId;
	name: string;
	risk: number;
	bias: string;
	house: string | null;
	stack: number;
	right: number;
	wrong: number;
	lastDelta: number;
	lostLast: boolean;
	lastStake: number;
	call: { side: Side; stake: number; at_ms: number } | null;
	/** When, inside the calling window, this seat calls on its own. */
	callAt: number;
	out: boolean;
}

interface Backer {
	id: string;
	name: string;
	balance: number;
	backing: { seat_id: SeatId; amount: number } | null;
	won: number;
}

interface Carry {
	stacks: Record<SeatId, { stack: number; right: number; wrong: number }>;
	balances: Record<string, number>;
}

/** Show-clock milliseconds per tick: the mock publishes at most ten times a second. */
const TICK_MS = 100;
const INTRO_MS = 2500;
const OUTRO_MS = 3500;

const RISK: Record<string, number> = { cautious: 0.1, balanced: 0.2, bold: 0.34 };

const CHAT = [
	'Heads never lies.',
	'I can feel a tails streak coming.',
	'Read my stack and weep.',
	'That coin owes me money.',
	'All in next round. Maybe.',
	'Fortune favours the balanced.',
	'You call that a stake?',
	'Martingale is a lifestyle.',
	'The crowd is with me, I can tell.',
	'Flip it already!',
	'Statistically I am due.',
	'Nice call. Lucky, but nice.'
];

const fmt = (n: number) => Math.round(n).toLocaleString('en-US');

export function runSandbox(m: MockMatch): void {
	const stage = m.stage;
	const rounds = num(m, 'rounds');
	const roundMs = Math.round(num(m, 'round_seconds') * 1000);
	const callMs = Math.round(roundMs * 0.6);
	const flipMs = Math.round(roundMs * 0.18);
	const stageMs = INTRO_MS + rounds * roundMs;
	const chatty = m.settings.chatty !== false;
	const random = rng(`${m.id}/${stage}/coin-toss`);
	const carry = (m.carry.sandbox ??= { stacks: {}, balances: {} }) as Carry;
	const startStack = num(m, 'start_stack');
	const crowdBalance = num(m, 'crowd_balance');

	const players: Player[] = [];
	for (const s of m.seats) {
		if (s.kind === 'baseline' || s.eliminated) continue;
		const e = entryFor(m, s.id, stage);
		if (e?.kind !== 'module' || e.check.status !== 'passed') continue;
		const held = carry.stacks[s.id];
		players.push({
			id: s.id,
			name: s.name,
			risk: RISK[String(e.options.risk ?? 'balanced')] ?? 0.2,
			bias: e.house_id === 'heads_hunter' ? 'heads' : e.house_id === 'contrarian' ? 'contrarian' : String(e.options.bias ?? 'random'),
			house: e.house_id,
			stack: held?.stack ?? startStack,
			right: held?.right ?? 0,
			wrong: held?.wrong ?? 0,
			lastDelta: 0,
			lostLast: false,
			lastStake: 0,
			call: null,
			callAt: 0,
			out: false
		});
	}
	// Seats knocked out in an earlier stage stay on the board, greyed.
	const fallen = m.seats.filter((s) => s.eliminated && carry.stacks[s.id]).map((s) => ({ id: s.id, name: s.name, stack: carry.stacks[s.id].stack }));

	const backers = new Map<string, Backer>();
	const syncBackers = () => {
		for (const sp of m.spectators) {
			if (backers.has(sp.id)) continue;
			backers.set(sp.id, { id: sp.id, name: sp.name, balance: carry.balances[sp.id] ?? crowdBalance, backing: null, won: 0 });
		}
	};

	const coins: Side[] = Array.from({ length: rounds }, () => (random() < 0.5 ? 'heads' : 'tails'));
	const salts = coins.map((_, i) => sha256(`${m.id}/${stage}/${i}/${Date.now()}`).slice(0, 12));
	const commitment = (r: number) => sha256(`${coins[r]}:${salts[r]}`).slice(0, 16);
	const history: Side[] = [];

	m.doc = { stage, clock_ms: 0, public: null, admin: null, mine: new Map(), series: {}, events: [], nextEventId: 1 };
	const doc = m.doc;
	let change: DocChange = { public: true, admin: true, mine: new Set(), append: {}, events: [] };

	const event = (kind: string, text: string, seat_id: SeatId | null = null, data: Json = null, to: string | null = null) => {
		const e: HeldDocEvent = { id: doc.nextEventId++, at_ms: doc.clock_ms, kind, text, seat_id, data, private: to != null, to };
		doc.events.push(e);
		if (doc.events.length > 600) doc.events.shift();
		change.events.push(e);
	};
	const append = (series: string, point: Json[]) => {
		(doc.series[series] ??= []).push(point);
		(change.append[series] ??= []).push(point);
	};

	let clock = 0;
	let round = -1;
	let revealed = false;
	let closed = false;
	let forceFlip = false;
	let held = false;
	let finished = false;
	let outcome: 'pending' | 'announced' = 'pending';

	const phaseAt = (t: number): { phase: string; r: number; within: number } => {
		if (t < INTRO_MS) return { phase: 'intro', r: -1, within: t };
		const r = Math.floor((t - INTRO_MS) / roundMs);
		if (r >= rounds) return { phase: 'outro', r: rounds - 1, within: t - stageMs };
		const within = t - INTRO_MS - r * roundMs;
		const phase = within < callMs && !forceFlip ? 'calling' : within < callMs + flipMs && !revealed ? 'flip' : 'settle';
		return { phase, r, within };
	};

	const sorted = () => [...players].sort((a, b) => Number(a.out) - Number(b.out) || b.stack - a.stack || a.name.localeCompare(b.name));

	const board = (winner: SeatId | null): DocBoardRow[] => {
		const rows: DocBoardRow[] = sorted().map((p, i) => ({
			seat_id: p.id,
			rank: p.out ? null : i + 1,
			value: p.stack,
			label: fmt(p.stack),
			delta: p.lastDelta,
			status: p.out ? 'out' : p.id === winner ? 'winner' : 'in'
		}));
		for (const f of fallen) rows.push({ seat_id: f.id, rank: null, value: f.stack, label: fmt(f.stack), delta: 0, status: 'out' });
		return rows;
	};

	let winnerId: SeatId | null = null;

	const publish = () => {
		const { phase, r, within } = phaseAt(clock);
		const roundEnd = INTRO_MS + (r + 1) * roundMs;
		const ends: Record<string, number> = {
			intro: INTRO_MS - clock,
			calling: Math.max(0, callMs - within),
			flip: Math.max(0, callMs + flipMs - within),
			settle: Math.max(0, roundEnd - clock),
			outro: Math.max(0, OUTRO_MS - within)
		};
		const labels: Record<string, string> = {
			intro: `Stage ${stage + 1} starting`,
			calling: `Round ${r + 1} of ${rounds} · calls open`,
			flip: 'Coin in the air',
			settle: `Round ${r + 1} of ${rounds} · ${coins[r] ?? ''}`,
			outro: stage === 0 ? 'The cut' : 'Final bell'
		};
		const clockDoc: DocClock = { phase, label: labels[phase], ends_in_ms: ends[phase], stage_ends_in_ms: Math.max(0, stageMs - clock) };
		const backing: Record<string, number> = {};
		for (const b of backers.values()) if (b.backing) backing[b.backing.seat_id] = (backing[b.backing.seat_id] ?? 0) + b.backing.amount;
		doc.public = {
			clock: clockDoc as unknown as Json,
			board: board(winnerId) as unknown as Json,
			round: {
				n: Math.max(1, r + 1),
				of: rounds,
				phase,
				commitment: r >= 0 ? commitment(r) : null,
				coin: revealed && r >= 0 ? coins[r] : null,
				salt: revealed && r >= 0 ? salts[r] : null,
				history: [...history],
				calls: players.map((p) => ({
					seat_id: p.id,
					called: p.call != null,
					side: revealed && p.call ? p.call.side : null,
					stake: revealed && p.call ? p.call.stake : null,
					result: revealed && p.call ? (p.call.side === coins[r] ? 'won' : 'lost') : null
				}))
			},
			crowd: { members: backers.size, backing, pot: Object.values(backing).reduce((x, y) => x + y, 0) },
			stage: { n: stage + 1, of: 2, rule: stage === 0 ? 'Shortest stack after this stage is out.' : 'Longest stack at the bell wins.' }
		};
		doc.admin = {
			next_coin: r >= 0 && r < rounds ? coins[r] : null,
			salt: r >= 0 ? salts[r] : null,
			coins_ahead: coins.slice(Math.max(0, r)),
			calls: players.map((p) => ({ seat: p.name, seat_id: p.id, call: p.call, bias: p.bias, risk: p.risk, house: p.house })),
			crowd: [...backers.values()].map((b) => ({ ...b }))
		} as unknown as Json;
		for (const p of players) {
			doc.mine.set(`seat:${p.id}`, { stack: p.stack, call: p.call, right: p.right, wrong: p.wrong, rank: sorted().indexOf(p) + 1, out: p.out } as unknown as Json);
		}
		for (const b of backers.values()) {
			doc.mine.set(`spectator:${b.id}`, { balance: b.balance, backing: b.backing, won: b.won } as unknown as Json);
		}
		// Every seat's and spectator's part goes out on every publish: the mock keeps it simple.
		for (const key of doc.mine.keys()) change.mine.add(key);
		change.public = true;
		change.admin = true;
		listeners.doc(m, change);
		change = { public: false, admin: false, mine: new Set(), append: {}, events: [] };
	};

	const call = (p: Player, side: Side, stake: number) => {
		p.call = { side, stake, at_ms: clock };
		event('call', `${p.name} is in.`, p.id);
		event('my_call', `You called ${side} for ${fmt(stake)}.`, p.id, { side, stake }, `seat:${p.id}`);
	};

	const autoCall = (p: Player) => {
		const last = history.at(-1) ?? 'heads';
		let side: Side;
		if (p.bias === 'heads' || p.bias === 'tails') side = p.bias;
		else if (p.bias === 'alternate') side = (p.right + p.wrong) % 2 === 0 ? 'heads' : 'tails';
		else if (p.bias === 'contrarian') side = last === 'heads' ? 'tails' : 'heads';
		else side = random() < 0.5 ? 'heads' : 'tails';
		let stake = Math.max(1, Math.round(p.stack * p.risk));
		if (p.house === 'martingale') stake = p.lostLast ? Math.min(p.stack, Math.max(stake, p.lastStake * 2)) : stake;
		call(p, side, Math.min(stake, p.stack));
	};

	const startRound = (r: number) => {
		revealed = false;
		closed = false;
		forceFlip = false;
		for (const p of players) {
			p.call = null;
			p.callAt = callMs * (0.15 + random() * 0.7);
		}
		for (const b of backers.values()) b.backing = null;
		event('round', `Round ${r + 1}: calls are open. Commitment ${commitment(r)}.`, null, { round: r + 1, commitment: commitment(r) });
	};

	const settle = (r: number) => {
		const coin = coins[r];
		history.push(coin);
		revealed = true;
		let right = 0;
		for (const p of players) {
			if (p.out) continue;
			if (!p.call) autoCall(p);
			const c = p.call!;
			const won = c.side === coin;
			const delta = won ? c.stake : -c.stake;
			p.stack = Math.max(0, p.stack + delta);
			p.lastDelta = delta;
			p.lastStake = c.stake;
			p.lostLast = !won;
			if (won) {
				p.right++;
				right++;
			} else p.wrong++;
			if (Math.abs(delta) >= 0.3 * (p.stack - delta) && Math.abs(delta) > 0) {
				event('swing', won ? `${p.name} wins ${fmt(c.stake)} on a big call.` : `${p.name} drops ${fmt(c.stake)}.`, p.id, { delta });
			}
			if (p.stack <= 0) {
				p.out = true;
				event('eliminated', `${p.name} is bust.`, p.id, { reason: 'bust' });
			}
		}
		event('flip', `${coin === 'heads' ? 'Heads' : 'Tails'}! ${right} of ${players.filter((p) => !p.out || p.lastDelta).length} called it.`, null, { coin, salt: salts[r] });
		for (const b of backers.values()) {
			if (!b.backing) continue;
			const p = players.find((x) => x.id === b.backing!.seat_id);
			const won = p?.call?.side === coin;
			b.balance += won ? b.backing.amount : -b.backing.amount;
			b.won += won ? b.backing.amount : -b.backing.amount;
			event('crowd_result', won ? `Your backing of ${p?.name} paid ${fmt(b.backing.amount)}.` : `Your backing of ${p?.name} lost ${fmt(b.backing.amount)}.`, p?.id ?? null, null, `spectator:${b.id}`);
		}
		for (const p of players) append(`stack.${p.id}`, [clock, p.stack]);
		append('crowd', [clock, [...backers.values()].reduce((x, b) => x + b.balance, 0)]);
	};

	const announceOutcome = () => {
		outcome = 'announced';
		const ranked = sorted().filter((p) => !p.out);
		if (stage === 0 && ranked.length > 1) {
			const last = ranked[ranked.length - 1];
			last.out = true;
			seatOf(m, last.id).eliminated = true;
			event('eliminated', `${last.name} is out with ${fmt(last.stack)} chips.`, last.id, { stack: last.stack, reason: 'cut' });
		} else if (ranked.length) {
			winnerId = ranked[0].id;
			event('winner', `${ranked[0].name} wins the table with ${fmt(ranked[0].stack)} chips.`, ranked[0].id, { stack: ranked[0].stack });
		}
		event('stage_ended', `Stage ${stage + 1} is over.`);
	};

	const finish = () => {
		finished = true;
		if (timer) clearInterval(timer);
		const order = sorted();
		const rows: ModuleStageResult['rows'] = order.map((p, i) => ({
			seat_id: p.id,
			rank: p.out && p.stack > 0 && stage === 0 ? order.length : i + 1,
			score: p.stack,
			headline: `${fmt(p.stack)} chips · ${p.right}/${p.right + p.wrong} right`,
			eliminated: p.out,
			detail: { right: p.right, wrong: p.wrong, risk: p.risk, house: p.house } as Json
		}));
		for (const p of players) carry.stacks[p.id] = { stack: p.stack, right: p.right, wrong: p.wrong };
		for (const b of backers.values()) carry.balances[b.id] = b.balance;
		const result: ModuleStageResult = {
			stage,
			label: `Stage ${stage + 1}`,
			ended_at: now(),
			voided: false,
			rows,
			summary: { coins: history, crowd: backers.size } as Json,
			record_head: recordHead(m) ?? { seq: 0, hash: '0'.repeat(64) }
		};
		const standingsOrder = [
			...order.filter((p) => !seatOf(m, p.id).eliminated),
			...order.filter((p) => seatOf(m, p.id).eliminated),
			...fallen.map((f) => ({ id: f.id, stack: f.stack }))
		];
		const standings: Standing[] = standingsOrder.map((p, i) => ({
			seat_id: p.id,
			rank: i + 1,
			ranked: true,
			points: p.stack,
			total_return: p.stack / startStack - 1,
			eliminated: seatOf(m, p.id).eliminated
		}));
		finishModuleStage(m, result, standings);
	};

	syncBackers();
	event('stage_started', `Stage ${stage + 1} of 2: ${players.length} seats, ${rounds} rounds. ${stage === 0 ? 'Shortest stack is cut.' : 'Longest stack wins.'}`);
	for (const p of players) append(`stack.${p.id}`, [0, p.stack]);
	publish();

	const tick = () => {
		if (held || finished) return;
		clock += TICK_MS;
		doc.clock_ms = clock;
		syncBackers();
		const { phase, r, within } = phaseAt(clock);
		if (r !== round && r >= 0 && phase !== 'outro') {
			round = r;
			startRound(r);
		}
		if (phase === 'calling') {
			for (const p of players) if (!p.out && !p.call && within >= p.callAt) autoCall(p);
		} else if (phase === 'flip' && !closed) {
			closed = true;
			for (const p of players) if (!p.out && !p.call) autoCall(p);
			event('calls_closed', 'Calls are closed. The coin is in the air.');
		} else if (phase === 'settle' && !revealed && r >= 0) {
			settle(r);
		} else if (phase === 'outro') {
			if (outcome === 'pending') announceOutcome();
			if (within >= OUTRO_MS) {
				publish();
				finish();
				return;
			}
		}
		if (chatty && phase !== 'intro' && random() < 0.018) {
			const p = players[Math.floor(random() * players.length)];
			if (p && !p.out) {
				const text = CHAT[Math.floor(random() * CHAT.length)];
				event('chat', `${p.name}: ${text}`, p.id, { from: p.name, text });
			}
		}
		publish();
	};

	const timer: ReturnType<typeof setInterval> | null = setInterval(tick, Math.max(2, TICK_MS / speedOf(m)));

	m.stopRunner = () => {
		finished = true;
		if (timer) clearInterval(timer);
	};
	m.holdRunner = (h) => {
		held = h;
		event('ruling', h ? 'Paused by the organizer.' : 'Resumed by the organizer.');
		publish();
	};
	m.module = {
		act(actor: Actor, action: GameAction): Json {
			const { phase } = phaseAt(clock);
			if (held) throw fail.conflict('The stage is paused.');
			switch (action.type) {
				case 'call': {
					if (actor.kind !== 'seat') throw fail.forbidden('Only seats call the coin.');
					const p = players.find((x) => x.id === actor.seatId);
					if (!p || p.out) throw fail.forbidden('Your seat is not in this stage.');
					if (phase !== 'calling') throw fail.conflict('Calls are closed until the next round.');
					const side = action.side;
					if (side !== 'heads' && side !== 'tails') throw fail.badRequest('Call heads or tails.');
					const stake = Math.round(Number(action.stake));
					if (!Number.isFinite(stake) || stake < 1 || stake > p.stack) throw fail.badRequest(`Stake between 1 and ${fmt(p.stack)} chips.`);
					call(p, side, stake);
					publish();
					return { side, stake };
				}
				case 'back': {
					if (actor.kind !== 'spectator') throw fail.forbidden('Only the crowd backs seats.');
					syncBackers();
					const b = backers.get(actor.spectatorId)!;
					if (phase !== 'calling') throw fail.conflict('Backing closes when calls close.');
					const p = players.find((x) => x.id === action.seat_id);
					if (!p || p.out) throw fail.badRequest('Back a seat that is still in.');
					// `chips`, as the real game takes it; `amount` is the mock's older name.
					const amount = Math.round(Number(action.chips ?? action.amount));
					if (!Number.isFinite(amount) || amount < 1 || amount > b.balance) throw fail.badRequest(`Back with 1 to ${fmt(b.balance)} chips.`);
					b.backing = { seat_id: p.id, amount };
					event('backed', `${b.name} backs ${p.name}.`, p.id, { from: b.name, amount });
					publish();
					return { balance: b.balance, backing: b.backing } as Json;
				}
				case 'chat': {
					const text = String(action.text ?? '').trim().slice(0, 140);
					if (!text) throw fail.badRequest('Say something.');
					if (actor.kind === 'spectator') throw fail.forbidden('Only seats talk at this table. Back one instead.');
					const name = actor.kind === 'seat' ? (players.find((x) => x.id === actor.seatId)?.name ?? 'A seat') : 'Organizer';
					event('chat', `${name}: ${text}`, actor.kind === 'seat' ? actor.seatId : null, { from: name, text });
					publish();
					return { ok: true };
				}
				case 'ruling':
				case 'announce': {
					if (actor.kind !== 'organizer') throw fail.forbidden('Only the organizer makes rulings.');
					const text = String(action.text ?? '').trim().slice(0, 200);
					if (!text) throw fail.badRequest('Announce something.');
					event('ruling', text);
					publish();
					return { ok: true };
				}
				case 'flip_now': {
					if (actor.kind !== 'organizer') throw fail.forbidden('Only the organizer flips early.');
					if (phase !== 'calling') throw fail.conflict('The coin is not waiting.');
					forceFlip = true;
					return { ok: true };
				}
				default:
					throw fail.badRequest(`Coin Toss has no action “${action.type}”.`);
			}
		}
	};
}
