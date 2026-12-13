<script lang="ts">
	// Every seat's score through the match, one line in its colour, rings as bands, the cut line of
	// the ring in play as a dashed rule, and a cut seat's line ending in a cross.
	import { seatColor } from '../../show/seats.ts';
	import { credits, thin, type RingBand, type ScoreLine } from './view.ts';

	let {
		lines,
		bands,
		now,
		line,
		seatName,
		over = false
	}: {
		lines: ScoreLine[];
		bands: RingBand[];
		now: number;
		/** The cut line of the ring in play, or null. */
		line: number | null;
		seatName: (id: string | null) => string;
		over?: boolean;
	} = $props();

	let w = $state(400);
	let h = $state(180);
	const pad = { l: 6, r: 46, t: 14, b: 8 };

	const view = $derived.by(() => {
		const all = lines.flatMap((l) => l.points);
		const t0 = bands[0]?.from ?? all[0]?.[0] ?? 0;
		const t1 = Math.max(t0 + 1, now, ...all.map((p) => p[0]));
		let lo = Math.min(0, line ?? 0);
		let hi = Math.max(0, line ?? 0);
		for (const p of all) {
			lo = Math.min(lo, p[1]);
			hi = Math.max(hi, p[1]);
		}
		const m = Math.max(50, (hi - lo) * 0.08);
		lo -= m;
		hi += m;
		const x = (t: number) => pad.l + ((Math.max(t0, t) - t0) / (t1 - t0)) * (w - pad.l - pad.r);
		const y = (v: number) => pad.t + (1 - (v - lo) / (hi - lo)) * (h - pad.t - pad.b);
		const paths = lines.map((l) => {
			const pts = thin(
				l.points.filter((p) => p[0] >= t0),
				Math.max(40, Math.floor(w / 3)),
				(p) => p[1]
			);
			const d = pts.map((p, i) => `${i ? 'L' : 'M'}${x(p[0]).toFixed(1)},${y(p[1]).toFixed(1)}`).join('');
			const end = pts.at(-1);
			return { l, d, end: end ? { x: x(end[0]), y: y(end[1]) } : null };
		});
		const step = niceStep((hi - lo) / 3);
		const ticks: number[] = [];
		for (let v = Math.ceil(lo / step) * step; v <= hi; v += step) ticks.push(v);
		return { x, y, paths, ticks };
	});

	function niceStep(raw: number): number {
		const p = 10 ** Math.floor(Math.log10(Math.max(1, raw)));
		const n = raw / p;
		return (n < 1.5 ? 1 : n < 3 ? 2 : n < 7 ? 5 : 10) * p;
	}
</script>

<section class="scores" aria-label="Scores through the match">
	<header>
		<h3>Scores</h3>
		<span class="legend"><i class="cross">✕</i> cut {#if line != null && !over}<i class="k"></i> cut line now{/if}</span>
	</header>
	<div class="plot" bind:clientWidth={w} bind:clientHeight={h}>
		<svg width={w} height={h} role="img" aria-label="One line per seat">
			{#each bands as b (b.ring)}
				<rect class={['band', { odd: b.ring % 2 === 1, open: b.open && !over }]} x={view.x(b.from)} y={pad.t - 4} width={Math.max(0, view.x(b.to) - view.x(b.from))} height={h - pad.t - pad.b + 4} />
				<text class="bandlabel" x={view.x(b.from) + 3} y={pad.t + 5}>R{b.ring}</text>
			{/each}
			{#each view.ticks as v (v)}
				<line class={['grid', { zero: v === 0 }]} x1={pad.l} x2={w - pad.r} y1={view.y(v)} y2={view.y(v)} />
				<text class="axis" x={w - pad.r + 4} y={view.y(v) + 3}>{credits(v)}</text>
			{/each}
			{#if line != null && !over}
				<line class="cut" x1={pad.l} x2={w - pad.r} y1={view.y(line)} y2={view.y(line)} />
			{/if}
			{#each view.paths as p (p.l.seat_id)}
				<path class={['line', { gone: p.l.cut }]} d={p.d} style:stroke={seatColor(p.l.seat_id)}><title>{seatName(p.l.seat_id)}</title></path>
			{/each}
			{#each view.paths as p (p.l.seat_id)}
				{#if p.end}
					{#if p.l.cut}
						<g class="x" transform="translate({p.end.x},{p.end.y})" style:stroke={seatColor(p.l.seat_id)}>
							<line x1="-4" y1="-4" x2="4" y2="4" />
							<line x1="-4" y1="4" x2="4" y2="-4" />
						</g>
					{:else}
						<circle cx={p.end.x} cy={p.end.y} r="3" style:fill={seatColor(p.l.seat_id)} class="end" />
					{/if}
				{/if}
			{/each}
		</svg>
	</div>
</section>

<style>
	.scores {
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
	}
	h3 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.legend {
		display: flex;
		align-items: center;
		gap: 0.3rem;
		font-size: 0.68rem;
		color: var(--text-3);
	}
	.cross {
		font-style: normal;
		color: var(--danger);
		font-weight: 900;
	}
	.k {
		display: inline-block;
		width: 0.9rem;
		margin-left: 0.4rem;
		border-top: 2px dashed var(--danger);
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
	}
	.grid.zero {
		stroke: var(--text-3);
	}
	.axis {
		font-size: 9.5px;
		fill: var(--text-3);
		font-variant-numeric: tabular-nums;
	}
	.cut {
		stroke: var(--danger);
		stroke-width: 1.5;
		stroke-dasharray: 5 3;
	}
	.line {
		fill: none;
		stroke-width: 1.7;
		stroke-linejoin: round;
	}
	.line.gone {
		opacity: 0.5;
	}
	.x {
		stroke-width: 2.4;
		stroke-linecap: round;
	}
	.end {
		stroke: var(--stage-bg);
		stroke-width: 1;
	}
</style>
