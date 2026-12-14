// Secret Ingredient's document read into typed shapes with safe defaults, and the pure functions
// that turn it into what the components draw: the clock, the training board and its validation
// chart, the service board, the market and profit charts, the pool, banner moments, the player's
// upload and pit stop, the organizer's facts and the results. No Svelte here, so all of it is
// unit-tested.

import type { DocEvent, Json, ModuleStageResult, Settings } from '../../api/types.ts';
import type { Moment } from '../../show/moments.ts';
import type {
	BoardRow,
	Card,
	Faults,
	Market,
	MyUpload,
	Opened,
	Phase,
	ResultDetail,
	ResultSummary,
	SeatMine,
	SeatStatus,
	SeatView,
	Shape,
	SiAdmin,
	SiPublic,
	SiSettings,
	SpectatorMine,
	TwistKind,
	Upload,
	UploadBy,
	UploadStatus
} from './types.ts';

// --- Reading ---

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (v != null && typeof v === 'object' && !Array.isArray(v) ? (v as Obj) : {});
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const num = (v: unknown, d = 0): number => (typeof v === 'number' && Number.isFinite(v) ? v : d);
const numOrNull = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const str = (v: unknown, d = ''): string => (typeof v === 'string' ? v : d);
const strOrNull = (v: unknown): string | null => (typeof v === 'string' ? v : null);
const PHASES: readonly Phase[] = ['reveal', 'training', 'buzzer', 'service', 'over'];
const STATUSES: readonly SeatStatus[] = ['cooking', 'locked', 'trading', 'pit', 'dark', 'out', 'winner'];
const phase = (v: unknown): Phase => (PHASES.includes(v as Phase) ? (v as Phase) : 'reveal');
const seatStatus = (v: unknown): SeatStatus => (STATUSES.includes(v as SeatStatus) ? (v as SeatStatus) : 'cooking');
const uploadStatus = (v: unknown): UploadStatus => (v === 'passed' || v === 'failed' ? v : 'pending');
const uploadBy = (v: unknown): UploadBy => (v === 'house' || v === 'organizer' ? v : 'seat');
const twistKind = (v: unknown): TwistKind => (v === 'move' || v === 'vanish' ? v : 'flip');
const numMap = (v: unknown): Record<string, number> => {
	const out: Record<string, number> = {};
	for (const [k, x] of Object.entries(obj(v))) if (typeof x === 'number' && Number.isFinite(x)) out[k] = x;
	return out;
};
const faults = (v: unknown): Faults => {
	const f = obj(v);
	return { late: num(f.late), invalid: num(f.invalid), failed: num(f.failed) };
};

export function readShape(v: unknown): Shape | null {
	const s = obj(v);
	if (typeof s.params !== 'number') return null;
	return { params: num(s.params), ops: numMap(s.ops), depth: num(s.depth), stateful: s.stateful === true };
}

export function readUpload(v: unknown): Upload | null {
	const u = obj(v);
	if (typeof u.upload_id !== 'number' || typeof u.seat_id !== 'string') return null;
	return {
		upload_id: u.upload_id,
		seat_id: u.seat_id,
		at_ms: num(u.at_ms),
		bytes: num(u.bytes),
		digest: str(u.digest),
		by: uploadBy(u.by),
		in_pit: u.in_pit === true,
		status: uploadStatus(u.status),
		code: strOrNull(u.code),
		shape: readShape(u.shape),
		val: numOrNull(u.val)
	};
}

function readSeat(v: unknown): SeatView | null {
	const s = obj(v);
	if (typeof s.seat_id !== 'string') return null;
	const cur = s.current == null ? null : obj(s.current);
	const lock = s.locked == null ? null : obj(s.locked);
	const run = s.running == null ? null : obj(s.running);
	const pit = s.pit == null ? null : obj(s.pit);
	return {
		seat_id: s.seat_id,
		name: str(s.name, s.seat_id),
		entry: str(s.entry),
		note: str(s.note),
		house_id: strOrNull(s.house_id),
		status: seatStatus(s.status),
		rank: num(s.rank, 99),
		uploads: num(s.uploads),
		failed: num(s.failed),
		last_upload_ms: numOrNull(s.last_upload_ms),
		best_val: numOrNull(s.best_val),
		current: cur ? { upload_id: num(cur.upload_id), bytes: num(cur.bytes), digest: str(cur.digest), shape: readShape(cur.shape), val: numOrNull(cur.val) } : null,
		locked: lock ? { upload_id: num(lock.upload_id), digest: str(lock.digest), bytes: num(lock.bytes), val: numOrNull(lock.val) } : null,
		running: run ? { upload_id: num(run.upload_id), digest: str(run.digest) } : null,
		profit: num(s.profit),
		equity: num(s.equity),
		position: num(s.position),
		target: num(s.target),
		urgency: num(s.urgency),
		idle_paid: num(s.idle_paid),
		pit: pit ? { start_step: num(pit.start_step), end_step: num(pit.end_step), stop_uploads: arr(pit.stop_uploads).map((x) => num(x)) } : null,
		stops_left: num(s.stops_left),
		faults: faults(s.faults)
	};
}

function readCard(v: unknown): Card | null {
	const c = obj(v);
	const feeds = arr(c.feeds)
		.map((f) => {
			const x = obj(f);
			return typeof x.id === 'string' ? { id: x.id, name: str(x.name, x.id) } : null;
		})
		.filter((f) => f != null);
	if (!feeds.length && typeof c.commit !== 'string') return null;
	return {
		feeds,
		structures: num(c.structures),
		twist: c.twist === true,
		commit: str(c.commit),
		files: arr(c.files)
			.map((f) => {
				const x = obj(f);
				return typeof x.name === 'string' ? { name: x.name, bytes: num(x.bytes), digest: str(x.digest) } : null;
			})
			.filter((f) => f != null)
	};
}

function readMarket(v: unknown): Market | null {
	if (v == null) return null;
	const m = obj(v);
	return {
		step: num(m.step),
		steps: num(m.steps, 1),
		mark: num(m.mark, 100),
		fair: num(m.fair, 100),
		bid: numOrNull(m.bid),
		ask: numOrNull(m.ask),
		volume: num(m.volume),
		feeds: arr(m.feeds).map((x) => num(x))
	};
}

function readOpened(v: unknown): Opened | null {
	if (v == null) return null;
	const o = obj(v);
	const t = o.twist == null ? null : obj(o.twist);
	return { kinds: arr(o.kinds).map((k) => obj(k)), twist: t ? { kind: twistKind(t.kind), step: num(t.step) } : null };
}

export function readPublic(pub: Json): SiPublic {
	const p = obj(pub);
	const c = obj(p.clock);
	const t = obj(p.tasting);
	const pit = obj(p.pit);
	const crowd = obj(p.crowd);
	return {
		clock: { phase: phase(c.phase), label: str(c.label), ends_in_ms: numOrNull(c.ends_in_ms), stage_ends_in_ms: numOrNull(c.stage_ends_in_ms) },
		board: arr(p.board)
			.map((v, i): BoardRow | null => {
				const r = obj(v);
				if (typeof r.seat_id !== 'string') return null;
				return { seat_id: r.seat_id, rank: num(r.rank, i + 1), value: num(r.value), label: str(r.label), status: r.status === 'out' || r.status === 'winner' ? r.status : 'in' };
			})
			.filter((r) => r != null),
		card: readCard(p.card),
		tasting: { k: num(t.k), of: num(t.of), next_in_ms: numOrNull(t.next_in_ms), slice_steps: num(t.slice_steps) },
		seats: arr(p.seats)
			.map(readSeat)
			.filter((s) => s != null),
		uploads: arr(p.uploads)
			.map(readUpload)
			.filter((u) => u != null),
		market: readMarket(p.market),
		pit: {
			open: pit.open === true,
			opens_in_ms: numOrNull(pit.opens_in_ms),
			closes_in_ms: numOrNull(pit.closes_in_ms),
			tapes: arr(pit.tapes)
				.map((x) => {
					const o = obj(x);
					return typeof o.name === 'string' ? { name: o.name, step: num(o.step) } : null;
				})
				.filter((x) => x != null)
		},
		crowd: { open: crowd.open === true, pool: num(crowd.pool), stakes: numMap(crowd.stakes), backers: num(crowd.backers) },
		opened: readOpened(p.opened)
	};
}

/** A seat's or a spectator's own part, or null for anyone else. */
export function readMine(mine: Json | null): SeatMine | SpectatorMine | null {
	const m = obj(mine);
	if (typeof m.spectator_id === 'string') {
		return {
			kind: 'spectator',
			spectator_id: m.spectator_id,
			name: str(m.name, m.spectator_id),
			balance: num(m.balance),
			won: num(m.won),
			backing: arr(m.backing)
				.map((v) => {
					const b = obj(v);
					return typeof b.seat_id === 'string' ? { backing_id: num(b.backing_id), seat_id: b.seat_id, stake: num(b.stake) } : null;
				})
				.filter((b) => b != null)
		};
	}
	if (!Array.isArray(m.uploads) || typeof m.next_upload_in_ms !== 'number') return null;
	const last = m.last == null ? null : obj(m.last);
	const action = arr(last?.action);
	return {
		kind: 'seat',
		next_upload_in_ms: num(m.next_upload_in_ms),
		uploads_left: num(m.uploads_left),
		uploads: m.uploads
			.map((v): MyUpload | null => {
				const u = readUpload(v);
				if (!u) return null;
				const o = obj(v);
				return { ...u, filename: str(o.filename), detail: strOrNull(o.detail), slices: arr(o.slices).map((x) => num(x)) };
			})
			.filter((u) => u != null),
		orders: arr(m.orders).map((v) => {
			const o = obj(v);
			return { id: num(o.id), side: o.side === 'sell' ? 'sell' : 'buy', price: num(o.price), size: num(o.size) };
		}),
		last: last ? { observation: arr(last.observation).map((x) => num(x)), action: [num(action[0]), num(action[1])], status: str(last.status, 'ok') } : null
	};
}

export function readAdmin(admin: Json | null): SiAdmin | null {
	const a = obj(admin);
	if (a.ledger == null && a.ingredient == null) return null;
	const ing = obj(a.ingredient);
	const tw = a.twist == null ? null : obj(a.twist);
	const sc = obj(a.scorer);
	const l = obj(a.ledger);
	const c = obj(a.crowd_ledger);
	return {
		ingredient: {
			structures: arr(ing.structures).map((s) => obj(s)),
			decoys: arr(ing.decoys).map((d) => ({ feed: str(obj(d).feed), source: str(obj(d).source) })),
			phi: arr(ing.phi).map((x) => num(x)),
			signal: num(ing.signal)
		},
		twist: tw ? { kind: str(tw.kind), step: num(tw.step) } : null,
		scorer: { queued: num(sc.queued), busy: num(sc.busy), mean_ms: num(sc.mean_ms) },
		ledger: { cash_sum: num(l.cash_sum), positions_net: num(l.positions_net), idle: num(l.idle), fees: num(l.fees), ok: l.ok === true },
		crowd_ledger: { balances: num(c.balances), pool: num(c.pool), house: num(c.house), total: num(c.total), ok: c.ok === true }
	};
}

/** The rules the screens show, from the match's settings, which the server fills in whole. A
 *  missing key reads as zero rather than as a number copied from the game's code. */
export function readSettings(settings: Settings | null | undefined): SiSettings {
	const s = obj(settings);
	const sec = (k: string, d: number) => num(s[k], d) * 1000;
	const step_ms = Math.max(1, num(s.step_ms, 0));
	const service_ms = sec('service_s', 0);
	return {
		reveal_ms: sec('reveal_s', 0),
		training_ms: sec('training_s', 0),
		tasting_ms: Math.max(1000, sec('tasting_s', 0)),
		lock_ms: sec('lock_s', 0),
		service_ms,
		over_ms: sec('over_s', 0),
		step_ms,
		service_steps: Math.max(1, Math.floor(service_ms / step_ms)),
		max_model_bytes: num(s.max_model_bytes, 0),
		deadline_ms: num(s.deadline_ms, 0),
		upload_gap_ms: sec('upload_gap_s', 0),
		max_uploads: num(s.max_uploads, 0),
		start_equity: num(s.start_equity, 0),
		max_position: num(s.max_position, 0),
		taker_fee_bps: num(s.taker_fee_bps, 0),
		idle_fee: num(s.idle_fee, 0),
		min_exposure: num(s.min_exposure, 0),
		pit_stops: num(s.pit_stops, 0),
		pit_ms: sec('pit_s', 0),
		pit_open: num(s.pit_open, 0),
		pit_close: num(s.pit_close, 0),
		crowd_start: num(s.crowd_start, 0),
		structures: num(s.structures, 0),
		twist: s.twist === true
	};
}

// --- Words and numbers ---

/** A file size as the game writes it: "128 KiB", "41 KiB", "9.2 KiB", "416 B". */
export function kib(bytes: number): string {
	if (bytes < 1024) return `${Math.round(bytes)} B`;
	const k = bytes / 1024;
	if (k >= 10) return `${Math.round(k)} KiB`;
	return `${(Math.round(k * 10) / 10).toFixed(1).replace(/\.0$/, '')} KiB`;
}

/** Credits on screen: whole, with thousands separators and a real minus sign. */
export function credits(n: number): string {
	const r = Math.round(n);
	const text = Math.abs(r).toLocaleString('en-US');
	return r < 0 ? `−${text}` : text;
}

/** "+956", "−1,074", "0". */
export function signedCredits(n: number): string {
	const r = Math.round(n);
	return r > 0 ? `+${credits(r)}` : credits(r);
}

/** A val as the game writes it, one decimal: "+12.0", "−3.4"; "—" for none. */
export function valText(v: number | null | undefined): string {
	if (v == null || !Number.isFinite(v)) return '—';
	const t = Math.abs(v).toLocaleString('en-US', { minimumFractionDigits: 1, maximumFractionDigits: 1 });
	return v < 0 && t !== '0.0' ? `−${t}` : `+${t}`;
}

/** Crowd chips: whole numbers. */
export const chips = (n: number): string => Math.round(n).toLocaleString('en-US');

/** Odds as a multiplier: "×3.1", "×24". */
export const oddsText = (o: number): string => `×${o < 10 ? o.toFixed(1) : Math.round(o)}`;

/** A weight count: "2,310", "10.2k", "1.4M". */
export function weights(n: number): string {
	if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
	if (n >= 10_000) return `${(n / 1000).toFixed(1).replace(/\.0$/, '')}k`;
	return Math.round(n).toLocaleString('en-US');
}

/** Weights in at most four characters, for a board cell: 834, 3.3k, 41k, 1.2M. */
export function weightsShort(n: number): string {
	if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
	if (n >= 10_000) return `${Math.round(n / 1000)}k`;
	if (n >= 1000) return `${(n / 1000).toFixed(1).replace(/\.0$/, '')}k`;
	return String(Math.round(n));
}

/** A model's shape in a few words: "2 layers · 10,240 w", "1 layer · 312 w · keeps state". */
export function shapeWords(shape: Shape | null): string {
	if (!shape) return '';
	const layers = `${shape.depth} ${shape.depth === 1 ? 'layer' : 'layers'}`;
	return `${layers} · ${weights(shape.params)} w${shape.stateful ? ' · keeps state' : ''}`;
}

/** Elapsed time, short: "0:40", "12:05". */
export function agoText(ms: number): string {
	const s = Math.max(0, Math.floor(ms / 1000));
	return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}

const WORDS = ['No', 'One', 'Two', 'Three', 'Four', 'Five', 'Six', 'Seven', 'Eight', 'Nine', 'Ten', 'Eleven', 'Twelve'];
export const countWord = (n: number): string => WORDS[n] ?? String(n);

/** The first `n` hex digits of a digest, for a tag. */
/** 1st, 2nd, 3rd, 4th … */
export function ordinal(n: number): string {
	const t = n % 100;
	const suffix = t >= 11 && t <= 13 ? 'th' : ({ 1: 'st', 2: 'nd', 3: 'rd' } as Record<number, string>)[n % 10] ?? 'th';
	return `${n}${suffix}`;
}

export const short = (digest: string, n = 8): string => digest.slice(0, n);

/** Why a check failed, in plain words. */
export const CHECK_WORDS: Record<string, string> = {
	over_cap: 'over the size cap',
	not_a_model: 'not a model the runner can load',
	slow: 'too slow: a call took longer than the time allowed'
};
export const checkWords = (code: string | null): string => (code ? (CHECK_WORDS[code] ?? code.replace(/_/g, ' ')) : 'failed the check');

const REFUSALS: Record<string, string> = {
	not_open: 'Uploads are taken during training, and in your own pit stop.',
	too_soon: 'Too soon after your last upload.',
	upload_limit: 'You have used all your uploads.',
	seat_out: 'That kitchen is out.',
	bad_file: 'Send the file to the model slot.',
	not_service: 'Pit stops are called during service.',
	pit_closed: 'The pit window is not open.',
	no_stops_left: 'You have used your pit stops.',
	in_pit: 'You are already in a pit stop.',
	dark: 'You have no model running, so there is nothing to stop.',
	bad_step: 'That step is outside the pit window.',
	not_in_pit: 'You are not in a pit stop yet: it starts on the step after the call.',
	no_upload: 'Nothing has passed the check in this stop yet: upload a file and wait for it to pass.',
	betting_closed: 'Backing closed at the buzzer.',
	unknown_seat: 'That kitchen is not in this match.',
	bad_stake: 'Stake a whole number of chips, at least one.',
	insufficient: 'You do not have that many crowd chips.',
	not_training: 'Training is not running.',
	bad_text: 'Write a ruling of 1 to 280 characters.',
	forbidden: 'You cannot do that from this seat.',
	paused: 'The organizer has held the clock. Try again when it runs.'
};

/** A refusal from the game ("too_soon: retry_in_ms 7986: uploads are…") in plain words. */
export function refusalWords(message: string): string {
	const m = /^\s*([a-z_]+):\s*(.*)$/s.exec(message);
	if (!m) return message;
	const base = REFUSALS[m[1]];
	if (!base) return message;
	if (m[1] === 'too_soon') {
		const wait = /retry_in_ms (\d+)/.exec(m[2]);
		return wait ? `${base} Try again in ${Math.ceil(Number(wait[1]) / 1000)} s.` : base;
	}
	if (m[1] === 'pit_closed' || m[1] === 'insufficient' || m[1] === 'upload_limit' || m[1] === 'bad_step') {
		const detail = m[2].trim();
		return detail ? `${detail.replace(/\.?$/, '.')}` : base;
	}
	return base;
}

// --- The clock ---

export type Half = 'reveal' | 'training' | 'buzzer' | 'service' | 'over';

export interface SiClock {
	phase: Phase;
	/** Big words: "The reveal", "Training", "Buzzer", "Service", "Final". */
	title: string;
	/** The phase's countdown, or null. */
	endsInMs: number | null;
	spanMs: number;
	/** Tasting `k` of `of`, the next in `nextInMs`. */
	k: number;
	of: number;
	nextTastingMs: number | null;
	/** Service: the step and the steps. */
	step: number;
	steps: number;
	/** How far through the phase, 0 to 1. */
	progress: number;
	/** The whole match as segments: reveal, training, buzzer, service; 0 to 1 each. */
	segments: { key: 'reveal' | 'training' | 'buzzer' | 'service'; label: string; share: number; done: number; now: boolean }[];
}

export function siClock(pub: SiPublic, s: SiSettings): SiClock {
	const p = pub.clock.phase;
	const span = p === 'reveal' ? s.reveal_ms : p === 'training' ? s.training_ms : p === 'buzzer' ? s.lock_ms : p === 'service' ? s.service_ms : s.over_ms;
	const steps = pub.market?.steps ?? s.service_steps;
	const step = pub.market?.step ?? 0;
	const left = pub.clock.ends_in_ms;
	let progress = 0;
	if (p === 'service') progress = Math.min(1, step / Math.max(1, steps));
	else if (p === 'over') progress = 1;
	else if (left != null) progress = Math.max(0, Math.min(1, 1 - left / Math.max(1, span)));
	const title = { reveal: 'The reveal', training: 'Training', buzzer: 'Buzzer', service: 'Service', over: 'Final' }[p];
	const order = ['reveal', 'training', 'buzzer', 'service'] as const;
	const at = p === 'over' ? 4 : order.indexOf(p as (typeof order)[number]);
	const total = s.reveal_ms + s.training_ms + s.lock_ms + s.service_ms;
	const lengths = { reveal: s.reveal_ms, training: s.training_ms, buzzer: s.lock_ms, service: s.service_ms };
	const labels = { reveal: 'Reveal', training: 'Training', buzzer: 'Lock', service: 'Service' };
	return {
		phase: p,
		title,
		endsInMs: p === 'over' ? null : left,
		spanMs: Math.max(1, span),
		k: pub.tasting.k,
		of: pub.tasting.of,
		nextTastingMs: p === 'training' ? pub.tasting.next_in_ms : null,
		step,
		steps,
		progress,
		segments: order.map((key, i) => ({
			key,
			label: labels[key],
			share: lengths[key] / Math.max(1, total),
			done: i < at ? 1 : i === at ? progress : 0,
			now: i === at
		}))
	};
}

/** Which of the two shows is on: the kitchen (reveal and training) or the dining room (service
 *  and after). The buzzer belongs to the kitchen: it is training's last moment. */
export const isKitchen = (p: Phase): boolean => p === 'reveal' || p === 'training' || p === 'buzzer';

// --- The training board ---

export type Move = 'up' | 'down' | 'same' | 'new';

export interface TrainingRow {
	seat: SeatView;
	rank: number;
	/** Current val, or null with no passing model. */
	val: number | null;
	label: string;
	move: Move;
	/** Show clock ms since the last upload, or null with none. */
	sinceMs: number | null;
	/** Uploads waiting for their check or first score. */
	pending: number;
	/** True for last year's recipe: the line to beat. */
	benchmark: boolean;
	out: boolean;
}

/** Ranks by val at each tasting, from the `val_board` series (`[at_ms, k, val_0, …]` in seat
 *  order, null for no model): the latest and the one before, each a map from seat to rank. */
export function tastingRanks(series: Record<string, Json[]>, seatIds: string[]): { latest: Map<string, number> | null; before: Map<string, number> | null } {
	const rows = (series.val_board ?? []).filter((p): p is Json[] => Array.isArray(p));
	const rank = (row: Json[] | undefined): Map<string, number> | null => {
		if (!row) return null;
		const vals = seatIds.map((id, i) => ({ id, i, v: typeof row[i + 2] === 'number' ? (row[i + 2] as number) : null }));
		vals.sort((a, b) => (a.v == null ? 1 : 0) - (b.v == null ? 1 : 0) || (b.v ?? 0) - (a.v ?? 0) || a.i - b.i);
		return new Map(vals.map((x, r) => [x.id, x.v == null ? Infinity : r + 1]));
	};
	return { latest: rank(rows.at(-1)), before: rank(rows.at(-2)) };
}

export function trainingRows(pub: SiPublic, series: Record<string, Json[]>, now: number, mine: { uploads: Upload[] } | null = null): TrainingRow[] {
	const order = new Map(pub.board.map((r, i) => [r.seat_id, i]));
	const label = new Map(pub.board.map((r) => [r.seat_id, r.label]));
	const seats = [...pub.seats].sort((a, b) => (order.get(a.seat_id) ?? 99 + a.rank) - (order.get(b.seat_id) ?? 99 + b.rank));
	const { latest, before } = tastingRanks(
		series,
		pub.seats.map((s) => s.seat_id)
	);
	const pendingBy = new Map<string, number>();
	for (const u of [...pub.uploads, ...(mine?.uploads ?? [])]) if (u.status === 'pending') pendingBy.set(u.seat_id, (pendingBy.get(u.seat_id) ?? 0) + 1);
	return seats.map((s, i) => {
		const val = s.current?.val ?? null;
		let move: Move = 'same';
		const a = before?.get(s.seat_id);
		const b = latest?.get(s.seat_id);
		if (b == null || b === Infinity) move = 'same';
		else if (a == null || a === Infinity) move = 'new';
		else if (b < a) move = 'up';
		else if (b > a) move = 'down';
		return {
			seat: s,
			rank: i + 1,
			val,
			// Grouped thousands, as the chart writes them, rather than the document's plain label.
			label: val == null ? (label.get(s.seat_id) ?? '—') : valText(val),
			move,
			sinceMs: s.last_upload_ms != null ? Math.max(0, now - s.last_upload_ms) : null,
			pending: Math.min(pendingBy.get(s.seat_id) ?? 0, 9),
			benchmark: s.house_id === 'old_recipe',
			out: s.status === 'out'
		};
	});
}

// --- The validation chart ---

export interface ValLine {
	seat_id: string;
	/** `[at_ms, val]`, a step line: each point holds until the next. */
	points: [number, number][];
	benchmark: boolean;
}

/** One line per seat from its `val:<seat_id>` series (`[at_ms, upload_id, val]`, a point each time
 *  a slice of its current model is tasted). A new upload is tasted on every open slice at once,
 *  so the running means in between are dropped: only the last of a burst for one upload stays. */
export function valLines(series: Record<string, Json[]>, seats: SeatView[], burstMs = 1500): ValLine[] {
	return seats.map((s) => {
		const raw: { t: number; id: number; v: number }[] = [];
		for (const p of series[`val:${s.seat_id}`] ?? []) {
			if (Array.isArray(p) && typeof p[0] === 'number' && typeof p[2] === 'number') raw.push({ t: p[0], id: num(p[1]), v: p[2] });
		}
		const points: [number, number][] = [];
		for (let i = 0; i < raw.length; i++) {
			const next = raw[i + 1];
			if (next && next.id === raw[i].id && next.t - raw[i].t <= burstMs) continue;
			points.push([raw[i].t, raw[i].v]);
		}
		return { seat_id: s.seat_id, points, benchmark: s.house_id === 'old_recipe' };
	});
}

export interface UploadMark {
	seat_id: string;
	upload_id: number;
	at_ms: number;
	/** Where it sits: the val it scored, or the seat's line (0 when none) for a failed one. */
	y: number;
	failed: boolean;
	code: string | null;
	in_pit: boolean;
}

/** The seat's val at time `t` on its step line, or null before its first point. */
export function lineAt(line: ValLine | undefined, t: number): number | null {
	if (!line) return null;
	let v: number | null = null;
	for (const [x, y] of line.points) {
		if (x > t) break;
		v = y;
	}
	return v;
}

/** A dot for each scored upload and a cross for each failed one. The dots come from the
 *  `val:<seat_id>` series, which the document keeps whole, so a page that joins late draws them
 *  all: an upload's dot is where its first burst of tastings ended. Events (`upload_scored`) add
 *  any the series lacks. Crosses come from `upload_failed` events only: the document keeps the
 *  last 500 events, so a late page can miss the crosses of a long match's early failures. */
export function uploadMarks(events: DocEvent[], lines: ValLine[], series: Record<string, Json[]> = {}, burstMs = 1500): UploadMark[] {
	const byId = new Map(lines.map((l) => [l.seat_id, l]));
	const out: UploadMark[] = [];
	const seen = new Set<string>();
	for (const l of lines) {
		const raw = (series[`val:${l.seat_id}`] ?? []).filter((p): p is Json[] => Array.isArray(p) && typeof p[0] === 'number' && typeof p[2] === 'number');
		for (let i = 0; i < raw.length; i++) {
			const id = num(raw[i][1]);
			const key = `${l.seat_id}-${id}`;
			if (seen.has(key)) continue;
			let j = i;
			while (j + 1 < raw.length && num(raw[j + 1][1]) === id && (raw[j + 1][0] as number) - (raw[j][0] as number) <= burstMs) j++;
			seen.add(key);
			out.push({ seat_id: l.seat_id, upload_id: id, at_ms: raw[j][0] as number, y: raw[j][2] as number, failed: false, code: null, in_pit: false });
		}
	}
	for (const e of events) {
		if (e.kind !== 'upload_scored' && e.kind !== 'upload_failed') continue;
		const d = obj(e.data);
		const seat = str(d.seat_id, e.seat_id ?? '');
		if (!seat) continue;
		const failed = e.kind === 'upload_failed';
		const val = numOrNull(d.val);
		if (!failed && val == null) continue;
		const key = `${seat}-${num(d.upload_id)}`;
		if (!failed && seen.has(key)) continue;
		seen.add(key);
		out.push({
			seat_id: seat,
			upload_id: num(d.upload_id),
			at_ms: e.at_ms,
			y: failed ? (lineAt(byId.get(seat), e.at_ms) ?? 0) : (val as number),
			failed,
			code: failed ? str(d.code) || null : null,
			in_pit: d.in_pit === true
		});
	}
	return out;
}

/** When each tasting fell, on the show clock: tasting `k` is `k × tasting` into training. */
export function tastingTimes(s: SiSettings, of: number): number[] {
	return Array.from({ length: Math.max(0, of) }, (_, i) => s.reveal_ms + (i + 1) * s.tasting_ms);
}

// --- Service ---

export interface MarkPoint {
	t: number;
	step: number;
	mark: number;
	fair: number;
}

/** The `mark` series: `[at_ms, mark, fair]`, one a service step, so the n-th is step n. */
export function markPoints(series: Record<string, Json[]>): MarkPoint[] {
	const out: MarkPoint[] = [];
	for (const p of series.mark ?? []) {
		if (Array.isArray(p) && typeof p[0] === 'number' && typeof p[1] === 'number') out.push({ t: p[0], step: out.length + 1, mark: p[1], fair: num(p[2], p[1]) });
	}
	return out;
}

/** A service step's time on the show clock, from the mark series; past its end, counted on at
 *  `stepMs` a step. */
export function stepTime(points: MarkPoint[], step: number, stepMs: number): number | null {
	if (!points.length) return null;
	const i = Math.round(step) - 1;
	if (i >= 0 && i < points.length) return points[i].t;
	if (i < 0) return points[0].t + i * stepMs;
	const last = points[points.length - 1];
	return last.t + (i - (points.length - 1)) * stepMs;
}

export interface PitSpan {
	seat_id: string;
	/** Service steps: the stop runs from `start` up to (not including) `end`. */
	start: number;
	end: number;
	/** Still dark: no `pit_ended` yet. */
	open: boolean;
	/** Ended with a retrained file. */
	retrained: boolean;
	upload_id: number | null;
	tape: string;
	profit: number;
}

/** Every pit stop, from `pit_called` and `pit_ended`. A stop ended early (`pit_return`) ends at
 *  the step it ended. */
export function pitSpans(events: DocEvent[]): PitSpan[] {
	const out: PitSpan[] = [];
	for (const e of events) {
		const d = obj(e.data);
		const seat = str(d.seat_id, e.seat_id ?? '');
		if (e.kind === 'pit_called') {
			out.push({ seat_id: seat, start: num(d.start_step), end: num(d.end_step), open: true, retrained: false, upload_id: null, tape: str(d.tape), profit: num(d.profit) });
		} else if (e.kind === 'pit_ended') {
			const span = out.findLast((p) => p.seat_id === seat && p.open);
			if (span) {
				span.open = false;
				span.end = num(d.at_step, span.end);
				span.retrained = d.retrained === true;
				span.upload_id = numOrNull(d.upload_id);
			}
		}
	}
	return out;
}

export interface ProfitLine {
	seat_id: string;
	/** Runs of `[at_ms, profit]`; `pit` runs are drawn dashed. */
	runs: { pit: boolean; points: [number, number][] }[];
	last: number | null;
}

/** One line per seat from the `profit` series (`[at_ms, p_0, …]` in seat order, every ten
 *  steps), cut into runs at its pit stops. */
export function profitLines(series: Record<string, Json[]>, seatIds: string[], pits: PitSpan[], marks: MarkPoint[], stepMs: number): ProfitLine[] {
	const rows = (series.profit ?? []).filter((p): p is Json[] => Array.isArray(p) && typeof p[0] === 'number');
	return seatIds.map((id, i) => {
		const spans = pits
			.filter((p) => p.seat_id === id)
			.map((p) => ({ from: stepTime(marks, p.start, stepMs) ?? Infinity, to: p.open ? Infinity : (stepTime(marks, p.end, stepMs) ?? Infinity) }));
		const inPit = (t: number) => spans.some((s) => t >= s.from && t < s.to);
		const runs: ProfitLine['runs'] = [];
		let last: number | null = null;
		for (const row of rows) {
			const v = row[i + 1];
			if (typeof v !== 'number') continue;
			const t = row[0] as number;
			const pit = inPit(t);
			const run = runs.at(-1);
			if (!run || run.pit !== pit) {
				// Runs share their joining point so the line has no gap.
				const join = run?.points.at(-1);
				runs.push({ pit, points: join ? [join, [t, v]] : [[t, v]] });
			} else run.points.push([t, v]);
			last = v;
		}
		return { seat_id: id, runs, last };
	});
}

export interface ServiceRow {
	seat: SeatView;
	rank: number;
	profit: number;
	/** The locked model's val: training's prediction. */
	lockedVal: number | null;
	/** Rank by locked val among seats with one, to show whether training predicted service. */
	valRank: number | null;
	move: Move;
	/** In a pit stop: the steps left until it ends. */
	pitStepsLeft: number | null;
	dark: boolean;
	out: boolean;
	retrained: boolean;
}

/** Ranks by profit some steps ago, from the `profit` series. */
function profitRanksAgo(series: Record<string, Json[]>, seatIds: string[], back: number): Map<string, number> | null {
	const rows = (series.profit ?? []).filter((p): p is Json[] => Array.isArray(p));
	const row = rows.at(-1 - back) ?? null;
	if (!row || rows.length <= back) return null;
	const vals = seatIds.map((id, i) => ({ id, i, v: num(row[i + 1]) }));
	vals.sort((a, b) => b.v - a.v || a.i - b.i);
	return new Map(vals.map((x, r) => [x.id, r + 1]));
}

export function serviceRows(pub: SiPublic, series: Record<string, Json[]>): ServiceRow[] {
	const order = new Map(pub.board.map((r, i) => [r.seat_id, i]));
	const seats = [...pub.seats].sort((a, b) => (order.get(a.seat_id) ?? 99 + a.rank) - (order.get(b.seat_id) ?? 99 + b.rank));
	const withVal = pub.seats.filter((s) => s.locked?.val != null && s.status !== 'out').sort((a, b) => (b.locked?.val ?? 0) - (a.locked?.val ?? 0));
	const valRank = new Map(withVal.map((s, i) => [s.seat_id, i + 1]));
	// A tenth of service back, in profit points (one each ten steps).
	const steps = pub.market?.steps ?? 0;
	const back = Math.max(1, Math.round(steps / 10 / 10));
	const before = profitRanksAgo(
		series,
		pub.seats.map((s) => s.seat_id),
		back
	);
	const step = pub.market?.step ?? 0;
	return seats.map((s, i) => {
		const was = before?.get(s.seat_id);
		const move: Move = was == null ? 'same' : i + 1 < was ? 'up' : i + 1 > was ? 'down' : 'same';
		return {
			seat: s,
			rank: i + 1,
			profit: s.profit,
			lockedVal: s.locked?.val ?? null,
			valRank: valRank.get(s.seat_id) ?? null,
			move: pub.clock.phase === 'over' ? 'same' : move,
			pitStepsLeft: s.pit ? Math.max(0, s.pit.end_step - Math.max(step, s.pit.start_step - 1) - 1) : null,
			dark: s.status === 'dark',
			out: s.status === 'out',
			retrained: s.running != null && s.locked != null && s.running.upload_id !== s.locked.upload_id
		};
	});
}

/** Each feed's name, A to J, from the card. */
export function feedNames(card: Card | null): { id: string; name: string }[] {
	const ids = 'ABCDEFGHIJ'.split('');
	return ids.map((id) => ({ id, name: card?.feeds.find((f) => f.id === id)?.name ?? `Feed ${id}` }));
}

// --- The crowd's pool ---

export interface PoolRow {
	seat: SeatView;
	stake: number;
	share: number;
	/** What one chip on the seat pays back if it wins: pool / stakes on it. */
	odds: number | null;
}

/** Every live seat, the most backed first; then the rest in board order. */
export function poolRows(pub: SiPublic): PoolRow[] {
	const pool = pub.crowd.pool;
	const order = new Map(pub.board.map((r, i) => [r.seat_id, i]));
	return pub.seats
		.filter((s) => s.status !== 'out')
		.map((s) => {
			const stake = pub.crowd.stakes[s.seat_id] ?? 0;
			return { seat: s, stake, share: pool > 0 ? stake / pool : 0, odds: stake > 0 ? pool / stake : null };
		})
		.sort((a, b) => b.stake - a.stake || (order.get(a.seat.seat_id) ?? 99) - (order.get(b.seat.seat_id) ?? 99));
}

/** Why backing cannot go in right now, in plain words, or null when it can. */
export function backProblem(me: SpectatorMine, pub: SiPublic, seatId: string | null, stake: number): string | null {
	if (pub.clock.phase === 'over') return 'The match has finished.';
	if (!pub.crowd.open) return 'Backing closed at the buzzer. Watch how your kitchen does in service.';
	if (!seatId) return 'Pick the kitchen you think wins.';
	const seat = pub.seats.find((s) => s.seat_id === seatId);
	if (!seat) return 'That kitchen is not in this match.';
	if (seat.status === 'out') return `${seat.name} is out.`;
	if (!Number.isInteger(stake) || stake < 1) return 'Stake a whole number of chips, at least one.';
	if (stake > me.balance) return `You have ${chips(me.balance)} crowd chips.`;
	return null;
}

/** What `stake` on `seatId` would return if it wins and nobody else backs anyone. */
export function payIfWins(pub: SiPublic, seatId: string, stake: number): number | null {
	if (!Number.isInteger(stake) || stake < 1) return null;
	const on = (pub.crowd.stakes[seatId] ?? 0) + stake;
	return Math.floor(((pub.crowd.pool + stake) * stake) / on);
}

// --- The player's console ---

export interface UploadView extends MyUpload {
	/** The seat's current model now (training), or the one running (service). */
	current: boolean;
	locked: boolean;
	words: string;
}

/** The seat's uploads, newest first, each with what happened to it in words. */
export function myUploads(mine: SeatMine, seat: SeatView | null, over = false): UploadView[] {
	return [...mine.uploads].reverse().map((u) => {
		const current = seat?.running ? seat.running.upload_id === u.upload_id : seat?.current?.upload_id === u.upload_id;
		let words: string;
		if (u.status === 'pending') words = 'being checked';
		else if (u.status === 'failed') words = `failed: ${checkWords(u.code)}`;
		else if (u.val == null && u.in_pit && current && !seat?.pit) words = over ? 'passed; traded to the end' : 'passed; trading now';
		else if (u.val == null && over) words = u.in_pit ? 'passed; never took over' : 'passed; never scored';
		else if (u.val == null) words = u.in_pit ? 'passed; takes over when the stop ends' : 'passed; scored at the next tasting';
		else words = `${valText(u.val)} a slice on ${u.slices.length} ${u.slices.length === 1 ? 'slice' : 'slices'}`;
		return {
			...u,
			current,
			locked: seat?.locked?.upload_id === u.upload_id,
			words
		};
	});
}

export interface UploadGate {
	/** Why an upload would be refused now, or null. */
	why: string | null;
	/** Milliseconds until the gap allows the next one. */
	waitMs: number;
	left: number;
	inPit: boolean;
}

export function uploadGate(pub: SiPublic, seat: SeatView | null, mine: SeatMine | null, s: SiSettings): UploadGate {
	const inPit = seat?.status === 'pit' || (seat?.pit != null && pub.clock.phase === 'service');
	const base = { waitMs: mine?.next_upload_in_ms ?? 0, left: mine?.uploads_left ?? 0, inPit };
	let why: string | null = null;
	if (!seat || !mine) why = 'You are not playing in this match.';
	else if (seat.status === 'out') why = 'Your kitchen is out.';
	else if (pub.clock.phase === 'reveal') why = 'Uploads open when training starts.';
	else if (pub.clock.phase !== 'training' && !inPit) {
		why =
			pub.clock.phase === 'over'
				? 'The match has finished.'
				: pub.clock.phase === 'buzzer'
					? 'The buzzer has gone: your model is locked.'
					: seat.stops_left > 0
						? 'Uploads reopen only inside your pit stop.'
						: 'Your model is locked for the rest of service.';
	} else if (mine.uploads_left <= 0) why = `You have used all ${s.max_uploads} uploads.`;
	return { ...base, why };
}

export interface PitPreview {
	/** Why Pit stop would be refused now, or null. */
	why: string | null;
	/** The stop's length in steps and on the clock. */
	steps: number;
	ms: number;
	/** Idle fees for the stop's length, in credits. */
	idleCost: number;
	opensInMs: number | null;
	closesInMs: number | null;
	position: number;
}

export function pitPreview(pub: SiPublic, seat: SeatView | null, s: SiSettings): PitPreview {
	const steps = Math.max(1, Math.round(s.pit_ms / s.step_ms));
	const base = {
		steps,
		ms: s.pit_ms,
		idleCost: (s.idle_fee * steps * s.step_ms) / 60_000,
		opensInMs: pub.pit.opens_in_ms,
		closesInMs: pub.pit.open ? pub.pit.closes_in_ms : null,
		position: seat?.position ?? 0
	};
	let why: string | null = null;
	if (!seat) why = 'You are not playing in this match.';
	else if (pub.clock.phase === 'over') why = 'The match has finished.';
	else if (pub.clock.phase !== 'service') why = 'Pit stops are called during service.';
	else if (seat.status === 'out') why = 'Your kitchen is out.';
	else if (seat.pit) why = 'You are in your pit stop.';
	else if (seat.stops_left <= 0) why = s.pit_stops === 0 ? 'This match has no pit stops.' : 'You have used your pit stop.';
	else if (!seat.running) why = 'You have no model running, so there is nothing to stop.';
	else if (!pub.pit.open) why = pub.pit.opens_in_ms != null ? 'The pit window has not opened yet.' : 'The pit window has closed.';
	return { ...base, why };
}

/** Return: allowed in a stop once a stop upload has passed. */
export function returnProblem(seat: SeatView | null, mine: SeatMine | null, step: number): string | null {
	if (!seat?.pit) return 'You are not in a pit stop.';
	if (step + 1 <= seat.pit.start_step) return 'Your stop starts on the next step.';
	const ids = new Set(seat.pit.stop_uploads);
	const passed = mine?.uploads.some((u) => ids.has(u.upload_id) && u.status === 'passed');
	if (!passed) return 'Upload a retrained file and wait for it to pass; then you can come back early. Otherwise your locked model resumes when the stop ends.';
	return null;
}

/** The observation's 24 inputs by name (docs/games/secret-ingredient.md, section 5). */
export const OBSERVATION = [
	'time left',
	...Array.from({ length: 8 }, (_, i) => `return ${i + 1}`),
	'spread',
	'imbalance',
	'position',
	'equity',
	...'ABCDEFGHIJ'.split('').map((f) => `feed ${f}`),
	'vol16'
];

// --- Moments: what gets a full-width banner ---

export interface MomentCtx {
	seatName: (id: string | null) => string;
	/** A seat's current or locked upload: for the winner's model in words. */
	seat: (id: string) => SeatView | null;
}

/** A banner for one event, or null. */
export function siMoment(e: DocEvent, ctx: MomentCtx): Moment | null {
	const d = obj(e.data);
	const id = `si-${e.id}`;
	const seatId = str(d.seat_id, e.seat_id ?? '') || null;
	const who = ctx.seatName(seatId);
	switch (e.kind) {
		case 'reveal':
			return { id, kind: 'stage', title: 'The reveal', subtitle: e.text, seatId: null, ms: 3000 };
		case 'tasting': {
			if (d.moves !== true || !d.leader) return null;
			const leader = str(d.leader);
			return { id, kind: 'level', title: 'New leader', subtitle: `${ctx.seatName(leader)} leads after tasting ${num(d.k)} of ${num(d.of)}`, seatId: leader, ms: 2600 };
		}
		case 'upload_scored': {
			const val = numOrNull(d.val);
			const prev = numOrNull(d.prev_val);
			if (val == null || prev == null || prev <= 0 || val < prev * 1.5) return null;
			const shape = readShape(d.shape);
			return { id, kind: 'good', title: 'Big jump', subtitle: `${who}: ${valText(prev)} → ${valText(val)} a slice${shape ? ` · ${shapeWords(shape)}` : ''}`, seatId, ms: 2600 };
		}
		case 'upload_failed':
			return { id, kind: 'info', title: 'Failed upload', subtitle: `${who} · upload #${num(d.upload_id)} is ${checkWords(strOrNull(d.code))}`, seatId, ms: 2400 };
		case 'buzzer':
			// The event's text starts with the word the title already says.
			return { id, kind: 'stage', title: 'Buzzer', subtitle: e.text.replace(/^Buzzer\.\s*/, ''), seatId: null, ms: 3200 };
		case 'pit_called':
			return { id, kind: 'think', title: 'Pit stop', subtitle: `${who} goes dark at ${signedCredits(num(d.profit))}`, seatId, ms: 2800 };
		case 'pit_ended':
			return {
				id,
				kind: 'think',
				title: d.retrained === true ? 'Back, retrained' : 'Back on the locked model',
				subtitle: `${who} trades again on #${num(d.upload_id)}`,
				seatId,
				ms: 2600
			};
		case 'model_fault':
			return { id, kind: 'info', title: 'Model fault', subtitle: e.text, seatId, ms: 2600 };
		case 'ingredient_opened':
			return { id, kind: 'news', title: 'The ingredient', subtitle: e.text, seatId: null, ms: 5200 };
		case 'disqualified':
			return { id, kind: 'eliminated', title: 'Disqualified', subtitle: e.text, seatId, ms: 2800 };
		case 'ruling':
			return { id, kind: 'ruling', title: 'Ruling', subtitle: e.text, seatId, ms: 2600 };
		case 'stage_ended': {
			const w = str(d.winner);
			if (!w) return null;
			return { id, kind: 'winner', title: 'Winner', subtitle: winnerWords(w, d, ctx), seatId: w, ms: 6000 };
		}
		default:
			return null;
	}
}

/** The winner and a line about them: from the results when the page has them, else from the
 *  document (a replay's page has no results), its winner row and the `stage_ended` event. */
export function winnerOf(pub: SiPublic, events: DocEvent[], result: ModuleStageResult | null): { seatId: string; headline: string } | null {
	const row = result?.rows.find((r) => r.rank === 1);
	if (row) return { seatId: row.seat_id, headline: row.headline };
	const seatId = pub.board.find((b) => b.status === 'winner')?.seat_id ?? pub.seats.find((s) => s.status === 'winner')?.seat_id;
	if (!seatId) return null;
	const ended = events.findLast((e) => e.kind === 'stage_ended');
	const d = obj(ended?.data);
	const seat = pub.seats.find((s) => s.seat_id === seatId);
	const bytes = num(d.bytes, seat?.locked?.bytes ?? 0);
	const ups = num(d.uploads, seat?.uploads ?? 0);
	const parts = [signedCredits(num(d.profit, seat?.profit ?? 0)), bytes > 0 ? kib(bytes) : 'no model', `${ups} ${ups === 1 ? 'upload' : 'uploads'}`];
	return { seatId, headline: parts.join(' · ') };
}

/** "Forager wins, +1,120, on a 41 KiB model: 2 layers · 10,240 w, 23 uploads." */
export function winnerWords(w: string, d: Obj, ctx: MomentCtx): string {
	const seat = ctx.seat(w);
	const bytes = num(d.bytes, seat?.locked?.bytes ?? 0);
	const shape = seat?.current?.shape ?? null;
	// A model that took over after a pit stop is not the one locked at the buzzer.
	const retrained = seat?.running != null && seat.locked != null && seat.running.upload_id !== seat.locked.upload_id;
	const model = bytes > 0 ? `on a ${retrained ? 'retrained ' : ''}${kib(bytes)} model${shape ? ` (${shapeWords(shape)})` : ''}` : 'without a model';
	const ups = numOrNull(d.uploads);
	return `${ctx.seatName(w)} wins at ${signedCredits(num(d.profit, seat?.profit ?? 0))} ${model}${ups != null ? ` · ${ups} ${ups === 1 ? 'upload' : 'uploads'}` : ''}`;
}

/** Moments among `events` newer than `afterId`, at most `max` (a seek or reconnect does not replay
 *  history). Failed uploads in one burst keep only the first two. */
export function siMoments(events: DocEvent[], afterId: number, ctx: MomentCtx, max = 4): Moment[] {
	const out: Moment[] = [];
	let failsAt = -1;
	let fails = 0;
	for (const e of events) {
		if (e.id <= afterId) continue;
		if (e.kind === 'upload_failed') {
			if (e.at_ms - failsAt > 3000) fails = 0;
			failsAt = e.at_ms;
			fails += 1;
			if (fails > 2) continue;
		}
		const m = siMoment(e, ctx);
		if (m) out.push(m);
	}
	return out.length > max ? out.slice(out.length - max) : out;
}

// --- The opening: the ingredient in words ---

/** One structure in plain words, with feed names from the card: "a lead on Freight orders (C),
 *  lag 2, rising". */
export function structureWords(k: Record<string, unknown>, card: Card | null): string {
	const name = (letter: unknown) => {
		const l = str(letter);
		const n = card?.feeds.find((f) => f.id === l)?.name;
		return n ? `${n} (${l})` : `feed ${l}`;
	};
	switch (k.kind) {
		case 'lead':
			return `A lead on ${name(k.feed)} at lag ${num(k.lag)}${num(k.sign) < 0 ? ', inverted' : ''}`;
		case 'pair':
			return `A pair: ${name(k.feed)} points, ${name(k.gate)} says when`;
		case 'regime':
			return `A regime on ${name(k.feed)}: momentum in one state, reversal in the other`;
		case 'fade':
			return 'A fade: big moves give some back';
		case 'storm':
			return `A storm on ${name(k.feed)}: no edge, but size must shrink`;
		default:
			return str(k.kind, 'A structure');
	}
}

export const TWIST_WORDS: Record<TwistKind, string> = {
	flip: 'the lead flipped its sign',
	move: 'the lead moved to another feed',
	vanish: 'one structure stopped and a second lead started'
};

// --- The finish and the results ---

/** The last stage that counted, or null. */
export function finalResult(results: ModuleStageResult[] | null | undefined): ModuleStageResult | null {
	return [...(results ?? [])].reverse().find((r) => !r.voided) ?? null;
}

export function readDetail(detail: Json): ResultDetail {
	const d = obj(detail);
	const l = d.locked == null ? null : obj(d.locked);
	const p = d.pit == null ? null : obj(d.pit);
	return {
		profit: num(d.profit),
		equity: num(d.equity),
		fees: num(d.fees),
		idle_paid: num(d.idle_paid),
		volume: num(d.volume),
		uploads: num(d.uploads),
		failed: num(d.failed),
		locked: l ? { upload_id: num(l.upload_id), digest: str(l.digest), bytes: num(l.bytes), val: numOrNull(l.val) } : null,
		pit: p ? { start_step: num(p.start_step), end_step: num(p.end_step), upload_id: numOrNull(p.upload_id), profit_before: num(p.profit_before), profit_after: num(p.profit_after) } : null,
		faults: faults(d.faults),
		profit_at_twist: numOrNull(d.profit_at_twist),
		slowest_call_us: num(d.slowest_call_us)
	};
}

export function readSummary(summary: Json): ResultSummary {
	const s = obj(summary);
	const ing = s.ingredient == null ? null : obj(s.ingredient);
	const tw = s.twist == null ? null : obj(s.twist);
	const u = obj(s.uploads);
	const pits = obj(s.pits);
	const c = obj(s.crowd);
	return {
		ingredient: ing ? { structures: arr(ing.structures).map((x) => obj(x)), decoys: arr(ing.decoys).map((d) => ({ feed: str(obj(d).feed), source: str(obj(d).source) })) } : null,
		twist: tw ? { kind: str(tw.kind), step: num(tw.step), lead: tw.lead == null ? null : obj(tw.lead) } : null,
		uploads: { total: num(u.total), failed: num(u.failed), by_seat: numMap(u.by_seat) },
		val_vs_profit: numOrNull(s.val_vs_profit),
		pits: { called: num(pits.called), paid_off: num(pits.paid_off) },
		crowd: { backers: num(c.backers), staked: num(c.staked), paid_out: num(c.paid_out), refunded: num(c.refunded) },
		winner: strOrNull(s.winner),
		ledger_ok: s.ledger_ok !== false
	};
}

/** How well training's val predicted service profit, in words. */
export function predictionWords(rho: number | null): string {
	if (rho == null) return 'Too few locked models to compare.';
	const r = rho.toFixed(2).replace('-', '−');
	if (rho >= 0.6) return `Training called it: val and profit ranked alike (${r}).`;
	if (rho >= 0.2) return `Training was a fair guide (${r}).`;
	if (rho > -0.2) return `Training said little about service (${r}).`;
	return `Service turned training upside down (${r}).`;
}

// --- The match's shape, for the lobby ---

/** The whole match's length: reveal, training, the lock, service, the opening. */
export const matchLengthMs = (s: SiSettings): number => s.reveal_ms + s.training_ms + s.lock_ms + s.service_ms + s.over_ms;

// --- What the document does not keep: gathered while the page watches ---

/** A seat's trade, seen as a change in its position between two updates. */
export interface TradeDot {
	step: number;
	seat_id: string;
	price: number;
	buy: boolean;
}

/** The trades between two updates: each seat whose position changed traded at about the mark.
 *  The document has no list of seat trades, so the page gathers these while it watches. */
export function positionTrades(before: Map<string, number> | null, pub: SiPublic): TradeDot[] {
	if (!before || !pub.market || pub.clock.phase !== 'service') return [];
	const out: TradeDot[] = [];
	for (const s of pub.seats) {
		const was = before.get(s.seat_id);
		if (was == null || was === s.position) continue;
		out.push({ step: pub.market.step, seat_id: s.seat_id, price: pub.market.mark, buy: s.position > was });
	}
	return out;
}

/** Feed values by step, A to J, gathered while the page watches: `[step, …ten values]`. */
export type FeedRow = [number, ...number[]];

/** Adds this update's feeds when the step moved on; a step earlier than the last starts over (a
 *  replay seek). Keeps the last `max` rows. */
export function addFeeds(rows: FeedRow[], market: Market | null, max = 4000): FeedRow[] {
	if (!market || market.feeds.length === 0) return rows;
	const last = rows.at(-1);
	if (last && last[0] === market.step) return rows;
	const base = last && market.step < last[0] ? [] : rows;
	const next = [...base, [market.step, ...market.feeds] as FeedRow];
	return next.length > max ? next.slice(next.length - max) : next;
}

/** The feeds the opened ingredient used, by letter, with the structure that used each. */
export function usedFeeds(opened: Opened | null): Record<string, string> {
	const out: Record<string, string> = {};
	for (const k of opened?.kinds ?? []) {
		const kind = str(k.kind);
		if (typeof k.feed === 'string') out[k.feed] = kind;
		if (typeof k.gate === 'string') out[k.gate] = 'gate';
	}
	return out;
}

/** The payout's sentence, once the crowd is settled. */
/** The pool as it stood: once paid out the document's pool is empty, so the payout's event
 *  says what it was. */
export function poolShown(pub: SiPublic, events: DocEvent[]): number {
	if (pub.clock.phase !== 'over') return pub.crowd.pool;
	const paid = events.findLast((e) => e.kind === 'backing_paid');
	return paid ? num(obj(paid.data).pool, pub.crowd.pool) : pub.crowd.pool;
}

export function payoutText(events: DocEvent[]): string | null {
	return events.findLast((e) => e.kind === 'backing_paid')?.text ?? null;
}
