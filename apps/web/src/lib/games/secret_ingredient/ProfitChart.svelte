<script lang="ts">
	// Profit through service: a line per kitchen, dashed while it sits in a pit stop, the zero
	// line, and the twist once it is opened. Plain SVG; end labels pushed apart so none overlap.
	import { seatColor } from '../../show/seats.ts';
	import type { ProfitLine } from './view.ts';
	import { signedCredits } from './view.ts';

	let {
		lines,
		from,
		to,
		twistAt = null,
		seatName,
		mySeatId = null
	}: {
		lines: ProfitLine[];
		/** Service's start and its planned end on the show clock. */
		from: number;
		to: number;
		/** The twist's time on the show clock, once opened. */
		twistAt?: number | null;
		seatName: (id: string | null) => string;
		mySeatId?: string | null;
	} = $props();

	let w = $state(600);
	let h = $state(200);
	const pad = { l: 46, r: 132, t: 10, b: 14 };

	const view = $derived.by(() => {
		let lo = 0;
		let hi = 0;
		for (const l of lines) for (const r of l.runs) for (const [, v] of r.points) ((lo = Math.min(lo, v)), (hi = Math.max(hi, v)));
		if (hi - lo < 10) ((hi += 5), (lo -= 5));
		const m = (hi - lo) * 0.08;
		lo -= m;
		hi += m;
		const t1 = Math.max(to, from + 1);
		const x = (t: number) => pad.l + ((Math.min(t1, Math.max(from, t)) - from) / (t1 - from)) * (w - pad.l - pad.r);
		const y = (v: number) => pad.t + (1 - (v - lo) / (hi - lo)) * (h - pad.t - pad.b);
		const raw = (hi - lo) / 4;
		const mag = 10 ** Math.floor(Math.log10(Math.max(raw, 1e-9)));
		const stepV = [1, 2, 2.5, 5, 10].map((f) => f * mag).find((s) => s >= raw) ?? raw;
		const ticks: number[] = [];
		for (let v = Math.ceil(lo / stepV) * stepV; v <= hi; v += stepV) ticks.push(Math.round(v));
		return { x, y, ticks, lo, hi };
	});

	const path = (pts: [number, number][]) => pts.map(([t, v], i) => `${i ? 'L' : 'M'}${view.x(t).toFixed(1)},${view.y(v).toFixed(1)}`).join('');

	const labels = $derived.by(() => {
		const gap = 12;
		const items = lines
			.filter((l) => l.last != null && l.runs.length)
			.map((l) => {
				const end = l.runs.at(-1)!.points.at(-1)!;
				return { id: l.seat_id, x: view.x(end[0]), want: view.y(end[1]), y: view.y(end[1]), v: l.last as number };
			})
			.sort((a, b) => a.want - b.want);
		for (let i = 1; i < items.length; i++) items[i].y = Math.max(items[i].y, items[i - 1].y + gap);
		for (let i = items.length - 1; i >= 0; i--) items[i].y = Math.min(items[i].y, i === items.length - 1 ? h - pad.b : items[i + 1].y - gap);
		return items;
	});
</script>

<section class="profit" aria-label="Profit by kitchen through service">
	<header>
		<h3>Profit</h3>
		<span class="legend"><i class="k solid"></i>trading <i class="k dash"></i>in a pit stop</span>
	</header>
	<div class="plot" bind:clientWidth={w} bind:clientHeight={h}>
		<svg width={w} height={h} role="img" aria-label="Profit lines for {lines.length} kitchens">
			{#each view.ticks as v (v)}
				<line class={['grid', { zero: v === 0 }]} x1={pad.l} x2={w - pad.r} y1={view.y(v)} y2={view.y(v)} />
				<text class="axis" x={pad.l - 6} y={view.y(v) + 3.5} text-anchor="end">{signedCredits(v)}</text>
			{/each}
			{#if twistAt != null}
				<line class="twist" x1={view.x(twistAt)} x2={view.x(twistAt)} y1={pad.t} y2={h - pad.b} />
			{/if}
			{#each lines as l (l.seat_id)}
				{#each l.runs as r, i (i)}
					<path class={['line', { pit: r.pit, mine: l.seat_id === mySeatId }]} d={path(r.points)} style:stroke={seatColor(l.seat_id)} />
				{/each}
			{/each}
			{#each labels as lb (lb.id)}
				<line class="lead" x1={lb.x + 2} x2={w - pad.r + 6} y1={lb.want} y2={lb.y} style:stroke={seatColor(lb.id)} />
				<text class={['lab', { mine: lb.id === mySeatId }]} x={w - pad.r + 9} y={lb.y + 4} style:fill={seatColor(lb.id)}>
					<tspan class="lv">{signedCredits(lb.v)}</tspan>
					<tspan dx="5">{seatName(lb.id).length > 13 ? `${seatName(lb.id).slice(0, 12)}…` : seatName(lb.id)}</tspan>
				</text>
			{/each}
		</svg>
	</div>
</section>

<style>
	.profit {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.2rem;
		padding: 0.45rem 0.6rem 0.35rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-height: 0;
		min-width: 0;
		overflow: hidden;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.5rem;
	}
	h3 {
		margin: 0;
		font-size: 0.75rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.legend {
		display: flex;
		align-items: center;
		gap: 0.3rem;
		font-size: 0.68rem;
		color: var(--text-3);
	}
	.k {
		display: inline-block;
		width: 1rem;
		margin-left: 0.3rem;
		border-top: 2px solid var(--text-2);
	}
	.k.dash {
		border-top-style: dashed;
	}
	.plot {
		position: relative;
		min-height: 0;
		overflow: hidden;
	}
	svg {
		position: absolute;
		inset: 0;
		display: block;
	}
	.grid {
		stroke: var(--stage-line);
	}
	.grid.zero {
		stroke: color-mix(in srgb, var(--text-3) 55%, transparent);
	}
	.axis {
		font-size: 9.5px;
		fill: var(--text-3);
		font-variant-numeric: tabular-nums;
	}
	.twist {
		stroke: var(--gold);
		stroke-width: 1.5;
		stroke-dasharray: 5 3;
	}
	.line {
		fill: none;
		stroke-width: 1.9;
		stroke-linejoin: round;
		opacity: 0.92;
	}
	.line.mine {
		stroke-width: 3.2;
	}
	.line.pit {
		stroke-dasharray: 4 4;
		opacity: 0.6;
	}
	.lead {
		stroke-width: 1;
		opacity: 0.4;
	}
	.lab {
		font-size: 11px;
		font-weight: 800;
	}
	.lab.mine {
		text-decoration: underline;
	}
	.lv {
		font-variant-numeric: tabular-nums;
	}
</style>
