// Fine Print's document read into typed shapes with safe defaults, and the pure functions that
// turn it into what the components draw: the two featured prompts, a rewrite as a diff, the board
// with its copy bands, the crowd's ten lines, the picks, the market strip, the banners, the
// console's checks and the results. No Svelte here, so all of it is unit-tested.

import type { DocEvent, Json, ModuleStageResult, Settings } from '../../api/types.ts';
import { utf8Length } from '../../bytes.ts';
import type { Moment } from '../../show/moments.ts';
import type {
	Answers,
	BoardRow,
	By,
	CopyStatus,
	CopyView,
	CrowdLine,
	CrowdView,
	FpAdmin,
	FpPublic,
	FpSettings,
	HeatDetail,
	Phase,
	PromptVersion,
	ResultSummary,
	RowDetail,
	SeatMine,
	SeatView,
	SpectatorMine
} from './types.ts';

// --- Reading ---

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (v != null && typeof v === 'object' && !Array.isArray(v) ? (v as Obj) : {});
const arr = (v: unknown): unknown[] => (Array.isArray(v) ? v : []);
const num = (v: unknown, d = 0): number => (typeof v === 'number' && Number.isFinite(v) ? v : d);
const numOrNull = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);
const str = (v: unknown, d = ''): string => (typeof v === 'string' ? v : d);
const strOrNull = (v: unknown): string | null => (typeof v === 'string' ? v : null);
const strs = (v: unknown): string[] => arr(v).filter((x): x is string => typeof x === 'string');
const numMap = (v: unknown): Record<string, number> => {
	const out: Record<string, number> = {};
	for (const [k, x] of Object.entries(obj(v))) if (typeof x === 'number' && Number.isFinite(x)) out[k] = x;
	return out;
};
const PHASES: readonly Phase[] = ['opening', 'heat', 'window', 'over'];
const STATUSES: readonly CopyStatus[] = ['thinking', 'ok', 'invalid', 'late', 'failed', 'voided', 'busted'];
const BYS: readonly By[] = ['entry', 'team', 'organizer', 'house_rewrite', 'copycat', 'crowd'];
const phase = (v: unknown): Phase => (PHASES.includes(v as Phase) ? (v as Phase) : 'opening');
const copyStatus = (v: unknown): CopyStatus => (STATUSES.includes(v as CopyStatus) ? (v as CopyStatus) : 'thinking');
const by = (v: unknown): By => (BYS.includes(v as By) ? (v as By) : 'entry');
const boardStatus = (v: unknown) => (v === 'out' || v === 'winner' ? v : 'in') as 'in' | 'out' | 'winner';
const pair = (v: unknown): [number, number] | null => {
	const a = arr(v);
	return a.length === 2 && typeof a[0] === 'number' && typeof a[1] === 'number' ? [a[0], a[1]] : null;
};
const answers = (v: unknown): Answers => {
	const a = obj(v);
	return { ok: num(a.ok), invalid: num(a.invalid), late: num(a.late), failed: num(a.failed), voided: num(a.voided) };
};

function readCopy(v: unknown): CopyView | null {
	const c = obj(v);
	if (typeof c.k !== 'number') return null;
	const q = arr(c.quote);
	return {
		k: c.k,
		ret: num(c.ret),
		pos: num(c.pos),
		target: numOrNull(c.target),
		quote: q.length === 3 && q.every((x) => typeof x === 'number') ? (q as [number, number, number]) : null,
		status: copyStatus(c.status)
	};
}

function readSeat(v: unknown): SeatView | null {
	const s = obj(v);
	if (typeof s.seat_id !== 'string') return null;
	const p = obj(s.prompt);
	const n = s.next == null ? null : obj(s.next);
	const say = s.say == null ? null : obj(s.say);
	const kind = s.kind === 'house' || s.kind === 'crowd' ? s.kind : 'team';
	return {
		seat_id: s.seat_id,
		name: str(s.name, s.seat_id),
		kind,
		house_id: strOrNull(s.house_id),
		status: boardStatus(s.status),
		points: num(s.points),
		heat_ranks: arr(s.heat_ranks).map(numOrNull),
		prompt: { version: num(p.version, 1), bytes: num(p.bytes), digest: str(p.digest), by: by(p.by), copy_of: strOrNull(p.copy_of) },
		next: n ? { version: num(n.version), bytes: num(n.bytes), by: by(n.by), copy_of: strOrNull(n.copy_of) } : null,
		score: numOrNull(s.score),
		band: pair(s.band),
		copies: arr(s.copies)
			.map(readCopy)
			.filter((c) => c != null),
		answers: answers(s.answers),
		say: say && typeof say.text === 'string' ? { k: num(say.k), text: say.text, at_ms: num(say.at_ms) } : null
	};
}

function readLine(v: unknown, i: number): CrowdLine {
	const l = obj(v);
	const p = l.pending == null ? null : obj(l.pending);
	return {
		line: num(l.line, i + 1),
		version: num(l.version, 1),
		text: str(l.text),
		author: strOrNull(l.author),
		since_ms: num(l.since_ms),
		next_fee: num(l.next_fee),
		pending: p ? { by: str(p.by), live_at_ms: num(p.live_at_ms) } : null
	};
}

function readCrowd(v: unknown): CrowdView | null {
	const c = obj(v);
	if (typeof c.seat_id !== 'string') return null;
	const last = c.last == null ? null : obj(c.last);
	const pool = obj(c.pool);
	return {
		seat_id: c.seat_id,
		bytes: num(c.bytes),
		version: num(c.version),
		pot: num(c.pot),
		fees: num(c.fees),
		spectators: num(c.spectators),
		lines: arr(c.lines).map(readLine),
		last:
			last && typeof last.line === 'number'
				? { line: last.line, version: num(last.version), by: str(last.by), at_ms: num(last.at_ms), live: last.live === true, fee: num(last.fee) }
				: null,
		pool: { heat: num(pool.heat, 1), total: num(pool.total), carried: num(pool.carried), stakes: numMap(pool.stakes), pickers: num(pool.pickers) }
	};
}

export function readPublic(pub: Json): FpPublic {
	const p = obj(pub);
	const c = obj(p.clock);
	const h = p.heat == null ? null : obj(p.heat);
	const m = p.market == null ? null : obj(p.market);
	const w = p.window == null ? null : obj(p.window);
	const lr = p.last_rewrite == null ? null : obj(p.last_rewrite);
	return {
		clock: { phase: phase(c.phase), label: str(c.label), ends_in_ms: numOrNull(c.ends_in_ms), stage_ends_in_ms: numOrNull(c.stage_ends_in_ms) },
		board: arr(p.board)
			.map((v, i): BoardRow | null => {
				const r = obj(v);
				if (typeof r.seat_id !== 'string') return null;
				return { seat_id: r.seat_id, rank: num(r.rank, i + 1), value: num(r.value), label: str(r.label), delta: numOrNull(r.delta), status: boardStatus(r.status) };
			})
			.filter((r) => r != null),
		heat: h
			? {
					n: num(h.n, 1),
					of: num(h.of, 1),
					try: num(h.try, 1),
					turn: num(h.turn),
					turns: num(h.turns),
					picks_open: h.picks_open === true,
					picks_close_in_ms: numOrNull(h.picks_close_in_ms)
				}
			: null,
		market: m ? { mark: num(m.mark, 100), change_heat: num(m.change_heat), fair_end: numOrNull(m.fair_end) } : null,
		seats: arr(p.seats)
			.map(readSeat)
			.filter((s) => s != null),
		crowd: readCrowd(p.crowd),
		window: w ? { n: num(w.n, 1), posted: strs(w.posted) } : null,
		last_rewrite: lr && typeof lr.seat_id === 'string' ? { seat_id: lr.seat_id, version: num(lr.version), at_ms: num(lr.at_ms) } : null,
		heats: arr(p.heats).map((v) => {
			const x = obj(v);
			return { n: num(x.n), winner: strs(x.winner), scores: numMap(x.scores), fair_end: num(x.fair_end), regimes: strs(x.regimes), pool_paid: num(x.pool_paid) };
		})
	};
}

function readLast(v: unknown) {
	if (v == null) return null;
	const l = obj(v);
	return { turn: num(l.turn), status: copyStatus(l.status), raw: str(l.raw), memo: str(l.memo) };
}

/** A seat's or a spectator's own part; null for neither. */
export function readMine(mine: Json | null): SeatMine | SpectatorMine | null {
	const m = obj(mine);
	if (typeof m.seat_id === 'string' && 'posts_left' in m) {
		return {
			kind: 'seat',
			seat_id: m.seat_id,
			text: strOrNull(m.text),
			next_text: strOrNull(m.next_text),
			posts_left: num(m.posts_left),
			copies: arr(m.copies).map((v) => {
				const c = obj(v);
				return { k: num(c.k), last: readLast(c.last) };
			})
		};
	}
	if (typeof m.spectator_id === 'string') {
		const p = m.pending == null ? null : obj(m.pending);
		return {
			kind: 'spectator',
			spectator_id: m.spectator_id,
			name: str(m.name),
			balance: num(m.balance),
			blocked: m.blocked === true,
			held: arr(m.held).filter((x): x is number => typeof x === 'number'),
			pending: p ? { line: num(p.line), text: str(p.text), live_at_ms: num(p.live_at_ms) } : null,
			cooldown_in_ms: num(m.cooldown_in_ms),
			fees_paid: num(m.fees_paid),
			won: num(m.won),
			shares: num(m.shares),
			picks: arr(m.picks).map((v) => {
				const x = obj(v);
				return { pick_id: num(x.pick_id), heat: num(x.heat), seat_id: str(x.seat_id), stake: num(x.stake) };
			})
		};
	}
	return null;
}

export function readAdmin(admin: Json | null): FpAdmin | null {
	const a = obj(admin);
	if (a.exchange == null && a.usage == null) return null;
	const ex = obj(a.exchange);
	const l = a.crowd_ledger == null ? null : obj(a.crowd_ledger);
	const usage: FpAdmin['usage'] = {};
	for (const [k, v] of Object.entries(obj(a.usage))) {
		const u = obj(v);
		usage[k] = { calls: num(u.calls), tokens: num(u.tokens), cost_usd: numOrNull(u.cost_usd) };
	}
	return {
		fair: numOrNull(a.fair),
		regimes: arr(a.regimes).map((v) => {
			const r = obj(v);
			return { at_ms: num(r.at_ms), kind: str(r.kind) };
		}),
		blocked: strs(a.blocked),
		pending: arr(a.pending).map((v) => {
			const p = obj(v);
			return { line: num(p.line), text: str(p.text), spectator_id: str(p.spectator_id), live_at_ms: num(p.live_at_ms) };
		}),
		exchange: { cash_sum_zero: ex.cash_sum_zero === true, positions_net_zero: ex.positions_net_zero === true, bank_ok: ex.bank_ok === true },
		crowd_ledger: l ? { balances: num(l.balances), pool: num(l.pool), pot: num(l.pot), house: num(l.house), minted: num(l.minted), ok: l.ok === true } : null,
		usage
	};
}

/** The match's settings, in milliseconds where they are times. Defaults are only for a match
 *  that somehow lacks a key; every screen reads the match's own values. */
export function readSettings(settings: Settings | null | undefined): FpSettings {
	const s = obj(settings);
	return {
		heats: num(s.heats, 3),
		copies: num(s.copies, 3),
		heat_ms: num(s.heat_s, 900) * 1000,
		window_ms: num(s.window_s, 300) * 1000,
		opening_ms: num(s.opening_s, 120) * 1000,
		turn_ms: num(s.turn_s, 15) * 1000,
		start_cash: num(s.start_cash, 10000),
		crowd_start: num(s.crowd_start, 1000),
		line_fee: num(s.line_fee, 20),
		fee_window_ms: num(s.fee_window_s, 120) * 1000,
		line_hold_ms: num(s.line_hold_s, 15) * 1000,
		cooldown_ms: num(s.overwrite_cooldown_s, 30) * 1000,
		hold_max: num(s.hold_max, 2),
		picks_close_ms: num(s.picks_close_s, 60) * 1000,
		model: str(s.model)
	};
}

/** Every version posted, oldest first, from the `prompts` series. */
export function readPrompts(series: Record<string, Json[]> | undefined): PromptVersion[] {
	const out: PromptVersion[] = [];
	for (const p of series?.prompts ?? []) {
		if (!Array.isArray(p) || typeof p[1] !== 'string' || typeof p[2] !== 'number') continue;
		out.push({ at_ms: num(p[0]), seat_id: p[1], version: p[2], by: by(p[3]), text: strOrNull(p[4]), copy_of: strOrNull(p[5]), note: strOrNull(p[6]) });
	}
	return out;
}

export function stageEnded(events: DocEvent[]): boolean {
	return events.some((e) => e.kind === 'stage_ended');
}

// --- Words and numbers ---

/** A return as a percentage with a real minus sign: "+1.79%", "−0.40%", "0.00%". */
export function pct(r: number, digits = 2): string {
	const v = r * 100;
	const t = Math.abs(v).toFixed(digits);
	if (Number(t) === 0) return `${(0).toFixed(digits)}%`;
	return `${v > 0 ? '+' : '−'}${t}%`;
}

/** Points with a half where there is one: "11", "3.5". */
export function points(n: number): string {
	const r = Math.round(n * 2) / 2;
	return Number.isInteger(r) ? String(r) : r.toFixed(1);
}

/** Whole chips with thousands separators. */
export function chips(n: number): string {
	return Math.round(n).toLocaleString('en-US');
}

export function bytesText(n: number): string {
	return `${n.toLocaleString('en-US')} B`;
}

export function price(n: number): string {
	return n.toFixed(2);
}

export function ordinal(n: number): string {
	const s = n % 100 >= 11 && n % 100 <= 13 ? 'th' : (['th', 'st', 'nd', 'rd'][n % 10] ?? 'th');
	return `${n}${n % 10 > 3 ? 'th' : s}`;
}

const BY_WORDS: Record<By, string> = {
	entry: 'entry',
	team: 'team rewrite',
	organizer: 'posted by the organizer',
	house_rewrite: 'house rewrite',
	copycat: 'copied by the Copycat',
	crowd: 'the crowd’s lines'
};
export function byWords(b: By): string {
	return BY_WORDS[b];
}

// --- Prompts and the diff ---

/** The versions of one seat, oldest first. */
export function versionsOf(prompts: PromptVersion[], seatId: string): PromptVersion[] {
	return prompts.filter((p) => p.seat_id === seatId);
}

export function versionOf(prompts: PromptVersion[], seatId: string, version: number): PromptVersion | null {
	for (let i = prompts.length - 1; i >= 0; i--) if (prompts[i].seat_id === seatId && prompts[i].version === version) return prompts[i];
	return null;
}

/** The version before `version`, for the diff. */
export function previousVersion(prompts: PromptVersion[], seatId: string, version: number): PromptVersion | null {
	let best: PromptVersion | null = null;
	for (const p of prompts) if (p.seat_id === seatId && p.version < version && (!best || p.version > best.version)) best = p;
	return best;
}

export type DiffKind = 'same' | 'add' | 'del' | 'change';
export interface WordPiece {
	kind: 'same' | 'add' | 'del';
	text: string;
}
export interface DiffRow {
	kind: DiffKind;
	/** Line numbers in the old and new text, 1-based. */
	oldNo: number | null;
	newNo: number | null;
	old: string | null;
	new: string | null;
	/** For a changed pair: the two lines diffed word by word. */
	words: WordPiece[] | null;
}

/** Longest common subsequence of two lists, as index pairs in order. */
function lcsPairs<T>(a: T[], b: T[], eq: (x: T, y: T) => boolean = (x, y) => x === y): [number, number][] {
	const n = a.length;
	const m = b.length;
	const t: Uint32Array[] = Array.from({ length: n + 1 }, () => new Uint32Array(m + 1));
	for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--) t[i][j] = eq(a[i], b[j]) ? t[i + 1][j + 1] + 1 : Math.max(t[i + 1][j], t[i][j + 1]);
	const out: [number, number][] = [];
	let i = 0;
	let j = 0;
	while (i < n && j < m) {
		if (eq(a[i], b[j])) {
			out.push([i, j]);
			i++;
			j++;
		} else if (t[i + 1][j] >= t[i][j + 1]) i++;
		else j++;
	}
	return out;
}

/** Splits into words, each with the spaces after it, so the pieces join back to the text and
 *  two changed words in a row read as one change. */
function tokens(text: string): string[] {
	return text.match(/^\s+|\S+\s*/g) ?? [];
}

/** Two lines diffed by word. Spaces stay with the words around them. */
export function wordDiff(a: string, b: string): WordPiece[] {
	const x = tokens(a);
	const y = tokens(b);
	const pairs = lcsPairs(x, y);
	const out: WordPiece[] = [];
	const push = (kind: WordPiece['kind'], text: string) => {
		const last = out[out.length - 1];
		if (last && last.kind === kind) last.text += text;
		else out.push({ kind, text });
	};
	let i = 0;
	let j = 0;
	for (const [pi, pj] of [...pairs, [x.length, y.length] as [number, number]]) {
		while (i < pi) push('del', x[i++]);
		while (j < pj) push('add', y[j++]);
		if (pi < x.length) push('same', x[pi]);
		i = pi + 1;
		j = pj + 1;
	}
	return out;
}

/** How much two lines share, 0 to 1, by words. */
function likeness(a: string, b: string): number {
	const x = a.split(/\s+/).filter(Boolean);
	const y = b.split(/\s+/).filter(Boolean);
	if (!x.length || !y.length) return 0;
	return (2 * lcsPairs(x, y).length) / (x.length + y.length);
}

/** Old against new, line by line: lines matched by longest common subsequence, so a moved line
 *  shows as struck where it was and added where it went, and a repeated line matches once per
 *  copy. Inside a run of struck and added lines, a struck line and an added one that share at
 *  least `pairAt` of their words become one changed pair, diffed word by word. */
export function lineDiff(oldText: string, newText: string, pairAt = 0.4): DiffRow[] {
	const a = oldText === '' ? [] : oldText.split('\n');
	const b = newText === '' ? [] : newText.split('\n');
	const pairs = lcsPairs(a, b);
	const rows: DiffRow[] = [];
	let i = 0;
	let j = 0;
	const gap = (toI: number, toJ: number) => {
		const dels: number[] = [];
		const adds: number[] = [];
		while (i < toI) dels.push(i++);
		while (j < toJ) adds.push(j++);
		// Pair struck and added lines in order: each added line with the first struck line left
		// that it resembles.
		const partner = new Map<number, number>();
		let from = 0;
		for (const aj of adds) {
			for (let k = from; k < dels.length; k++) {
				if (likeness(a[dels[k]], b[aj]) >= pairAt) {
					partner.set(aj, dels[k]);
					from = k + 1;
					break;
				}
			}
		}
		const pairedDels = new Set(partner.values());
		// Struck lines come before the added lines around them, a changed pair where it falls.
		let d = 0;
		const flush = (until: number) => {
			while (d < dels.length && dels[d] < until) {
				if (!pairedDels.has(dels[d])) rows.push({ kind: 'del', oldNo: dels[d] + 1, newNo: null, old: a[dels[d]], new: null, words: null });
				d++;
			}
		};
		adds.forEach((aj, t) => {
			const ai = partner.get(aj);
			if (ai != null) {
				flush(ai);
				d++;
				rows.push({ kind: 'change', oldNo: ai + 1, newNo: aj + 1, old: a[ai], new: b[aj], words: wordDiff(a[ai], b[aj]) });
				return;
			}
			const later = adds.slice(t + 1).find((x) => partner.has(x));
			flush(later != null ? partner.get(later)! : Infinity);
			rows.push({ kind: 'add', oldNo: null, newNo: aj + 1, old: null, new: b[aj], words: null });
		});
		flush(Infinity);
	};
	for (const [pi, pj] of pairs) {
		gap(pi, pj);
		rows.push({ kind: 'same', oldNo: pi + 1, newNo: pj + 1, old: a[pi], new: b[pj], words: null });
		i = pi + 1;
		j = pj + 1;
	}
	gap(a.length, b.length);
	return rows;
}

/** Lines struck and added, as the game counts them (a changed pair is one of each). */
export function diffCounts(rows: DiffRow[]): { removed: number; added: number } {
	let removed = 0;
	let added = 0;
	for (const r of rows) {
		if (r.kind === 'del' || r.kind === 'change') removed++;
		if (r.kind === 'add' || r.kind === 'change') added++;
	}
	return { removed, added };
}

/** How long a rewrite's diff holds the screen after it posts. */
export const DIFF_HOLD_MS = 10_000;

export interface PromptCard {
	seat_id: string;
	/** Why it is on screen. */
	why: 'leader' | 'latest' | 'pinned' | 'second';
	version: PromptVersion | null;
	/** The seat whose prompt this copies, and that seat's name. */
	copyOf: string | null;
	/** Set while the rewrite's diff is shown: the version it replaced. */
	diffFrom: PromptVersion | null;
	/** Milliseconds left of the diff's hold, for a fading bar. */
	diffLeftMs: number;
}

/** The latest post by a seat other than the crowd's (whose lines have their own column). */
export function latestPost(prompts: PromptVersion[], crowdId: string | null): PromptVersion | null {
	for (let i = prompts.length - 1; i >= 0; i--) {
		const p = prompts[i];
		if (p.seat_id !== crowdId && p.version > 1) return p;
	}
	return null;
}

/** The leader for the prompt pair: the best seat on the board that is not the crowd's. */
export function leaderSeat(pub: FpPublic): string | null {
	const crowd = pub.crowd?.seat_id ?? null;
	return pub.board.find((r) => r.seat_id !== crowd && r.status !== 'out')?.seat_id ?? pub.board.find((r) => r.seat_id !== crowd)?.seat_id ?? null;
}

/** The two prompts on screen: the leader on the left; on the right the seat a viewer pinned,
 *  else the seat that posted last, else the next on the board. While a rewrite is fresh (within
 *  `DIFF_HOLD_MS` of `last_rewrite`) or a viewer asks for it, a card shows its diff. */
export function featured(
	pub: FpPublic,
	prompts: PromptVersion[],
	now: number,
	opts: { pinned?: string | null; diffFor?: ReadonlySet<string>; hold?: boolean } = {}
): PromptCard[] {
	const crowd = pub.crowd?.seat_id ?? null;
	const leader = leaderSeat(pub);
	const latest = latestPost(prompts, crowd);
	const ids: { id: string; why: PromptCard['why'] }[] = [];
	if (leader) ids.push({ id: leader, why: 'leader' });
	const pinned = opts.pinned && opts.pinned !== crowd && pub.seats.some((s) => s.seat_id === opts.pinned) ? opts.pinned : null;
	if (pinned && pinned !== leader) ids.push({ id: pinned, why: 'pinned' });
	else if (latest && latest.seat_id !== leader) ids.push({ id: latest.seat_id, why: 'latest' });
	else {
		const next = pub.board.find((r) => r.seat_id !== crowd && r.seat_id !== leader && r.status !== 'out');
		if (next) ids.push({ id: next.seat_id, why: 'second' });
	}
	const fresh = pub.last_rewrite && opts.hold !== false ? Math.max(0, pub.last_rewrite.at_ms + DIFF_HOLD_MS - now) : 0;
	return ids.map(({ id, why }) => {
		const seat = pub.seats.find((s) => s.seat_id === id);
		// The version shown is the newest posted: a rewrite in a window shows before it plays.
		const all = versionsOf(prompts, id);
		const version = all[all.length - 1] ?? null;
		const isFresh = fresh > 0 && pub.last_rewrite?.seat_id === id && version?.version === pub.last_rewrite.version;
		const asked = opts.diffFor?.has(id) ?? false;
		const diffFrom = (isFresh || asked) && version ? previousVersion(prompts, id, version.version) : null;
		return {
			seat_id: id,
			why,
			version,
			copyOf: version?.copy_of ?? seat?.prompt.copy_of ?? null,
			diffFrom,
			diffLeftMs: isFresh ? fresh : 0
		};
	});
}

/** A prompt's text as numbered lines. Empty lines keep their number. */
export function numbered(text: string): { no: number; text: string }[] {
	return text.split('\n').map((t, i) => ({ no: i + 1, text: t }));
}

// --- The board ---

export interface BoardLine {
	seat_id: string;
	name: string;
	rank: number;
	points: number;
	/** The live heat's points on top of those banked. */
	delta: number | null;
	score: number | null;
	band: [number, number] | null;
	/** Each copy's return, for the band's dots, and whether it is late. */
	copies: { k: number; ret: number; late: boolean; status: CopyStatus }[];
	copy: boolean;
	copyOf: string | null;
	kind: SeatView['kind'];
	out: boolean;
	winner: boolean;
	version: number;
	nextVersion: number | null;
	posted: boolean;
	heatRanks: (number | null)[];
}

export function boardLines(pub: FpPublic): BoardLine[] {
	const seats = new Map(pub.seats.map((s) => [s.seat_id, s]));
	const rows = pub.board.length ? pub.board : pub.seats.map((s, i) => ({ seat_id: s.seat_id, rank: i + 1, value: s.points, label: '', delta: null, status: s.status }));
	// Between heats the document has no live score: the column shows the last heat's.
	const last = pub.clock.phase !== 'heat' ? pub.heats[pub.heats.length - 1] : undefined;
	return rows.map((r) => {
		const s = seats.get(r.seat_id);
		return {
			seat_id: r.seat_id,
			name: s?.name ?? r.seat_id,
			rank: r.rank,
			points: r.value,
			delta: r.delta,
			score: s?.score ?? last?.scores[r.seat_id] ?? null,
			band: s?.band ?? null,
			copies: (s?.copies ?? []).map((c) => ({ k: c.k, ret: c.ret, late: c.status === 'late', status: c.status })),
			copy: (s?.prompt.copy_of ?? null) != null,
			copyOf: s?.prompt.copy_of ?? null,
			kind: s?.kind ?? 'team',
			out: r.status === 'out',
			winner: r.status === 'winner',
			version: s?.prompt.version ?? 1,
			nextVersion: s?.next?.version ?? null,
			posted: pub.window?.posted.includes(r.seat_id) ?? false,
			heatRanks: s?.heat_ranks ?? []
		};
	});
}

/** One scale for every band on the board, symmetric about zero so gains and losses read alike,
 *  with a floor so a quiet heat does not blow small moves up to full width. */
export function bandScale(lines: BoardLine[], floor = 0.005): number {
	let m = floor;
	for (const l of lines) {
		if (l.band) m = Math.max(m, Math.abs(l.band[0]), Math.abs(l.band[1]));
		for (const c of l.copies) m = Math.max(m, Math.abs(c.ret));
	}
	return m;
}

/** A return's place on a band 0..1 for the scale `m`. */
export function bandPos(r: number, m: number): number {
	return Math.max(0, Math.min(1, 0.5 + r / (2 * m)));
}

// --- The crowd's prompt ---

/** What the public replay carries in place of a blanked line's text. */
export const REDACTED = '[removed]';

export interface CrowdRow {
	line: number;
	version: number;
	text: string;
	/** Removed by the organizer (or, in the public replay, redacted): drawn as an empty bar. */
	removed: boolean;
	empty: boolean;
	author: string | null;
	authorName: string | null;
	nextFee: number;
	pending: { by: string; byName: string; leftMs: number } | null;
	/** The newest overwrite, lit. */
	newest: boolean;
	mine: boolean;
}

/** Spectator names by id, from the overwrite events (the document carries ids only). */
export function spectatorNames(events: DocEvent[]): Map<string, string> {
	const out = new Map<string, string>();
	for (const e of events) {
		if (e.kind !== 'line_overwritten') continue;
		const id = str(obj(e.data).by);
		const m = /overwritten by (.+) for [\d,]+\.?$/.exec(e.text);
		if (id && m) out.set(id, m[1]);
	}
	return out;
}

/** A spectator's name, or a neutral word when the events that named them are gone. */
export function nameOrFan(names: Map<string, string>, id: string | null): string | null {
	if (id == null) return null;
	return names.get(id) ?? 'a spectator';
}

export function crowdRows(crowd: CrowdView, now: number, names: Map<string, string>, me: string | null = null): CrowdRow[] {
	return crowd.lines.map((l) => {
		const redacted = l.text === REDACTED;
		// A line's version rises on each accepted overwrite and on a blank: an empty line past
		// version 1 with nothing pending was taken down.
		const removed = redacted || (l.text === '' && l.version > 1 && l.pending == null);
		const newest = crowd.last != null && crowd.last.line === l.line && crowd.last.version === l.version;
		return {
			line: l.line,
			version: l.version,
			text: redacted ? '' : l.text,
			removed,
			empty: l.text === '' && !removed,
			author: l.author,
			authorName: l.author ? nameOrFan(names, l.author) : null,
			nextFee: l.next_fee,
			pending: l.pending ? { by: l.pending.by, byName: nameOrFan(names, l.pending.by) ?? '', leftMs: Math.max(0, l.pending.live_at_ms - now) } : null,
			newest,
			mine: me != null && (l.author === me || l.pending?.by === me)
		};
	});
}

// --- Picks ---

export interface PickRow {
	seat_id: string;
	name: string;
	stake: number;
	/** What one chip on this seat returns if it wins alone: the pool over the stakes on it. */
	pays: number | null;
	share: number;
}

export function pickRows(pub: FpPublic): PickRow[] {
	const c = pub.crowd;
	if (!c) return [];
	const total = c.pool.total;
	const staked = Object.values(c.pool.stakes).reduce((a, b) => a + b, 0);
	return pub.board
		.filter((r) => r.status !== 'out')
		.map((r) => {
			const stake = c.pool.stakes[r.seat_id] ?? 0;
			return {
				seat_id: r.seat_id,
				name: pub.seats.find((s) => s.seat_id === r.seat_id)?.name ?? r.seat_id,
				stake,
				pays: stake > 0 && total > 0 ? total / stake : null,
				share: staked > 0 ? stake / staked : 0
			};
		});
}

/** "×2.4", "×12". */
export function multiple(x: number): string {
	return x >= 10 ? `×${Math.round(x)}` : `×${x.toFixed(1)}`;
}

// --- The top bar ---

export interface TopLine {
	title: string;
	sub: string;
	leftMs: number | null;
	leader: { seat_id: string; name: string; points: number; delta: number | null } | null;
	picks: string;
	over: boolean;
}

export function topLine(pub: FpPublic, s: FpSettings, since = 0): TopLine {
	const leftMs = pub.clock.ends_in_ms != null ? Math.max(0, pub.clock.ends_in_ms - since) : null;
	const top = pub.board[0];
	const seat = top ? pub.seats.find((x) => x.seat_id === top.seat_id) : null;
	const leader = top && seat ? { seat_id: top.seat_id, name: seat.name, points: top.value, delta: top.delta } : null;
	const heats = pub.heat?.of ?? s.heats;
	let title = 'Opening';
	let sub = `heat 1 of ${heats} next`;
	if (pub.clock.phase === 'heat' && pub.heat) {
		title = `Heat ${pub.heat.n} of ${pub.heat.of}`;
		sub = `turn ${pub.heat.turn}/${pub.heat.turns}${pub.heat.try > 1 ? ` · restart ${pub.heat.try}` : ''}`;
	} else if (pub.clock.phase === 'window') {
		const n = pub.window?.n ?? 1;
		title = `Window ${n}`;
		sub = `rewrites · next: heat ${n + 1}`;
	} else if (pub.clock.phase === 'over') {
		title = 'Final';
		sub = `${heats} heats played`;
	}
	let picks = '';
	if (pub.crowd) {
		if (pub.clock.phase === 'heat') picks = pub.heat?.picks_open ? `picks close in` : 'picks closed';
		else if (pub.clock.phase !== 'over') picks = `picks open · heat ${pub.crowd.pool.heat}`;
	}
	return { title, sub, leftMs, leader, picks, over: pub.clock.phase === 'over' };
}

// --- The market strip ---

export interface StripData {
	heat: number;
	marks: [number, number][];
	turns: number[];
	/** Turns that were void, by the time they opened. */
	voids: number[];
	fair: number | null;
	start: number | null;
}

/** The mark through the heat on screen (the last one between heats), a tick per turn. */
export function marketStrip(series: Record<string, Json[]> | undefined, heat: number | null): StripData {
	const marks: [number, number][] = [];
	let h = heat;
	if (h == null) for (const p of series?.mark ?? []) if (Array.isArray(p) && typeof p[1] === 'number') h = p[1];
	for (const p of series?.mark ?? []) if (Array.isArray(p) && p[1] === h && typeof p[0] === 'number' && typeof p[2] === 'number') marks.push([p[0], p[2]]);
	const turns: number[] = [];
	const voids: number[] = [];
	for (const p of series?.turns ?? []) {
		if (!Array.isArray(p) || p[1] !== h || typeof p[0] !== 'number') continue;
		turns.push(p[0]);
		const voided = num(p[7]);
		const total = num(p[3]) + num(p[4]) + num(p[5]) + num(p[6]) + voided;
		if (total > 0 && voided === total) voids.push(p[0]);
	}
	let fair: number | null = null;
	for (const p of series?.fair ?? []) if (Array.isArray(p) && p[0] === h && typeof p[2] === 'number') fair = p[2];
	return { heat: h ?? 0, marks, turns, voids, fair, start: marks[0]?.[1] ?? null };
}

// --- The ticker of what the models said ---

export interface SayItem {
	seat_id: string;
	name: string;
	k: number;
	text: string;
	at_ms: number;
}

export function sayings(pub: FpPublic, limit = 12): SayItem[] {
	return pub.seats
		.filter((s) => s.say && s.say.text.trim())
		.map((s) => ({ seat_id: s.seat_id, name: s.name, k: s.say!.k, text: s.say!.text, at_ms: s.say!.at_ms }))
		.sort((a, b) => b.at_ms - a.at_ms)
		.slice(0, limit);
}

// --- Banners ---

const num0 = (v: unknown) => num(v);

/** How old, in show time, an event may be and still get a banner: a replay seek or a late join
 *  shows the state, not a burst of old news. */
export const FRESH_MS = 4000;

/** Fine Print's full-width moments among `events` newer than `afterId` (and, given `now`, no
 *  older than `FRESH_MS`). A crowd line going live or blanked is not one: lines go live every few
 *  seconds, so they get a notice in the crowd's column (`crowdNotice`) instead of covering the
 *  prompts. Crowd line text never appears: the events carry none. */
export function fpMoments(events: DocEvent[], afterId: number, ctx: { now?: number } = {}, max = 3): Moment[] {
	const out: Moment[] = [];
	for (const e of events) {
		if (e.id <= afterId) continue;
		if (ctx.now != null && e.at_ms < ctx.now - FRESH_MS) continue;
		const d = obj(e.data);
		const id = `fp-${e.id}`;
		switch (e.kind) {
			case 'stage_started':
				out.push({ id, kind: 'stage', title: 'Fine Print', subtitle: e.text, seatId: null, ms: 2600 });
				break;
			case 'heat_started':
				out.push({ id, kind: 'stage', title: `Heat ${num0(d.heat)}${num0(d.try) > 1 ? ' restarts' : ''}`, subtitle: 'Prompts locked. The copies trade.', seatId: null, ms: 2400 });
				break;
			case 'heat_ended': {
				const w = arr(d.winner)[0] ?? d.winner;
				out.push({ id, kind: 'good', title: `Heat ${num0(d.heat)} won`, subtitle: e.text, seatId: typeof w === 'string' ? w : null, ms: 3200 });
				break;
			}
			case 'window_opened':
				out.push({ id, kind: 'level', title: `Window ${num0(d.window)}`, subtitle: 'Rewrite time. Every prompt is public.', seatId: null, ms: 2400 });
				break;
			case 'prompt_posted':
				if (d.by === 'copycat') break; // the `copycat` event that follows says it better
				// The title stays short: a team's name can run to 60 bytes, and the text names it.
				out.push({ id, kind: 'news', title: `Rewrite v${num0(d.version)}`, subtitle: e.text, seatId: str(d.seat_id) || null, ms: 2600 });
				break;
			case 'copycat':
				out.push({ id, kind: 'think', title: 'Copycat', subtitle: e.text, seatId: str(d.seat_id) || null, ms: 3000 });
				break;
			case 'picks_closed':
				out.push({ id, kind: 'info', title: 'Picks closed', subtitle: e.text, seatId: null, ms: 1800 });
				break;
			case 'picks_paid':
				out.push({ id, kind: 'good', title: 'Picks paid', subtitle: e.text, seatId: null, ms: 2400 });
				break;
			case 'turn_void':
				out.push({ id, kind: 'ruling', title: `Turn ${num0(d.turn)} void`, subtitle: e.text, seatId: null, ms: 2000 });
				break;
			case 'outage':
				out.push({ id, kind: 'eliminated', title: 'Model outage', subtitle: e.text, seatId: null, ms: 2800 });
				break;
			case 'heat_voided':
				out.push({ id, kind: 'eliminated', title: `Heat ${num0(d.heat)} voided`, subtitle: e.text, seatId: null, ms: 3000 });
				break;
			case 'rewrite_failed':
				out.push({ id, kind: 'info', title: 'Rewrite failed', subtitle: e.text, seatId: str(d.seat_id) || null, ms: 2000 });
				break;
			case 'copy_busted':
				out.push({ id, kind: 'eliminated', title: 'Copy bust', subtitle: e.text, seatId: e.seat_id, ms: 2200 });
				break;
			case 'eliminated':
				out.push({ id, kind: 'eliminated', title: 'Disqualified', subtitle: e.text, seatId: e.seat_id ?? (str(d.seat_id) || null), ms: 2800 });
				break;
			case 'ruling':
				out.push({ id, kind: 'ruling', title: 'Ruling', subtitle: e.text, seatId: e.seat_id, ms: 2600 });
				break;
			case 'stage_ended':
				out.push({ id, kind: 'winner', title: 'Winner', subtitle: e.text, seatId: str(d.winner) || null, ms: 4600 });
				break;
		}
	}
	// The winner's banner says the match is over; the last heat and its picks, which land at the
	// same moment, would only delay it.
	const won = out.find((m) => m.kind === 'winner');
	if (won) return [won];
	// A burst (a reconnect, a replay seek) keeps the last few.
	if (out.length <= max) return out;
	return out.slice(out.length - max);
}

/** How long a crowd line's notice holds its column. */
export const NOTICE_MS = 2500;

export interface CrowdNotice {
	id: number;
	kind: 'live' | 'blanked';
	line: number;
	leftMs: number;
}

/** The crowd column's notice: the newest line that went live or was blanked within the last
 *  `NOTICE_MS` of show time, a blank winning over a line going live at the same moment. Read from
 *  the events and the clock, so every viewer, a late one or a replay, sees the same. No text. */
export function crowdNotice(events: DocEvent[], now: number): CrowdNotice | null {
	let best: CrowdNotice | null = null;
	for (let i = events.length - 1; i >= 0; i--) {
		const e = events[i];
		if (e.at_ms < now - NOTICE_MS) break;
		if (e.at_ms > now || (e.kind !== 'line_live' && e.kind !== 'line_blanked')) continue;
		const n: CrowdNotice = { id: e.id, kind: e.kind === 'line_blanked' ? 'blanked' : 'live', line: num(obj(e.data).line), leftMs: e.at_ms + NOTICE_MS - now };
		if (!best || (n.kind === 'blanked' && best.kind === 'live')) best = n;
		if (best.kind === 'blanked') break;
	}
	return best;
}

// --- The consoles ---

const REFUSALS: Record<string, string> = {
	closed: 'That is closed right now.',
	over_cap: 'The prompt is over the byte cap.',
	empty: 'Write something first.',
	unchanged: 'That is the prompt already posted.',
	crowd_seat: 'The crowd seat’s prompt is its lines; post nothing for it.',
	seat_out: 'That seat is out.',
	too_many: 'No posts left in this window.',
	no_crowd_seat: 'This match has no crowd seat.',
	bad_line: 'Pick a line from 1 to 10.',
	too_long: 'The line is too long.',
	filtered: 'The line was refused: no links, no shouting in capitals, no blocked words.',
	stale_line: 'Someone overwrote that line first. Look at it again and retry.',
	line_pending: 'That line already has an overwrite waiting to go live.',
	cooldown: 'Wait a little before your next overwrite.',
	hold_limit: 'You already write as many lines as one spectator may.',
	insufficient: 'Not enough chips for that.',
	blocked: 'The organizer has blocked you.',
	picks_closed: 'Picks for this heat are closed.',
	unknown_seat: 'There is no such seat.',
	bad_stake: 'A stake is a whole number of chips, at least 1.',
	forbidden: 'You cannot do that from here.',
	no_text: 'That line is already empty.',
	unknown_spectator: 'There is no such spectator.',
	phase: 'Not in this phase.',
	void_limit: 'A heat can be voided only once.',
	bad_text: 'Write the ruling first.'
};

/** A refusal from the game in plain words. The game's message starts with the error's name. */
export function refusalWords(message: string): string {
	const m = /^\s*(?:[A-Za-z ]+:\s*)?([a-z_]+):\s*(.*)$/s.exec(message);
	if (!m) return message;
	const base = REFUSALS[m[1]];
	if (!base) return message;
	const detail = m[2].trim();
	if (m[1] === 'cooldown' || m[1] === 'line_pending') {
		const ms = /retry_in_ms (\d+)/.exec(detail)?.[1];
		if (ms) return `${base} Try again in ${Math.ceil(Number(ms) / 1000)} s.`;
	}
	if (m[1] === 'insufficient' || m[1] === 'too_long' || m[1] === 'over_cap') return `${base} ${detail.charAt(0).toUpperCase()}${detail.slice(1)}${/[.]$/.test(detail) ? '' : '.'}`;
	return base;
}

/** Why a prompt cannot be posted now, or null. */
export function postProblem(pub: FpPublic, mine: SeatMine, text: string, cap: number | null): string | null {
	if (pub.clock.phase !== 'window') return pub.clock.phase === 'over' ? 'The match is over.' : 'Prompts change only in a rewrite window.';
	if (mine.posts_left <= 0) return 'No posts left in this window.';
	if (!text.trim()) return 'Write the prompt first.';
	const used = utf8Length(text);
	if (cap != null && used > cap) return `${used.toLocaleString('en-US')} bytes: ${(used - cap).toLocaleString('en-US')} over the cap of ${cap.toLocaleString('en-US')}.`;
	if (text === (mine.next_text ?? mine.text)) return 'That is the prompt already posted.';
	return null;
}

/** Why an overwrite cannot be sent, or null. The game checks again and has the last word. */
export function overwriteProblem(pub: FpPublic, me: SpectatorMine, s: FpSettings, line: number | null, text: string, cap: number): string | null {
	if (!pub.crowd) return 'This match has no crowd seat.';
	if (me.blocked) return 'The organizer has blocked you.';
	if (pub.clock.phase === 'over') return 'The match is over.';
	if (line == null) return 'Pick a line.';
	const l = pub.crowd.lines.find((x) => x.line === line);
	if (!l) return 'Pick a line from the list.';
	if (l.pending) return 'That line has an overwrite waiting to go live.';
	if (me.pending) return 'Your last overwrite is still waiting to go live.';
	if (me.cooldown_in_ms > 0) return `Next overwrite in ${Math.ceil(me.cooldown_in_ms / 1000)} s.`;
	if (!me.held.includes(line) && me.held.length >= s.hold_max) return `You already write ${s.hold_max} lines; overwrite one of yours.`;
	if (!text.trim()) return 'Write the line first.';
	const used = utf8Length(text);
	if (used > cap) return `${used} bytes: a line holds ${cap}.`;
	if (l.next_fee > me.balance) return `It costs ${chips(l.next_fee)}; you hold ${chips(me.balance)}.`;
	return null;
}

export function pickProblem(pub: FpPublic, me: SpectatorMine, seatId: string | null, stake: number): string | null {
	if (!pub.crowd) return 'This match has no crowd seat.';
	if (me.blocked) return 'The organizer has blocked you.';
	const open = pub.clock.phase === 'opening' || pub.clock.phase === 'window' || (pub.clock.phase === 'heat' && pub.heat?.picks_open === true);
	if (!open) return pub.clock.phase === 'over' ? 'The match is over.' : 'Picks for this heat are closed; they open again with the next window.';
	if (!seatId) return 'Pick a seat.';
	if (!Number.isInteger(stake) || stake < 1) return 'A stake is a whole number of chips, at least 1.';
	if (stake > me.balance) return `You hold ${chips(me.balance)}.`;
	return null;
}

/** The heat a pick placed now is for. */
export function pickHeat(pub: FpPublic): number {
	return pub.crowd?.pool.heat ?? (pub.heat?.n ?? 1);
}

// --- Results ---

function readHeatDetail(v: unknown): HeatDetail | null {
	const h = obj(v);
	if (typeof h.heat !== 'number') return null;
	return {
		heat: h.heat,
		score: num(h.score),
		band: pair(h.band) ?? [0, 0],
		rank: num(h.rank),
		points: num(h.points),
		prompt_version: num(h.prompt_version, 1),
		prompt_digest: str(h.prompt_digest),
		copy_of: strOrNull(h.copy_of),
		copies: arr(h.copies).map((c) => {
			const x = obj(c);
			return { copy_id: str(x.copy_id), return: num(x.return), fills: num(x.fills), volume: num(x.volume), fees: num(x.fees), busted: x.busted === true };
		})
	};
}

export interface ResultRow {
	seat_id: string;
	rank: number | null;
	score: number;
	headline: string;
	eliminated: boolean;
	detail: RowDetail;
}

export interface FpResult {
	voided: boolean;
	rows: ResultRow[];
	summary: ResultSummary;
}

export function readResult(results: ModuleStageResult[]): FpResult | null {
	const r = results[results.length - 1];
	if (!r) return null;
	const s = obj(r.summary);
	const calls = obj(s.calls);
	const crowd = s.crowd == null ? null : obj(s.crowd);
	const usage: ResultSummary['usage'] = {};
	for (const [k, v] of Object.entries(obj(s.usage))) {
		const u = obj(v);
		usage[k] = { calls: num(u.calls), tokens: num(u.tokens), cost_usd: numOrNull(u.cost_usd) };
	}
	return {
		voided: r.voided,
		rows: r.rows.map((row) => {
			const d = obj(row.detail);
			return {
				seat_id: row.seat_id,
				rank: row.rank,
				score: row.score,
				headline: row.headline,
				eliminated: row.eliminated,
				detail: {
					points: num(d.points),
					versions: num(d.versions, 1),
					slippage_bps: numOrNull(d.slippage_bps),
					answers: answers(d.answers),
					heats: arr(d.heats)
						.map(readHeatDetail)
						.filter((h) => h != null),
					calls: num(d.calls),
					tokens: num(d.tokens),
					cost_usd: numOrNull(d.cost_usd)
				}
			};
		}),
		summary: {
			calls: { decide: num(calls.decide), rewrite: num(calls.rewrite) },
			heats: arr(s.heats).map((v) => {
				const h = obj(v);
				return { heat: num(h.heat), tries: num(h.tries, 1), winner: strs(h.winner), fair_start: num(h.fair_start), fair_end: num(h.fair_end), regimes: strs(h.regimes), pool: num(h.pool), paid: num(h.paid) };
			}),
			copycat: arr(s.copycat).map((v) => {
				const c = obj(v);
				return {
					heat: num(c.heat),
					copier: str(c.copier),
					leader: str(c.leader),
					leader_score: numOrNull(c.leader_score),
					copier_score: numOrNull(c.copier_score),
					leader_slippage_bps: numOrNull(c.leader_slippage_bps),
					field_slippage_bps: numOrNull(c.field_slippage_bps)
				};
			}),
			crowd: crowd
				? {
						spectators: num(crowd.spectators),
						overwrites: num(crowd.overwrites),
						fees: num(crowd.fees),
						pot: num(crowd.pot),
						pot_paid: num(crowd.pot_paid),
						picks_staked: num(crowd.picks_staked),
						picks_paid: num(crowd.picks_paid),
						blanked: num(crowd.blanked),
						blocked: num(crowd.blocked)
					}
				: null,
			usage
		}
	};
}

/** "2nd, 1st, 1st" from a row's heats. */
export function heatPlaces(d: RowDetail, heats: number): string[] {
	const out: string[] = [];
	for (let h = 1; h <= heats; h++) {
		const x = d.heats.find((y) => y.heat === h);
		out.push(x ? ordinal(x.rank) : '–');
	}
	return out;
}

/** The regime words as people say them. */
export function regimeWord(r: string): string {
	return r === 'up' ? 'up' : r === 'down' ? 'down' : r === 'range' ? 'range' : r === 'shock' ? 'shock' : r;
}
