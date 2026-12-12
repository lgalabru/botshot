// Synthetic stages. Not an engine: prices are random walks shaped a little by the scenario's
// name, and "decisions" are random draws, so every screen has plausible ticks, events and
// results to show. Nothing here reproduces a game rule beyond what the screens display.

import type {
	Action,
	ArenaLive,
	ArenaStatus,
	ArenaTick,
	DecisionData,
	LeaderRow,
	Leg,
	LegResult,
	Pairing,
	RunResult,
	Seat,
	SeatId,
	StageResult,
	StageRow,
	Standing
} from '../src/lib/api/types.ts';
import { broadcastTick, startRecording } from './feed.ts';
import { runSandbox } from './sandbox.ts';
import { speedOf } from './speed.ts';
import {
	entryFor,
	finishStage,
	listeners,
	num,
	pushEvent,
	record,
	recordHead,
	seat,
	settlePairing,
	stageLabel,
	str,
	type MockMatch
} from './store.ts';
import { gauss, now, rng, sha256 } from './util.ts';

export { setSpeed } from './speed.ts';

const START_EQUITY = 10_000;
const START_PRICE = 142;

interface Clock {
	stop(): void;
	hold(held: boolean): void;
}

/** Calls `step` every `ms` until it returns false, unless held. */
function every(ms: number, step: () => boolean): Clock {
	let held = false;
	let stopped = false;
	const timer = setInterval(() => {
		if (held || stopped) return;
		if (!step()) {
			stopped = true;
			clearInterval(timer);
		}
	}, ms);
	return {
		stop() {
			stopped = true;
			clearInterval(timer);
		},
		hold(h) {
			held = h;
		}
	};
}

function emptySeries(): ArenaLive['series'] {
	return { step: [], mark: [], equity: [], position: [], margin_ratio: [] };
}

/** One synthetic price path. */
function pricePath(scenario: string, seed: string, steps: number) {
	const random = rng(seed);
	const direction = random() < 0.5 ? -1 : 1;
	let mark = START_PRICE * (0.95 + random() * 0.1);
	const anchor = mark;
	return (step: number): number => {
		let drift = 0;
		let vol = 0.0035;
		switch (scenario) {
			case 'trend':
				drift = 0.0007 * direction;
				break;
			case 'range':
				drift = -0.08 * Math.log(mark / anchor);
				break;
			case 'shock':
				if (step === Math.floor(steps * 0.4)) drift = -0.07;
				else if (step > steps * 0.4) drift = 0.0004;
				vol = 0.0025;
				break;
			case 'squeeze':
				vol = 0.007;
				if (random() < 0.02) drift = (random() < 0.5 ? -1 : 1) * 0.035;
				break;
			case 'cascade':
				vol = 0.006;
				drift = -0.0012;
				if (random() < 0.015) drift = -0.04;
				break;
		}
		mark *= Math.exp(drift + vol * gauss(random));
		return mark;
	};
}

const clamp = (x: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, x));

// --- Fine Print -----------------------------------------------------------------------------

const SAYS = {
	long: ['Trend intact, adding on the pullback.', 'Buyers in control. Leaning long.', 'Higher lows. Staying long.'],
	short: ['Rolling over. Short the bounce.', 'Lower highs. Pressing short.', 'Fading the spike.'],
	flat: ['Nothing clean here. Standing aside.', 'Flat until the range breaks.', 'Too noisy. Waiting.'],
	quote: ['Quoting both sides, wide.', 'Making a market while it chops.']
};

interface FpArena {
	live: ArenaLive;
	seat: Seat;
	run: number;
	bias: number;
	target: number;
	pending: { target: number; at: number; quote: boolean } | null;
	equity: number;
	position: number;
	peak: number;
	drawdown: number;
	fills: number;
	decisions: RunResult['decisions'];
	baseline: number | null;
	duplicate: boolean;
}

function runFinePrint(m: MockMatch): void {
	const stage = m.stage;
	const K = num(m, 'steps_per_turn');
	const turns = num(m, 'turns');
	const steps = K * turns;
	const runs = num(m, 'runs');
	const think = Math.min(4, K - 1);
	const scenarios = (m.settings.scenarios as string[]) ?? [];
	const scenario = scenarios[stage] ?? 'trend';
	const seed = sha256(`${m.id}/${stage}/${Date.now()}`).slice(0, 16);
	const stepMs = Math.max(m.speed ? 5 : 20, (num(m, 'step_seconds') * 1000) / speedOf(m));
	const maxPosition = 60;

	const paths = Array.from({ length: runs }, (_, r) => pricePath(scenario, `${seed}/${r + 1}`, steps));
	const marks = Array.from({ length: runs }, () => START_PRICE);
	const random = rng(seed);

	const playing = m.seats.filter((s) => s.kind === 'baseline' || entryFor(m, s.id, stage));
	const arenas: FpArena[] = [];
	for (const s of playing) {
		const entry = entryFor(m, s.id, stage);
		const baseline = s.kind === 'baseline' ? m.seats.filter((x) => x.kind === 'baseline').indexOf(s) : null;
		for (let r = 1; r <= runs; r++) {
			arenas.push({
				live: {
					id: `${m.id}-h${stage}-${s.id}-r${r}`,
					seat_id: s.id,
					run: r,
					group: `run ${r}`,
					pairing: null,
					status: 'running',
					start_equity: START_EQUITY,
					max_position: maxPosition,
					series: emptySeries()
				},
				seat: s,
				run: r,
				bias: entry && entry.kind === 'prompt' ? (Number.parseInt(entry.digest.slice(0, 4), 16) / 65535) * 2 - 1 : 0,
				target: 0,
				pending: null,
				equity: START_EQUITY,
				position: 0,
				peak: START_EQUITY,
				drawdown: 0,
				fills: 0,
				decisions: { accepted: 0, rejected: 0, late: 0 },
				baseline,
				duplicate: entry?.kind === 'prompt' && entry.duplicate_of != null
			});
		}
	}

	m.live = {
		stage,
		segment: 'heat',
		segment_label: `${stageLabel(m)} ${stage + 1}`,
		step: 0,
		steps,
		turn: 0,
		turns,
		step_ms: stepMs,
		resumes_at: null,
		arenas: arenas.map((a) => a.live),
		leaderboard: [],
		events: []
	};
	listeners.snapshot(m);
	pushEvent(m, {
		segment: 'heat',
		step: 0,
		kind: 'segment_started',
		seat_id: null,
		arena_id: null,
		text: `${stageLabel(m)} ${stage + 1} started: ${scenario}, ${runs} run${runs === 1 ? '' : 's'} per seat.`,
		decision: null
	});

	const history = Array.from({ length: runs }, () => [START_PRICE]);
	let step = 0;

	const leaderboard = (): LeaderRow[] => {
		const rows = playing.map((s) => {
			const returns = arenas.filter((a) => a.seat === s).map((a) => a.equity / START_EQUITY - 1);
			const mean = returns.reduce((x, y) => x + y, 0) / Math.max(1, returns.length);
			const spread = returns.length ? Math.max(...returns) - Math.min(...returns) : 0;
			const ranked = s.kind === 'player' && !arenas.find((a) => a.seat === s)?.duplicate;
			return { seat_id: s.id, rank: null as number | null, ranked, value: mean, spread, knockouts: 0 };
		});
		rows.sort((a, b) => Number(b.ranked) - Number(a.ranked) || b.value - a.value);
		let rank = 0;
		for (const row of rows) if (row.ranked) row.rank = ++rank;
		return rows;
	};

	const decide = (a: FpArena, turn: number) => {
		const h = history[a.run - 1];
		const momentum = (h[h.length - 1] - h[Math.max(0, h.length - 1 - K)]) / h[h.length - 1];
		if (a.baseline != null) {
			a.pending = { target: [0, 0.5, -Math.sign(momentum) * 0.5][a.baseline] ?? 0, at: step + think, quote: false };
			return;
		}
		const roll = random();
		const base = { turn, run: a.run, latency_ms: Math.round(700 + random() * 3500) };
		if (roll < 0.04) {
			a.decisions.late++;
			const decision: DecisionData = { ...base, actions: [], say: null, effective_step: null, latency_ms: null, reason: 'No answer within 5 s.', memo: null, raw: null };
			pushEvent(m, { segment: 'heat', step, kind: 'late', seat_id: a.seat.id, arena_id: a.live.id, text: `${a.seat.name} run ${a.run}: no answer in time; the previous decision stands.`, decision });
			return;
		}
		if (roll < 0.07) {
			a.decisions.rejected++;
			const raw = '{"actions":[{"type":"target","position":1.4,"urgency":"normal"}]}';
			const decision: DecisionData = { ...base, actions: [], say: null, effective_step: null, reason: 'target.position 1.4 is outside −1 to 1.', memo: null, raw };
			pushEvent(m, { segment: 'heat', step, kind: 'rejected', seat_id: a.seat.id, arena_id: a.live.id, text: `${a.seat.name} run ${a.run}: answer refused (position out of range).`, decision });
			return;
		}
		a.decisions.accepted++;
		const target = Number(clamp(a.bias * 0.6 + momentum * 120 + gauss(random) * 0.25, -1, 1).toFixed(2));
		const quote = random() < 0.25;
		const actions: Action[] = [{ type: 'target', position: target, urgency: random() < 0.3 ? 'aggressive' : 'normal' }];
		if (quote) actions.push({ type: 'quote', bid_bps: 8, ask_bps: 12, size: 0.1 });
		const mood = Math.abs(target) < 0.15 ? 'flat' : target > 0 ? 'long' : 'short';
		const lines = quote && mood === 'flat' ? SAYS.quote : SAYS[mood];
		const say = lines[Math.floor(random() * lines.length)];
		const memo = `Turn ${turn}: ${mood} ${Math.abs(target).toFixed(2)}. Momentum ${(momentum * 100).toFixed(2)}%.`;
		const decision: DecisionData = {
			...base,
			actions,
			say,
			effective_step: step + think,
			reason: null,
			memo,
			raw: JSON.stringify({ actions, memo, say })
		};
		a.pending = { target, at: step + think, quote };
		const words = `${mood === 'flat' ? 'flat' : `${mood} ${Math.abs(target).toFixed(2)}`}${quote ? ', quoting 8/12 bps' : ''}`;
		pushEvent(m, { segment: 'heat', step, kind: 'decision', seat_id: a.seat.id, arena_id: a.live.id, text: `${a.seat.name} run ${a.run}: ${words}`, decision });
	};

	const clock = every(stepMs, () => {
		step += 1;
		for (let r = 0; r < runs; r++) {
			marks[r] = paths[r](step);
			history[r].push(marks[r]);
		}
		const ticks: ArenaTick[] = [];
		for (const a of arenas) {
			const offset = (a.run - 1) * 2;
			if ((step - 1 - offset) % K === 0 && step - 1 >= offset) decide(a, Math.floor((step - 1 - offset) / K) + 1);
			if (a.pending && step >= a.pending.at) {
				a.target = a.pending.target;
				a.pending = null;
			}
			const mark = marks[a.run - 1];
			const previous = history[a.run - 1][history[a.run - 1].length - 2];
			a.equity += a.position * (mark - previous);
			const wanted = a.target * maxPosition;
			const trade = (wanted - a.position) * 0.4;
			if (Math.abs(trade) > 0.05) {
				a.position += trade;
				a.equity -= Math.abs(trade) * mark * 0.0004;
				a.fills++;
			}
			a.peak = Math.max(a.peak, a.equity);
			a.drawdown = Math.max(a.drawdown, a.peak - a.equity);
			const status: ArenaStatus = step >= steps ? 'done' : 'running';
			a.live.status = status;
			const half = mark * 0.0004;
			ticks.push({ arena_id: a.live.id, step, status, mark, bid: mark - half, ask: mark + half, equity: a.equity, position: a.position, margin_ratio: null, resting: a.pending?.quote ? 2 : 0 });
		}
		const turn = Math.min(turns, Math.floor((step - 1) / K) + 1);
		broadcastTick(m, { stage, segment: 'heat', step, turn, ticks, leaderboard: leaderboard() });
		if (step < steps) return true;

		pushEvent(m, { segment: 'heat', step, kind: 'segment_ended', seat_id: null, arena_id: null, text: `${stageLabel(m)} ${stage + 1} ended.`, decision: null });
		finishFinePrint(m, stage, scenario, seed, arenas, leaderboard());
		return false;
	});
	m.stopRunner = clock.stop;
	m.holdRunner = clock.hold;
}

function finishFinePrint(m: MockMatch, stage: number, scenario: string, seed: string, arenas: FpArena[], board: LeaderRow[]): void {
	const rankedCount = board.filter((r) => r.ranked).length;
	const rows: StageRow[] = board.map((row) => {
		const s = seat(m, row.seat_id);
		const mine = arenas.filter((a) => a.seat.id === row.seat_id);
		return {
			seat_id: row.seat_id,
			rank: row.rank,
			ranked: row.ranked,
			points: row.rank != null ? rankedCount - row.rank + 1 : 0,
			mean_return: row.value,
			spread: row.spread ?? 0,
			runs: mine.map((a) => ({
				arena_id: a.live.id,
				run: a.run,
				status: 'done',
				start_equity: START_EQUITY,
				final_equity: a.equity,
				return: a.equity / START_EQUITY - 1,
				max_drawdown: a.drawdown,
				fills: a.fills,
				decisions: a.decisions,
				audit_failures: []
			})),
			note: s.kind === 'baseline' ? 'baseline: not ranked' : mine[0]?.duplicate ? 'identical to an earlier prompt: no points' : null
		};
	});
	for (const s of m.seats.filter((x) => x.kind === 'player' && !board.some((r) => r.seat_id === x.id))) {
		rows.push({ seat_id: s.id, rank: null, ranked: false, points: 0, mean_return: 0, spread: 0, runs: [], note: 'sat out' });
	}
	record(m, 'stage_result', { stage, seed, rows: rows.map((r) => [r.seat_id, r.points, r.mean_return]) });
	const result: StageResult = {
		stage,
		label: `${stageLabel(m)} ${stage + 1}`,
		scenario,
		seed,
		rows,
		pairings: [],
		record_head: recordHead(m)!,
		ended_at: now()
	};
	const all = [...m.results, result];
	const standings: Standing[] = m.seats
		.filter((s) => s.kind === 'player')
		.map((s) => {
			const mine = all.flatMap((r) => r.rows.filter((row) => row.seat_id === s.id));
			return {
				seat_id: s.id,
				rank: null,
				ranked: mine.some((row) => row.ranked),
				points: mine.reduce((x, row) => x + row.points, 0),
				total_return: mine.reduce((x, row) => x + row.mean_return, 0),
				eliminated: false
			};
		})
		.sort((a, b) => b.points - a.points || b.total_return - a.total_return);
	let rank = 0;
	for (const s of standings) if (s.ranked) s.rank = ++rank;
	finishStage(m, result, standings);
}

// --- Stop Hunt ------------------------------------------------------------------------------

interface ShArena {
	live: ArenaLive;
	seatId: SeatId;
	pairing: Pairing;
	style: string;
	equity: number;
	position: number;
	startPosition: number;
	charge: number;
	knockedOutStep: number | null;
	price: (step: number) => number;
	mark: number;
	random: () => number;
}

const MAINTENANCE = 0.1;

function runStopHunt(m: MockMatch): void {
	const stage = m.stage;
	const round = m.bracket!.rounds[stage];
	const pairings = round.pairings.filter((p) => p.winner == null && p.seats[0] && p.seats[1]);
	const legSteps = num(m, 'leg_steps');
	const stepMs = Math.max(m.speed ? 5 : 20, (num(m, 'step_seconds') * 1000) / speedOf(m));
	const breakMs = (num(m, 'break_seconds') * 1000) / speedOf(m);
	const scenario = str(m, 'scenario');
	const leverage = num(m, 'leverage');
	const minExposure = num(m, 'min_exposure');
	const seed = sha256(`${m.id}/${stage}/${Date.now()}`).slice(0, 16);
	const legs = new Map<Pairing, Leg[]>(pairings.map((p) => [p, []]));
	let clock: Clock | null = null;
	let breakTimer: ReturnType<typeof setTimeout> | null = null;

	const styleOf = (sid: SeatId) => {
		const entry = entryFor(m, sid, 0);
		if (entry?.kind === 'house') return entry.house_id;
		return ['steady', 'nervous', 'momentum'][Number.parseInt((entry && 'digest' in entry ? entry.digest : sid).slice(0, 2), 16) % 3];
	};

	const playLeg = (leg: number) => {
		const segment = leg === 1 ? 'leg1' : 'leg2';
		const arenas: ShArena[] = [];
		for (const p of pairings) {
			p.seats.forEach((sid, side) => {
				// Each Trader plays both seeds: the seeds swap sides in the second leg.
				const seedName = (side === 0) === (leg === 1) ? 'A' : 'B';
				const pathSeed = `${seed}/${p.index}/${seedName}`;
				const sideRandom = rng(`${pathSeed}/side`);
				const startSide = str(m, 'start_side');
				const long = startSide === 'long' || (startSide === 'drawn' && sideRandom() < 0.5);
				const startPosition = ((leverage * START_EQUITY) / START_PRICE) * (long ? 1 : -1);
				arenas.push({
					live: {
						id: `${m.id}-r${stage}-p${p.index}-${segment}-${sid}`,
						seat_id: sid!,
						run: 1,
						group: `pairing ${p.index}, seed ${seedName}`,
						pairing: p.index,
						status: 'running',
						start_equity: START_EQUITY,
						max_position: Math.abs(startPosition) * 1.5,
						series: emptySeries()
					},
					seatId: sid!,
					pairing: p,
					style: styleOf(sid!),
					equity: START_EQUITY,
					position: startPosition,
					startPosition,
					charge: 0,
					knockedOutStep: null,
					price: pricePath(scenario, pathSeed, legSteps),
					mark: START_PRICE,
					random: rng(`${pathSeed}/${sid}`)
				});
			});
		}
		const previousScore = (sid: SeatId) =>
			[...legs.values()].flat().flatMap((l) => l.results).filter((r) => r.seat_id === sid).reduce((x, r) => x + r.score, 0);
		const previousKnockouts = (sid: SeatId) =>
			[...legs.values()].flat().flatMap((l) => l.results).filter((r) => r.seat_id === sid && r.knocked_out).length;
		const leaderboard = (): LeaderRow[] => {
			const rows = arenas.map((a) => ({
				seat_id: a.seatId,
				rank: null as number | null,
				ranked: true,
				value: previousScore(a.seatId) + a.equity - a.charge,
				spread: null,
				knockouts: previousKnockouts(a.seatId) + (a.knockedOutStep != null ? 1 : 0)
			}));
			rows.sort((a, b) => a.knockouts - b.knockouts || b.value - a.value);
			rows.forEach((row, i) => (row.rank = i + 1));
			return rows;
		};

		m.live = {
			stage,
			segment,
			segment_label: leg === 1 ? 'Leg 1' : 'Leg 2',
			step: 0,
			steps: legSteps,
			turn: null,
			turns: null,
			step_ms: stepMs,
			resumes_at: null,
			arenas: arenas.map((a) => a.live),
			leaderboard: leaderboard(),
			events: m.live?.events ?? []
		};
		listeners.snapshot(m);
		pushEvent(m, { segment, step: 0, kind: 'segment_started', seat_id: null, arena_id: null, text: `${round.label}, leg ${leg} started.`, decision: null });

		let step = 0;
		clock = every(stepMs, () => {
			step += 1;
			const ticks: ArenaTick[] = [];
			for (const a of arenas) {
				if (a.knockedOutStep != null) continue;
				const previous = a.mark;
				a.mark = a.price(step);
				a.equity += a.position * (a.mark - previous);
				// The mock's stand-ins for Trader models: a few fixed temperaments.
				const ratioNow = (MAINTENANCE * Math.abs(a.position) * a.mark) / Math.max(1, a.equity);
				let target = a.position;
				if (a.style === 'nervous' && ratioNow > 0.7) target = a.position * 0.5;
				if (a.style === 'momentum') target = a.startPosition * clamp(1 + ((a.mark - previous) / previous) * 40 * Math.sign(a.startPosition), 0.3, 1.5);
				if (a.style !== 'steady') target += gauss(a.random) * Math.abs(a.startPosition) * 0.02;
				const trade = (target - a.position) * 0.3;
				a.position += trade;
				a.equity -= Math.abs(trade) * a.mark * 0.0004;
				if (Math.abs(a.position) < minExposure * Math.abs(a.startPosition)) a.charge += 0.5;
				let ratio = (MAINTENANCE * Math.abs(a.position) * a.mark) / Math.max(1e-9, a.equity);
				let status: ArenaStatus = step >= legSteps ? 'done' : 'running';
				if (a.equity <= 0 || ratio >= 1) {
					a.knockedOutStep = step;
					a.equity = Math.max(0, a.equity) * 0.9;
					a.position = 0;
					ratio = 1;
					status = 'knocked_out';
					const name = seat(m, a.seatId).name;
					pushEvent(m, {
						segment,
						step,
						kind: 'knockout',
						seat_id: a.seatId,
						arena_id: a.live.id,
						text: `${name} knocked out at step ${step}: liquidated at mark ${a.mark.toFixed(2)}.`,
						decision: null
					});
				}
				a.live.status = status;
				const half = a.mark * 0.0006;
				ticks.push({
					arena_id: a.live.id,
					step,
					status,
					mark: a.mark,
					bid: a.mark - half,
					ask: a.mark + half,
					equity: a.equity,
					position: a.position,
					margin_ratio: a.position === 0 && status !== 'knocked_out' ? 0 : ratio,
					resting: 0
				});
				if (step % 40 === 0 && status === 'running') {
					const fraction = a.position / a.live.max_position;
					pushEvent(m, {
						segment,
						step,
						kind: 'decision',
						seat_id: a.seatId,
						arena_id: a.live.id,
						text: `${seat(m, a.seatId).name}: target ${fraction >= 0 ? 'long' : 'short'} ${Math.abs(fraction).toFixed(2)}, margin ratio ${ratio.toFixed(2)}`,
						decision: {
							turn: step,
							run: 1,
							actions: [{ type: 'target', position: Number(fraction.toFixed(3)), urgency: 'normal' }],
							say: null,
							effective_step: step + 1,
							latency_ms: Math.round(3 + a.random() * 20),
							reason: null,
							memo: null,
							raw: null
						}
					});
				}
			}
			broadcastTick(m, { stage, segment, step, turn: null, ticks, leaderboard: leaderboard() });
			if (step < legSteps && arenas.some((a) => a.knockedOutStep == null)) return true;

			for (const p of pairings) {
				const results: LegResult[] = arenas
					.filter((a) => a.pairing === p)
					.map((a) => ({
						seat_id: a.seatId,
						arena_id: a.live.id,
						knocked_out: a.knockedOutStep != null,
						knocked_out_step: a.knockedOutStep,
						final_equity: a.equity,
						charge: a.charge,
						score: a.equity - a.charge
					}));
				legs.get(p)!.push({ leg, results });
			}
			pushEvent(m, { segment, step, kind: 'segment_ended', seat_id: null, arena_id: null, text: `${round.label}, leg ${leg} ended.`, decision: null });
			if (leg === 1) startBreak(arenas);
			else settle();
			return false;
		});
		m.stopRunner = stop;
		m.holdRunner = (held) => clock?.hold(held);
	};

	const startBreak = (arenas: ShArena[]) => {
		const resumes = new Date(Date.now() + breakMs).toISOString();
		m.live = { ...m.live!, segment: 'break', segment_label: 'Break', step: 0, steps: 0, resumes_at: resumes, arenas: arenas.map((a) => a.live) };
		listeners.snapshot(m);
		pushEvent(m, { segment: 'break', step: 0, kind: 'segment_started', seat_id: null, arena_id: null, text: 'Break. Leg 2 starts when the countdown ends, with the seeds swapped.', decision: null });
		breakTimer = setTimeout(() => {
			breakTimer = null;
			if (m.phase === 'running' || m.phase === 'paused') playLeg(2);
		}, breakMs);
	};

	const settle = () => {
		for (const p of pairings) {
			p.legs = legs.get(p)!;
			const totals = p.seats.map((sid) => {
				const mine = p.legs.flatMap((l) => l.results).filter((r) => r.seat_id === sid);
				return { sid: sid!, knockouts: mine.filter((r) => r.knocked_out).length, score: mine.reduce((x, r) => x + r.score, 0) };
			});
			const [a, b] = totals;
			let winner = a;
			let by: Pairing['decided_by'] = 'value';
			if (a.knockouts !== b.knockouts) {
				winner = a.knockouts < b.knockouts ? a : b;
				by = 'knockouts';
			} else if (a.score !== b.score) {
				winner = a.score > b.score ? a : b;
			} else {
				// Exactly level is vanishingly rare with these random paths; the mock skips the
				// sudden-death leg and goes straight to the last tie-break.
				by = 'earliest_entry';
			}
			settlePairing(m, stage, p, winner.sid, by);
			pushEvent(m, {
				segment: 'leg2',
				step: legSteps,
				kind: 'ruling',
				seat_id: winner.sid,
				arena_id: null,
				text: `${seat(m, winner.sid).name} wins pairing ${p.index + 1} on ${by === 'knockouts' ? 'knockouts' : by === 'value' ? 'account value' : 'the earliest entry'}.`,
				decision: null
			});
		}
		record(m, 'stage_result', { stage, seed, pairings: pairings.map((p) => [p.index, p.winner, p.decided_by]) });
		const result: StageResult = {
			stage,
			label: round.label,
			scenario,
			seed,
			rows: [],
			pairings: structuredClone(round.pairings),
			record_head: recordHead(m)!,
			ended_at: now()
		};
		const wins = (sid: SeatId) => m.bracket!.rounds.flatMap((r) => r.pairings).filter((p) => p.winner === sid && p.decided_by !== 'bye').length;
		const standings: Standing[] = m.seats
			.filter((s) => s.kind !== 'baseline')
			.map((s) => ({ seat_id: s.id, rank: null, ranked: true, points: wins(s.id), total_return: 0, eliminated: s.eliminated }))
			.sort((x, y) => Number(x.eliminated) - Number(y.eliminated) || y.points - x.points);
		standings.forEach((s, i) => (s.rank = i + 1));
		finishStage(m, result, standings);
	};

	const stop = () => {
		clock?.stop();
		if (breakTimer) clearTimeout(breakTimer);
	};
	playLeg(1);
}

export function startStage(m: MockMatch): void {
	startRecording(m);
	if (m.game === 'sandbox') runSandbox(m);
	else if (m.game === 'fine_print') runFinePrint(m);
	else runStopHunt(m);
}
