<script lang="ts">
	// The signature of training: val on the hidden tape, one step line per kitchen across the
	// whole of training, a dot where each upload scored and a cross where one failed, last year's
	// recipe as the gold line to beat, a tick per tasting and the next one counting down. Plain
	// SVG so labels, ticks and marks sit exactly where they belong.
	import { countdownText } from '../../show/format.ts';
	import { seatColor } from '../../show/seats.ts';
	import type { SeatView } from './types.ts';
	import { checkWords, valText, type UploadMark, type ValLine } from './view.ts';

	let {
		lines,
		marks,
		tastings,
		seats,
		from,
		to,
		now,
		k,
		nextInMs,
		over = false,
		mySeatId = null
	}: {
		lines: ValLine[];
		marks: UploadMark[];
		/** Each tasting's time on the show clock. */
		tastings: number[];
		seats: SeatView[];
		/** Training's start and end on the show clock: the chart's width. */
		from: number;
		to: number;
		now: number;
		/** Tastings opened. */
		k: number;
		nextInMs: number | null;
		/** Training is finished: nothing looks live. */
		over?: boolean;
		mySeatId?: string | null;
	} = $props();

	let w = $state(800);
	let h = $state(320);
	// The right margin holds each line's end label: its val and as much of the name as fits.
	const pad = $derived({ l: 44, r: w >= 640 ? 200 : w >= 440 ? 160 : 120, t: 26, b: 22 });
	const nameRoom = $derived(w >= 640 ? 16 : w >= 440 ? 11 : 5);
	const clip = (name: string) => (name.length > nameRoom ? `${name.slice(0, nameRoom - 1).trimEnd()}…` : name);
	const nameOf = (id: string) => seats.find((s) => s.seat_id === id)?.name ?? id;
	const outOf = (id: string) => seats.find((s) => s.seat_id === id)?.status === 'out';

	const view = $derived.by(() => {
		let lo = 0;
		let hi = 0;
		for (const l of lines) for (const [, y] of l.points) ((lo = Math.min(lo, y)), (hi = Math.max(hi, y)));
		for (const m of marks) if (!m.failed) ((lo = Math.min(lo, m.y)), (hi = Math.max(hi, m.y)));
		if (hi - lo < 1) hi = lo + 1;
		const m = (hi - lo) * 0.1;
		lo -= m;
		hi += m;
		const t0 = from;
		const t1 = Math.max(to, from + 1);
		const tNow = Math.min(t1, Math.max(t0, now));
		const x = (t: number) => pad.l + ((Math.min(t1, Math.max(t0, t)) - t0) / (t1 - t0)) * (w - pad.l - pad.r);
		const y = (v: number) => pad.t + (1 - (v - lo) / (hi - lo)) * (h - pad.t - pad.b);
		// Gridlines at round numbers.
		const raw = (hi - lo) / 4;
		const mag = 10 ** Math.floor(Math.log10(raw));
		const stepV = [1, 2, 2.5, 5, 10].map((f) => f * mag).find((s) => s >= raw) ?? raw;
		const ticks: number[] = [];
		for (let v = Math.ceil(lo / stepV) * stepV; v <= hi; v += stepV) ticks.push(Math.round(v * 1000) / 1000);
		return { x, y, t0, t1, tNow, lo, hi, ticks };
	});

	/** A step line: each value holds until the next, and the last runs to now. */
	function stepPath(points: [number, number][]): string {
		if (!points.length) return '';
		let d = '';
		points.forEach(([t, v], i) => {
			const X = view.x(t).toFixed(1);
			const Y = view.y(v).toFixed(1);
			d += i === 0 ? `M${X},${Y}` : `H${X}V${Y}`;
		});
		return `${d}H${view.x(view.tNow).toFixed(1)}`;
	}

	const drawn = $derived(
		lines
			.filter((l) => l.points.length)
			.map((l) => ({ ...l, d: stepPath(l.points), last: l.points[l.points.length - 1][1], out: outOf(l.seat_id) }))
			// The benchmark and the viewer's own line on top.
			.sort((a, b) => Number(a.benchmark) - Number(b.benchmark) || Number(a.seat_id === mySeatId) - Number(b.seat_id === mySeatId))
	);

	/** End labels, pushed apart so none overlap. */
	const labels = $derived.by(() => {
		const gap = 13;
		// A narrow chart labels only the leaders, the line to beat and the viewer's own line.
		const keep = w >= 440 ? null : new Set([...drawn].filter((l) => !l.benchmark).sort((a, b) => b.last - a.last).slice(0, 3).map((l) => l.seat_id));
		const items = drawn.filter((l) => !l.out && (!keep || keep.has(l.seat_id) || l.benchmark || l.seat_id === mySeatId)).map((l) => ({ id: l.seat_id, want: view.y(l.last), y: view.y(l.last), val: l.last, benchmark: l.benchmark }));
		items.sort((a, b) => a.want - b.want);
		for (let i = 1; i < items.length; i++) items[i].y = Math.max(items[i].y, items[i - 1].y + gap);
		const bottom = h - pad.b;
		for (let i = items.length - 1; i >= 0; i--) {
			const limit = i === items.length - 1 ? bottom : items[i + 1].y - gap;
			items[i].y = Math.min(items[i].y, limit);
		}
		return items;
	});

	const nextAt = $derived(k < tastings.length ? tastings[k] : null);
	const zeroIn = $derived(view.lo < 0 && view.hi > 0);
</script>

<section class="val" aria-label="Validation score on the hidden tape, by kitchen">
	<header>
		<h3>Val on the hidden tape <span class="unit">credits a slice</span></h3>
		<span class="legend">
			<i class="k dot"></i>upload scored
			<i class="k cross">✕</i>failed
			<i class="k bench"></i>last year's recipe
		</span>
	</header>
	<div class="plot" bind:clientWidth={w} bind:clientHeight={h}>
		<svg width={w} height={h} role="img" aria-label="Validation lines for {drawn.length} kitchens after {k} tastings">
			<rect class="future" x={view.x(view.tNow)} y={pad.t} width={Math.max(0, view.x(view.t1) - view.x(view.tNow))} height={h - pad.t - pad.b} />
			{#each drawn.length ? view.ticks : [] as v (v)}
				<line class={['grid', { zero: v === 0 }]} x1={pad.l} x2={w - pad.r} y1={view.y(v)} y2={view.y(v)} />
				<text class="axis" x={pad.l - 6} y={view.y(v) + 3.5} text-anchor="end">{valText(v).replace('.0', '')}</text>
			{/each}
			{#if !zeroIn && view.lo <= 0 && view.hi >= 0}
				<line class="grid zero" x1={pad.l} x2={w - pad.r} y1={view.y(0)} y2={view.y(0)} />
			{/if}
			{#each tastings as t, i (i)}
				{@const opened = i < k}
				<line class={['tasting', { opened }]} x1={view.x(t)} x2={view.x(t)} y1={pad.t - 4} y2={h - pad.b} />
				{#if opened || tastings.length <= 24 || (i + 1) % 5 === 0}
					<text class={['tnum', { opened }]} x={view.x(t)} y={pad.t - 8} text-anchor="middle">{i + 1}</text>
				{/if}
			{/each}
			{#if nextAt != null && nextInMs != null && !over}
				<line class="next" x1={view.x(nextAt)} x2={view.x(nextAt)} y1={pad.t - 4} y2={h - pad.b} />
			{/if}

			{#each drawn as l (l.seat_id)}
				<path
					class={['line', { bench: l.benchmark, mine: l.seat_id === mySeatId, out: l.out }]}
					d={l.d}
					style:stroke={l.benchmark ? undefined : seatColor(l.seat_id)}
				/>
			{/each}

			{#each marks as m (`${m.seat_id}-${m.upload_id}`)}
				{@const X = view.x(m.at_ms)}
				{@const Y = view.y(m.y)}
				{#if m.failed}
					<g class="cross" transform="translate({X},{Y})" style:--c={seatColor(m.seat_id)}>
						<path d="M-4.5,-4.5L4.5,4.5M4.5,-4.5L-4.5,4.5" />
						<title>{nameOf(m.seat_id)}: upload #{m.upload_id} failed, {checkWords(m.code)}</title>
					</g>
				{:else}
					<circle class="dot" cx={X} cy={Y} r="4" style:fill={seatColor(m.seat_id)}>
						<title>{nameOf(m.seat_id)}: upload #{m.upload_id} scored {valText(m.y)}</title>
					</circle>
				{/if}
			{/each}

			{#if !over}<line class="now" x1={view.x(view.tNow)} x2={view.x(view.tNow)} y1={pad.t} y2={h - pad.b} />{/if}

			{#each labels as lb (lb.id)}
				<line class="lead" x1={view.x(view.tNow) + 2} x2={w - pad.r + 6} y1={lb.want} y2={lb.y} style:stroke={lb.benchmark ? 'var(--gold)' : seatColor(lb.id)} />
				<text class={['lab', { bench: lb.benchmark, mine: lb.id === mySeatId, narrow: w < 440 }]} x={w - pad.r + 9} y={lb.y + 4} style:fill={lb.benchmark ? 'var(--gold)' : seatColor(lb.id)}>
					<tspan class="lv">{valText(lb.val)}</tspan>
					<tspan dx="5">{clip(nameOf(lb.id))}</tspan>
				</text>
			{/each}

			{#if nextAt != null && nextInMs != null && !over}
				{@const nx = Math.min(view.x(nextAt), w - pad.r - 64)}
				<g transform="translate({nx},{h - pad.b - 12})">
					<rect class="chip" x="-62" y="-11" width="124" height="20" rx="10" />
					<text class="chiptext" text-anchor="middle" y="3.5">tasting {k + 1} in {countdownText(nextInMs)}</text>
				</g>
			{/if}
			<text class="axis" x={pad.l} y={h - 5}>tasting</text>
			{#if !drawn.length}
				<text class="empty" x={(pad.l + w - pad.r) / 2} y={h / 2 - 8} text-anchor="middle">No model scored yet.</text>
				<text class="empty small" x={(pad.l + w - pad.r) / 2} y={h / 2 + 10} text-anchor="middle">The first tasting opens a slice.</text>
			{/if}
		</svg>
	</div>
</section>

<style>
	.val {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.2rem;
		padding: 0.5rem 0.7rem 0.35rem;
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
		gap: 0.6rem;
		flex-wrap: wrap;
	}
	h3 {
		margin: 0;
		font-size: 0.78rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text);
	}
	.unit {
		margin-left: 0.4rem;
		font-size: 0.7rem;
		letter-spacing: 0.04em;
		text-transform: none;
		color: var(--text-3);
		font-weight: 700;
	}
	.legend {
		display: flex;
		align-items: center;
		gap: 0.3rem;
		font-size: 0.7rem;
		color: var(--text-3);
	}
	.k {
		display: inline-block;
		margin-left: 0.5rem;
		font-style: normal;
	}
	.k.dot {
		width: 0.5rem;
		height: 0.5rem;
		border-radius: 50%;
		background: var(--text-2);
	}
	.k.cross {
		color: var(--bad);
		font-weight: 900;
	}
	.k.bench {
		width: 1rem;
		border-top: 2px dashed var(--gold);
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
		overflow: visible;
	}
	.future {
		fill: color-mix(in srgb, var(--text-3) 5%, transparent);
	}
	.grid {
		stroke: var(--stage-line);
	}
	.grid.zero {
		stroke: color-mix(in srgb, var(--text-3) 45%, transparent);
		stroke-dasharray: 3 3;
	}
	.axis {
		font-size: 10px;
		fill: var(--text-3);
		font-variant-numeric: tabular-nums;
	}
	.tasting {
		stroke: color-mix(in srgb, var(--text-3) 14%, transparent);
	}
	.tasting.opened {
		stroke: color-mix(in srgb, var(--si-kitchen) 30%, transparent);
	}
	.tnum {
		font-size: 9.5px;
		font-weight: 800;
		fill: var(--text-3);
		font-variant-numeric: tabular-nums;
	}
	.tnum.opened {
		fill: var(--si-kitchen);
	}
	.next {
		stroke: var(--si-kitchen);
		stroke-width: 1.5;
		stroke-dasharray: 4 3;
	}
	.now {
		stroke: color-mix(in srgb, var(--text) 30%, transparent);
	}
	.line {
		fill: none;
		stroke-width: 2.2;
		stroke-linejoin: round;
		opacity: 0.92;
	}
	.line.mine {
		stroke-width: 3.4;
	}
	.line.out {
		opacity: 0.25;
	}
	.line.bench {
		stroke: var(--gold);
		stroke-width: 2.6;
		stroke-dasharray: 7 4;
	}
	.dot {
		stroke: var(--stage-bg);
		stroke-width: 1.5;
		animation: pop 0.45s ease-out;
		transform-box: fill-box;
		transform-origin: center;
	}
	.cross path {
		stroke: var(--c);
		stroke-width: 2.6;
		stroke-linecap: round;
	}
	.cross {
		filter: drop-shadow(0 0 2px var(--bad));
	}
	@keyframes pop {
		from {
			transform: scale(2.4);
			opacity: 0;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.dot {
			animation: none;
		}
	}
	.lead {
		stroke-width: 1;
		opacity: 0.45;
	}
	.lab {
		font-size: 11.5px;
		font-weight: 800;
	}
	/* A phone has room for the value and a few letters of the name only at a smaller size. */
	.lab.narrow {
		font-size: 10.5px;
	}
	.lab.mine {
		font-weight: 900;
		text-decoration: underline;
	}
	.lv {
		font-variant-numeric: tabular-nums;
	}
	.chip {
		fill: color-mix(in srgb, var(--si-kitchen) 85%, #000);
	}
	.chiptext {
		font-size: 10.5px;
		font-weight: 800;
		fill: #fff;
		font-variant-numeric: tabular-nums;
	}
	.empty {
		font-size: 14px;
		font-weight: 750;
		fill: var(--text-2);
		paint-order: stroke;
		stroke: var(--stage-panel);
		stroke-width: 4px;
	}
	.empty.small {
		font-size: 12px;
		font-weight: 600;
		fill: var(--text-3);
	}
</style>
