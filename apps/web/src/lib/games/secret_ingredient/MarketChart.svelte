<script lang="ts">
	// The market in service: the mark and fair value across the whole service, a dot for each seat
	// trade in the seat's colour, each pit stop as a band in the seat's colour, and the twist marked
	// once the ingredient is opened. Plain SVG, so bands and marks sit where they belong.
	import { seatColor } from '../../show/seats.ts';
	import type { MarkPoint, PitSpan, TradeDot } from './view.ts';

	let {
		points,
		steps,
		pits,
		trades,
		twist,
		mark,
		fair,
		seatName,
		over = false
	}: {
		points: MarkPoint[];
		steps: number;
		pits: PitSpan[];
		trades: TradeDot[];
		/** Opened at the end: the step and what changed. */
		twist: { step: number; words: string } | null;
		mark: number;
		fair: number;
		seatName: (id: string | null) => string;
		over?: boolean;
	} = $props();

	let w = $state(600);
	let h = $state(220);
	const pad = { l: 6, r: 48, t: 22, b: 16 };

	/** Every n-th point when there are more than the chart has pixels, keeping highs and lows. */
	function thin(pts: MarkPoint[], n: number): MarkPoint[] {
		if (pts.length <= n * 2) return pts;
		const size = Math.ceil(pts.length / n);
		const out: MarkPoint[] = [];
		for (let i = 0; i < pts.length; i += size) {
			const b = pts.slice(i, i + size);
			let lo = b[0];
			let hi = b[0];
			for (const p of b) {
				if (p.mark < lo.mark) lo = p;
				if (p.mark > hi.mark) hi = p;
			}
			for (const p of new Set([b[0], lo, hi, b[b.length - 1]])) out.push(p);
		}
		return out;
	}

	const view = $derived.by(() => {
		const pts = thin(points, Math.max(80, Math.floor(w / 2)));
		let lo = Infinity;
		let hi = -Infinity;
		for (const p of pts) ((lo = Math.min(lo, p.mark, p.fair)), (hi = Math.max(hi, p.mark, p.fair)));
		if (!Number.isFinite(lo)) ((lo = 99.5), (hi = 100.5));
		const m = Math.max(0.05, (hi - lo) * 0.1);
		lo -= m;
		hi += m;
		const n = Math.max(steps, points.length, 1);
		const x = (step: number) => pad.l + (Math.max(0, Math.min(n, step)) / n) * (w - pad.l - pad.r);
		const y = (v: number) => pad.t + (1 - (v - lo) / (hi - lo)) * (h - pad.t - pad.b);
		const path = (f: (p: MarkPoint) => number) => pts.map((p, i) => `${i ? 'L' : 'M'}${x(p.step).toFixed(1)},${y(f(p)).toFixed(1)}`).join('');
		const ticks = [lo + (hi - lo) * 0.15, (lo + hi) / 2, hi - (hi - lo) * 0.15];
		return { x, y, lo, hi, markPath: path((p) => p.mark), fairPath: path((p) => p.fair), ticks, n };
	});
	const last = $derived(points.at(-1));
	const shownTrades = $derived(trades.slice(-1500));
</script>

<section class="market" aria-label="The market: mark and fair value">
	<header>
		<h3>SI <span class="mark num">{mark.toFixed(2)}</span> <span class="fairv num">fair {fair.toFixed(2)}</span></h3>
		<span class="legend">
			<i class="k mark-k"></i>mark
			<i class="k fair-k"></i>fair
			<i class="k dot-k"></i>seat trade
			<i class="k pit-k"></i>pit stop
		</span>
	</header>
	<div class="plot" bind:clientWidth={w} bind:clientHeight={h}>
		<svg width={w} height={h} role="img" aria-label="Mark {mark.toFixed(2)}, fair value {fair.toFixed(2)}">
			{#each pits as p, i (i)}
				{@const x0 = view.x(p.start)}
				{@const x1 = view.x(p.open && last ? Math.max(p.start, last.step) : p.end)}
				<rect class="pit" x={x0} y={pad.t} width={Math.max(2, x1 - x0)} height={h - pad.t - pad.b} style:--c={seatColor(p.seat_id)} />
				<text class="pitlabel" x={x0 + 3} y={pad.t + 10 + (i % 3) * 11} style:fill={seatColor(p.seat_id)}>{seatName(p.seat_id)} pit</text>
			{/each}
			{#each view.ticks as v, i (i)}
				<line class="grid" x1={pad.l} x2={w - pad.r} y1={view.y(v)} y2={view.y(v)} />
				<text class="axis" x={w - pad.r + 4} y={view.y(v) + 3}>{v.toFixed(2)}</text>
			{/each}
			{#if twist}
				<line class="twist" x1={view.x(twist.step)} x2={view.x(twist.step)} y1={pad.t - 14} y2={h - pad.b} />
				<g transform="translate({Math.min(view.x(twist.step), w - pad.r - 70)},{pad.t - 14})">
					<rect class="twistchip" x="-2" y="-8" width="72" height="15" rx="7" />
					<text class="twisttext" x="34" y="3" text-anchor="middle">TWIST · {twist.step}</text>
					<title>Step {twist.step}: {twist.words}</title>
				</g>
			{/if}
			<path class="fair" d={view.fairPath} />
			<path class="markline" d={view.markPath} />
			{#each shownTrades as t, i (i)}
				<circle class="trade" cx={view.x(t.step)} cy={view.y(t.price)} r="2.6" style:fill={seatColor(t.seat_id)} />
			{/each}
			{#if last}
				<circle class={['head', { live: !over }]} cx={view.x(last.step)} cy={view.y(last.mark)} r="3.5" />
			{/if}
			<text class="axis" x={pad.l} y={h - 3}>step 1</text>
			<text class="axis" x={w - pad.r} y={h - 3} text-anchor="end">{view.n.toLocaleString('en-US')}</text>
		</svg>
	</div>
</section>

<style>
	.market {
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
		flex-wrap: wrap;
	}
	h3 {
		margin: 0;
		font-size: 0.75rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		color: var(--text-2);
	}
	.mark {
		margin-left: 0.3rem;
		font-size: 1.15rem;
		letter-spacing: 0;
		color: var(--text);
	}
	.fairv {
		margin-left: 0.4rem;
		font-size: 0.8rem;
		letter-spacing: 0;
		color: var(--si-service);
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
		width: 0.9rem;
		height: 0;
		margin-left: 0.3rem;
	}
	.mark-k {
		border-top: 2px solid var(--text);
	}
	.fair-k {
		border-top: 2px dashed var(--si-service);
	}
	.dot-k {
		width: 0.45rem;
		height: 0.45rem;
		border-radius: 50%;
		background: var(--seat-2);
	}
	.pit-k {
		width: 0.7rem;
		height: 0.6rem;
		background: color-mix(in srgb, var(--text-3) 30%, transparent);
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
	.pit {
		fill: color-mix(in srgb, var(--c) 16%, transparent);
		stroke: color-mix(in srgb, var(--c) 50%, transparent);
		stroke-dasharray: 3 3;
	}
	.pitlabel {
		font-size: 9.5px;
		font-weight: 800;
	}
	.grid {
		stroke: var(--stage-line);
	}
	.axis {
		font-size: 9.5px;
		fill: var(--text-3);
		font-variant-numeric: tabular-nums;
	}
	.twist {
		stroke: var(--gold);
		stroke-width: 2;
		stroke-dasharray: 5 3;
	}
	.twistchip {
		fill: var(--gold);
	}
	.twisttext {
		font-size: 9px;
		font-weight: 900;
		fill: var(--gold-ink);
		letter-spacing: 0.05em;
	}
	.fair {
		fill: none;
		stroke: var(--si-service);
		stroke-width: 1.4;
		stroke-dasharray: 4 3;
		opacity: 0.9;
	}
	.markline {
		fill: none;
		stroke: var(--text);
		stroke-width: 1.6;
		stroke-linejoin: round;
	}
	.trade {
		opacity: 0.85;
		stroke: var(--stage-bg);
		stroke-width: 0.6;
	}
	.head {
		fill: var(--text);
	}
	.head.live {
		filter: drop-shadow(0 0 4px var(--text));
	}
</style>
