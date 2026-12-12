<script lang="ts">
	// At the bell: the table's result, desks in finishing order with what made their worth (trading,
	// wages, fees) and who goes through; the stage's worth chart; and the whole bracket. After
	// the final, the champion.
	import PriceChart, { type ChartMarker, type PriceLine } from '../../show/PriceChart.svelte';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import Bracket from './Bracket.svelte';
	import type { DeskPublic } from './types.ts';
	import type { BracketStage } from './view.ts';
	import { credits, deskColor, ordinal, signedCredits, stageTitle } from './view.ts';

	let {
		pub,
		stages,
		lines,
		markers,
		advance,
		start,
		mySeatId = null
	}: {
		pub: DeskPublic;
		stages: BracketStage[];
		lines: PriceLine[];
		markers: ChartMarker[];
		/** Seats going through, from the stage's end. */
		advance: string[];
		start: number;
		mySeatId?: string | null;
	} = $props();

	const order = $derived([...pub.desks].sort((a, b) => a.rank - b.rank));
	const isFinal = $derived(pub.stage.kind === 'final');
	const winner = $derived(order[0] ?? null);
	const yFormat = (v: number) => `${(v / 1000).toFixed(1).replace(/\.0$/, '')}k`;
</script>

<div class="finish">
	<section class="result" aria-label="{stageTitle(pub.stage)}: the result">
		<header class="title">
			<span class="kicker">{stageTitle(pub.stage)} · the bell</span>
			{#if isFinal && winner}
				<h2><span class="crown" aria-hidden="true">♛</span> {winner.name} wins the match</h2>
			{:else if winner}
				<h2>{winner.name} wins the table{#if advance.length}{' '}· two go through{/if}</h2>
			{/if}
		</header>
		<ol class="ranks">
			{#each order as d (d.desk)}
				{@const through = d.seat_id != null && advance.includes(d.seat_id)}
				{@const out = !isFinal && d.seat_id != null && !through}
				<li class={{ through, out, first: d.rank === 1, me: d.seat_id != null && d.seat_id === mySeatId }} style:--c={deskColor(d.desk)}>
					<span class="pos">{ordinal(d.rank)}</span>
					<span class="letter">{d.desk}</span>
					<span class="who">
						<span class="name">{#if d.seat_id}<SeatAvatar seatId={d.seat_id} size={20} />{/if}<b>{d.name}</b></span>
						<span class="parts num">trading {signedCredits(d.trading_pnl)} · wages −{credits(d.wages_paid)} · fees −{credits(d.fees_paid)}</span>
					</span>
					<span class="worth num">{credits(d.worth)}<small class={d.worth >= start ? 'up' : 'down'}>{signedCredits(d.worth - start)}</small></span>
					<span class="verdict">{isFinal ? (d.rank === 1 ? 'Champion' : '') : through ? 'Through' : out ? 'Out' : d.seat_id ? '' : 'House'}</span>
				</li>
			{/each}
		</ol>
		<div class="chart">
			<PriceChart {lines} {markers} height={290} {yFormat} label="Each desk's worth through the stage" />
		</div>
	</section>
	<section class="side" aria-label="The bracket">
		<h3>The bracket</h3>
		<Bracket {stages} {mySeatId} />
	</section>
</div>

<style>
	.finish {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: 0.8rem;
		min-height: 0;
	}
	.result,
	.side {
		display: grid;
		align-content: start;
		gap: 0.5rem;
		padding: 0.7rem 0.9rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
		min-height: 0;
		overflow: hidden;
	}
	.side {
		align-content: center;
	}
	.kicker {
		font-size: 0.72rem;
		font-weight: 900;
		letter-spacing: 0.18em;
		text-transform: uppercase;
		color: var(--desk-accent);
	}
	h2 {
		margin: 0.15rem 0 0;
		font-family: var(--display);
		font-size: 1.7rem;
		line-height: 1.1;
	}
	.crown {
		color: var(--gold);
	}
	h3 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.ranks {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.35rem;
	}
	.ranks li {
		display: grid;
		grid-template-columns: 2.4rem 2rem minmax(0, 1fr) auto 5.5rem;
		align-items: center;
		gap: 0.6rem;
		padding: 0.45rem 0.7rem;
		border-radius: 10px;
		border-left: 5px solid var(--c);
		background: color-mix(in srgb, var(--c) 8%, var(--surface-2));
	}
	.ranks li.first {
		box-shadow: inset 0 0 0 1px var(--gold);
		background: linear-gradient(90deg, color-mix(in srgb, var(--gold) 20%, var(--surface-2)), color-mix(in srgb, var(--c) 8%, var(--surface-2)));
	}
	.ranks li.out {
		opacity: 0.6;
	}
	.ranks li.me {
		outline: 2px dashed var(--text-2);
	}
	.pos {
		font-weight: 900;
		font-size: 1rem;
		color: var(--text-2);
	}
	.letter {
		display: grid;
		place-items: center;
		width: 1.9rem;
		height: 1.9rem;
		border-radius: 8px;
		background: var(--c);
		color: #0b0e13;
		font-weight: 900;
		font-family: var(--display);
		font-size: 1.1rem;
	}
	.who {
		display: grid;
		min-width: 0;
	}
	.name {
		display: flex;
		align-items: center;
		gap: 0.35rem;
		min-width: 0;
		font-size: 1.05rem;
	}
	.name b {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.name :global(svg) {
		flex: none;
	}
	.parts {
		font-size: 0.72rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.worth {
		display: grid;
		justify-items: end;
		font-family: var(--display);
		font-weight: 900;
		font-size: 1.35rem;
		line-height: 1.05;
	}
	.worth small {
		font-family: var(--font, inherit);
		font-size: 0.72rem;
		font-weight: 800;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--down);
	}
	.verdict {
		justify-self: end;
		font-size: 0.72rem;
		font-weight: 900;
		letter-spacing: 0.12em;
		text-transform: uppercase;
	}
	.through .verdict {
		color: var(--up);
	}
	.out .verdict {
		color: var(--down);
	}
	.first .verdict {
		color: var(--gold);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	@container desk (max-width: 1000px) {
		.finish {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	@container desk (max-width: 600px) {
		.ranks li {
			grid-template-columns: 2rem 1.6rem minmax(0, 1fr) auto;
		}
		.verdict {
			grid-column: 3 / -1;
		}
	}
</style>
