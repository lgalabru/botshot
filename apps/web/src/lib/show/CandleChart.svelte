<script lang="ts" module>
	import type { CandleBar, XBreak } from './candles.ts';

	/** A horizontal line across part of the chart: a price level, a band edge. */
	export interface ChartLevel {
		y: number;
		label: string;
		color: string;
		/** Where the line starts; the left edge when left out. */
		from?: number;
		/** Drawn solid; dashed otherwise. */
		solid?: boolean;
	}

	/** A tinted band between two prices, from an x to the right edge, optionally named. */
	export interface ChartZone {
		y1: number;
		y2: number;
		from: number;
		color: string;
		/** Words drawn inside the band, at its right end. */
		label?: string;
		labelColor?: string;
	}

	/** A vertical line at an x, labelled at the top. */
	export interface ChartFlag {
		x: number;
		label: string;
		color: string;
	}

	export type { CandleBar, XBreak };
</script>

<script lang="ts">
	// Candles with volume, drawn in SVG: a main series, an optional continuation drawn in its own
	// colour (a replay of what came next), level lines and tinted zones, flags, a "now" dot and a
	// big stamp. The x axis can be split so a short stretch is drawn wide; the price axis can be
	// logarithmic, so a halving and a doubling sit the same distance from where they start. The
	// range is the caller's: keep it fixed and the chart never jumps as candles arrive.
	import { prefersReducedMotion } from 'svelte/motion';
	import { candleShapes, scales } from './candles.ts';

	let {
		bars,
		after = [],
		xDomain,
		xBreak = null,
		yDomain,
		log = true,
		levels = [],
		zones = [],
		flags = [],
		xTicks = [],
		now = null,
		stamp = null,
		afterColor = 'var(--info)',
		volumeShare = 0.18,
		label,
		dim = false
	}: {
		bars: CandleBar[];
		after?: CandleBar[];
		xDomain: [number, number];
		xBreak?: XBreak | null;
		yDomain: [number, number];
		log?: boolean;
		levels?: ChartLevel[];
		zones?: ChartZone[];
		flags?: ChartFlag[];
		xTicks?: { x: number; label: string }[];
		now?: { x: number; y: number; label: string; color: string } | null;
		/** Big words over the chart: "Pool drained at +33 min". */
		stamp?: { text: string; color: string } | null;
		afterColor?: string;
		volumeShare?: number;
		/** What the chart shows, for screen readers. */
		label: string;
		/** Greys the main series, so the continuation stands out. */
		dim?: boolean;
	} = $props();

	let width = $state(640);
	let height = $state(320);
	// Narrow charts keep the level labels to their first word ("×2").
	const narrow = $derived(width < 520);
	const pad = $derived({ top: 14, right: narrow ? 48 : 132, bottom: 22, left: narrow ? 4 : 10 });
	const s = $derived(scales({ width, height, pad, xDomain, yDomain, log, xBreak, volumeShare }));
	const maxVol = $derived(Math.max(1, ...bars.map((b) => b.v), ...after.map((b) => b.v)));
	const main = $derived(candleShapes(bars, s, maxVol));
	const next = $derived(candleShapes(after, s, maxVol, 0.7));
	const nowXY = $derived(now ? { x: s.x(now.x) + s.unit(now.x) / 2, y: s.y(now.y) } : null);
	const still = $derived(prefersReducedMotion.current);
	// Tick labels that would touch the last one kept are dropped (about 6.5 px a character; the
	// first label is drawn from its left edge, the rest centred).
	const ticks = $derived.by(() => {
		const kept: { x: number; label: string; px: number }[] = [];
		const w = (label: string) => label.length * 6.5;
		for (const t of xTicks) {
			const px = s.x(t.x);
			const last = kept.at(-1);
			const lastRight = last ? (kept.length === 1 && last.px < s.plot.left + 30 ? last.px + w(last.label) : last.px + w(last.label) / 2) : -Infinity;
			if (px - w(t.label) / 2 >= lastRight + 8) kept.push({ ...t, px });
		}
		return kept;
	});
	// A zone label is drawn only where it fits inside its zone (about 8 px a character, capitals spaced).
	const fits = (z: ChartZone) => !!z.label && (s.plot.right - s.x(z.from)) - 16 >= z.label.length * 8;

	// Level labels that would overlap are nudged apart.
	const levelYs = $derived.by(() => {
		const ys = levels.map((l, i) => ({ i, y: s.y(l.y) })).sort((a, b) => a.y - b.y);
		for (let k = 1; k < ys.length; k++) if (ys[k].y - ys[k - 1].y < 16) ys[k].y = ys[k - 1].y + 16;
		const out: number[] = [];
		for (const v of ys) out[v.i] = v.y;
		return out;
	});
</script>

<div class="chart" bind:clientWidth={width} bind:clientHeight={height}>
	<svg {width} {height} viewBox="0 0 {width} {height}" role="img" aria-label={label}>
		{#each zones as z, i (i)}
			{@const ya = s.y(z.y1)}
			{@const yb = s.y(z.y2)}
			<rect x={s.x(z.from)} y={Math.min(ya, yb)} width={Math.max(0, s.plot.right - s.x(z.from))} height={Math.abs(ya - yb)} fill={z.color} />
			{#if fits(z) && Math.abs(ya - yb) > 16}
				<text class="zt" x={s.plot.right - 8} y={Math.min(ya, yb) + 15} text-anchor="end" fill={z.labelColor ?? 'var(--text-2)'}>{z.label}</text>
			{/if}
		{/each}

		{#each ticks as t, i (t.x)}
			<text class="xt" x={t.px} y={height - 6} text-anchor={i === 0 && t.px < s.plot.left + 30 ? 'start' : 'middle'}>{t.label}</text>
		{/each}

		<g class={['bars', { dim }]}>
			{#each main as c, i (i)}
				{#if c.vh > 0}<rect class="vol" x={c.bx} y={c.vy} width={c.bw} height={c.vh} />{/if}
				<line class={['wick', c.up ? 'up' : 'down']} x1={c.x} x2={c.x} y1={c.wy1} y2={c.wy2} />
				<rect class={['body', c.up ? 'up' : 'down', { flat: c.flat }]} x={c.bx} y={c.by} width={c.bw} height={c.bh} rx="1" />
			{/each}
		</g>

		<g class="after" style:--a={afterColor}>
			{#each next as c, i (i)}
				<g class={['na', { still }]}>
					{#if c.vh > 0}<rect class="vol" x={c.bx} y={c.vy} width={c.bw} height={c.vh} />{/if}
					{#if c.floored}
						<line class="drop" x1={c.x} x2={c.x} y1={c.wy1} y2={s.plot.priceBottom} />
					{:else}
						<line class="wick" x1={c.x} x2={c.x} y1={c.wy1} y2={c.wy2} />
						<rect class="body" x={c.bx} y={c.by} width={c.bw} height={c.bh} rx="0.5" />
					{/if}
				</g>
			{/each}
		</g>

		{#each levels as l, i (i)}
			{@const y = s.y(l.y)}
			<line class={['level', { solid: l.solid }]} x1={l.from != null ? s.x(l.from) : s.plot.left} x2={s.plot.right} y1={y} y2={y} stroke={l.color} />
			<text class="lt" x={s.plot.right + 8} y={levelYs[i] + 4} fill={l.color}>{narrow ? l.label.split(' ')[0] : l.label}</text>
		{/each}

		{#each flags as f (f.x)}
			{@const x = s.x(f.x)}
			<line class="flag" x1={x} x2={x} y1={s.plot.top - 4} y2={s.plot.bottom} stroke={f.color} />
			{#if f.label}<text class="ft" x={x - 6} y={s.plot.top + 8} text-anchor="end" fill={f.color}>{f.label}</text>{/if}
		{/each}

		{#if now && nowXY}
			<circle class={['pulse', { still }]} cx={nowXY.x} cy={nowXY.y} r="9" fill={now.color} />
			<circle cx={nowXY.x} cy={nowXY.y} r="4.5" fill={now.color} stroke="var(--stage-bg)" stroke-width="2" />
			{#if now.label}
				<text class="nt" x={Math.min(nowXY.x + 10, s.plot.right - 4)} y={nowXY.y - 10} text-anchor={nowXY.x + 70 > s.plot.right ? 'end' : 'start'} fill={now.color}>{now.label}</text>
			{/if}
		{/if}
	</svg>
	{#if stamp}
		{#key stamp.text}
			<div class={['stamp', { still, narrow }]} style:--c={stamp.color} style:left="{s.x(xBreak?.at ?? xDomain[0])}px" style:right="{pad.right}px">
				<span>{stamp.text}</span>
			</div>
		{/key}
	{/if}
</div>

<style>
	.chart {
		position: relative;
		width: 100%;
		height: 100%;
		min-height: 0;
		overflow: hidden;
	}
	svg {
		position: absolute;
		inset: 0;
		display: block;
	}
	.xt {
		font-size: 11px;
		fill: var(--text-3);
		font-variant-numeric: tabular-nums;
	}
	.zt {
		font-size: 11px;
		font-weight: 850;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		opacity: 0.85;
	}
	.vol {
		fill: color-mix(in srgb, var(--text) 16%, transparent);
	}
	.wick {
		stroke-width: 1.4;
	}
	.wick.up,
	.body.up {
		stroke: var(--up);
		fill: var(--up);
	}
	.wick.down,
	.body.down {
		stroke: var(--down);
		fill: var(--down);
	}
	.body.flat {
		fill-opacity: 0.6;
	}
	.bars {
		transition: opacity 0.6s;
	}
	.bars.dim {
		opacity: 0.55;
	}
	.after .wick {
		stroke: var(--a);
		stroke-width: 1.2;
	}
	.after .body {
		fill: var(--a);
	}
	.after .vol {
		fill: color-mix(in srgb, var(--a) 30%, transparent);
	}
	.after .drop {
		stroke: var(--down);
		stroke-width: 3;
		stroke-linecap: round;
	}
	.na {
		animation: grow 0.35s ease-out both;
		transform-box: fill-box;
	}
	.na.still {
		animation: none;
	}
	@keyframes grow {
		from {
			opacity: 0;
		}
		to {
			opacity: 1;
		}
	}
	.level {
		stroke-width: 1.5;
		stroke-dasharray: 6 5;
		opacity: 0.9;
	}
	.level.solid {
		stroke-dasharray: none;
		opacity: 0.5;
	}
	.lt {
		font-size: 12px;
		font-weight: 800;
		font-variant-numeric: tabular-nums;
	}
	.flag {
		stroke-width: 2;
	}
	.ft {
		font-size: 11px;
		font-weight: 850;
		letter-spacing: 0.08em;
		text-transform: uppercase;
	}
	.nt {
		font-size: 15px;
		font-weight: 900;
		font-variant-numeric: tabular-nums;
		paint-order: stroke;
		stroke: var(--stage-bg);
		stroke-width: 4px;
	}
	.pulse {
		opacity: 0.35;
		animation: pulse 1.4s ease-out infinite;
		transform-box: fill-box;
		transform-origin: center;
	}
	.pulse.still {
		animation: none;
	}
	@keyframes pulse {
		0% {
			transform: scale(0.6);
			opacity: 0.55;
		}
		100% {
			transform: scale(1.8);
			opacity: 0;
		}
	}
	.stamp {
		position: absolute;
		/* Low in the future part, clear of the zone labels that sit at the top of each band. */
		bottom: 24%;
		display: grid;
		place-items: center;
		pointer-events: none;
	}
	.stamp span {
		padding: 0.35rem 0.9rem;
		border: 3px solid var(--c);
		border-radius: 8px;
		color: var(--c);
		/* Opaque enough that the band labels and level lines under it do not read through. */
		background: color-mix(in srgb, var(--stage-bg) 94%, transparent);
		font-family: var(--display);
		font-size: 1.35rem;
		font-weight: 900;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		transform: rotate(-4deg);
		animation: stamp 0.45s cubic-bezier(0.2, 0.9, 0.3, 1.4) both;
		/* Kept inside the future part: a long stamp wraps rather than spill over the axis labels. */
		max-width: 100%;
		text-align: center;
		text-wrap: balance;
	}
	/* In a narrow chart the future part is a few dozen pixels: the stamp wraps and shrinks to fit. */
	.stamp.narrow span {
		font-size: 0.85rem;
		white-space: normal;
		text-align: center;
		max-width: 100%;
		padding: 0.2rem 0.4rem;
	}
	.stamp.still span {
		animation: none;
	}
	@keyframes stamp {
		from {
			transform: rotate(-4deg) scale(1.8);
			opacity: 0;
		}
		to {
			transform: rotate(-4deg);
			opacity: 1;
		}
	}
</style>
