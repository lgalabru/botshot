<script lang="ts">
	// Who is buying and who is selling: lots bought above the line, sold below, people bright and
	// backfill dim, over the whole match. Tip windows are shaded, and while a tip is out the panel
	// glows: informed flow is about to hit the book. Never which way the tip goes.
	import { showClock } from '../../show/format.ts';
	import { signedLots, type FlowBar, type JumpFlag, type TipWindow } from './view.ts';

	let {
		bars,
		bucketMs,
		jumps,
		tips,
		net,
		tipping,
		now,
		over = false,
		minSpanMs = 1
	}: {
		bars: FlowBar[];
		bucketMs: number;
		jumps: JumpFlag[];
		tips: TipWindow[];
		/** The crowd's net lots over the last 10 s. */
		net: number;
		tipping: boolean;
		now: number;
		over?: boolean;
		/** The shortest time the x axis spans. */
		minSpanMs?: number;
	} = $props();

	let w = $state(400);
	let h = $state(180);
	const pad = { l: 4, r: 30, t: 8, b: 14 };

	const view = $derived.by(() => {
		const t0 = bars[0]?.t ?? 0;
		const t1 = Math.max(t0 + bucketMs, t0 + minSpanMs, over ? (bars.at(-1)?.t ?? 0) + bucketMs : now);
		let top = 1;
		for (const b of bars) top = Math.max(top, b.buy + b.bfBuy, b.sell + b.bfSell);
		const x = (t: number) => pad.l + ((t - t0) / (t1 - t0)) * (w - pad.l - pad.r);
		const mid = pad.t + (h - pad.t - pad.b) / 2;
		const half = (h - pad.t - pad.b) / 2;
		const y = (lots: number) => (lots / top) * half;
		const bw = Math.max(1, ((w - pad.l - pad.r) * bucketMs) / (t1 - t0) - 1);
		return { x, y, mid, half, top, bw, t0, t1 };
	});
</script>

<section class={['chart', { tipping: tipping && !over }]} aria-label="Crowd flow: lots bought and sold over time">
	<header>
		<h3>Flow <span class={['v', 'num', net > 0 ? 'up' : net < 0 ? 'down' : '']}>{signedLots(net)}</span><span class="sub">net lots, last 10 s</span></h3>
		<span class="legend">
			<i class="k people-k"></i>people
			<i class="k bf-k"></i>backfill
		</span>
	</header>
	<div class="plot" bind:clientWidth={w} bind:clientHeight={h}>
		<svg width={w} height={h} role="img" aria-label="Net crowd flow {signedLots(net)} lots in the last 10 seconds">
			{#each tips as tw (tw.id)}
				<rect class="tipwin" x={view.x(tw.from)} y={pad.t} width={Math.max(1, view.x(Math.min(tw.to, view.t1)) - view.x(tw.from))} height={h - pad.t - pad.b} />
			{/each}
			<line class="zero" x1={pad.l} x2={w - pad.r} y1={view.mid} y2={view.mid} />
			{#each bars as b (b.t)}
				{@const x = view.x(b.t)}
				<rect class="bf buy" {x} y={view.mid - view.y(b.buy + b.bfBuy)} width={view.bw} height={view.y(b.bfBuy)} />
				<rect class="people buy" {x} y={view.mid - view.y(b.buy)} width={view.bw} height={view.y(b.buy)} />
				<rect class="bf sell" {x} y={view.mid + view.y(b.sell)} width={view.bw} height={view.y(b.bfSell)} />
				<rect class="people sell" {x} y={view.mid} width={view.bw} height={view.y(b.sell)} />
			{/each}
			{#each jumps as j (j.id)}
				<line class={['flag', j.pct >= 0 ? 'up' : 'down']} x1={view.x(j.t)} x2={view.x(j.t)} y1={pad.t} y2={h - pad.b} />
			{/each}
			<text class="axis" x={w - pad.r + 4} y={pad.t + 8}>buy</text>
			<text class="axis" x={w - pad.r + 4} y={h - pad.b - 2}>sell</text>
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
		transition:
			border-color 0.4s ease,
			box-shadow 0.4s ease;
	}
	.chart.tipping {
		border-color: var(--tip);
		box-shadow:
			0 0 0 1px var(--tip),
			0 0 26px color-mix(in srgb, var(--tip) 35%, transparent);
		background: linear-gradient(180deg, color-mix(in srgb, var(--tip) 10%, var(--stage-panel)), var(--stage-panel));
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.5rem;
		min-width: 0;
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
	.v {
		margin-left: 0.3rem;
		font-size: 1.05rem;
		letter-spacing: 0;
		color: var(--text);
	}
	.v.up {
		color: var(--up);
	}
	.v.down {
		color: var(--down);
	}
	.sub {
		margin-left: 0.35rem;
		font-size: 0.66rem;
		font-weight: 600;
		letter-spacing: 0;
		text-transform: none;
		color: var(--text-3);
	}
	.legend {
		display: flex;
		align-items: center;
		gap: 0.25rem;
		font-size: 0.66rem;
		color: var(--text-3);
		white-space: nowrap;
	}
	.k {
		display: inline-block;
		width: 0.6rem;
		height: 0.6rem;
		margin-left: 0.3rem;
		border-radius: 2px;
	}
	.people-k {
		background: var(--up);
	}
	.bf-k {
		background: color-mix(in srgb, var(--text-3) 50%, transparent);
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
	.tipwin {
		fill: color-mix(in srgb, var(--tip) 14%, transparent);
	}
	.zero {
		stroke: var(--text-3);
		stroke-width: 1;
	}
	.people.buy {
		fill: var(--up);
	}
	.people.sell {
		fill: var(--down);
	}
	.bf {
		fill: color-mix(in srgb, var(--text-3) 45%, transparent);
	}
	.flag {
		stroke-width: 1.2;
		stroke-dasharray: 3 2;
	}
	.flag.up {
		stroke: var(--up);
	}
	.flag.down {
		stroke: var(--down);
	}
	.axis {
		font-size: 9.5px;
		fill: var(--text-3);
		font-variant-numeric: tabular-nums;
	}
	@container po (max-width: 600px) {
		.sub {
			display: none;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.chart {
			transition: none;
		}
	}
</style>
