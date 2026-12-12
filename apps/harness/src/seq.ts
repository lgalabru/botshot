// Feed messages carry `seq`, rising by one per message on a connection. A gap means the client
// missed something; the harness counts gaps instead of reconnecting, because any gap is a bug.

export interface SeqGap {
	after: number;
	got: number;
	at_ms: number;
}

export class SeqTracker {
	last: number | null = null;
	count = 0;
	readonly gaps: SeqGap[] = [];
	/** Messages whose seq went backwards or repeated. */
	readonly repeats: SeqGap[] = [];

	/** Feeds one message's seq. Messages without one (an `error`) are ignored. */
	push(seq: number | undefined | null, atMs = 0): void {
		if (typeof seq !== 'number') return;
		this.count++;
		if (this.last !== null) {
			if (seq > this.last + 1) this.gaps.push({ after: this.last, got: seq, at_ms: atMs });
			else if (seq <= this.last) this.repeats.push({ after: this.last, got: seq, at_ms: atMs });
		}
		if (this.last === null || seq > this.last) this.last = seq;
	}

	get ok(): boolean {
		return this.gaps.length === 0 && this.repeats.length === 0;
	}
}
