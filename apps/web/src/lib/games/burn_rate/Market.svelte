<script lang="ts">
	// The three tokens: each mark and its move over the last minute, then all three marks on one
	// chart with a flag at every news item, in the token's colour, carrying its move once it lands.
	// The organizer also sees each token's hidden fair value.
	import PriceChart, { type ChartMarker } from '../../show/PriceChart.svelte';
	import type { BurnPublic, Sym } from './types.ts';
	import { pct, SYM_COLOR, type NewsMarker } from './view.ts';

	let {
		tokens,
		lines,
		markers,
		fair = null
	}: {
		tokens: BurnPublic['tokens'];
		lines: { sym: Sym; points: [number, number][] }[];
		markers: NewsMarker[];
		fair?: Record<Sym, number> | null;
	} = $props();

	// The chart fills whatever height the layout gives it.
	let box = $state(0);
	const height = $derived(Math.max(140, box - 6));

	const chartLines = $derived(lines.filter((l) => l.points.length).map((l) => ({ label: l.sym, points: l.points, color: SYM_COLOR[l.sym] })));
	// Only the latest items carry a label; older ones keep their line, so a long match stays legible.
	const LABELLED = 6;
	const flags = $derived<ChartMarker[]>(
		markers.map((m, i) => ({
			x: m.x,
			color: SYM_COLOR[m.sym],
			label: i < markers.length - LABELLED ? '' : m.impact == null ? `${m.sym} news` : `${m.sym} ${pct(m.impact, 0)}`,
			strong: m.impact != null
		}))
	);
</script>

<section class="market" aria-label="The market">
	<div class="tokens">
		{#each tokens as t (t.sym)}
			{@const ch = t.change_60s * 100}
			<div class="token" style:--s={SYM_COLOR[t.sym]}>
				<div class="sym"><b>{t.sym}</b><span class="nm">{t.name}</span></div>
				<div class="mark num">{t.mark.toFixed(2)}</div>
				<div class={['ch', 'num', ch > 0 ? 'up' : ch < 0 ? 'down' : '']}>{ch > 0 ? '▲' : ch < 0 ? '▼' : '•'} {pct(ch, 2)} <span class="per">1 min</span></div>
				{#if fair}<div class="fair num" title="Fair value, hidden from players">fair {fair[t.sym].toFixed(2)}</div>{/if}
			</div>
		{/each}
	</div>
	<div class="chart" bind:clientHeight={box}>
		{#if chartLines.length && chartLines[0].points.length > 1}
			<PriceChart lines={chartLines} markers={flags} {height} label="Marks of ARC, BEL and CYN over the match, with a flag at each news item" yFormat={(v) => v.toFixed(1)} />
		{:else}
			<div class="wait">The market opens when the stage starts.</div>
		{/if}
	</div>
</section>

<style>
	.market {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.45rem;
		min-height: 0;
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		border-radius: var(--radius);
		padding: 0.55rem 0.6rem 0.2rem;
	}
	.tokens {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(9.5rem, 1fr));
		gap: 0.45rem;
	}
	.token {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		align-items: baseline;
		column-gap: 0.4rem;
		padding: 0.35rem 0.55rem;
		border-radius: 8px;
		border-top: 3px solid var(--s);
		background: color-mix(in srgb, var(--s) 8%, transparent);
	}
	.sym {
		display: flex;
		gap: 0.4rem;
		align-items: baseline;
		min-width: 0;
	}
	.sym b {
		color: var(--s);
		font-weight: 900;
		letter-spacing: 0.04em;
	}
	.nm {
		font-size: 0.72rem;
		color: var(--text-3);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.mark {
		font-family: var(--display);
		font-weight: 850;
		font-size: 1.35rem;
		text-align: right;
	}
	.ch {
		grid-column: 1 / span 2;
		font-size: 0.76rem;
		font-weight: 700;
		color: var(--text-3);
	}
	.ch.up {
		color: var(--up);
	}
	.ch.down {
		color: var(--bad);
	}
	.per {
		color: var(--text-3);
		font-weight: 500;
	}
	.fair {
		grid-column: 1 / span 2;
		font-size: 0.72rem;
		color: var(--warn);
	}
	.chart {
		min-height: 0;
		min-width: 0;
		overflow: hidden;
	}
	.wait {
		height: 100%;
		display: grid;
		place-items: center;
		color: var(--text-3);
	}
</style>
