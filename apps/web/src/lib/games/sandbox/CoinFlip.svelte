<script lang="ts">
	// The coin: face down with a "?" while calls are open, spinning while it is in the air, landing
	// on heads or tails. With reduced motion it simply shows the result.
	import { prefersReducedMotion } from 'svelte/motion';
	import type { Side } from './view.ts';

	let { coin, spinning, size = 150 }: { coin: Side | null; spinning: boolean; size?: number } = $props();
</script>

<div
	class={['coin', { spinning: spinning && !prefersReducedMotion.current, landed: coin != null }]}
	style:--size="{size}px"
	role="img"
	aria-label={coin ? `The coin landed ${coin}` : spinning ? 'The coin is in the air' : 'The coin waits'}
>
	{#key coin}
		<div class="face" class:tails={coin === 'tails'}>
			<span class="mark">{coin === 'heads' ? 'H' : coin === 'tails' ? 'T' : '?'}</span>
			<span class="word">{coin ?? (spinning ? 'in the air' : 'call it')}</span>
		</div>
	{/key}
</div>

<style>
	.coin {
		width: var(--size);
		height: var(--size);
		perspective: 800px;
		flex: none;
	}
	.face {
		width: 100%;
		height: 100%;
		border-radius: 50%;
		display: grid;
		place-content: center;
		text-align: center;
		background:
			radial-gradient(circle at 35% 30%, #fff6cf, transparent 45%),
			conic-gradient(from 20deg, #d9a420, #f7d36a, #b98710, #f4cf5d, #d9a420);
		box-shadow:
			inset 0 0 0 6px rgba(120, 80, 0, 0.35),
			inset 0 0 0 10px rgba(255, 240, 190, 0.4),
			0 18px 40px rgba(0, 0, 0, 0.45);
		color: #4a3300;
	}
	.face.tails {
		background:
			radial-gradient(circle at 35% 30%, #f4f6fa, transparent 45%),
			conic-gradient(from 20deg, #9aa3b2, #e6eaf0, #7d8696, #dfe3ea, #9aa3b2);
		color: #242a33;
		box-shadow:
			inset 0 0 0 6px rgba(40, 50, 60, 0.3),
			inset 0 0 0 10px rgba(255, 255, 255, 0.45),
			0 18px 40px rgba(0, 0, 0, 0.45);
	}
	.mark {
		font-family: var(--display);
		font-weight: 900;
		font-size: calc(var(--size) * 0.42);
		line-height: 0.9;
	}
	.word {
		font-size: calc(var(--size) * 0.085);
		font-weight: 800;
		letter-spacing: 0.16em;
		text-transform: uppercase;
	}
	.spinning .face {
		animation: spin 0.5s linear infinite;
	}
	.landed .face {
		animation: land 0.7s cubic-bezier(0.2, 1.4, 0.4, 1);
	}
	@keyframes spin {
		from {
			transform: rotateX(0deg);
		}
		to {
			transform: rotateX(360deg);
		}
	}
	@keyframes land {
		0% {
			transform: rotateX(540deg) scale(1.15);
		}
		100% {
			transform: rotateX(0) scale(1);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.landed .face {
			animation: none;
		}
	}
</style>
