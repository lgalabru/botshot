// Reads the conventions every module game follows (docs/platform.md, section 6) out of a doc,
// defensively: a game that publishes something malformed gets a generic view, not a crash.

import type { DocBoardRow, DocClock, DocEvent, Json } from '../../api/types.ts';
import type { ChatMessage } from '../../show/ChatFeed.svelte';
import { xyPoints } from '../../show/format.ts';

const isObject = (v: unknown): v is Record<string, Json> => v != null && typeof v === 'object' && !Array.isArray(v);
const num = (v: unknown): number | null => (typeof v === 'number' && Number.isFinite(v) ? v : null);

export function readClock(pub: Json): DocClock | null {
	if (!isObject(pub) || !isObject(pub.clock)) return null;
	const c = pub.clock;
	return {
		phase: typeof c.phase === 'string' ? c.phase : '',
		label: typeof c.label === 'string' ? c.label : '',
		ends_in_ms: num(c.ends_in_ms),
		stage_ends_in_ms: num(c.stage_ends_in_ms)
	};
}

export function readBoard(pub: Json): DocBoardRow[] {
	if (!isObject(pub) || !Array.isArray(pub.board)) return [];
	const rows: DocBoardRow[] = [];
	for (const r of pub.board) {
		if (!isObject(r) || typeof r.seat_id !== 'string') continue;
		const value = num(r.value) ?? 0;
		const status = r.status === 'out' || r.status === 'winner' ? r.status : 'in';
		rows.push({
			seat_id: r.seat_id,
			rank: num(r.rank),
			value,
			label: typeof r.label === 'string' ? r.label : String(value),
			delta: num(r.delta),
			status
		});
	}
	return rows;
}

/** `chat` events as chat messages (`data: { from, text }`). */
export function chatMessages(events: DocEvent[]): ChatMessage[] {
	const out: ChatMessage[] = [];
	for (const e of events) {
		if (e.kind !== 'chat') continue;
		const d = isObject(e.data) ? e.data : {};
		out.push({
			id: e.id,
			seat_id: e.seat_id,
			from: typeof d.from === 'string' ? d.from : 'Someone',
			text: typeof d.text === 'string' ? d.text : e.text,
			at_ms: e.at_ms
		});
	}
	return out;
}

/** Parts of `public` the generic view does not draw as such, for the inspector. */
export function otherPublic(pub: Json): Record<string, Json> {
	if (!isObject(pub)) return pub == null ? {} : { value: pub };
	const { clock: _c, board: _b, ...rest } = pub;
	return rest;
}

export interface SeriesGroup {
	/** "stack" for `stack.<seat>`; the whole name otherwise. */
	name: string;
	lines: { key: string; seatId: string | null; points: [number, number][] }[];
}

/** Groups numeric `[x, y]` series for charts. Names of the form `<name>.<seat id>` are one line
 *  per seat on a shared chart. Series whose points are not `[x, y]` numbers are left out. */
export function seriesGroups(series: Record<string, Json[]>, seatIds: Set<string>): SeriesGroup[] {
	const groups = new Map<string, SeriesGroup>();
	for (const [key, raw] of Object.entries(series)) {
		const points = xyPoints(raw as unknown[]);
		if (!points.length) continue;
		const dot = key.indexOf('.');
		const tail = dot > 0 ? key.slice(dot + 1) : '';
		const perSeat = dot > 0 && seatIds.has(tail);
		const name = perSeat ? key.slice(0, dot) : key;
		let g = groups.get(name);
		if (!g) groups.set(name, (g = { name, lines: [] }));
		g.lines.push({ key, seatId: perSeat ? tail : null, points });
	}
	return [...groups.values()];
}

export const titleCase = (s: string) => s.replace(/[_.]/g, ' ').replace(/^\w/, (c) => c.toUpperCase());
