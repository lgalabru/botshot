<script lang="ts">
	// Full-width moments: STAGE START, ELIMINATED, WINNER. Moments pushed while one is showing
	// wait their turn (banner-queue.ts). Place it over the stage; it covers nothing it does not
	// need and lets clicks through. Call `push` with moments from moments.ts.
	import { onDestroy } from 'svelte';
	import { prefersReducedMotion } from 'svelte/motion';
	import { MomentQueue } from './banner-queue.ts';
	import type { Moment } from './moments.ts';
	import SeatAvatar from './SeatAvatar.svelte';
	import { seatColor } from './seats.ts';

	let { onshow }: { /** Told when a moment goes up: a winner can fire confetti. */ onshow?: (m: Moment) => void } = $props();

	const queue = new MomentQueue();
	let current = $state<Moment | null>(null);
	let timer: ReturnType<typeof setTimeout> | null = null;

	function show() {
		if (current) return;
		const next = queue.advance();
		if (!next) return;
		current = next;
		onshow?.(next);
		timer = setTimeout(() => {
			timer = null;
			current = null;
			queue.current = null;
			// A short gap between moments, so two read as two.
			setTimeout(show, 250);
		}, next.ms);
	}

	export function push(moment: Moment): void {
		if (queue.push(moment)) show();
	}

	/** Drops everything waiting and what is showing (a replay seek). */
	export function clear(): void {
		queue.clear();
		if (timer) clearTimeout(timer);
		timer = null;
		current = null;
	}

	onDestroy(() => {
		if (timer) clearTimeout(timer);
	});
</script>

<div class="host" aria-live="assertive" aria-atomic="true">
	{#if current}
		{#key current.id}
			<div class={['banner', current.kind, { still: prefersReducedMotion.current }]} style:--c={seatColor(current.seatId)} style:--ms="{current.ms}ms">
				<div class="band">
					{#if current.seatId}<SeatAvatar seatId={current.seatId} size={56} out={current.kind === 'eliminated'} />{/if}
					<div class="words">
						<div class="title">{current.title}</div>
						{#if current.subtitle}<div class="subtitle">{current.subtitle}</div>{/if}
					</div>
				</div>
			</div>
		{/key}
	{/if}
</div>

<style>
	.host {
		position: absolute;
		inset: 0;
		pointer-events: none;
		display: grid;
		place-items: center;
		z-index: 20;
		overflow: hidden;
	}
	.banner {
		width: 100%;
		display: grid;
		place-items: center;
		animation: hold var(--ms) linear forwards;
	}
	.band {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 1.1rem;
		width: 100%;
		padding: 1rem 2rem;
		background: linear-gradient(90deg, transparent, var(--band) 18%, var(--band) 82%, transparent);
		border-block: 2px solid var(--edge);
		box-shadow: 0 20px 60px rgba(0, 0, 0, 0.45);
		backdrop-filter: blur(4px);
		animation: sweep 0.5s cubic-bezier(0.2, 0.9, 0.2, 1) both;
	}
	.stage {
		--band: color-mix(in srgb, var(--accent) 88%, #000);
		--edge: var(--accent);
		--ink: var(--accent-ink);
	}
	.eliminated {
		/* Nearly opaque: what is behind the band must not read through the words. */
		--band: color-mix(in srgb, #3a0d10 95%, transparent);
		--edge: var(--bad);
		--ink: #fff;
	}
	.winner {
		--band: color-mix(in srgb, var(--gold) 92%, #000);
		--edge: #fff3c4;
		--ink: var(--gold-ink);
	}
	.level {
		--band: color-mix(in srgb, #ff6a3d 88%, #000);
		--edge: #ffd0a8;
		--ink: #fff;
	}
	.think {
		--band: color-mix(in srgb, #7c4dff 80%, #000);
		--edge: #cdb8ff;
		--ink: #fff;
	}
	.good {
		--band: color-mix(in srgb, var(--up) 70%, #000);
		--edge: var(--up);
		--ink: #fff;
	}
	.alert {
		--band: color-mix(in srgb, #f2b43c 90%, #000);
		--edge: #ffe2a3;
		--ink: #1a1200;
	}
	/* A loss that does not end the seat's game: red like an elimination, the avatar in colour. */
	.hit {
		--band: color-mix(in srgb, #5c1016 94%, transparent);
		--edge: var(--bad);
		--ink: #fff;
	}
	.hit .title {
		color: #ff9a92;
	}
	.news {
		--band: color-mix(in srgb, var(--surface-3) 95%, transparent);
		--edge: var(--info);
		--ink: var(--text);
	}
	.ruling,
	.info {
		--band: color-mix(in srgb, var(--surface-3) 95%, transparent);
		--edge: var(--warn);
		--ink: var(--text);
	}
	.words {
		color: var(--ink);
		text-align: left;
		min-width: 0;
	}
	.title {
		font-family: var(--display);
		font-weight: 900;
		font-size: clamp(1.6rem, 4.2vw, 3.2rem);
		line-height: 1;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		animation: punch 0.6s 0.1s cubic-bezier(0.2, 0.9, 0.3, 1.4) both;
	}
	.subtitle {
		margin-top: 0.3rem;
		font-weight: 650;
		font-size: clamp(0.95rem, 1.6vw, 1.3rem);
		opacity: 0.92;
		max-width: 56rem;
		/* Two lines at most: a long seat name must not cut the sentence short. */
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
	.eliminated .title {
		color: #ff8f88;
		text-shadow: 0 0 18px rgba(255, 80, 70, 0.5);
	}
	@keyframes sweep {
		from {
			transform: translateX(-30%) skewX(-12deg);
			opacity: 0;
		}
		to {
			transform: none;
			opacity: 1;
		}
	}
	@keyframes punch {
		from {
			transform: scale(1.6);
			opacity: 0;
			letter-spacing: 0.3em;
		}
		to {
			transform: none;
			opacity: 1;
		}
	}
	@keyframes hold {
		0%,
		88% {
			opacity: 1;
		}
		100% {
			opacity: 0;
		}
	}
	.still .band,
	.still .title {
		animation: none;
	}
</style>
