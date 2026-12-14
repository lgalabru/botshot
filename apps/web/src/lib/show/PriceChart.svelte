<script lang="ts" module>
	export interface PriceLine {
		label: string;
		/** `[x, y]` points, x ascending. */
		points: [number, number][];
		/** A colour, or `var(--token)`. */
		color: string;
		/** Fill under the line (one line at a time looks best). */
		fill?: boolean;
	}

	/** A flag at one x: a news item, a level change. Drawn as a thin vertical line with a label. */
	export interface ChartMarker {
		x: number;
		/** Empty: the line alone. */
		label: string;
		color: string;
		/** Drawn solid and bold: something already resolved. */
		strong?: boolean;
	}

	/** A shaded stretch of x: a window that was open, such as an embargo. */
	export interface ChartBand {
		from: number;
		to: number;
		color: string;
		/** Shaded more deeply: the window open now. */
		strong?: boolean;
	}

	/** A horizontal line at one y with a label at the right: an opening price, a true value.
	 *  The y axis always stretches to show it. */
	export interface ChartLevel {
		y: number;
		label: string;
		color: string;
		/** Drawn solid and thicker. */
		strong?: boolean;
	}

	/** A dot at one point: a trade landing. The label sits above it. */
	export interface ChartDot {
		x: number;
		y: number;
		color: string;
		label?: string;
	}
</script>

<script lang="ts">
	// A broadcast-styled line chart on uPlot: soft gradient fill, a dot and label on the latest
	// value, x as show-clock time. Built once per set of lines and theme; new points go in with
	// setData.
	import { onDestroy, untrack } from 'svelte';
	import uPlot from 'uplot';
	import 'uplot/dist/uPlot.min.css';
	import { theme } from '../theme.svelte.ts';
	import { alignPoints, compact, showClock } from './format.ts';

	let {
		lines,
		height = 200,
		label,
		yFormat = compact,
		xFormat = (x: number) => showClock(x),
		legend = false,
		markers = [],
		bands = [],
		levels = [],
		dots = [],
		xRange = null
	}: {
		lines: PriceLine[];
		height?: number;
		/** What the chart shows, for screen readers. */
		label: string;
		yFormat?: (v: number) => string;
		xFormat?: (x: number) => string;
		legend?: boolean;
		markers?: ChartMarker[];
		bands?: ChartBand[];
		levels?: ChartLevel[];
		dots?: ChartDot[];
		/** Fixes the x axis (a call's whole length) instead of fitting it to the data. */
		xRange?: [number, number] | null;
	} = $props();

	let host: HTMLDivElement | undefined = $state();
	let chart: uPlot | null = null;

	// Canvas needs a real colour: `var(--token)` and `var(--token, fallback)` are looked up here.
	const resolve = (el: HTMLElement, color: string): string => {
		const m = /^var\((--[\w-]+)\s*(?:,\s*(.+))?\)$/.exec(color.trim());
		if (!m) return color;
		const value = getComputedStyle(el).getPropertyValue(m[1]).trim();
		return value || (m[2] ? resolve(el, m[2]) : '#888');
	};
	const data = () => alignPoints(lines.map((l) => l.points)) as uPlot.AlignedData;
	const shape = $derived(lines.map((l) => `${l.label}|${l.color}|${l.fill ? 1 : 0}`).join(',') + theme.name + height + legend + (xRange != null));
	const latest = $derived(lines.map((l) => l.points.at(-1)?.[1] ?? null));

	$effect(() => {
		void shape;
		const el = host;
		if (!el) return;
		untrack(() => {
			chart?.destroy();
			const ink = resolve(el, 'var(--text-3)');
			const grid = resolve(el, 'var(--stage-line)');
			const fmt = yFormat;
			const xf = xFormat;
			const fixedX = xRange != null;
			chart = new uPlot(
				{
					width: Math.max(160, el.clientWidth),
					height,
					legend: { show: legend, live: true },
					cursor: { drag: { x: false, y: false }, points: { size: 6 } },
					scales: {
						x: fixedX ? { time: false, range: (_u, _min, max) => (xRange ? [xRange[0], Math.max(xRange[1], max ?? xRange[1])] : [_min, max]) } : { time: false },
						y: { range: (_u, min, max) => yRange(min, max) }
					},
					axes: [
						{ stroke: ink, grid: { show: false }, ticks: { show: false }, font: '11px system-ui', size: 24, values: (_u, ticks) => ticks.map((t) => xf(t)) },
						{ stroke: ink, grid: { stroke: grid, width: 1 }, ticks: { show: false }, font: '11px system-ui', size: 54, side: 1, values: (_u, ticks) => ticks.map((t) => fmt(t)) }
					],
					hooks: { drawAxes: [(u: uPlot) => drawUnder(u, el)], draw: [(u: uPlot) => drawMarkers(u, el), (u: uPlot) => drawDots(u, el)] },
					series: [
						{ label: 'Time', value: (_u, v) => (v == null ? '—' : xf(v)) },
						...lines.map((l) => {
							const stroke = resolve(el, l.color);
							return {
								label: l.label,
								stroke,
								width: 2.2,
								spanGaps: true,
								points: { show: false },
								fill: l.fill
									? (u: uPlot) => {
											const g = u.ctx.createLinearGradient(0, u.bbox.top, 0, u.bbox.top + u.bbox.height);
											g.addColorStop(0, stroke + '55');
											g.addColorStop(1, stroke + '00');
											return g;
										}
									: undefined,
								value: (_u: uPlot, v: number | null) => (v == null ? '—' : fmt(v))
							};
						})
					]
				},
				data(),
				el
			);
		});
	});

	$effect(() => {
		void lines;
		void markers;
		void bands;
		void levels;
		void dots;
		void xRange;
		untrack(() => chart?.setData(data()));
	});

	// The y axis covers the data and every level, with a little air, so a true value far from the
	// price still shows as a gap.
	function yRange(min: number | null, max: number | null): uPlot.Range.MinMax {
		if (!levels.length && !dots.length) return min == null || max == null ? [null, null] : uPlot.rangeNum(min, max, 0.1, true);
		const ys = levels.map((l) => l.y).concat(dots.map((d) => d.y));
		let lo = Math.min(min ?? Infinity, ...ys);
		let hi = Math.max(max ?? -Infinity, ...ys);
		if (!Number.isFinite(lo) || !Number.isFinite(hi)) return [0, 1];
		if (hi - lo < 1e-9) {
			const pad = Math.abs(hi) * 0.02 || 1;
			return [lo - pad, hi + pad];
		}
		// More room above when flags are drawn: their labels sit in rows along the top.
		const span = hi - lo;
		lo -= span * 0.08;
		hi += span * (markers.length ? 0.2 : 0.08);
		return [lo, hi];
	}

	// Bands and levels go under the lines.
	function drawUnder(u: uPlot, el: HTMLElement) {
		if (!bands.length && !levels.length) return;
		const ctx = u.ctx;
		const { left, top, width, height } = u.bbox;
		const dpr = devicePixelRatio || 1;
		ctx.save();
		for (const b of bands) {
			const x0 = Math.max(left, u.valToPos(b.from, 'x', true));
			const x1 = Math.min(left + width, u.valToPos(b.to, 'x', true));
			if (x1 <= x0) continue;
			ctx.fillStyle = resolve(el, b.color);
			ctx.globalAlpha = b.strong ? 0.26 : 0.11;
			ctx.fillRect(x0, top, x1 - x0, height);
		}
		ctx.globalAlpha = 1;
		ctx.font = `${Math.round(10.5 * dpr)}px system-ui, sans-serif`;
		ctx.textBaseline = 'bottom';
		for (const l of levels) {
			const y = Math.round(u.valToPos(l.y, 'y', true));
			if (y < top - 1 || y > top + height + 1) continue;
			const color = resolve(el, l.color);
			ctx.strokeStyle = color;
			ctx.lineWidth = (l.strong ? 2 : 1) * dpr;
			ctx.globalAlpha = l.strong ? 0.95 : 0.6;
			ctx.setLineDash(l.strong ? [] : [5 * dpr, 4 * dpr]);
			ctx.beginPath();
			ctx.moveTo(left, y);
			ctx.lineTo(left + width, y);
			ctx.stroke();
			ctx.setLineDash([]);
			ctx.fillStyle = color;
			const w = ctx.measureText(l.label).width;
			ctx.fillText(l.label, left + width - w - 4 * dpr, y - 3 * dpr);
		}
		ctx.restore();
	}

	function drawDots(u: uPlot, el: HTMLElement) {
		if (!dots.length) return;
		const ctx = u.ctx;
		const { left, top, width, height } = u.bbox;
		const dpr = devicePixelRatio || 1;
		ctx.save();
		ctx.font = `bold ${Math.round(10 * dpr)}px system-ui, sans-serif`;
		ctx.textBaseline = 'bottom';
		for (const d of dots) {
			const x = u.valToPos(d.x, 'x', true);
			const y = u.valToPos(d.y, 'y', true);
			if (x < left || x > left + width || y < top || y > top + height) continue;
			const color = resolve(el, d.color);
			ctx.beginPath();
			ctx.arc(x, y, 5 * dpr, 0, Math.PI * 2);
			ctx.fillStyle = color;
			ctx.fill();
			ctx.lineWidth = 2 * dpr;
			ctx.strokeStyle = '#0b0f14';
			ctx.stroke();
			if (d.label) {
				// Beside the dot rather than above it, so a label never sits over the next dot up.
				const w = ctx.measureText(d.label).width;
				const gap = 9 * dpr;
				const lx = x - gap - w >= left ? x - gap - w : Math.min(x + gap, left + width - w);
				const h = 14 * dpr;
				ctx.fillStyle = 'rgba(11, 15, 20, 0.85)';
				ctx.fillRect(lx - 3 * dpr, y - h / 2, w + 6 * dpr, h);
				ctx.fillStyle = color;
				ctx.textBaseline = 'middle';
				ctx.fillText(d.label, lx, y);
			}
		}
		ctx.restore();
	}

	// Flags are drawn on the canvas after each redraw, so they move with the data and cost nothing
	// when there are none.
	function drawMarkers(u: uPlot, el: HTMLElement) {
		if (!markers.length) return;
		const ctx = u.ctx;
		const { left, top, width, height } = u.bbox;
		const dpr = devicePixelRatio || 1;
		ctx.save();
		ctx.font = `${Math.round(10 * dpr)}px system-ui, sans-serif`;
		ctx.textBaseline = 'top';
		// Labels that would overlap drop to a second or third row; past that they are left off.
		const rowEnds = [-Infinity, -Infinity, -Infinity];
		const sorted = [...markers].sort((a, b) => a.x - b.x);
		for (const m of sorted) {
			const x = Math.round(u.valToPos(m.x, 'x', true));
			if (x < left || x > left + width) continue;
			const color = resolve(el, m.color);
			ctx.strokeStyle = color;
			ctx.globalAlpha = m.strong ? 0.85 : 0.55;
			ctx.lineWidth = (m.strong ? 1.6 : 1) * dpr;
			ctx.setLineDash(m.strong ? [] : [4 * dpr, 4 * dpr]);
			ctx.beginPath();
			const w = m.label ? ctx.measureText(m.label).width + 8 * dpr : 0;
			const lx = Math.min(Math.max(left, x - w / 2), left + width - w);
			// A label with no room in any row would cover another: the flag keeps its line alone.
			const row = m.label ? rowEnds.findIndex((end) => lx >= end + 2 * dpr) : -1;
			if (m.label && row === -1) {
				ctx.moveTo(x, top);
				ctx.lineTo(x, top + height);
				ctx.stroke();
				ctx.setLineDash([]);
				ctx.globalAlpha = 1;
				continue;
			}
			if (!m.label) {
				ctx.globalAlpha = 0.35;
				ctx.lineWidth = dpr;
				ctx.setLineDash([3 * dpr, 4 * dpr]);
				ctx.beginPath();
				ctx.moveTo(x, top);
				ctx.lineTo(x, top + height);
				ctx.stroke();
				ctx.setLineDash([]);
				ctx.globalAlpha = 1;
				continue;
			}
			rowEnds[row] = lx + w;
			const ly = top + row * 15 * dpr;
			ctx.moveTo(x, ly + 14 * dpr);
			ctx.lineTo(x, top + height);
			ctx.stroke();
			ctx.setLineDash([]);
			ctx.globalAlpha = 1;
			ctx.fillStyle = color;
			ctx.beginPath();
			ctx.roundRect(lx, ly, w, 13 * dpr, 3 * dpr);
			ctx.fill();
			ctx.fillStyle = '#0b0f14';
			ctx.fillText(m.label, lx + 4 * dpr, ly + 1.5 * dpr);
		}
		ctx.restore();
	}

	$effect(() => {
		const el = host;
		if (!el) return;
		const observer = new ResizeObserver(() => {
			if (chart && el.clientWidth > 0) chart.setSize({ width: el.clientWidth, height });
		});
		observer.observe(el);
		return () => observer.disconnect();
	});

	onDestroy(() => chart?.destroy());
</script>

<figure class="price">
	<div class="plot" role="img" aria-label={label} bind:this={host}></div>
	{#if !legend && lines.length === 1 && latest[0] != null}
		<figcaption class="last" style:--c={lines[0].color}>{yFormat(latest[0])}</figcaption>
	{/if}
</figure>

<style>
	.price {
		position: relative;
		margin: 0;
		min-width: 0;
	}
	.plot {
		width: 100%;
	}
	.last {
		position: absolute;
		top: 4px;
		left: 8px;
		font-family: var(--display);
		font-weight: 800;
		font-size: 1.05rem;
		font-variant-numeric: tabular-nums;
		color: var(--c);
	}
	.price :global(.u-legend) {
		font-size: 0.75rem;
	}
	.price :global(.u-legend th),
	.price :global(.u-legend td) {
		border: none;
		padding: 0 0.3rem;
		text-transform: none;
		letter-spacing: normal;
	}
</style>
