<script lang="ts" module>
	export interface ChartSeries {
		label: string;
		/** A colour, or `var(--token)` read from the page's theme. */
		color: string;
		dash?: number[];
		width?: number;
	}
</script>

<script lang="ts">
	// A line chart on uPlot. The chart is built once per set of series (and per theme); new data
	// is pushed into the same chart with setData when `version` moves, so a live chart updates in
	// place as ticks arrive.
	import { onDestroy, untrack } from 'svelte';
	import uPlot from 'uplot';
	import 'uplot/dist/uPlot.min.css';
	import { theme } from '../theme.svelte.ts';

	let {
		series,
		getData,
		version,
		height = 180,
		label,
		yFormat = (v: number) => String(v),
		xLabel = 'Step',
		yRange = null,
		legend = true
	}: {
		series: ChartSeries[];
		/** x values first, then one array per series, all the same length. */
		getData: () => (number | null)[][];
		version: number;
		height?: number;
		/** What the chart shows, for screen readers. */
		label: string;
		yFormat?: (v: number) => string;
		xLabel?: string;
		/** Fixed y bounds; null fits the data. */
		yRange?: [number, number] | null;
		legend?: boolean;
	} = $props();

	let host: HTMLDivElement | undefined = $state();
	let chart: uPlot | null = null;

	function resolve(el: HTMLElement, color: string): string {
		const m = /^var\((--[\w-]+)\)$/.exec(color.trim());
		return m ? getComputedStyle(el).getPropertyValue(m[1]).trim() || '#888' : color;
	}

	function data(): uPlot.AlignedData {
		const raw = getData();
		const length = raw[0]?.length ?? 0;
		// uPlot needs every array as long as x; a series that stopped early (a knocked-out arena)
		// is padded with gaps.
		return raw.map((arr) => (arr.length === length ? arr : Array.from({ length }, (_, i) => arr[i] ?? null))) as uPlot.AlignedData;
	}

	/** Fits the data with a little headroom. A flat line (every account still at its starting value)
	 *  gets a narrow band around it instead of uPlot's default of zero to twice the value. */
	function fitRange(_u: uPlot, min: number | null, max: number | null): uPlot.Range.MinMax {
		if (min == null || max == null) return [0, 1];
		if (min === max) {
			const pad = Math.max(Math.abs(min) * 0.005, 0.01);
			return [min - pad, max + pad];
		}
		return uPlot.rangeNum(min, max, 0.1, true);
	}

	const key = $derived(JSON.stringify(series) + theme.name + height + legend);

	$effect(() => {
		void key;
		const el = host;
		if (!el) return;
		untrack(() => {
			chart?.destroy();
			const ink = resolve(el, 'var(--text-2)');
			const grid = resolve(el, 'var(--grid)');
			const axis = resolve(el, 'var(--axis)');
			const fmt = yFormat;
			const opts: uPlot.Options = {
				width: Math.max(200, el.clientWidth),
				height,
				legend: { show: legend, live: true },
				cursor: { drag: { x: false, y: false }, points: { size: 7 } },
				scales: { x: { time: false }, y: { range: yRange ? () => yRange as [number, number] : fitRange } },
				axes: [
					{
						stroke: ink,
						grid: { stroke: grid, width: 1 },
						ticks: { stroke: axis, width: 1 },
						font: '11px system-ui',
						size: 28,
						// Steps are whole numbers; never label step 1.5.
						incrs: [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000, 2000, 5000, 10000]
					},
					{
						stroke: ink,
						grid: { stroke: grid, width: 1 },
						ticks: { stroke: axis, width: 1 },
						font: '11px system-ui',
						size: 62,
						values: (_u, ticks) => ticks.map((t) => fmt(t))
					}
				],
				series: [
					{ label: xLabel, value: (_u, v) => (v == null ? '—' : String(v)) },
					...series.map((s) => ({
						label: s.label,
						stroke: resolve(el, s.color),
						width: s.width ?? 2,
						dash: s.dash,
						points: { show: false },
						spanGaps: false,
						value: (_u: uPlot, v: number | null) => (v == null ? '—' : fmt(v))
					}))
				]
			};
			chart = new uPlot(opts, data(), el);
		});
	});

	$effect(() => {
		void version;
		untrack(() => chart?.setData(data(), !yRange));
	});

	$effect(() => {
		const el = host;
		if (!el) return;
		const observer = new ResizeObserver(() => {
			if (chart && el.clientWidth > 0) chart.setSize({ width: el.clientWidth, height });
		});
		observer.observe(el);
		return () => observer.disconnect();
	});

	onDestroy(() => {
		chart?.destroy();
		chart = null;
	});
</script>

<div class="chart" role="img" aria-label={label} bind:this={host}></div>

<style>
	.chart {
		width: 100%;
		min-width: 0;
	}
	/* uPlot draws its legend as a table; undo the page's table styles so it reads as a compact key. */
	.chart :global(.u-legend) {
		width: auto;
		font-size: 0.78rem;
		text-align: left;
		margin-top: 0.35rem;
		line-height: 1.5;
	}
	.chart :global(.u-legend tr) {
		margin-right: 0.9rem;
	}
	.chart :global(.u-legend th),
	.chart :global(.u-legend td) {
		padding: 0;
		border: none;
		text-transform: none;
		letter-spacing: normal;
		font-size: inherit;
		vertical-align: middle;
	}
	.chart :global(.u-legend th) {
		font-weight: 500;
	}
	/* uPlot paints the label in the series colour; text stays in text colours, the marker carries identity. */
	.chart :global(.u-legend .u-label) {
		color: var(--text-2) !important;
	}
	.chart :global(.u-legend .u-marker) {
		width: 1.4em;
		height: 0;
		margin-right: 0.35em;
		border-left: none !important;
		border-right: none !important;
		border-bottom: none !important;
		background: none !important;
	}
	.chart :global(.u-legend .u-value) {
		color: var(--text);
		font-variant-numeric: tabular-nums;
		padding-left: 0.3em;
	}
	/* The x entry is only useful while hovering, where it names the step. */
	.chart :global(.u-legend .u-series:first-child .u-marker) {
		display: none;
	}
	.chart :global(.u-cursor-x) {
		border-right: 1px solid var(--text-3);
	}
	.chart :global(.u-cursor-y) {
		border-bottom: none;
	}
</style>
