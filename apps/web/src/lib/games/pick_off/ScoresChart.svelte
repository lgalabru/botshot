<script lang="ts">
	// Every maker's score through the match, one line each in its seat colour, with a flag at each
	// jump so a step down reads as a pick-off.
	import { showClock } from '../../show/format.ts';
	import { seatColor } from '../../show/seats.ts';
	import { thin, type JumpFlag, type ScoreLine } from './view.ts';

	let {
		lines,
		jumps,
		now,
		mySeatId = null,
		over = false,
		minSpanMs = 1
	}: {
		lines: ScoreLine[];
		jumps: JumpFlag[];
		now: number;
		mySeatId?: string | null;
		over?: boolean;
		/** The shortest time the x axis spans. */
		minSpanMs?: number;
	} = $props();

	let w = $state(400);
	let h = $state(180);
	const pad = { l: 4, r: 42, t: 8, b: 14 };

	const view = $derived.by(() => {
		let t0 = Infinity;
		let t1 = -Infinity;
		let lo = 0;
		let hi = 0;
		for (const l of lines)
			for (const [t, v] of l.points) {
				t0 = Math.min(t0, t);
				t1 = Math.max(t1, t);
				lo = Math.min(lo, v);
				hi = Math.max(hi, v);
			}
		if (!Number.isFinite(t0)) {
			t0 = 0;
			t1 = 1;
		}
		if (!over) t1 = Math.max(t1, now);
		t1 = Math.max(t1, t0 + minSpanMs);
		const m = Math.max(1, (hi - lo) * 0.08);
		lo -= m;
		hi += m;
		const x = (t: number) => pad.l + ((t - t0) / (t1 - t0)) * (w - pad.l - pad.r);
		const y = (v: number) => pad.t + (1 - (v - lo) / (hi - lo)) * (h - pad.t - pad.b);
		const paths = lines.map((l) => {
			const pts = thin(l.points, Math.max(40, Math.floor(w / 3)), (p) => p[1]);
			return { seat_id: l.seat_id, d: pts.map((p, i) => `${i ? 'L' : 'M'}${x(p[0]).toFixed(1)},${y(p[1]).toFixed(1)}`).join(''), last: l.points.at(-1) ?? null };
		});
		return { x, y, t0, t1, lo, hi, paths };
	});
	const nice = (v: number) => (Math.abs(v) >= 100 ? Math.round(v).toString() : v.toFixed(0));
</script>

<section class="chart" aria-label="Each maker's score over time">
	<header>
		<h3>Scores <span class="sub">profit + flow bonus</span></h3>
	</header>
	<div class="plot" bind:clientWidth={w} bind:clientHeight={h}>
		<svg width={w} height={h} role="img" aria-label="Scores">
			<line class="zero" x1={pad.l} x2={w - pad.r} y1={view.y(0)} y2={view.y(0)} />
			<text class="axis" x={w - pad.r + 4} y={view.y(0) + 3}>0</text>
			<text class="axis" x={w - pad.r + 4} y={pad.t + 8}>{nice(view.hi)}</text>
			<text class="axis" x={w - pad.r + 4} y={h - pad.b}>{nice(view.lo)}</text>
			{#each jumps as j (j.id)}
				<line class="flag" x1={view.x(j.t)} x2={view.x(j.t)} y1={pad.t} y2={h - pad.b} />
			{/each}
			{#each view.paths as p (p.seat_id)}
				<path class={['line', { me: p.seat_id === mySeatId }]} d={p.d} style:stroke={seatColor(p.seat_id)} />
				{#if p.last}<circle cx={view.x(p.last[0])} cy={view.y(p.last[1])} r="3" style:fill={seatColor(p.seat_id)} />{/if}
			{/each}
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
	h3 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
	}
	.sub {
		margin-left: 0.35rem;
		font-size: 0.66rem;
		font-weight: 600;
		letter-spacing: 0;
		text-transform: none;
		color: var(--text-3);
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
	.zero {
		stroke: var(--text-3);
		stroke-dasharray: 4 3;
	}
	.flag {
		stroke: color-mix(in srgb, var(--text-3) 60%, transparent);
		stroke-dasharray: 3 2;
	}
	.line {
		fill: none;
		stroke-width: 1.7;
		stroke-linejoin: round;
	}
	.line.me {
		stroke-width: 3;
	}
	.axis {
		font-size: 9.5px;
		fill: var(--text-3);
		font-variant-numeric: tabular-nums;
	}
</style>
