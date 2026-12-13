<script lang="ts">
	// One market through the bout: the mark, the Trader's stop as a dashed red line the Hunter is
	// pushing the price toward, the gap between them shaded at the right edge, fair value now as a
	// thin grey tick, the Hunter's fills as red triangles (down for a sell) and the Trader's as dots
	// in its colour. The x axis is the whole bout, so the empty part is the time left. During a
	// knockout the chart zooms to the Hunter's last twenty steps and replays them. Plain SVG.
	import { seatColor } from '../../show/seats.ts';
	import type { Fill } from './types.ts';
	import { price, replayStep, thin, type MarketTrace, type StopGap } from './view.ts';

	let {
		trace,
		boutSteps,
		step,
		fair,
		gap,
		traderSeat,
		replay = null,
		over = false,
		compact = false
	}: {
		trace: MarketTrace;
		boutSteps: number;
		step: number;
		fair: number | null;
		gap: StopGap | null;
		traderSeat: string | null;
		/** A knockout replay: the window of steps, and how far through it the replay is. */
		replay?: { from: number; to: number; progress: number; mark: number } | null;
		over?: boolean;
		compact?: boolean;
	} = $props();

	let w = $state(500);
	let h = $state(260);
	const pad = $derived(compact ? { l: 4, r: 44, t: 8, b: 14 } : { l: 6, r: 52, t: 10, b: 18 });

	const view = $derived.by(() => {
		const from = replay ? replay.from : 0;
		const shownTo = replay ? replayStep({ step: replay.to, progress: replay.progress }, replay.to - replay.from) : Number.POSITIVE_INFINITY;
		const to = replay ? replay.to + 2 : Math.max(boutSteps, 1);
		const inWin = (s: number) => s >= from && s <= shownTo;
		const pts = thin(
			trace.points.filter((p) => inWin(p.step)),
			Math.max(80, Math.floor(w / 1.5)),
			(p) => p.mark
		);
		const hf = trace.hunterFills.filter((f) => inWin(f.step));
		const tf = trace.traderFills.filter((f) => inWin(f.step));
		let lo = Infinity;
		let hi = -Infinity;
		for (const p of pts) {
			lo = Math.min(lo, p.mark);
			hi = Math.max(hi, p.mark);
		}
		// The stop stays in view: the gap to it is the story.
		const stopNow = replay ? null : gap?.stop ?? null;
		const stops = replay ? trace.points.filter((p) => inWin(p.step) && p.stop != null).map((p) => p.stop!) : [];
		for (const v of [stopNow, ...stops.slice(-1), replay?.mark]) {
			if (v == null) continue;
			lo = Math.min(lo, v);
			hi = Math.max(hi, v);
		}
		if (fair != null && !replay) {
			lo = Math.min(lo, fair);
			hi = Math.max(hi, fair);
		}
		if (!Number.isFinite(lo)) {
			lo = 99;
			hi = 101;
		}
		const m = Math.max(0.25, (hi - lo) * 0.1);
		lo -= m;
		hi += m;
		const x = (s: number) => pad.l + ((s - from) / Math.max(1, to - from)) * (w - pad.l - pad.r);
		const y = (v: number) => pad.t + (1 - (v - lo) / (hi - lo)) * (h - pad.t - pad.b);
		const markPath = pts.map((p, i) => `${i ? 'L' : 'M'}${x(p.step).toFixed(1)},${y(p.mark).toFixed(1)}`).join('');
		// The stop moves when the Trader changes size: a stepped line, broken where it has none.
		let stopPath = '';
		let prev: number | null = null;
		for (const p of trace.points) {
			if (!inWin(p.step)) continue;
			if (p.stop == null) {
				prev = null;
				continue;
			}
			stopPath += prev == null ? `M${x(p.step).toFixed(1)},${y(p.stop).toFixed(1)}` : `H${x(p.step).toFixed(1)}V${y(p.stop).toFixed(1)}`;
			prev = p.stop;
		}
		const ticks = [lo + (hi - lo) * 0.2, (lo + hi) / 2, hi - (hi - lo) * 0.2];
		return { x, y, lo, hi, from, to, markPath, stopPath, hf, tf, ticks, last: pts.at(-1) ?? null };
	});

	const maxSize = $derived(Math.max(1, ...view.hf.map((f) => f.size)));
	const tri = (f: Fill) => {
		const s = 3.2 + 4.2 * Math.sqrt(f.size / maxSize);
		const cx = view.x(f.step);
		const cy = view.y(f.price);
		// A sell points down, a buy up.
		return f.side < 0 ? `M${cx - s},${cy - s * 0.7}L${cx + s},${cy - s * 0.7}L${cx},${cy + s * 0.9}Z` : `M${cx - s},${cy + s * 0.7}L${cx + s},${cy + s * 0.7}L${cx},${cy - s * 0.9}Z`;
	};
	const stopY = $derived(gap && !replay ? view.y(gap.stop) : null);
	const headY = $derived(view.last ? view.y(view.last.mark) : null);
	const headX = $derived(view.last ? view.x(view.last.step) : null);
</script>

<div class="plot" bind:clientWidth={w} bind:clientHeight={h}>
	<svg width={w} height={h} role="img" aria-label={gap ? `Mark ${price(view.last?.mark)}, stop ${price(gap.stop)}, ${gap.pct.toFixed(1)} % away` : `Mark ${price(view.last?.mark)}`}>
		{#each view.ticks as v, i (i)}
			<line class="grid" x1={pad.l} x2={w - pad.r} y1={view.y(v)} y2={view.y(v)} />
			<text class="axis" x={w - pad.r + 5} y={view.y(v) + 3.5}>{v.toFixed(v >= 1000 ? 0 : 1)}</text>
		{/each}
		{#if !replay}
			<rect class="ahead" x={view.x(step)} y={pad.t} width={Math.max(0, w - pad.r - view.x(step))} height={h - pad.t - pad.b} />
		{/if}
		{#if stopY != null && headY != null && headX != null}
			<!-- The gap: from the mark down (or up) to the stop, at the price's head. -->
			<rect class="gap" x={pad.l} y={Math.min(stopY, headY)} width={Math.max(0, headX - pad.l)} height={Math.abs(stopY - headY)} />
		{/if}
		{#if view.stopPath}<path class="stopline" d={view.stopPath} />{/if}
		{#if stopY != null}
			<line class="stopnow" x1={headX ?? pad.l} x2={w - pad.r} y1={stopY} y2={stopY} />
			<g transform="translate({w - pad.r + 2},{stopY})">
				<rect class="stoptag" x="0" y="-8" width={pad.r - 4} height="16" rx="3" />
				<text class="stoptext" x={(pad.r - 4) / 2} y="4" text-anchor="middle">{price(gap!.stop)}</text>
			</g>
		{/if}
		{#if fair != null && !replay && headX != null}
			<line class="fair" x1={Math.max(pad.l, headX - 46)} x2={headX + 10} y1={view.y(fair)} y2={view.y(fair)}><title>Fair value {price(fair)}</title></line>
		{/if}
		<path class="markline" d={view.markPath} />
		{#each view.tf as f, i (i)}
			<circle class="tfill" cx={view.x(f.step)} cy={view.y(f.price)} r={compact ? 2 : 2.6} style:fill={seatColor(traderSeat)} />
		{/each}
		{#each view.hf as f, i (i)}
			<path class="hfill" d={tri(f)} />
		{/each}
		{#if replay}
			<line class="stopnow" x1={pad.l} x2={w - pad.r} y1={view.y(replay.mark)} y2={view.y(replay.mark)} />
			<text class="kotext" x={w - pad.r - 4} y={view.y(replay.mark) - 6} text-anchor="end">liquidated at {price(replay.mark)}</text>
		{/if}
		{#if view.last && headX != null && headY != null}
			<circle class={['head', { live: !over && !replay }]} cx={headX} cy={headY} r="4" />
		{/if}
	</svg>
</div>

<style>
	.plot {
		position: relative;
		min-height: 0;
		min-width: 0;
		height: 100%;
		overflow: hidden;
	}
	svg {
		display: block;
	}
	.grid {
		stroke: var(--stage-line);
		stroke-width: 1;
	}
	.axis {
		fill: var(--text-3);
		font-size: 10.5px;
		font-variant-numeric: tabular-nums;
	}
	.ahead {
		fill: color-mix(in srgb, var(--text-3) 5%, transparent);
	}
	.gap {
		fill: color-mix(in srgb, var(--bad) 9%, transparent);
	}
	.stopline {
		fill: none;
		stroke: color-mix(in srgb, var(--bad) 55%, transparent);
		stroke-width: 1.4;
		stroke-dasharray: 5 4;
	}
	.stopnow {
		stroke: var(--bad);
		stroke-width: 1.8;
		stroke-dasharray: 7 5;
	}
	.stoptag {
		fill: var(--bad);
	}
	.stoptext {
		fill: #fff;
		font-size: 10.5px;
		font-weight: 800;
		font-variant-numeric: tabular-nums;
	}
	.fair {
		stroke: var(--text-3);
		stroke-width: 1.2;
		opacity: 0.8;
	}
	.markline {
		fill: none;
		stroke: var(--text);
		stroke-width: 1.7;
		stroke-linejoin: round;
	}
	.tfill {
		stroke: var(--stage-bg);
		stroke-width: 0.8;
	}
	.hfill {
		fill: var(--bad);
		stroke: color-mix(in srgb, var(--stage-bg) 70%, transparent);
		stroke-width: 0.8;
		opacity: 0.92;
	}
	.kotext {
		fill: var(--bad);
		font-size: 12px;
		font-weight: 800;
	}
	.head {
		fill: var(--text);
	}
	.head.live {
		animation: beat 1.4s ease-in-out infinite;
	}
	@keyframes beat {
		50% {
			opacity: 0.45;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.head.live {
			animation: none;
		}
	}
</style>
