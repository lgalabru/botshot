// The feed connection: opens the socket, sends the hello, feeds every message through the
// reducer, and reconnects with backoff when the socket drops or a message is missed.
// Framework-free so it can be tested with a fake socket; `feed.svelte.ts` wraps it in state.

import type { FeedHello, FeedMessage } from '../api/types.ts';
import { applyFeedMessage, emptyFeedState, type FeedState } from './reducer.ts';

export type FeedStatus =
	| 'connecting' // first attempt, nothing received yet
	| 'live' // a snapshot has arrived and messages are flowing
	| 'reconnecting' // dropped or out of step; showing what was last held
	| 'stopped'; // given up for good (the match does not exist, or the credential was refused)

export interface MinimalSocket {
	readyState: number;
	onopen: ((ev: unknown) => void) | null;
	onmessage: ((ev: { data: unknown }) => void) | null;
	onclose: ((ev: unknown) => void) | null;
	onerror: ((ev: unknown) => void) | null;
	send(data: string): void;
	close(code?: number, reason?: string): void;
}

export interface FeedClientOptions {
	url: string;
	hello: () => FeedHello;
	onChange: (state: FeedState, status: FeedStatus, problem: string | null) => void;
	createSocket?: (url: string) => MinimalSocket;
	random?: () => number;
	setTimer?: (fn: () => void, ms: number) => unknown;
	clearTimer?: (handle: unknown) => void;
}

const BASE_DELAY_MS = 500;
const MAX_DELAY_MS = 10_000;

/** Wait before reconnect attempt `attempt` (0 for the first retry): doubling from half a second
 *  to ten, with jitter so a room full of viewers does not reconnect in step after a restart. */
export function backoffDelay(attempt: number, random: () => number = Math.random): number {
	const ceiling = Math.min(MAX_DELAY_MS, BASE_DELAY_MS * 2 ** Math.max(0, attempt));
	return Math.round(ceiling * (0.5 + random() * 0.5));
}

/** The feed URL for a match, on the same host the page came from. */
export function feedUrl(location: { protocol: string; host: string }, matchId: string): string {
	const scheme = location.protocol === 'https:' ? 'wss:' : 'ws:';
	return `${scheme}//${location.host}/api/matches/${encodeURIComponent(matchId)}/feed`;
}

const FINAL_CODES = new Set(['not_found', 'unauthorized', 'forbidden']);

export class FeedClient {
	private state: FeedState = emptyFeedState();
	private status: FeedStatus = 'connecting';
	private problem: string | null = null;
	private socket: MinimalSocket | null = null;
	private timer: unknown = null;
	private attempt = 0;
	private stopped = false;
	private readonly options: Required<FeedClientOptions>;

	constructor(options: FeedClientOptions) {
		this.options = {
			createSocket: (url) => new WebSocket(url) as unknown as MinimalSocket,
			random: Math.random,
			setTimer: (fn, ms) => setTimeout(fn, ms),
			clearTimer: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>),
			...options
		};
	}

	start(): void {
		this.stopped = false;
		this.connect();
	}

	stop(): void {
		this.stopped = true;
		if (this.timer != null) this.options.clearTimer(this.timer);
		this.timer = null;
		this.drop();
	}

	/** Drops the connection and opens a new one now, as after a gap. */
	reconnectNow(): void {
		this.attempt = 0;
		this.drop();
		this.connect();
	}

	private emit(): void {
		this.options.onChange(this.state, this.status, this.problem);
	}

	private drop(): void {
		const socket = this.socket;
		this.socket = null;
		if (socket) {
			socket.onopen = socket.onmessage = socket.onclose = socket.onerror = null;
			try {
				socket.close();
			} catch {
				// Already closed.
			}
		}
	}

	private connect(): void {
		if (this.stopped) return;
		this.timer = null;
		let socket: MinimalSocket;
		try {
			socket = this.options.createSocket(this.options.url);
		} catch {
			this.scheduleReconnect('The live feed could not be opened.');
			return;
		}
		this.socket = socket;
		socket.onopen = () => {
			socket.send(JSON.stringify(this.options.hello()));
		};
		socket.onmessage = (event) => {
			if (this.socket !== socket) return;
			let message: FeedMessage;
			try {
				message = JSON.parse(String(event.data)) as FeedMessage;
			} catch {
				this.scheduleReconnect('The live feed sent something unreadable.');
				return;
			}
			this.handle(message);
		};
		socket.onclose = () => {
			if (this.socket !== socket) return;
			this.scheduleReconnect(this.problem ?? 'Connection to the live feed dropped.');
		};
		socket.onerror = () => {
			// A close event always follows; reconnecting is decided there.
		};
	}

	private handle(message: FeedMessage): void {
		const { state, outcome } = applyFeedMessage(this.state, message);
		this.state = state;
		switch (outcome.kind) {
			case 'applied':
				this.attempt = 0;
				this.status = 'live';
				this.problem = null;
				this.emit();
				return;
			case 'gap':
			case 'resync':
				// Missed something: the held state may be wrong, so take a new snapshot at once.
				this.status = 'reconnecting';
				this.problem = 'Catching up with the live feed.';
				this.emit();
				this.drop();
				this.connect();
				return;
			case 'error':
				if (FINAL_CODES.has(outcome.code)) {
					this.status = 'stopped';
					this.problem = outcome.message;
					this.emit();
					this.stop();
				} else {
					this.problem = outcome.message;
					this.emit();
				}
				return;
		}
	}

	private scheduleReconnect(problem: string): void {
		this.drop();
		if (this.stopped) return;
		this.status = 'reconnecting';
		this.problem = problem;
		this.emit();
		const delay = backoffDelay(this.attempt, this.options.random);
		this.attempt += 1;
		this.timer = this.options.setTimer(() => this.connect(), delay);
	}
}
