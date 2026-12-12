// The queue behind `Banner`: moments wait their turn so two never overlap, a moment already
// shown is never shown again, and a long backlog drops its oldest ordinary moments first
// (a winner is never dropped).

import type { Moment } from './moments.ts';

export const MAX_WAITING = 4;

export class MomentQueue {
	private waiting: Moment[] = [];
	private seen = new Set<string>();
	current: Moment | null = null;

	/** Adds a moment. Returns false when it was a repeat. */
	push(moment: Moment): boolean {
		if (this.seen.has(moment.id)) return false;
		this.seen.add(moment.id);
		this.waiting.push(moment);
		while (this.waiting.length > MAX_WAITING) {
			const drop = this.waiting.findIndex((m) => m.kind !== 'winner');
			this.waiting.splice(drop === -1 ? 0 : drop, 1);
		}
		return true;
	}

	/** Moves to the next moment, if nothing is showing. Returns what is showing now. */
	advance(): Moment | null {
		if (!this.current) this.current = this.waiting.shift() ?? null;
		return this.current;
	}

	/** Ends the moment on screen and shows the next one. */
	done(): Moment | null {
		this.current = null;
		return this.advance();
	}

	get length(): number {
		return this.waiting.length;
	}

	clear(): void {
		this.waiting = [];
		this.current = null;
	}
}
