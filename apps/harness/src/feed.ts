// A feed client (WS /api/matches/:id/feed). It sends the hello, checks `seq` continuity, keeps
// every message when asked (the public recorder does; crowd connections do not, so hundreds stay
// cheap) and keeps the latest match and, for module games, the live document.

import type { FeedMessage, MatchView, Json, Doc, DocMessage } from './contract.ts';
import { SeqTracker } from './seq.ts';

export interface FeedOptions {
	/** Seat, spectator or organizer token. Null watches as the public. */
	token?: string | null;
	/** A label for logs and checks: "public", "admin", "seat:Kestrel", "crowd:17". */
	label: string;
	/** Keep every message with its arrival time. */
	keep?: boolean;
	onMessage?: (msg: FeedMessage, feed: Feed) => void;
}

export interface KeptMessage {
	/** Milliseconds since the connection opened. */
	t: number;
	msg: FeedMessage;
}

export class Feed {
	readonly seq = new SeqTracker();
	readonly kept: KeptMessage[] = [];
	readonly errors: string[] = [];
	match: MatchView | null = null;
	doc: Doc | null = null;
	tier: string | null = null;
	messages = 0;
	closedByUs = false;
	closed = false;
	private ws: WebSocket | null = null;
	private openedAt = 0;
	private ready: Promise<void>;

	constructor(
		readonly base: string,
		readonly matchId: string,
		readonly options: FeedOptions
	) {
		this.ready = this.connect();
	}

	/** Resolves once the first snapshot has arrived. */
	whenReady(): Promise<void> {
		return this.ready;
	}

	private connect(): Promise<void> {
		const url = this.base.replace(/^http/, 'ws') + `/api/matches/${encodeURIComponent(this.matchId)}/feed`;
		return new Promise((resolve, reject) => {
			const ws = new WebSocket(url);
			this.ws = ws;
			this.openedAt = performance.now();
			let resolved = false;
			const timer = setTimeout(() => {
				if (!resolved) reject(new Error(`${this.options.label}: no snapshot within 10 s`));
			}, 10_000);
			ws.onopen = () => ws.send(JSON.stringify({ type: 'hello', token: this.options.token ?? null }));
			ws.onmessage = (event) => {
				let msg: FeedMessage;
				try {
					msg = JSON.parse(String(event.data));
				} catch {
					this.errors.push('a message that is not JSON');
					return;
				}
				this.handle(msg);
				if (!resolved && msg.type === 'snapshot') {
					resolved = true;
					clearTimeout(timer);
					resolve();
				}
			};
			ws.onerror = () => {
				if (!this.closedByUs) this.errors.push('socket error');
			};
			ws.onclose = (event) => {
				this.closed = true;
				if (!this.closedByUs) this.errors.push(`closed by the server (${event.code}${event.reason ? `: ${event.reason}` : ''})`);
				if (!resolved) {
					clearTimeout(timer);
					reject(new Error(`${this.options.label}: closed before the snapshot`));
				}
			};
		});
	}

	private handle(msg: FeedMessage): void {
		this.messages++;
		const t = Math.round(performance.now() - this.openedAt);
		this.seq.push('seq' in msg ? msg.seq : null, t);
		if (this.options.keep) this.kept.push({ t, msg });
		switch (msg.type) {
			case 'snapshot':
				this.tier = msg.tier;
				this.match = msg.match as MatchView;
				// A copy: later `doc` messages are applied to it, and the kept snapshot must stay as sent.
				this.doc = structuredClone(('doc' in msg ? (msg.doc as Doc | null | undefined) : null) ?? null);
				break;
			case 'match':
				this.match = msg.match as MatchView;
				break;
			case 'doc':
				this.applyDoc(msg);
				break;
			case 'error':
				this.errors.push(`error message: ${msg.code}: ${msg.message}`);
				break;
		}
		this.options.onMessage?.(msg, this);
	}

	private applyDoc(msg: DocMessage): void {
		const doc: Doc = this.doc && this.doc.stage === msg.stage
			? this.doc
			: { stage: msg.stage, clock_ms: 0, public: null, mine: null, admin: null, series: {}, events: [] };
		doc.clock_ms = msg.clock_ms;
		if (msg.public !== undefined) doc.public = msg.public;
		if (msg.mine !== undefined) doc.mine = msg.mine;
		if (msg.admin !== undefined) doc.admin = msg.admin;
		for (const [name, points] of Object.entries(msg.append ?? {})) {
			(doc.series[name] ??= []).push(...(points as Json[]));
		}
		if (msg.events?.length) {
			doc.events.push(...msg.events);
			// The same cap a snapshot has, so a long stage does not grow without bound.
			if (doc.events.length > 500) doc.events.splice(0, doc.events.length - 500);
		}
		this.doc = doc;
	}

	close(): void {
		this.closedByUs = true;
		try {
			this.ws?.close();
		} catch {
			// Already closed.
		}
	}
}
