<script lang="ts">
	// Under the table: every stack over the hands so far, and the last hands with the true sum
	// against where the market last traded.
	import PriceChart, { type PriceLine } from '../../show/PriceChart.svelte';
	import { seatColor } from '../../show/seats.ts';
	import { chips, type HandRow } from './view.ts';

	let {
		lines,
		hands,
		floor,
		height = 96
	}: {
		lines: { seat_id: string; name: string; points: [number, number][] }[];
		hands: HandRow[];
		floor: number;
		height?: number;
	} = $props();

	const chart = $derived<PriceLine[]>(lines.map((l) => ({ label: l.name, points: l.points, color: seatColor(l.seat_id) })));
	const enough = $derived(lines.some((l) => l.points.length > 1));
</script>

<div class="strip">
	<section class="stacks" aria-label="Stacks over the hands">
		<header><h3>Stacks by hand</h3><span class="sub">bust floor now {chips(floor)}</span></header>
		{#if enough}
			<PriceChart lines={chart} {height} label="Each seat's stack after every hand" xFormat={(x) => (Number.isInteger(x) ? `H${x}` : '')} yFormat={(v) => chips(v)} />
		{:else}
			<p class="wait">Lines appear after the first settlement.</p>
		{/if}
	</section>
	<section class="hands" aria-label="Last hands">
		<header><h3>Last hands</h3><span class="sub">sum · last trade</span></header>
		<ol>
			{#each hands as h (h.hand)}
				<li>
					<span class="h num">H{h.hand}</span>
					<span class="s num">{h.sum}</span>
					<span class="l num">{h.last ?? '—'}</span>
					<span class={['m', 'num', h.miss == null ? '' : Math.abs(h.miss) <= 2 ? 'close' : 'far']}>
						{h.miss == null ? 'no trade' : h.miss === 0 ? 'exact' : `${h.miss > 0 ? '+' : '−'}${Math.abs(h.miss)}`}
					</span>
				</li>
			{:else}
				<li class="none">No hand has settled yet.</li>
			{/each}
		</ol>
	</section>
</div>

<style>
	.strip {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 15rem);
		gap: 0.6rem;
		min-height: 0;
	}
	section {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.2rem;
		min-height: 0;
		min-width: 0;
		padding: 0.4rem 0.6rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	header {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 0.6rem;
	}
	h3 {
		margin: 0;
		font-size: 0.7rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.sub {
		font-size: 0.68rem;
		color: var(--text-3);
	}
	.wait {
		margin: 0;
		align-self: center;
		color: var(--text-3);
		font-size: 0.85rem;
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		align-content: start;
		gap: 0.1rem;
		overflow: hidden;
	}
	li {
		display: grid;
		grid-template-columns: 2.4rem 2rem 2rem minmax(0, 1fr);
		gap: 0.4rem;
		font-size: 0.8rem;
		align-items: baseline;
	}
	.h {
		color: var(--text-3);
	}
	.s {
		font-weight: 850;
		color: var(--gold);
	}
	.l {
		color: var(--text-2);
	}
	.m {
		text-align: right;
		font-size: 0.72rem;
		color: var(--text-3);
	}
	.m.close {
		color: var(--up);
	}
	.m.far {
		color: #ff8a80;
	}
	.none {
		display: block;
		color: var(--text-3);
	}
	@container ts (max-width: 760px) {
		.strip {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
