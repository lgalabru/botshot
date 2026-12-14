<script lang="ts">
	// The radio: each order's note as a line from its desk, tagged house or live, newest at the
	// top, with the orders it carried underneath.
	import { prefersReducedMotion } from 'svelte/motion';
	import { fly } from 'svelte/transition';
	import { showClock } from '../../show/format.ts';
	import type { RadioRow } from './view.ts';
	import { deskColor } from './view.ts';

	let { rows, max = 12 }: { rows: RadioRow[]; max?: number } = $props();

	const shown = $derived(rows.slice(-max).reverse());
</script>

<section class="radio" aria-label="The radio">
	<h3>Radio <span class="sub">each desk's line with its orders</span></h3>
	<ul aria-live="polite">
		{#each shown as r (r.key)}
			<li style:--c={deskColor(r.desk)} in:fly={{ y: -14, duration: prefersReducedMotion.current ? 0 : 300 }}>
				<div class="meta">
					<span class="letter">{r.desk}</span>
					<span class="name">{r.name}</span>
					<span class={['by', r.by]}>{r.by === 'console' ? 'LIVE' : 'house'}</span>
					<span class="at num">{showClock(r.at_ms)}</span>
				</div>
				{#if r.text}<p class="text">“{r.text}”</p>{/if}
				{#if r.orders.length}<p class="orders">{r.orders.join(' · ')}</p>{/if}
			</li>
		{:else}
			<li class="empty">Quiet on the radio.</li>
		{/each}
	</ul>
</section>

<style>
	.radio {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.25rem;
		padding: 0.4rem 0.5rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-height: 0;
		min-width: 0;
		overflow: hidden;
	}
	h3 {
		margin: 0;
		font-size: 0.7rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.sub {
		margin-left: 0.3rem;
		font-size: 0.64rem;
		font-weight: 600;
		letter-spacing: 0;
		text-transform: none;
		color: var(--text-3);
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		align-content: start;
		gap: 0.3rem;
		min-height: 0;
		overflow: hidden;
		/* Older lines fade out at the foot instead of being cut. */
		mask-image: linear-gradient(to bottom, #000 82%, transparent);
	}
	li {
		padding: 0.2rem 0.4rem 0.25rem;
		border-radius: 6px;
		border-left: 3px solid var(--c);
		background: color-mix(in srgb, var(--c) 7%, transparent);
		min-width: 0;
	}
	.meta {
		display: flex;
		align-items: center;
		gap: 0.3rem;
		min-width: 0;
	}
	.letter {
		display: grid;
		place-items: center;
		width: 1rem;
		height: 1rem;
		border-radius: 4px;
		background: var(--c);
		color: #0b0e13;
		font-size: 0.62rem;
		font-weight: 900;
		flex: none;
	}
	.name {
		font-size: 0.72rem;
		font-weight: 800;
		color: var(--c);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
	}
	.by {
		flex: none;
		font-size: 0.55rem;
		font-weight: 900;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		padding: 0 0.25rem;
		border-radius: 3px;
		color: var(--text-3);
		border: 1px solid var(--stage-line);
	}
	.by.console {
		color: #fff;
		background: var(--down);
		border-color: var(--down);
	}
	.at {
		margin-left: auto;
		flex: none;
		font-size: 0.62rem;
		color: var(--text-3);
	}
	.text {
		margin: 0.1rem 0 0;
		font-size: 0.82rem;
		line-height: 1.25;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
	.orders {
		margin: 0.05rem 0 0;
		font-size: 0.64rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.empty {
		border: none;
		background: none;
		font-size: 0.72rem;
		color: var(--text-3);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
</style>
