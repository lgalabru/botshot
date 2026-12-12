// Pure helpers the live view and results screens share.

import type { ArenaLive, Entry, LiveEvent, MatchView, PromptEntry, SeatId } from '../api/types.ts';
import { diffLines, hasChanges, type DiffLine } from '../diff.ts';

export const SERIES_SLOTS = 8;

/** Dash patterns that tell a seat's runs apart on one chart; colour tells seats apart. */
export const RUN_DASH: (number[] | undefined)[] = [undefined, [7, 4], [2, 3], [9, 3, 2, 3]];

export function runDash(run: number): number[] | undefined {
	return RUN_DASH[(run - 1) % RUN_DASH.length];
}

export function seatName(match: Pick<MatchView, 'seats'> | null, seatId: SeatId | null | undefined): string {
	if (!seatId) return '—';
	return match?.seats.find((s) => s.id === seatId)?.name ?? 'Unknown seat';
}

/** Gives each chosen seat a colour slot and keeps it while the seat stays chosen, so choosing or
 *  dropping another seat never repaints the ones already on the chart. */
export function assignSlots(previous: Map<SeatId, number>, chosen: SeatId[]): Map<SeatId, number> {
	const next = new Map<SeatId, number>();
	for (const id of chosen) if (previous.has(id)) next.set(id, previous.get(id)!);
	const used = new Set(next.values());
	for (const id of chosen) {
		if (next.has(id)) continue;
		let slot = 0;
		while (used.has(slot) && slot < SERIES_SLOTS) slot++;
		if (slot >= SERIES_SLOTS) continue; // no ninth colour: the caller caps the selection
		next.set(id, slot);
		used.add(slot);
	}
	return next;
}

export function slotColor(slot: number): string {
	return `var(--series-${(slot % SERIES_SLOTS) + 1})`;
}

export function last<T>(values: T[]): T | undefined {
	return values.length ? values[values.length - 1] : undefined;
}

/** An arena's newest figures. */
export interface ArenaNow {
	step: number | undefined;
	mark: number | undefined;
	equity: number | undefined;
	position: number;
	/** Null when the arena has no margin or no step yet. */
	marginRatio: number | null;
}

/** The newest figures of every arena, keyed by arena id. The feed grows the series arrays in place,
 *  so screens rebuild this when the feed's version changes instead of reading the arrays directly. */
export function latestFigures(arenas: ArenaLive[]): Map<string, ArenaNow> {
	const out = new Map<string, ArenaNow>();
	for (const a of arenas) {
		out.set(a.id, {
			step: last(a.series.step),
			mark: last(a.series.mark),
			equity: last(a.series.equity),
			position: last(a.series.position) ?? 0,
			marginRatio: last(a.series.margin_ratio) ?? null
		});
	}
	return out;
}

export function groupArenas(arenas: ArenaLive[]): Map<string, ArenaLive[]> {
	const groups = new Map<string, ArenaLive[]>();
	for (const arena of arenas) {
		const list = groups.get(arena.group);
		if (list) list.push(arena);
		else groups.set(arena.group, [arena]);
	}
	return groups;
}

/** The newest decision, refusal or timeout per arena. */
export function latestDecisions(events: LiveEvent[]): Map<string, LiveEvent> {
	const out = new Map<string, LiveEvent>();
	for (const event of events) {
		if (!event.arena_id) continue;
		if (event.kind === 'decision' || event.kind === 'rejected' || event.kind === 'late') out.set(event.arena_id, event);
	}
	return out;
}

export type MarginLevel = 'safe' | 'tight' | 'danger' | 'out' | 'none';

/** How close a margin ratio is to liquidation (1.0), in a word and a level. */
export function marginState(ratio: number | null | undefined, knockedOut = false): { level: MarginLevel; label: string } {
	if (knockedOut) return { level: 'out', label: 'Knocked out' };
	if (ratio == null || !Number.isFinite(ratio)) return { level: 'none', label: 'No margin' };
	if (ratio >= 1) return { level: 'out', label: 'Liquidation' };
	if (ratio >= 0.8) return { level: 'danger', label: 'Danger' };
	if (ratio >= 0.55) return { level: 'tight', label: 'Tight' };
	return { level: 'safe', label: 'Safe' };
}

/** Seconds left in a segment from its step count and step length. */
export function secondsLeft(step: number, steps: number, stepMs: number): number {
	return Math.max(0, ((steps - step) * stepMs) / 1000);
}

function isPrompt(entry: Entry): entry is PromptEntry {
	return entry.kind === 'prompt';
}

/** Each seat's prompt in force for `stage`: its own for that stage, or the latest before. */
export function promptsFor(entries: Entry[], stage: number): Map<SeatId, PromptEntry> {
	const out = new Map<SeatId, PromptEntry>();
	const prompts = entries.filter(isPrompt).filter((e) => e.stage <= stage);
	prompts.sort((a, b) => a.stage - b.stage || a.submitted_at.localeCompare(b.submitted_at));
	for (const entry of prompts) out.set(entry.seat_id, entry);
	return out;
}

export interface PromptChange {
	seatId: SeatId;
	before: PromptEntry | null;
	after: PromptEntry;
	lines: DiffLine[];
	changed: boolean;
}

/** What each seat changed between the previous stage's prompt and the one for `stage`. */
export function promptChanges(entries: Entry[], stage: number): PromptChange[] {
	if (stage <= 0) return [];
	const before = promptsFor(entries, stage - 1);
	const after = promptsFor(entries, stage);
	const out: PromptChange[] = [];
	for (const [seatId, entry] of after) {
		const previous = before.get(seatId) ?? null;
		const lines = diffLines(previous?.text ?? '', entry.text);
		out.push({ seatId, before: previous, after: entry, lines, changed: hasChanges(lines) });
	}
	return out;
}

/** Turn progress from the live state: the turn in progress and how far through it. */
export function turnProgress(step: number, steps: number, turn: number | null, turns: number | null): number {
	if (!turn || !turns || steps <= 0) return 0;
	const perTurn = steps / turns;
	return Math.min(1, Math.max(0, (step - (turn - 1) * perTurn) / perTurn));
}
