// The replay player's engine (docs/platform.md, section 8): a recorded feed, fed through the
// same reducer as the live feed on a virtual clock. Seeking is "reset and fast-forward", started
// from the last snapshot at or before the target, since a snapshot replaces everything held.
// Framework-free so it is tested without a browser; replay.svelte.ts wraps it in state.

import type { FeedMessage, ReplayHeader, ReplayLine } from '../api/types.ts';
import { applyFeedMessage, emptyFeedState, type FeedState } from '../feed/reducer.ts';
import { markerKind, type MomentKind } from '../show/moments.ts';

export interface ReplayFile {
	header: ReplayHeader;
	frames: ReplayLine[];
	/** Show-time length: the header's, or the last frame's when that is later. */
	duration: number;
}

/** Reads the NDJSON file. Blank and unreadable lines after the header are skipped; frames are
 *  sorted by time in case a writer flushed out of order. */
export function parseReplay(text: string): ReplayFile {
	const lines = text.split('\n').filter((l) => l.trim());
	if (!lines.length) throw new Error('The replay is empty.');
	let header: ReplayHeader;
	try {
		header = JSON.parse(lines[0]);
	} catch {
		throw new Error('The replay’s first line is not readable.');
	}
	if (!header || typeof header.match_id !== 'string') throw new Error('The replay has no header.');
	const frames: ReplayLine[] = [];
	for (const line of lines.slice(1)) {
		try {
			const parsed = JSON.parse(line) as ReplayLine;
			if (typeof parsed?.t === 'number' && parsed.msg && typeof parsed.msg.type === 'string') frames.push(parsed);
		} catch {
			// One damaged line does not spoil the rest.
		}
	}
	frames.sort((a, b) => a.t - b.t);
	const duration = Math.max(header.duration_ms ?? 0, frames.at(-1)?.t ?? 0);
	return { header, frames, duration };
}

export interface Marker {
	t: number;
	kind: MomentKind;
	label: string;
}

/** Notable moments for the scrubber: stage starts and ends, eliminations, knockouts, winners. */
export function replayMarkers(file: ReplayFile): Marker[] {
	const out: Marker[] = [];
	const seen = new Set<string>();
	const add = (t: number, kind: string, text: string, key: string) => {
		const k = markerKind(kind);
		if (!k || seen.has(key)) return;
		seen.add(key);
		out.push({ t, kind: k, label: text });
	};
	for (const { t, msg } of file.frames) {
		if (msg.type === 'event') add(t, msg.event.kind, msg.event.text, `e${msg.event.id}`);
		else if (msg.type === 'doc') for (const e of msg.events ?? []) add(t, e.kind, e.text, `d${msg.stage}:${e.id}`);
	}
	return out;
}

/** Copies a snapshot before it is applied: the reducer appends arena ticks to the snapshot's
 *  arrays in place, and a seek applies the same snapshot again. */
function fresh(msg: FeedMessage): FeedMessage {
	return msg.type === 'snapshot' ? structuredClone(msg) : msg;
}

export class ReplayEngine {
	state: FeedState = emptyFeedState();
	/** Show time reached, in ms. */
	position = 0;
	/** The next frame to apply. */
	private index = 0;
	readonly snapshots: number[];

	constructor(readonly file: ReplayFile) {
		this.snapshots = file.frames.flatMap((f, i) => (f.msg.type === 'snapshot' ? [i] : []));
	}

	get duration(): number {
		return this.file.duration;
	}

	/** Moves to `t`: forward by applying frames, backward by seeking. Returns whether the state
	 *  changed. */
	advanceTo(t: number): boolean {
		const target = Math.max(0, Math.min(this.duration, t));
		if (target < this.position) return this.seek(target);
		this.position = target;
		return this.applyThrough(target);
	}

	/** Resets and fast-forwards to `t`. */
	seek(t: number): boolean {
		const target = Math.max(0, Math.min(this.duration, t));
		const frames = this.file.frames;
		// The last snapshot at or before the target; from the start when there is none.
		let start = 0;
		for (const i of this.snapshots) {
			if (frames[i].t <= target) start = i;
			else break;
		}
		this.state = { ...emptyFeedState(), version: this.state.version + 1, epoch: this.state.epoch + 1 };
		this.index = start;
		this.position = target;
		this.applyThrough(target);
		return true;
	}

	private applyThrough(target: number): boolean {
		const frames = this.file.frames;
		let changed = false;
		while (this.index < frames.length && frames[this.index].t <= target) {
			const { state, outcome } = applyFeedMessage(this.state, fresh(frames[this.index].msg), { trustOrder: true });
			// A message that does not fit (a tick before its snapshot) is skipped, not fatal.
			if (outcome.kind === 'applied') {
				this.state = state;
				changed = true;
			}
			this.index += 1;
		}
		return changed;
	}

	get ended(): boolean {
		return this.position >= this.duration;
	}
}

export const SPEEDS = [1, 2, 4, 8, 16] as const;

/** The virtual clock: show time advances at `speed` while playing. `now` is injectable. */
export class ReplayClock {
	private base = 0;
	private startedAt = 0;
	playing = false;
	speed = 1;

	constructor(
		readonly duration: number,
		private readonly now: () => number = () => performance.now()
	) {}

	current(): number {
		const t = this.playing ? this.base + (this.now() - this.startedAt) * this.speed : this.base;
		return Math.max(0, Math.min(this.duration, t));
	}

	play(): void {
		if (this.playing) return;
		// Playing from the end starts again.
		if (this.base >= this.duration) this.base = 0;
		this.startedAt = this.now();
		this.playing = true;
	}

	pause(): void {
		this.base = this.current();
		this.playing = false;
	}

	setSpeed(speed: number): void {
		this.base = this.current();
		this.startedAt = this.now();
		this.speed = speed;
	}

	seek(t: number): void {
		this.base = Math.max(0, Math.min(this.duration, t));
		this.startedAt = this.now();
	}
}

/** Reads `?replay=1&t=<seconds>&speed=<n>&autoplay=1&tier=admin`. */
export function replayParams(params: Pick<URLSearchParams, 'get'>): { replay: boolean; t: number; speed: number; autoplay: boolean; admin: boolean } {
	const t = Number(params.get('t'));
	const speed = Number(params.get('speed'));
	return {
		replay: params.get('replay') === '1' || params.get('replay') === 'true',
		t: Number.isFinite(t) && t > 0 ? t * 1000 : 0,
		speed: (SPEEDS as readonly number[]).includes(speed) ? speed : 1,
		autoplay: params.get('autoplay') === '1' || params.get('autoplay') === 'true',
		admin: params.get('tier') === 'admin'
	};
}
