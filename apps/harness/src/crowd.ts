// The simulated crowd. Each spectator holds its own feed connection that keeps no history, so a
// few hundred stay cheap. In a game with a crowd (GameInfo.crowd) each joins the crowd and acts on
// a jittered timer through POST /act; in a game without one they only watch.

import type { Api } from './api.ts';
import { ApiFailure } from './api.ts';
import { Feed } from './feed.ts';
import type { Log } from './log.ts';
import type { Rng } from './rng.ts';
import type { CrowdBehaviour } from './scenario.ts';

const NAMES = ['Ada', 'Bo', 'Cy', 'Dee', 'Eli', 'Fay', 'Gus', 'Hal', 'Ivy', 'Jo', 'Kai', 'Lux', 'Mo', 'Nia', 'Oz', 'Pip', 'Quin', 'Rae', 'Sol', 'Tam', 'Uma', 'Vic', 'Wren', 'Xan', 'Yul', 'Zed'];

/** The name the crowd gives its spectator at `index`, so a scenario can give spectators roles. */
export function crowdName(index: number): string {
	return `${NAMES[index % NAMES.length]}${index >= NAMES.length ? Math.floor(index / NAMES.length) + 1 : ''}`;
}

export interface CrowdStats {
	size: number;
	joined: number;
	join_failures: number;
	actions_sent: number;
	actions_ok: number;
	/** Refused actions by error code: a game refusing a bad stake is expected, a 500 is not. */
	actions_refused: Record<string, number>;
	feeds: number;
	/** The slowest answer to one action, and the 95th percentile, in milliseconds. */
	slowest_action_ms: number;
	p95_action_ms: number | null;
	/** How long the server took to answer each action, from sending it to the reply. */
	latency_ms: { count: number; p50: number; p99: number; max: number } | null;
}

interface Member {
	name: string;
	spectatorId: string;
	token: string | null;
	feed: Feed;
	rng: Rng;
	timer: ReturnType<typeof setTimeout> | null;
}

export class Crowd {
	readonly members: Member[] = [];
	readonly stats: CrowdStats;
	private stopped = false;
	private latencies: number[] = [];

	constructor(
		readonly api: Api,
		readonly matchId: string,
		readonly size: number,
		readonly acts: boolean,
		readonly behaviour: CrowdBehaviour | undefined,
		readonly rng: Rng,
		readonly log: Log
	) {
		this.stats = { size, joined: 0, join_failures: 0, actions_sent: 0, actions_ok: 0, actions_refused: {}, feeds: 0, slowest_action_ms: 0, p95_action_ms: null, latency_ms: null };
	}

	async start(): Promise<void> {
		// Join in small batches so a big crowd does not open hundreds of sockets in one tick.
		for (let i = 0; i < this.size; i += 25) {
			const batch = [];
			for (let j = i; j < Math.min(this.size, i + 25); j++) batch.push(this.add(j));
			await Promise.all(batch);
		}
		this.log.line(`crowd: ${this.stats.joined} of ${this.size} ${this.acts ? 'joined the crowd' : 'watching'}`);
	}

	private async add(index: number): Promise<void> {
		const name = crowdName(index);
		let token: string | null = null;
		let spectatorId = `watcher-${index}`;
		if (this.acts) {
			try {
				const joined = await this.api.joinCrowd(this.matchId, name);
				token = joined.token;
				spectatorId = joined.spectator_id;
			} catch (error) {
				this.stats.join_failures++;
				if (this.stats.join_failures <= 3) this.log.warn(`crowd join failed: ${(error as Error).message}`);
				return;
			}
		}
		const watch = this.behaviour?.watch;
		const feed = new Feed(this.api.base, this.matchId, {
			token,
			label: `crowd:${name}`,
			onMessage: watch ? (msg, f) => watch({ spectator_id: spectatorId, name, msg, doc: f.doc }) : undefined
		});
		try {
			await feed.whenReady();
		} catch (error) {
			this.stats.join_failures++;
			this.log.warn(`crowd feed failed: ${(error as Error).message}`);
			return;
		}
		this.stats.joined++;
		this.stats.feeds++;
		const member: Member = { name, spectatorId, token, feed, rng: this.rng.fork(`spectator:${index}`), timer: null };
		this.members.push(member);
		if (this.acts && this.behaviour) this.schedule(member);
	}

	private schedule(m: Member): void {
		if (this.stopped || !this.behaviour) return;
		const every = this.behaviour.everyMs;
		const delay = every * (0.5 + m.rng.next());
		m.timer = setTimeout(() => {
			this.turn(m).finally(() => this.schedule(m));
		}, delay);
	}

	private async turn(m: Member): Promise<void> {
		const phase = m.feed.match?.phase;
		if (phase !== 'running' || !this.behaviour || !m.token) return;
		const actions = this.behaviour.act({
			spectator_id: m.spectatorId,
			name: m.name,
			match: m.feed.match,
			doc: m.feed.doc,
			mine: m.feed.doc?.mine ?? null,
			rng: m.rng
		});
		for (const action of actions) {
			this.stats.actions_sent++;
			const sent = performance.now();
			try {
				const answer = await this.api.act(this.matchId, m.token, action);
				this.took(performance.now() - sent);
				this.stats.actions_ok++;
				this.behaviour.settled?.({ spectator_id: m.spectatorId, name: m.name, action, ok: true, result: answer.result, error: null });
			} catch (error) {
				this.took(performance.now() - sent);
				const code = error instanceof ApiFailure ? error.code : 'network';
				this.stats.actions_refused[code] = (this.stats.actions_refused[code] ?? 0) + 1;
				const message = error instanceof Error ? error.message : String(error);
				this.behaviour.settled?.({ spectator_id: m.spectatorId, name: m.name, action, ok: false, result: null, error: message });
			}
		}
	}

	private took(ms: number): void {
		this.latencies.push(ms);
		this.stats.slowest_action_ms = Math.max(this.stats.slowest_action_ms, Math.round(ms));
	}

	feeds(): Feed[] {
		return this.members.map((m) => m.feed);
	}

	stop(): void {
		this.stopped = true;
		if (this.latencies.length) {
			const sorted = [...this.latencies].sort((a, b) => a - b);
			this.stats.p95_action_ms = Math.round(sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * 0.95))]!);
		}
		this.stats.latency_ms = latencySummary(this.latencies);
		for (const m of this.members) {
			if (m.timer) clearTimeout(m.timer);
			m.feed.close();
		}
	}
}

/** Count, median, 99th percentile and maximum, in whole milliseconds. */
export function latencySummary(values: number[]): CrowdStats['latency_ms'] {
	if (values.length === 0) return null;
	const sorted = [...values].sort((a, b) => a - b);
	const at = (q: number) => Math.round(sorted[Math.min(sorted.length - 1, Math.ceil(q * sorted.length) - 1)]!);
	return { count: sorted.length, p50: at(0.5), p99: at(0.99), max: Math.round(sorted.at(-1)!) };
}
