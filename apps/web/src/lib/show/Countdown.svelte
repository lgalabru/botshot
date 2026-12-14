<script lang="ts">
	// A ring that drains and big digits. `ms` is the time left when it was last told; between
	// updates the ring keeps counting down on its own at `rate` (a replay's speed), so it moves
	// smoothly even though a game publishes a few times a second. The last ten seconds turn red
	// and pulse once a second.
	import { onDestroy } from 'svelte';
	import { prefersReducedMotion } from 'svelte/motion';
	import { countdownText } from './format.ts';

	let {
		ms,
		total = null,
		label = '',
		running = true,
		rate = 1,
		size = 96,
		urgentBelow = 10_000
	}: {
		/** Milliseconds left, or null when there is no deadline. */
		ms: number | null;
		/** The full span, for the ring. Null: the largest `ms` seen since it last went up. */
		total?: number | null;
		label?: string;
		/** False holds the count (a paused match). */
		running?: boolean;
		rate?: number;
		size?: number;
		urgentBelow?: number;
	} = $props();

	let left = $state(0);
	let span = $state(1);
	let base = 0;
	let baseAt = 0;
	let frame = 0;

	// Only a new value restarts the count. A prop's expression is read again whenever the objects
	// it comes from change (a game's clock object rebuilt on any match update), and without this
	// each such read put the ring back to the last published time.
	const told = $derived(ms);
	$effect(() => {
		const value = told;
		if (value == null) return;
		// A deadline that moved out is a new countdown: the ring starts full.
		if (value > base + 250 || span < value) span = Math.max(value, 1);
		base = value;
		baseAt = performance.now();
		left = value;
	});

	$effect(() => {
		const go = running && ms != null && ms > 0;
		const r = rate;
		if (!go) return;
		const loop = () => {
			left = Math.max(0, base - (performance.now() - baseAt) * r);
			if (left > 0) frame = requestAnimationFrame(loop);
		};
		frame = requestAnimationFrame(loop);
		return () => cancelAnimationFrame(frame);
	});
	onDestroy(() => cancelAnimationFrame(frame));

	const full = $derived(total ?? span);
	const fraction = $derived(ms == null ? 0 : Math.min(1, Math.max(0, left / Math.max(1, full))));
	const urgent = $derived(ms != null && left > 0 && left <= urgentBelow);
	const second = $derived(Math.ceil(left / 1000));
	const R = 44;
	const C = 2 * Math.PI * R;
</script>

<div
	class={['countdown', { urgent, idle: ms == null, held: !running }]}
	style:--size="{size}px"
	role="timer"
	aria-label={ms == null ? `${label}: no deadline` : `${label}: ${countdownText(left)} left`}
>
	<svg viewBox="0 0 100 100" aria-hidden="true">
		<circle class="track" cx="50" cy="50" r={R} />
		<circle class="ring" cx="50" cy="50" r={R} stroke-dasharray={C} stroke-dashoffset={C * (1 - fraction)} transform="rotate(-90 50 50)" />
	</svg>
	<div class="face">
		{#key urgent && !prefersReducedMotion.current ? second : 0}
			<span class="digits">{ms == null ? '–:––' : countdownText(left)}</span>
		{/key}
		{#if label}<span class="label">{running ? label : 'held'}</span>{/if}
	</div>
</div>

<style>
	.countdown {
		position: relative;
		width: var(--size);
		height: var(--size);
		flex: none;
		--ring: var(--accent);
	}
	svg {
		width: 100%;
		height: 100%;
		display: block;
	}
	.track {
		fill: color-mix(in srgb, var(--stage-bg) 70%, transparent);
		stroke: var(--stage-line);
		stroke-width: 7;
	}
	.ring {
		fill: none;
		stroke: var(--ring);
		stroke-width: 7;
		stroke-linecap: round;
		transition: stroke 0.3s;
	}
	.urgent {
		--ring: var(--live);
	}
	.held {
		--ring: var(--warn);
	}
	.face {
		position: absolute;
		inset: 0;
		display: grid;
		place-content: center;
		text-align: center;
		line-height: 1;
	}
	.digits {
		display: block;
		font-family: var(--display);
		font-weight: 800;
		font-size: calc(var(--size) * 0.235);
		font-variant-numeric: tabular-nums;
		letter-spacing: -0.02em;
	}
	.urgent .digits {
		color: var(--live);
		animation: beat 1s ease-out;
	}
	.label {
		display: block;
		margin-top: 0.2em;
		font-size: max(9px, calc(var(--size) * 0.1));
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--text-2);
		max-width: calc(var(--size) * 0.74);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.idle .digits {
		color: var(--text-3);
	}
	@keyframes beat {
		0% {
			transform: scale(1.14);
		}
		100% {
			transform: scale(1);
		}
	}
</style>
