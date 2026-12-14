<script lang="ts">
	// The worth race: the four desks richest first with their worth, its change since the bell
	// opened and which way it is going; the worth of each desk through the stage with the
	// exchange's changes flagged on it; and what is coming, with countdowns.
	import { flip } from 'svelte/animate';
	import { prefersReducedMotion } from 'svelte/motion';
	import PriceChart, { type ChartMarker, type PriceLine } from '../../show/PriceChart.svelte';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import TickNumber from '../../show/TickNumber.svelte';
	import Coming from './Coming.svelte';
	import type { ComingRow, RaceRow } from './view.ts';
	import { credits, deskColor, signedCredits } from './view.ts';

	let {
		rows,
		lines,
		markers,
		coming,
		over,
		start,
		height,
		privateNote = null
	}: {
		rows: RaceRow[];
		lines: PriceLine[];
		markers: ChartMarker[];
		coming: ComingRow[];
		over: boolean;
		start: number;
		height: number;
		/** Shown under the coming list when scout reports are mixed in. */
		privateNote?: string | null;
	} = $props();

	const yFormat = (v: number) => (Math.abs(v) >= 1000 ? `${(v / 1000).toFixed(1).replace(/\.0$/, '')}k` : String(Math.round(v)));
	const arrow = { up: '▲', down: '▼', flat: '' } as const;
	// One point makes a chart of nothing (a zero axis, repeated times); wait for a few seconds of race.
	const drawn = $derived(lines.some((l) => l.points.length >= 3 && l.points[l.points.length - 1][0] - l.points[0][0] >= 4000));
</script>

<section class="race" aria-label="The worth race">
	<ol class="standings" aria-label="Worth, richest first">
		{#each rows as r (r.desk)}
			<li class={[r.dir, { leader: r.leader }]} style:--c={deskColor(r.desk)} animate:flip={{ duration: prefersReducedMotion.current ? 0 : 500 }}>
				<span class="rank num">{r.rank}</span>
				<span class="letter">{r.desk}</span>
				<span class="who">
					<span class="name" title={r.name}>{#if r.seat_id}<SeatAvatar seatId={r.seat_id} size={16} />{/if}<span class="nm">{r.name}</span></span>
					<span class="sub">{#if r.leader}<b class="lead">{over ? 'top at the bell' : 'leads'}</b>{' · '}{/if}{#if r.control === 'console' && !over}<b class="live">● LIVE</b>{:else}house desk head{/if}</span>
				</span>
				<span class="worth num"><TickNumber value={r.worth} format={credits} /></span>
				<span class={['delta', 'num', r.delta > 0 ? 'up' : r.delta < 0 ? 'down' : 'flat']}>{signedCredits(r.delta)}</span>
				<span class={['arrow', r.dir]} aria-label={r.dir === 'flat' ? '' : `going ${r.dir}`}>{over ? '' : arrow[r.dir]}</span>
			</li>
		{/each}
	</ol>

	<div class="chart">
		<h3>Worth <span class="sub">each desk through the stage · start {credits(start)} · flags: changes on the exchange</span></h3>
		{#if drawn}
			<PriceChart {lines} {markers} {height} {yFormat} label="Each desk's worth through the stage, with the exchange's changes flagged" />
		{:else}
			<p class="wait" style:height="{height}px">The race draws from the first seconds of the stage.</p>
		{/if}
	</div>

	<div class="coming">
		<h3>Coming <span class="sub">announced changes</span></h3>
		<Coming rows={coming} {over} />
		{#if privateNote}<p class="note">{privateNote}</p>{/if}
	</div>
</section>

<style>
	.race {
		display: grid;
		grid-template-columns: minmax(0, 31rem) minmax(0, 1fr) minmax(0, 17rem);
		gap: 0.6rem;
		min-height: 0;
		min-width: 0;
	}
	.standings,
	.chart,
	.coming {
		margin: 0;
		padding: 0.4rem 0.55rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
		min-height: 0;
		overflow: hidden;
	}
	.standings {
		list-style: none;
		display: grid;
		grid-auto-rows: minmax(0, 1fr);
		gap: 0.2rem;
	}
	.standings li {
		display: grid;
		grid-template-columns: 1rem 1.7rem minmax(0, 1fr) auto 4.3rem 0.8rem;
		align-items: center;
		gap: 0.45rem;
		padding: 0.1rem 0.45rem;
		border-radius: 8px;
		border-left: 4px solid var(--c);
		background: color-mix(in srgb, var(--c) 7%, transparent);
	}
	.standings li.leader {
		background: linear-gradient(90deg, color-mix(in srgb, var(--gold) 18%, transparent), color-mix(in srgb, var(--c) 7%, transparent));
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--gold) 45%, transparent);
	}
	.rank {
		font-size: 0.8rem;
		font-weight: 800;
		color: var(--text-3);
	}
	.letter {
		display: grid;
		place-items: center;
		width: 1.6rem;
		height: 1.6rem;
		border-radius: 6px;
		background: var(--c);
		color: #0b0e13;
		font-weight: 900;
		font-family: var(--display);
	}
	.who {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		min-width: 0;
		overflow: hidden;
		line-height: 1.15;
	}
	.name {
		display: flex;
		align-items: center;
		gap: 0.3rem;
		font-weight: 800;
		font-size: 0.88rem;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.name :global(svg) {
		flex: none;
	}
	.nm {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.sub {
		font-size: 0.66rem;
		font-weight: 600;
		color: var(--text-3);
		white-space: nowrap;
		/* On a phone the line is wider than its row: who leads comes first and the rest is cut
		   with an ellipsis, not mid-word. */
		overflow: hidden;
		text-overflow: ellipsis;
		letter-spacing: 0;
		text-transform: none;
	}
	.live {
		color: var(--down);
		letter-spacing: 0.06em;
	}
	.lead {
		color: var(--gold);
	}
	.worth {
		font-family: var(--display);
		font-size: 1.15rem;
		font-weight: 900;
		text-align: right;
		min-width: 5.6rem;
	}
	.delta {
		font-size: 0.78rem;
		font-weight: 800;
		text-align: right;
	}
	.delta.up,
	.arrow.up {
		color: var(--up);
	}
	.delta.down,
	.arrow.down {
		color: var(--down);
	}
	.delta.flat {
		color: var(--text-3);
	}
	.arrow {
		font-size: 0.7rem;
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	h3 {
		margin: 0 0 0.15rem;
		font-size: 0.7rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	h3 .sub {
		margin-left: 0.3rem;
	}
	.chart {
		padding-bottom: 0;
	}
	.coming {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr) auto;
	}
	.note {
		margin: 0.2rem 0 0;
		font-size: 0.64rem;
		color: var(--text-3);
	}
	@container desk (max-width: 1100px) {
		.race {
			grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		}
		.chart {
			grid-column: 1 / -1;
			grid-row: 2;
		}
	}
	@container desk (max-width: 700px) {
		.race {
			grid-template-columns: minmax(0, 1fr);
		}
		.chart {
			grid-row: auto;
		}
	}
	@container desk (max-width: 460px) {
		/* A phone: the worth keeps its room and the name gives way. */
		.standings li {
			grid-template-columns: 0.8rem 1.6rem minmax(0, 1fr) auto 3.4rem;
			gap: 0.35rem;
			padding: 0.15rem 0.35rem;
		}
		.worth {
			font-size: 1rem;
			min-width: 0;
		}
		.delta {
			font-size: 0.7rem;
		}
		.arrow {
			display: none;
		}
	}
	.wait {
		margin: 0;
		display: grid;
		place-items: center;
		color: var(--text-3);
		font-size: 0.85rem;
	}
</style>
