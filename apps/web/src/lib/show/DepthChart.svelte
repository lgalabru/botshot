<script lang="ts">
	// An order book's depth: cumulative size on each side of the mid, drawn as stepped areas on
	// uPlot. Bids rise to the left in the "up" colour, asks to the right in the "down" colour.
	import { onDestroy, untrack } from 'svelte';
	import uPlot from 'uplot';
	import 'uplot/dist/uPlot.min.css';
	import { theme } from '../theme.svelte.ts';
	import { compact } from './format.ts';

	let {
		bids,
		asks,
		height = 160,
		label = 'Order book depth',
		priceFormat = (p: number) => p.toFixed(2)
	}: {
		/** `[price, size]`, any order. */
		bids: [number, number][];
		asks: [number, number][];
		height?: number;
		label?: string;
		priceFormat?: (p: number) => string;
	} = $props();

	let host: HTMLDivElement | undefined = $state();
	let chart: uPlot | null = null;

	/** One x axis of prices: bids cumulate from the best bid down, asks from the best ask up. */
	function data(): uPlot.AlignedData {
		const b = [...bids].sort((x, y) => y[0] - x[0]);
		const a = [...asks].sort((x, y) => x[0] - y[0]);
		let sum = 0;
		const bidPts = b.map(([p, s]) => [p, (sum += s)] as const).reverse();
		sum = 0;
		const askPts = a.map(([p, s]) => [p, (sum += s)] as const);
		const xs = [...bidPts.map((p) => p[0]), ...askPts.map((p) => p[0])];
		const bidY = [...bidPts.map((p) => p[1]), ...askPts.map(() => null)];
		const askY = [...bidPts.map(() => null), ...askPts.map((p) => p[1])];
		return [xs, bidY, askY] as uPlot.AlignedData;
	}

	const resolve = (el: HTMLElement, token: string) => getComputedStyle(el).getPropertyValue(token).trim() || '#888';

	$effect(() => {
		void theme.name;
		void height;
		const el = host;
		if (!el) return;
		untrack(() => {
			chart?.destroy();
			const up = resolve(el, '--up');
			const down = resolve(el, '--down');
			const ink = resolve(el, '--text-3');
			const grid = resolve(el, '--stage-line');
			const stepped = uPlot.paths.stepped!({ align: 1 });
			const pf = priceFormat;
			chart = new uPlot(
				{
					width: Math.max(160, el.clientWidth),
					height,
					legend: { show: false },
					cursor: { drag: { x: false, y: false } },
					scales: { x: { time: false } },
					axes: [
						{ stroke: ink, grid: { show: false }, ticks: { show: false }, font: '11px system-ui', size: 24, values: (_u, t) => t.map((v) => pf(v)) },
						{ stroke: ink, grid: { stroke: grid }, ticks: { show: false }, font: '11px system-ui', size: 44, values: (_u, t) => t.map((v) => compact(v)) }
					],
					series: [
						{},
						{ label: 'Bids', stroke: up, fill: up + '33', width: 2, paths: stepped, points: { show: false } },
						{ label: 'Asks', stroke: down, fill: down + '33', width: 2, paths: stepped, points: { show: false } }
					]
				},
				data(),
				el
			);
		});
	});

	$effect(() => {
		void bids;
		void asks;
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

<div class="depth" role="img" aria-label="{label}: {bids.length} bid levels, {asks.length} ask levels" bind:this={host}></div>

<style>
	.depth {
		width: 100%;
		min-width: 0;
	}
</style>
