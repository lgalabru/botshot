<script lang="ts">
	// The market as a strip under the prompts: the mark through the heat with a tick per turn (a
	// void turn in red) and, once the heat ends, the fair value it was scored at; beside it where
	// each seat's copies stand, long or short, in the seat's colour.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { FpPublic } from './types.ts';
	import { pct, price, type StripData } from './view.ts';

	let {
		strip,
		pub,
		heatMs,
		seatName,
		over
	}: {
		strip: StripData;
		pub: FpPublic;
		heatMs: number;
		seatName: (id: string | null) => string;
		over: boolean;
	} = $props();

	let w = $state(600);
	let h = $state(110);
	const pad = { l: 6, r: 52, t: 10, b: 16 };
	const t0 = $derived(strip.marks[0]?.[0] ?? 0);
	const x = (t: number) => pad.l + ((t - t0) / Math.max(1, heatMs)) * (w - pad.l - pad.r);
	const range = $derived.by(() => {
		const ys = strip.marks.map((p) => p[1]);
		if (strip.fair != null) ys.push(strip.fair);
		if (!ys.length) return [99, 101] as const;
		let lo = Math.min(...ys);
		let hi = Math.max(...ys);
		const mid = (lo + hi) / 2;
		const half = Math.max((hi - lo) / 2, mid * 0.004);
		lo = mid - half * 1.15;
		hi = mid + half * 1.15;
		return [lo, hi] as const;
	});
	const y = (v: number) => pad.t + (1 - (v - range[0]) / (range[1] - range[0])) * (h - pad.t - pad.b);
	const path = $derived(strip.marks.map((p, i) => `${i ? 'L' : 'M'}${x(p[0]).toFixed(1)},${y(p[1]).toFixed(1)}`).join(''));
	const area = $derived(strip.marks.length ? `${path}L${x(strip.marks[strip.marks.length - 1][0]).toFixed(1)},${h - pad.b}L${x(t0).toFixed(1)},${h - pad.b}Z` : '');
	const last = $derived(strip.marks[strip.marks.length - 1] ?? null);
	const mark = $derived(pub.market?.mark ?? last?.[1] ?? null);
	const change = $derived(pub.market?.change_heat ?? (strip.start && last ? last[1] / strip.start - 1 : 0));
	const up = $derived(change >= 0);
	const positions = $derived(
		pub.seats
			.filter((s) => s.copies.length && s.status !== 'out')
			.map((s) => ({ id: s.seat_id, pos: s.copies.reduce((a, c) => a + c.pos, 0) / s.copies.length, quoting: s.copies.some((c) => c.quote) }))
	);
	const heatOn = $derived(pub.clock.phase === 'heat');
</script>

<section class="strip" aria-label="The market">
	<div class="head">
		<span class="label">INK{#if strip.heat}{' · '}heat {strip.heat}{/if}</span>
		{#if mark != null}<span class="mark num">{price(mark)}</span>{/if}
		<span class={['chg', 'num', up ? 'up' : 'down']}>{pct(change)}</span>
		{#if strip.fair != null}<span class="fair num">scored at {price(strip.fair)}</span>{:else if !heatOn}<span class="fair">{over ? 'final heat' : 'between heats'}</span>{/if}
	</div>
	<div class="body">
		<div class="chart" bind:clientWidth={w} bind:clientHeight={h}>
			<svg width={w} height={h} viewBox="0 0 {w} {h}" role="img" aria-label="The mark through the heat">
				{#each strip.turns as t (t)}
					<line class={['turn', { void: strip.voids.includes(t) }]} x1={x(t)} x2={x(t)} y1={h - pad.b + 2} y2={h - pad.b + (strip.voids.includes(t) ? 12 : 7)} />
				{/each}
				<line class="base" x1={pad.l} x2={w - pad.r} y1={h - pad.b} y2={h - pad.b} />
				{#if strip.start != null}<line class="open" x1={pad.l} x2={w - pad.r} y1={y(strip.start)} y2={y(strip.start)} />{/if}
				{#if area}<path class={['area', up ? 'up' : 'down']} d={area} />{/if}
				{#if path}<path class={['line', up ? 'up' : 'down']} d={path} />{/if}
				{#if strip.fair != null}
					<line class="fairline" x1={pad.l} x2={w - pad.r} y1={y(strip.fair)} y2={y(strip.fair)} />
				{/if}
				{#if last && heatOn}<circle class="now" cx={x(last[0])} cy={y(last[1])} r="3.5" />{/if}
				<text class="ax" x={w - pad.r + 4} y={pad.t + 8}>{price(range[1])}</text>
				<text class="ax" x={w - pad.r + 4} y={h - pad.b}>{price(range[0])}</text>
			</svg>
		</div>
		{#if positions.length}
			<ol class="pos" aria-label="Where each seat's copies stand">
				{#each positions as p (p.id)}
					<li title={`${seatName(p.id)}: ${Math.round(p.pos * 100)}% of the largest position`}>
						<SeatAvatar seatId={p.id} size={14} />
						<span class="track"><span class="mid"></span><span class="fill" style:background={seatColor(p.id)} style:left="{p.pos < 0 ? 50 + p.pos * 50 : 50}%" style:width="{Math.abs(p.pos) * 50}%"></span></span>
					</li>
				{/each}
			</ol>
		{/if}
	</div>
</section>

<style>
	.strip {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.2rem;
		min-height: 0;
		min-width: 0;
		padding: 0.4rem 0.65rem 0.35rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
	}
	.head {
		display: flex;
		align-items: baseline;
		gap: 0.6rem;
		white-space: nowrap;
		min-width: 0;
		overflow: hidden;
	}
	.label {
		font-size: 0.68rem;
		font-weight: 900;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.mark {
		font-family: var(--display);
		font-weight: 900;
		font-size: 1.15rem;
	}
	.chg {
		font-weight: 800;
		font-size: 0.85rem;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--down);
	}
	.fair {
		font-size: 0.75rem;
		color: var(--text-3);
	}
	.body {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 11rem);
		gap: 0.7rem;
		min-height: 0;
	}
	.chart {
		min-height: 0;
		min-width: 0;
		overflow: hidden;
	}
	svg {
		display: block;
	}
	.turn {
		stroke: var(--text-3);
		stroke-width: 1;
	}
	.turn.void {
		stroke: var(--bad);
		stroke-width: 2;
	}
	.base {
		stroke: var(--axis);
	}
	.open {
		stroke: var(--text-3);
		stroke-dasharray: 2 4;
		opacity: 0.6;
	}
	.line {
		fill: none;
		stroke-width: 2;
		stroke-linejoin: round;
	}
	.line.up {
		stroke: var(--up);
	}
	.line.down {
		stroke: var(--down);
	}
	.area.up {
		fill: color-mix(in srgb, var(--up) 10%, transparent);
	}
	.area.down {
		fill: color-mix(in srgb, var(--down) 10%, transparent);
	}
	.fairline {
		stroke: var(--gold);
		stroke-width: 1.5;
		stroke-dasharray: 6 4;
	}
	.now {
		fill: var(--text);
	}
	.ax {
		fill: var(--text-3);
		font-size: 10px;
		font-variant-numeric: tabular-nums;
	}
	.pos {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		align-content: center;
		gap: 3px;
		min-height: 0;
		overflow: hidden;
	}
	.pos li {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		gap: 0.35rem;
		align-items: center;
	}
	.track {
		position: relative;
		height: 6px;
		border-radius: 3px;
		background: color-mix(in srgb, var(--surface-3) 80%, transparent);
	}
	.mid {
		position: absolute;
		left: 50%;
		top: -2px;
		bottom: -2px;
		width: 1px;
		background: var(--axis);
	}
	.fill {
		position: absolute;
		top: 0;
		bottom: 0;
		border-radius: 3px;
		transition:
			left 0.4s ease,
			width 0.4s ease;
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	@media (prefers-reduced-motion: reduce) {
		.fill {
			transition: none;
		}
	}
</style>
