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
		legend = false
	}: {
		lines: PriceLine[];
		height?: number;
		/** What the chart shows, for screen readers. */
		label: string;
		yFormat?: (v: number) => string;
		xFormat?: (x: number) => string;
		legend?: boolean;
	} = $props();

	let host: HTMLDivElement | undefined = $state();
	let chart: uPlot | null = null;

	const resolve = (el: HTMLElement, color: string) => {
		const m = /^var\((--[\w-]+)\)$/.exec(color.trim());
		return m ? getComputedStyle(el).getPropertyValue(m[1]).trim() || '#888' : color;
	};
	const data = () => alignPoints(lines.map((l) => l.points)) as uPlot.AlignedData;
	const shape = $derived(lines.map((l) => `${l.label}|${l.color}|${l.fill ? 1 : 0}`).join(',') + theme.name + height + legend);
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
			chart = new uPlot(
				{
					width: Math.max(160, el.clientWidth),
					height,
					legend: { show: legend, live: true },
					cursor: { drag: { x: false, y: false }, points: { size: 6 } },
					scales: { x: { time: false } },
					axes: [
						{ stroke: ink, grid: { show: false }, ticks: { show: false }, font: '11px system-ui', size: 24, values: (_u, ticks) => ticks.map((t) => xf(t)) },
						{ stroke: ink, grid: { stroke: grid, width: 1 }, ticks: { show: false }, font: '11px system-ui', size: 54, side: 1, values: (_u, ticks) => ticks.map((t) => fmt(t)) }
					],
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
		untrack(() => chart?.setData(data()));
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
