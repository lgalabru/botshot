<script lang="ts">
	// The token's price through the call: a flag at each answer, the embargo windows shaded, the
	// asker's own trades as dots inside its window, the opening price as a reference line and, at
	// the reveal, the true value and the gap to it.
	import PriceChart, { type ChartBand, type ChartDot, type ChartLevel, type ChartMarker } from '../../show/PriceChart.svelte';
	import { price } from './view.ts';

	let {
		points,
		markers,
		bands,
		dots,
		levels,
		ticker,
		span,
		gap
	}: {
		points: [number, number][];
		markers: ChartMarker[];
		bands: ChartBand[];
		dots: ChartDot[];
		levels: ChartLevel[];
		ticker: string;
		/** The call's trading span on the show clock, so the line grows across a fixed axis. */
		span: [number, number];
		/** At the reveal: the last price, the true value and its colour. */
		gap: { from: number; to: number; color: string; text: string } | null;
	} = $props();

	let boxH = $state(0);
	let boxW = $state(0);
	// On a narrow chart the trade labels would pile onto the answer flags: keep only the dots.
	const shownDots = $derived(boxW > 0 && boxW < 560 ? dots.map((d) => ({ ...d, label: undefined })) : dots);
	const lines = $derived([{ label: ticker, points, color: 'var(--accent-game, #c95fb3)', fill: true }]);
</script>

<section class="chart" aria-label="{ticker} price through the call">
	<header>
		<h3>{ticker} <span class="sub">mid through the call</span></h3>
		{#if gap}
			<span class="gaptext num" style:color={gap.color}>gap {gap.text}</span>
		{:else}
			<span class="key"><i class="band"></i>embargo window</span>
			<span class="key"><i class="dot"></i>asker's trade</span>
		{/if}
	</header>
	<div class="box" bind:clientHeight={boxH} bind:clientWidth={boxW}>
		{#if points.length > 1}
			<PriceChart {lines} {markers} {bands} dots={shownDots} {levels} xRange={span} height={Math.max(120, boxH - 4)} label="{ticker} price through the call, with a flag at each answer" yFormat={(v) => price(v)} />
		{:else}
			<p class="empty">The price line starts when trading opens.</p>
		{/if}
	</div>
</section>

<style>
	.chart {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.3rem;
		min-height: 0;
		min-width: 0;
		padding: 0.5rem 0.6rem 0.3rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	header {
		display: flex;
		align-items: center;
		gap: 0.8rem;
		min-width: 0;
		white-space: nowrap;
	}
	h3 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.sub {
		margin-left: 0.3rem;
		font-weight: 600;
		letter-spacing: 0;
		text-transform: none;
		color: var(--text-3);
	}
	.key {
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
		font-size: 0.7rem;
		color: var(--text-3);
	}
	.key i.band {
		width: 14px;
		height: 10px;
		border-radius: 2px;
		background: color-mix(in srgb, var(--gold) 35%, transparent);
	}
	.key i.dot {
		width: 9px;
		height: 9px;
		border-radius: 50%;
		background: var(--text-2);
		box-shadow: 0 0 0 2px var(--stage-bg);
	}
	.gaptext {
		margin-left: auto;
		font-size: 0.85rem;
		font-weight: 850;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	.box {
		min-height: 0;
		position: relative;
	}
	.empty {
		margin: 0;
		padding: 2rem 0;
		text-align: center;
		color: var(--text-3);
		font-size: 0.9rem;
	}
	.box :global(.last) {
		display: none;
	}
</style>
