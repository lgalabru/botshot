<script lang="ts">
	// The market through the match: the mark and fair value, the rings as bands, a flag for each
	// market event (drift, echo, whisper; a decoy's flag is hollow) and a dot per seat trade in the
	// seat's colour. Plain SVG, so the bands, flags and dots sit exactly where they belong.
	import { showClock } from '../../show/format.ts';
	import { seatColor } from '../../show/seats.ts';
	import type { TapeRow } from './types.ts';
	import { stackFlags, thin, type MarketFlag, type RingBand } from './view.ts';

	let {
		points,
		flags,
		bands,
		trades,
		now,
		mark,
		fair,
		over = false
	}: {
		points: { t: number; mark: number; fair: number }[];
		flags: MarketFlag[];
		bands: RingBand[];
		trades: TapeRow[];
		now: number;
		mark: number;
		fair: number;
		over?: boolean;
	} = $props();

	let w = $state(400);
	let h = $state(180);
	const pad = { l: 6, r: 46, t: 40, b: 16 };

	const view = $derived.by(() => {
		const pts = thin(points, Math.max(60, Math.floor(w / 2)), (p) => p.mark);
		const t0 = points[0]?.t ?? 0;
		const t1 = Math.max(t0 + 1, now, points.at(-1)?.t ?? 0);
		let lo = Infinity;
		let hi = -Infinity;
		for (const p of pts) {
			lo = Math.min(lo, p.mark, p.fair);
			hi = Math.max(hi, p.mark, p.fair);
		}
		if (!Number.isFinite(lo)) {
			lo = 99;
			hi = 101;
		}
		const m = Math.max(0.3, (hi - lo) * 0.08);
		lo -= m;
		hi += m;
		const x = (t: number) => pad.l + ((t - t0) / (t1 - t0)) * (w - pad.l - pad.r);
		const y = (v: number) => pad.t + (1 - (v - lo) / (hi - lo)) * (h - pad.t - pad.b);
		const path = (f: (p: (typeof pts)[number]) => number) => pts.map((p, i) => `${i ? 'L' : 'M'}${x(p.t).toFixed(1)},${y(f(p)).toFixed(1)}`).join('');
		const ticks = [lo + (hi - lo) * 0.15, (lo + hi) / 2, hi - (hi - lo) * 0.15];
		return { x, y, t0, t1, lo, hi, markPath: path((p) => p.mark), fairPath: path((p) => p.fair), ticks };
	});
	const shownTrades = $derived(trades.filter((t) => t.at_ms >= view.t0).slice(-1500));
	const shownFlags = $derived(stackFlags(flags.filter((f) => f.x >= view.t0), ((view.t1 - view.t0) / Math.max(1, w - pad.l - pad.r)) * 14));
	const LETTER: Record<string, string> = { drift: 'D', echo: 'E', whisper: 'W' };
	const last = $derived(points.at(-1));
</script>

<section class="market" aria-label="The market: mark and fair value">
	<header>
		<h3>SQZ <span class="mark num">{mark.toFixed(2)}</span></h3>
		<span class="legend">
			<i class="k mark-k"></i>mark
			<i class="k fair-k"></i>fair
			<i class="k dot-k"></i>seat trade
		</span>
	</header>
	<div class="plot" bind:clientWidth={w} bind:clientHeight={h}>
		<svg width={w} height={h} role="img" aria-label="Mark {mark.toFixed(2)}, fair value {fair.toFixed(2)}">
			{#each bands as b (b.ring)}
				<rect class={['band', { odd: b.ring % 2 === 1, open: b.open && !over }]} x={view.x(b.from)} y={pad.t - 4} width={Math.max(0, view.x(b.to) - view.x(b.from))} height={h - pad.t - pad.b + 4} />
				<text class="bandlabel" x={view.x(b.from) + 3} y={pad.t + 6}>R{b.ring}</text>
			{/each}
			{#each view.ticks as v, i (i)}
				<line class="grid" x1={pad.l} x2={w - pad.r} y1={view.y(v)} y2={view.y(v)} />
				<text class="axis" x={w - pad.r + 4} y={view.y(v) + 3}>{v.toFixed(1)}</text>
			{/each}
			{#each shownFlags as f, i (i)}
				<line class={['flag', f.kind]} x1={view.x(f.x)} x2={view.x(f.x)} y1={pad.t - 4 - f.level * 13} y2={h - pad.b} />
				<g transform="translate({view.x(f.x)},{pad.t - 10 - f.level * 13})">
					<circle class={['chip', f.kind, { decoy: f.decoy }]} r="6" />
					<text class="chiptext" text-anchor="middle" y="3">{LETTER[f.kind]}</text>
					<title>{f.text}</title>
				</g>
			{/each}
			<path class="fair" d={view.fairPath} />
			<path class="markline" d={view.markPath} />
			{#each shownTrades as t, i (i)}
				<circle class="trade" cx={view.x(t.at_ms)} cy={view.y(t.price)} r="2.8" style:fill={seatColor(t.seat_id)} />
			{/each}
			{#if last}
				<circle class={['head', { live: !over }]} cx={view.x(last.t)} cy={view.y(last.mark)} r="3.5" />
			{/if}
			<text class="axis" x={pad.l} y={h - 3}>{showClock(view.t0)}</text>
			<text class="axis" x={w - pad.r} y={h - 3} text-anchor="end">{showClock(view.t1)}</text>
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
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		color: var(--text-2);
	}
	.mark {
		margin-left: 0.3rem;
		font-size: 1.05rem;
		letter-spacing: 0;
		color: var(--text);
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
		border-top: 2px dashed var(--line);
	}
	.dot-k {
		width: 0.45rem;
		height: 0.45rem;
		border-radius: 50%;
		background: var(--seat-2);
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
	.band {
		fill: transparent;
	}
	.band.odd {
		fill: color-mix(in srgb, var(--text-3) 7%, transparent);
	}
	.band.open {
		fill: color-mix(in srgb, var(--danger) 7%, transparent);
	}
	.bandlabel {
		font-size: 9px;
		font-weight: 800;
		fill: var(--text-3);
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
	.flag {
		stroke-width: 1;
		stroke-dasharray: 2 2;
		opacity: 0.6;
	}
	.flag.drift,
	.chip.drift {
		stroke: #6aa9ff;
	}
	.flag.echo,
	.chip.echo {
		stroke: #c48cff;
	}
	.flag.whisper,
	.chip.whisper {
		stroke: #45d0c0;
	}
	.chip {
		stroke-width: 1.5;
		fill: var(--stage-panel);
	}
	.chip.drift:not(.decoy) {
		fill: #6aa9ff;
	}
	.chip.echo:not(.decoy) {
		fill: #c48cff;
	}
	.chip.whisper:not(.decoy) {
		fill: #45d0c0;
	}
	.chiptext {
		font-size: 8px;
		font-weight: 900;
		fill: #0b0f17;
	}
	.chip.decoy + .chiptext {
		fill: var(--text-2);
	}
	.fair {
		fill: none;
		stroke: var(--line);
		stroke-width: 1.3;
		stroke-dasharray: 4 3;
		opacity: 0.85;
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
