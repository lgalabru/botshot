// A replay as a feed source: the engine and clock of replay.ts driven by animation frames, with
// the position, play state and speed as Svelte state for the controls.

import type { FeedStatus } from '../feed/client.ts';
import type { FeedSource } from '../feed/feed.svelte.ts';
import { emptyFeedState, type FeedState } from '../feed/reducer.ts';
import { ReplayClock, ReplayEngine, type ReplayFile } from './replay.ts';

export class ReplayFeed implements FeedSource {
	data: FeedState = $state.raw(emptyFeedState());
	readonly status: FeedStatus = 'live';
	readonly problem: string | null = null;
	position = $state(0);
	playing = $state(false);
	speed = $state(1);
	readonly duration: number;
	private engine: ReplayEngine;
	private clock: ReplayClock;
	private frame = 0;

	constructor(file: ReplayFile, options: { t?: number; speed?: number; autoplay?: boolean } = {}) {
		this.engine = new ReplayEngine(file);
		this.duration = this.engine.duration;
		this.clock = new ReplayClock(this.duration);
		this.speed = options.speed ?? 1;
		this.clock.setSpeed(this.speed);
		this.seek(options.t ?? 0);
		if (options.autoplay) this.play();
	}

	private sync(): void {
		const t = this.clock.current();
		if (this.engine.advanceTo(t)) this.data = this.engine.state;
		this.position = t;
	}

	private loop = () => {
		this.sync();
		if (this.position >= this.duration) {
			this.pause();
			return;
		}
		this.frame = requestAnimationFrame(this.loop);
	};

	play(): void {
		if (this.playing) return;
		if (this.position >= this.duration) this.seek(0);
		this.clock.play();
		this.playing = true;
		cancelAnimationFrame(this.frame);
		this.frame = requestAnimationFrame(this.loop);
	}

	pause(): void {
		this.clock.pause();
		this.playing = false;
		cancelAnimationFrame(this.frame);
		this.sync();
	}

	toggle(): void {
		if (this.playing) this.pause();
		else this.play();
	}

	setSpeed(speed: number): void {
		this.clock.setSpeed(speed);
		this.speed = speed;
	}

	seek(t: number): void {
		this.clock.seek(t);
		this.engine.seek(this.clock.current());
		this.data = this.engine.state;
		this.position = this.clock.current();
	}

	skip(ms: number): void {
		this.seek(this.clock.current() + ms);
	}

	reconnect(): void {}

	destroy(): void {
		cancelAnimationFrame(this.frame);
	}
}
