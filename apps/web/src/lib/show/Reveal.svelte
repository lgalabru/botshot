<script lang="ts">
	// A face-down value that flips over when `revealed` turns true: a hidden card, a sealed coin,
	// a committed number. With reduced motion it fades instead of turning.
	import type { Snippet } from 'svelte';
	import { prefersReducedMotion } from 'svelte/motion';

	let {
		revealed,
		children,
		back = null,
		width = '4.5rem',
		height = '6rem',
		label = 'Hidden value'
	}: {
		revealed: boolean;
		/** The face: what is revealed. */
		children: Snippet;
		/** What the back shows; a pattern when absent. */
		back?: Snippet | null;
		width?: string;
		height?: string;
		label?: string;
	} = $props();
</script>

<div class={['reveal', { revealed, fade: prefersReducedMotion.current }]} style:--w={width} style:--h={height} aria-label={revealed ? undefined : `${label}, not yet revealed`} role={revealed ? undefined : 'img'}>
	<div class="card">
		<div class="side back" aria-hidden={revealed ? 'true' : undefined}>
			{#if back}{@render back()}{:else}<span class="q">?</span>{/if}
		</div>
		<div class="side face" aria-hidden={revealed ? undefined : 'true'}>
			{#if revealed}{@render children()}{/if}
		</div>
	</div>
</div>

<style>
	.reveal {
		width: var(--w);
		height: var(--h);
		perspective: 600px;
		flex: none;
	}
	.card {
		position: relative;
		width: 100%;
		height: 100%;
		transform-style: preserve-3d;
		transition: transform 0.6s cubic-bezier(0.3, 1.3, 0.5, 1);
	}
	.revealed .card {
		transform: rotateY(180deg);
	}
	.side {
		position: absolute;
		inset: 0;
		display: grid;
		place-items: center;
		border-radius: 10px;
		backface-visibility: hidden;
		border: 1px solid var(--stage-line);
		box-shadow: var(--glow);
	}
	.back {
		background:
			repeating-linear-gradient(45deg, color-mix(in srgb, var(--accent) 22%, transparent) 0 6px, transparent 6px 12px),
			var(--surface-3);
	}
	.q {
		font-family: var(--display);
		font-size: 1.8rem;
		font-weight: 900;
		color: var(--text-2);
	}
	.face {
		transform: rotateY(180deg);
		background: var(--surface);
		font-family: var(--display);
		font-weight: 900;
		font-size: 1.6rem;
	}
	.fade .card {
		transition: none;
		transform: none;
	}
	.fade .side {
		transition: opacity 0.3s;
		transform: none;
	}
	.fade .face {
		opacity: 0;
	}
	.fade.revealed .face {
		opacity: 1;
	}
	.fade.revealed .back {
		opacity: 0;
	}
</style>
