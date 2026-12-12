<script lang="ts">
	// Thinking made visible: a row per agent across the whole match, a dot for every call it paid
	// for, coloured by tier and sized by its charge. A hollow dot is a wasted call (late, invalid,
	// failed). A call in flight is a bar growing from when it started. The bands behind are the
	// price levels, so the same call visibly costs more as the match goes on.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import type { AgentView } from './types.ts';
	import { TIER_COLOR, type CallDot } from './view.ts';

	let {
		agents,
		dots,
		levels,
		now,
		duration,
		height = 200
	}: {
		agents: AgentView[];
		dots: CallDot[];
		levels: { t: number; n: number; mult: number }[];
		now: number;
		duration: number;
		height?: number;
	} = $props();

	let width = $state(600);
	const LABEL = 118;
	const TOP = 16;
	const plotW = $derived(Math.max(60, width - LABEL - 6));
	const rowH = $derived((height - TOP - 4) / Math.max(1, agents.length));
	// The time axis grows with the match (a little ahead of now, at least two minutes) up to the
	// bell, so early calls are not crowded into a corner of a long match.
	const span = $derived(Math.min(duration, Math.max(120_000, now * 1.12)));
	const x = (t: number) => LABEL + (Math.min(Math.max(t, 0), span) / Math.max(1, span)) * plotW;
	const index = $derived(new Map(agents.map((a, i) => [a.seat_id, i])));
	const y = (i: number) => TOP + rowH * (i + 0.5);
	const radius = (charge: number) => Math.min(rowH / 2 - 0.5, 2.4 + Math.log10(1 + Math.max(0, charge)) * 2.3);
	const bands = $derived(
		levels.map((l, i) => ({ ...l, x0: x(l.t), x1: x(levels[i + 1]?.t ?? span) }))
	);
</script>

<section class="strip" aria-label="Every model call so far, by agent">
	<header>
		<h3>Thinking</h3>
		<span class="legend">
			<span><i style:background={TIER_COLOR.small}></i>small</span>
			<span><i style:background={TIER_COLOR.medium}></i>medium</span>
			<span><i style:background={TIER_COLOR.large}></i>large</span>
			<span><i class="hollow"></i>wasted</span>
			<span class="muted">size = charge</span>
		</span>
	</header>
	<div class="plot" bind:clientWidth={width}>
		<svg {width} {height} role="img" aria-label="Calls by agent over the match">
			{#each bands as b, i (b.t)}
				<rect x={b.x0} y={TOP - 2} width={Math.max(0, b.x1 - b.x0)} height={height - TOP} class="band" style:opacity={0.04 + Math.min(0.22, i * 0.04)} />
				<text x={b.x0 + 3} y={TOP - 5} class="lv">×{b.mult}</text>
			{/each}
			{#each agents as a, i (a.seat_id)}
				<line x1={LABEL} x2={a.out_at_ms != null ? x(a.out_at_ms) : LABEL + plotW} y1={y(i)} y2={y(i)} class="lane" />
				{#if a.out_at_ms != null}<text x={x(a.out_at_ms) + 3} y={y(i) + 3.5} class="x">✕</text>{/if}
				{#if a.thinking}
					{@const x0 = x(a.thinking.started_ms)}
					<rect x={x0} y={y(i) - Math.min(4, rowH / 2 - 1)} width={Math.max(3, x(now) - x0)} height={Math.min(8, rowH - 2)} rx="3" class="flight" fill={TIER_COLOR[a.thinking.tier]} />
				{/if}
			{/each}
			{#each dots as d, k (k)}
				{@const i = index.get(d.seat_id)}
				{#if i != null}
					{@const wasted = d.status !== 'ok'}
					<circle cx={x(d.t)} cy={y(i)} r={radius(d.charge)} fill={wasted ? 'none' : TIER_COLOR[d.tier]} stroke={TIER_COLOR[d.tier]} stroke-width={wasted ? 1.6 : 0.8} fill-opacity="0.85" />
				{/if}
			{/each}
			<line x1={x(now)} x2={x(now)} y1={TOP - 2} y2={height} class="now" />
		</svg>
		<ol class="names" style:top="{TOP}px" style:width="{LABEL - 8}px">
			{#each agents as a (a.seat_id)}
				<li style:height="{rowH}px" class={{ out: a.status === 'out' }}>
					<SeatAvatar seatId={a.seat_id} size={Math.max(12, Math.min(18, rowH - 3))} out={a.status === 'out'} />
					<span>{a.name}</span>
				</li>
			{/each}
		</ol>
	</div>
</section>

<style>
	.strip {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		grid-template-rows: auto minmax(0, 1fr);
		min-height: 0;
		min-width: 0;
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		border-radius: var(--radius);
		padding: 0.5rem 0.6rem 0.4rem;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.6rem;
		margin-bottom: 0.25rem;
	}
	h3 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.legend {
		display: flex;
		gap: 0.6rem;
		font-size: 0.66rem;
		color: var(--text-2);
		white-space: nowrap;
		overflow: hidden;
	}
	.legend span {
		display: inline-flex;
		align-items: center;
		gap: 0.25rem;
	}
	.legend i {
		width: 0.55rem;
		height: 0.55rem;
		border-radius: 50%;
	}
	.legend i.hollow {
		border: 1.5px solid var(--text-2);
	}
	.muted {
		color: var(--text-3);
	}
	.plot {
		position: relative;
		min-width: 0;
		overflow: hidden;
	}
	svg {
		display: block;
	}
	.band {
		fill: #ff6a3d;
	}
	.lv {
		font-size: 10px;
		font-weight: 800;
		fill: #ff8a5c;
	}
	.lane {
		stroke: var(--stage-line);
		stroke-width: 1;
	}
	.x {
		font-size: 10px;
		fill: var(--bad);
	}
	.flight {
		opacity: 0.75;
		animation: pulse 1s ease-in-out infinite;
	}
	.now {
		stroke: var(--text-2);
		stroke-width: 1;
		stroke-dasharray: 2 3;
	}
	.names {
		position: absolute;
		left: 0;
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.names li {
		display: flex;
		align-items: center;
		gap: 0.3rem;
		font-size: 0.7rem;
		font-weight: 650;
		color: var(--text-2);
		white-space: nowrap;
		overflow: hidden;
	}
	.names li span {
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.names li.out {
		opacity: 0.45;
	}
	@keyframes pulse {
		50% {
			opacity: 0.35;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.flight {
			animation: none;
		}
	}
</style>
