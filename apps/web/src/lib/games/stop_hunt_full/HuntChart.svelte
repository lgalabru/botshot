<script lang="ts">
	// One market: the mark, the Trader's stop as a dashed red line the Hunter is pushing the price
	// toward, the gap between them as a red band at the price's head, fair value now as a thin grey
	// tick, the Hunter's fills as red triangles (down for a sell) and the Trader's as dots in its
	// colour. The window rolls with the bout so the latest steps keep their detail. A stop too far
	// from the price to share its scale is drawn at the edge with its price. During a knockout the
	// chart zooms to the Hunter's last twenty steps and replays them. Plain SVG.
	import { seatColor } from '../../show/seats.ts';
	import type { Fill } from './types.ts';
	import { chartWindow, price, replayStep, stopNear, thin, type MarketTrace, type StopGap } from './view.ts';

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

	const uid = $props.id();
	let w = $state(500);
	let h = $state(260);
	const pad = $derived(compact ? { l: 4, r: 48, t: 10, b: 16 } : { l: 6, r: 56, t: 12, b: 18 });

	const view = $derived.by(() => {
		const lastStep = trace.points.at(-1)?.step ?? step;
		const win = replay ? { from: replay.from, to: replay.to + 2 } : chartWindow(Math.max(step, lastStep), boutSteps);
		const shownTo = replay ? replayStep({ step: replay.to, progress: replay.progress }, replay.to - replay.from) : Number.POSITIVE_INFINITY;
		const inWin = (s: number) => s >= win.from && s <= shownTo && s <= win.to;
		const pts = thin(
			trace.points.filter((p) => inWin(p.step)),
			Math.max(80, Math.floor(w / 1.5)),
			(p) => p.mark
		);
		const hf = trace.hunterFills.filter((f) => inWin(f.step));
		const tf = trace.traderFills.filter((f) => inWin(f.step));
		const last = pts.at(-1) ?? null;
		const ref = last?.mark ?? 100;
		let lo = Infinity;
		let hi = -Infinity;
		const take = (v: number | null | undefined) => {
			if (v == null || !Number.isFinite(v)) return;
			lo = Math.min(lo, v);
			hi = Math.max(hi, v);
		};
		for (const p of pts) take(p.mark);
		for (const f of hf) take(f.price);
		// The stop is the story: on the scale whenever it is near enough to read against the price.
		const stopNow = replay ? null : (gap?.stop ?? null);
		const stopOn = stopNear(stopNow, ref);
		if (stopOn) take(stopNow);
		if (replay) {
			take(replay.mark);
			const lastStop = trace.points.filter((p) => inWin(p.step) && stopNear(p.stop, p.mark)).at(-1)?.stop;
			take(lastStop);
		}
		if (fair != null && !replay && stopNear(fair, ref)) take(fair);
		if (!Number.isFinite(lo)) {
			lo = ref - 1;
			hi = ref + 1;
		}
		const m = Math.max(ref * 0.002, (hi - lo) * 0.08);
		lo -= m;
		hi += m;
		const x = (s: number) => pad.l + ((s - win.from) / Math.max(1, win.to - win.from)) * (w - pad.l - pad.r);
		const y = (v: number) => pad.t + (1 - (v - lo) / (hi - lo)) * (h - pad.t - pad.b);
		const markPath = pts.map((p, i) => `${i ? 'L' : 'M'}${x(p.step).toFixed(1)},${y(p.mark).toFixed(1)}`).join('');
		// The stop moves when the Trader changes size: a stepped line, broken where it has none or
		// where it is off the scale.
		let stopPath = '';
		let open = false;
		for (const p of trace.points) {
			if (!inWin(p.step)) continue;
			if (p.stop == null || p.stop < lo || p.stop > hi) {
				open = false;
				continue;
			}
			stopPath += open ? `H${x(p.step).toFixed(1)}V${y(p.stop).toFixed(1)}` : `M${x(p.step).toFixed(1)},${y(p.stop).toFixed(1)}`;
			open = true;
		}
		const ticks = [lo + (hi - lo) * 0.2, (lo + hi) / 2, hi - (hi - lo) * 0.2];
		return { x, y, lo, hi, win, markPath, stopPath, hf, tf, ticks, last, stopOn, stopNow };
	});

	const maxSize = $derived(Math.max(1, ...view.hf.map((f) => f.size)));
	const tri = (f: Fill) => {
		const s = 3 + 4.5 * Math.sqrt(f.size / maxSize);
		const cx = view.x(f.step);
		const cy = view.y(f.price);
		// A sell points down, a buy up.
		return f.side < 0 ? `M${cx - s},${cy - s * 0.7}L${cx + s},${cy - s * 0.7}L${cx},${cy + s * 0.9}Z` : `M${cx - s},${cy + s * 0.7}L${cx + s},${cy + s * 0.7}L${cx},${cy - s * 0.9}Z`;
	};
	const headY = $derived(view.last ? view.y(view.last.mark) : null);
	const headX = $derived(view.last ? view.x(view.last.step) : null);
	// The stop's line on the scale, or the edge it lies beyond.
	const stopY = $derived.by(() => {
		if (replay || !gap) return null;
		if (view.stopOn) return view.y(gap.stop);
		return gap.toward === 'down' ? h - pad.b : pad.t;
	});
	const plotRight = $derived(w - pad.r);
	// Where the price and stop tags sit on the axis: tick labels there would be covered.
	const markTagY = $derived(headY == null || replay ? null : Math.max(pad.t + 8, Math.min(h - pad.b - 8, headY)));
	// Close to the stop the two tags would overlap just when the gap matters most: spread them
	// around their midpoint, the stop on its own side (below the mark for a long).
	const tagYs = $derived.by((): { mark: number | null; stop: number | null } => {
		if (markTagY == null || stopY == null || !gap || Math.abs(markTagY - stopY) >= 17) return { mark: markTagY, stop: stopY };
		const mid = (markTagY + stopY) / 2;
		const down = gap.toward === 'down' ? 1 : -1;
		let mark = mid - down * 8.5;
		let stop = mid + down * 8.5;
		const shift = Math.max(0, Math.max(mark, stop) - (h - pad.b + 6)) - Math.max(0, pad.t - 6 - Math.min(mark, stop));
		mark -= shift;
		stop -= shift;
		return { mark, stop };
	});
	const tags = $derived([tagYs.mark, tagYs.stop, replay ? view.y(replay.mark) : null].filter((y): y is number => y != null));
</script>

<div class="plot" bind:clientWidth={w} bind:clientHeight={h}>
	<svg width={w} height={h} role="img" aria-label={gap ? `Mark ${price(view.last?.mark)}, stop ${price(gap.stop)}, ${gap.pct.toFixed(1)} % away` : `Mark ${price(view.last?.mark)}`}>
		<defs>
			<linearGradient id="{uid}-fade" x1="0" x2="0" y1={gap?.toward === 'up' ? '1' : '0'} y2={gap?.toward === 'up' ? '0' : '1'}>
				<stop offset="0" stop-color="var(--bad)" stop-opacity="0.04" />
				<stop offset="1" stop-color="var(--bad)" stop-opacity="0.22" />
			</linearGradient>
			<clipPath id="{uid}-clip"><rect x={pad.l} y={pad.t - 2} width={Math.max(0, plotRight - pad.l)} height={Math.max(0, h - pad.t - pad.b + 4)} /></clipPath>
		</defs>
		{#each view.ticks as v, i (i)}
			{@const ty = view.y(v)}
			<line class="grid" x1={pad.l} x2={plotRight} y1={ty} y2={ty} />
			{#if !tags.some((y) => Math.abs(y - ty) < 15)}<text class="axis" x={plotRight + 5} y={ty + 3.5}>{v.toFixed(v >= 1000 ? 0 : 2)}</text>{/if}
		{/each}
		<g clip-path="url(#{uid}-clip)">
			{#if stopY != null && headY != null && headX != null && plotRight - headX > 8}
				<!-- The gap: the ground between the price and the stop that the Hunter must cover. -->
				<rect class={['gap', { far: !view.stopOn }]} x={headX + 4} y={Math.min(stopY, headY)} width={plotRight - headX - 4} height={Math.max(1, Math.abs(stopY - headY))} fill="url(#{uid}-fade)" />
				<line class="gapedge" x1={headX + 10} x2={headX + 10} y1={headY} y2={stopY} />
			{/if}
			{#if view.stopPath}<path class="stopline" d={view.stopPath} />{/if}
			{#if stopY != null && view.stopOn}
				<line class="stopnow" x1={headX ?? pad.l} x2={plotRight} y1={stopY} y2={stopY} />
			{/if}
			{#if fair != null && !replay && headX != null && fair >= view.lo && fair <= view.hi}
				<line class="fair" x1={Math.max(pad.l, headX - 60)} x2={Math.min(plotRight, headX + 18)} y1={view.y(fair)} y2={view.y(fair)}><title>Fair value {price(fair)}</title></line>
				<text class="fairtext" x={Math.max(pad.l + 2, headX - 60)} y={view.y(fair) - 4}>fair</text>
			{/if}
			<path class="markline" d={view.markPath} />
			{#each view.tf as f (`${f.step}:${f.side}`)}
				<circle class="tfill" cx={view.x(f.step)} cy={view.y(f.price)} r={compact ? 2.2 : 2.8} style:fill={seatColor(traderSeat)} />
			{/each}
			{#each view.hf as f (`${f.step}:${f.side}`)}
				<path class="hfill" d={tri(f)} />
			{/each}
			{#if replay}
				<line class="stopnow" x1={pad.l} x2={plotRight} y1={view.y(replay.mark)} y2={view.y(replay.mark)} />
			{/if}
			{#if view.last && headX != null && headY != null}
				<circle class={['head', { live: !over && !replay }]} cx={headX} cy={headY} r="4" />
			{/if}
		</g>
		{#if stopY != null && gap}
			<g transform="translate({plotRight + 2},{tagYs.stop ?? stopY})">
				<rect class="stoptag" x="0" y="-8" width={pad.r - 4} height="16" rx="3" />
				<text class="stoptext" x={(pad.r - 4) / 2} y="4" text-anchor="middle">{view.stopOn ? '' : gap.toward === 'down' ? '▼' : '▲'}{price(gap.stop)}</text>
			</g>
		{/if}
		{#if replay}
			<g transform="translate({plotRight + 2},{view.y(replay.mark)})">
				<rect class="stoptag" x="0" y="-8" width={pad.r - 4} height="16" rx="3" />
				<text class="stoptext" x={(pad.r - 4) / 2} y="4" text-anchor="middle">{price(replay.mark)}</text>
			</g>
		{/if}
		{#if tagYs.mark != null && view.last}
			<g transform="translate({plotRight + 2},{tagYs.mark})">
				<rect class="marktag" x="0" y="-8" width={pad.r - 4} height="16" rx="3" />
				<text class="marktext" x={(pad.r - 4) / 2} y="4" text-anchor="middle">{price(view.last.mark)}</text>
			</g>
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
		position: absolute;
		inset: 0;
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
	.gap.far {
		opacity: 0.6;
	}
	.gapedge {
		stroke: color-mix(in srgb, var(--bad) 75%, transparent);
		stroke-width: 2;
		stroke-dasharray: 2 3;
	}
	.fairtext {
		fill: var(--text-3);
		font-size: 9.5px;
		letter-spacing: 0.06em;
	}
	.stopline {
		fill: none;
		stroke: color-mix(in srgb, var(--bad) 50%, transparent);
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
	.stoptext,
	.marktext {
		fill: #fff;
		font-size: 10.5px;
		font-weight: 800;
		font-variant-numeric: tabular-nums;
	}
	.marktag {
		fill: var(--surface-3);
		stroke: var(--border-strong);
	}
	.marktext {
		fill: var(--text);
	}
	.fair {
		stroke: var(--text-3);
		stroke-width: 1.2;
		opacity: 0.85;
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
		opacity: 0.9;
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
