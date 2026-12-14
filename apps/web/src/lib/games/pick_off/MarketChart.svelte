<script lang="ts">
	// PICK through the match: the reference line, the band between the best bid and the best ask,
	// a dot per person's fill in the colour of the maker it hit, each tip's window shaded and a
	// flag at each jump. Plain SVG, so the bands, flags and dots sit exactly where they belong.
	import { showClock } from '../../show/format.ts';
	import { seatColor } from '../../show/seats.ts';
	import type { Trade } from './types.ts';
	import { px, signedPct, thin, type JumpFlag, type RefPoint, type TipWindow } from './view.ts';

	let {
		points,
		jumps,
		tips,
		trades,
		now,
		over = false,
		minSpanMs = 1
	}: {
		points: RefPoint[];
		jumps: JumpFlag[];
		tips: TipWindow[];
		trades: Trade[];
		now: number;
		over?: boolean;
		/** The shortest time the x axis spans. */
		minSpanMs?: number;
	} = $props();

	let w = $state(400);
	let h = $state(180);
	const pad = { l: 4, r: 40, t: 18, b: 14 };

	const view = $derived.by(() => {
		const n = Math.max(60, Math.floor(w / 2));
		const pts = thin(points, n, (p) => p.ref);
		const stride = Math.max(1, Math.ceil(points.length / n));
		const band = points.filter((_, i) => i % stride === 0 || i === points.length - 1);
		const t0 = points[0]?.t ?? 0;
		// Early on the time axis spans `minSpanMs`, so the first seconds fill in from the left
		// rather than stretching across the panel.
		const t1 = Math.max(t0 + minSpanMs, over ? (points.at(-1)?.t ?? 0) : now, points.at(-1)?.t ?? 0);
		let lo = Infinity;
		let hi = -Infinity;
		for (const p of band) {
			lo = Math.min(lo, p.ref, p.bid ?? p.ref);
			hi = Math.max(hi, p.ref, p.ask ?? p.ref);
		}
		if (!Number.isFinite(lo)) {
			lo = 24.5;
			hi = 25.5;
		}
		const m = Math.max(0.05, (hi - lo) * 0.08);
		lo -= m;
		hi += m;
		const x = (t: number) => pad.l + ((t - t0) / (t1 - t0)) * (w - pad.l - pad.r);
		const y = (v: number) => pad.t + (1 - (v - lo) / (hi - lo)) * (h - pad.t - pad.b);
		const refPath = pts.map((p, i) => `${i ? 'L' : 'M'}${x(p.t).toFixed(1)},${y(p.ref).toFixed(1)}`).join('');
		const withBoth = band.filter((p) => p.bid != null && p.ask != null);
		const bandPath = withBoth.length
			? withBoth.map((p, i) => `${i ? 'L' : 'M'}${x(p.t).toFixed(1)},${y(p.ask!).toFixed(1)}`).join('') +
				[...withBoth]
					.reverse()
					.map((p) => `L${x(p.t).toFixed(1)},${y(p.bid!).toFixed(1)}`)
					.join('') +
				'Z'
			: '';
		const ticks = [lo + (hi - lo) * 0.15, (lo + hi) / 2, hi - (hi - lo) * 0.15];
		return { x, y, t0, t1, refPath, bandPath, ticks };
	});
	// A jump's label is left out when it would touch the previous one; its flag line stays.
	const labelled = $derived.by(() => {
		const out = new Set<number>();
		let last = -Infinity;
		for (const j of jumps) {
			const x = view.x(j.t);
			if (x - last >= 38) {
				out.add(j.id);
				last = x;
			}
		}
		return out;
	});
	const dots = $derived(trades.filter((t) => t.taker === 'crowd' && t.at_ms >= view.t0).slice(-1200));
	const last = $derived(points.at(-1));
</script>

<section class="chart" aria-label="PICK's reference price, its spread and the crowd's fills">
	<header>
		<h3>PICK <span class="v num">{last ? px(last.ref) : '—'}</span></h3>
		<span class="legend">
			<i class="k ref-k"></i>ref
			<i class="k band-k"></i>bid–ask
			<i class="k dot-k"></i>a person's fill
			<i class="k tip-k"></i>tip out
		</span>
	</header>
	<div class="plot" bind:clientWidth={w} bind:clientHeight={h}>
		<svg width={w} height={h} role="img" aria-label="Reference {last ? px(last.ref) : ''}">
			{#each tips as tw (tw.id)}
				<rect class="tipwin" x={view.x(tw.from)} y={pad.t} width={Math.max(1, view.x(Math.min(tw.to, view.t1)) - view.x(tw.from))} height={h - pad.t - pad.b} />
			{/each}
			{#each view.ticks as v, i (i)}
				<line class="grid" x1={pad.l} x2={w - pad.r} y1={view.y(v)} y2={view.y(v)} />
				<text class="axis" x={w - pad.r + 4} y={view.y(v) + 3}>{v.toFixed(2)}</text>
			{/each}
			{#if view.bandPath}<path class="band" d={view.bandPath} />{/if}
			<path class="refline" d={view.refPath} />
			{#each jumps as j (j.id)}
				<line class={['flag', j.pct >= 0 ? 'up' : 'down']} x1={view.x(j.t)} x2={view.x(j.t)} y1={pad.t - 2} y2={h - pad.b} />
				{#if labelled.has(j.id)}<text class={['flagtext', j.pct >= 0 ? 'up' : 'down']} x={view.x(j.t)} y={pad.t - 5} text-anchor="middle">{signedPct(j.pct).replace(' ', '')}</text>{/if}
			{/each}
			{#each dots as t (t.id)}
				<circle class="dot" cx={view.x(t.at_ms)} cy={view.y(t.price)} r={Math.min(4.5, 2 + t.size * 0.4)} style:fill={seatColor(t.seat_id)} />
			{/each}
			{#if last}
				<circle class={['head', { live: !over }]} cx={view.x(last.t)} cy={view.y(last.ref)} r="3.5" />
			{/if}
			<text class="axis" x={pad.l} y={h - 2}>{showClock(view.t0)}</text>
			<text class="axis" x={w - pad.r} y={h - 2} text-anchor="end">{showClock(view.t1)}</text>
		</svg>
	</div>
</section>

<style>
	.chart {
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
		min-width: 0;
	}
	h3 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		color: var(--text-2);
		white-space: nowrap;
	}
	.v {
		margin-left: 0.3rem;
		font-size: 1.05rem;
		letter-spacing: 0;
		color: var(--text);
	}
	.legend {
		display: flex;
		align-items: center;
		gap: 0.25rem;
		font-size: 0.66rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
	}
	.k {
		display: inline-block;
		width: 0.8rem;
		height: 0;
		margin-left: 0.3rem;
	}
	.ref-k {
		border-top: 2px solid var(--text);
	}
	.band-k {
		height: 0.5rem;
		background: color-mix(in srgb, var(--info) 35%, transparent);
	}
	.dot-k {
		width: 0.45rem;
		height: 0.45rem;
		border-radius: 50%;
		background: var(--seat-2);
	}
	.tip-k {
		height: 0.5rem;
		background: color-mix(in srgb, var(--tip) 30%, transparent);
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
	.tipwin {
		fill: color-mix(in srgb, var(--tip) 13%, transparent);
	}
	.grid {
		stroke: var(--stage-line);
		stroke-width: 1;
	}
	.axis {
		font-size: 9.5px;
		fill: var(--text-3);
		font-variant-numeric: tabular-nums;
	}
	.band {
		fill: color-mix(in srgb, var(--info) 26%, transparent);
		stroke: none;
	}
	.refline {
		fill: none;
		stroke: var(--text);
		stroke-width: 1.6;
		stroke-linejoin: round;
	}
	.flag {
		stroke-width: 1.2;
		stroke-dasharray: 3 2;
	}
	.flag.up,
	.flagtext.up {
		stroke: var(--up);
		fill: var(--up);
	}
	.flag.down,
	.flagtext.down {
		stroke: var(--down);
		fill: var(--down);
	}
	.flagtext {
		stroke: none !important;
		font-size: 9.5px;
		font-weight: 900;
	}
	.dot {
		opacity: 0.9;
		stroke: var(--stage-bg);
		stroke-width: 0.7;
	}
	.head {
		fill: var(--text);
	}
	.head.live {
		filter: drop-shadow(0 0 4px var(--text));
	}
</style>
