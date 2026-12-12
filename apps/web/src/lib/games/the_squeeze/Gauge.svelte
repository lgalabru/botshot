<script lang="ts">
	// The shrinking circle: seven circles whose areas are the seven caps, 128 KiB to 2 KiB. Outside
	// the cap in force is the storm; the next cap is dashed. Every live seat is a dot on the circle
	// of the rung it runs, so a seat that dropped early sits a circle further in. Below, the same
	// seven rungs as a list with sizes and the seats on each.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { SqPublic } from './types.ts';
	import { darkSeats, kib, type GaugeRung } from './view.ts';

	let {
		rungs,
		pub,
		seatName,
		over,
		mySeatId = null
	}: {
		rungs: GaugeRung[];
		pub: SqPublic;
		seatName: (id: string | null) => string;
		over: boolean;
		mySeatId?: string | null;
	} = $props();

	const uid = $props.id();
	const C = 120;
	const R = 112;
	const now = $derived(rungs.find((r) => r.state === 'now') ?? rungs[0]);
	const dark = $derived(darkSeats(pub));
	const winner = $derived(pub.seats.find((s) => s.zone === 'winner')?.seat_id ?? null);

	/** Dots spread round a circle, starting at the top and turned a little per rung so rungs do
	 *  not line up. */
	function dots(r: GaugeRung) {
		const n = r.seats.length;
		const rad = R * r.radius;
		const turn = -Math.PI / 2 + r.ring * 0.42;
		return r.seats.map((s, i) => {
			const a = turn + (i / Math.max(1, n)) * Math.PI * 2;
			return { s, x: C + Math.cos(a) * rad, y: C + Math.sin(a) * rad };
		});
	}
	const dotR = (r: GaugeRung) => (r.radius < 0.2 ? 4.5 : r.radius < 0.4 ? 5.5 : 6.5);
</script>

<section class={['gauge', { over }]} aria-label="The cap: model size by ring">
	<header>
		<h3>The circle</h3>
		<span class="sub">area = model size</span>
	</header>

	<div class="disc">
		<svg viewBox="0 0 240 240" role="img" aria-label="Cap {kib(now.bytes)}; seats shown on the size they run">
			<defs>
				<pattern id="{uid}-storm" width="7" height="7" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
					<rect width="7" height="7" style:fill="color-mix(in srgb, var(--danger) 10%, transparent)" />
					<line x1="0" y1="0" x2="0" y2="7" style:stroke="color-mix(in srgb, var(--danger) 30%, transparent)" stroke-width="2.4" />
				</pattern>
				<radialGradient id="{uid}-glow">
					<stop offset="0.7" style:stop-color="transparent" />
					<stop offset="1" style:stop-color="color-mix(in srgb, var(--danger) 22%, transparent)" />
				</radialGradient>
			</defs>
			<!-- The storm: everything outside the cap in force. -->
			<circle cx={C} cy={C} r={R} fill="url(#{uid}-storm)" />
			<circle class="safe-zone" cx={C} cy={C} r={R * now.radius} style:fill="var(--stage-bg)" />
			<circle cx={C} cy={C} r={R * now.radius} fill="url(#{uid}-glow)" />
			{#each rungs as r (r.ring)}
				<circle class={['ring', r.state]} cx={C} cy={C} r={R * r.radius} />
			{/each}
			{#each rungs as r (r.ring)}
				{#each dots(r) as d (d.s.seat_id)}
					<circle
						class={['dot', { me: d.s.seat_id === mySeatId, win: d.s.seat_id === winner, dropped: d.s.dropped != null }]}
						cx={d.x}
						cy={d.y}
						r={dotR(r)}
						style:fill={seatColor(d.s.seat_id)}
					>
						<title>{seatName(d.s.seat_id)} · {kib(d.s.rung_bytes)}</title>
					</circle>
				{/each}
			{/each}
		</svg>
		<div class="centre" aria-hidden="true">
			<span class="cap num">{kib(now.bytes)}</span>
		</div>
	</div>

	<ol class="rungs">
		{#each rungs as r (r.ring)}
			<li class={r.state}>
				<span class="icon" aria-hidden="true"><i style:width="{Math.max(3, 22 * r.radius)}px" style:height="{Math.max(3, 22 * r.radius)}px"></i></span>
				<span class="size num">{kib(r.bytes)}</span>
				<span class="tag">{r.state === 'now' ? (over ? 'last' : 'now') : r.state === 'next' ? 'next' : `R${r.ring}`}</span>
				<span class="who tight">
					{#each r.seats as s (s.seat_id)}
						<span class="pip" title="{seatName(s.seat_id)} · {kib(s.rung_bytes)}{s.dropped ? ' · dropped early' : ''}">
							<SeatAvatar seatId={s.seat_id} size={17} ring={s.seat_id === mySeatId || s.seat_id === winner} />
						</span>
					{/each}
				</span>
			</li>
		{/each}
		{#if dark.length}
			<li class="dark">
				<span class="icon" aria-hidden="true">✕</span>
				<span class="size">no model</span>
				<span class="tag">dark</span>
				<span class="who">
					{#each dark as s (s.seat_id)}<span class="pip" title={seatName(s.seat_id)}><SeatAvatar seatId={s.seat_id} size={17} /></span>{/each}
				</span>
			</li>
		{/if}
	</ol>
</section>

<style>
	.gauge {
		display: grid;
		grid-template-rows: auto auto minmax(0, 1fr);
		gap: 0.4rem;
		padding: 0.55rem 0.65rem 0.6rem;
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
	.sub {
		font-size: 0.68rem;
		color: var(--text-3);
	}
	.disc {
		position: relative;
		width: min(100%, 16.5rem);
		justify-self: center;
		aspect-ratio: 1;
	}
	svg {
		display: block;
		width: 100%;
		height: 100%;
		overflow: visible;
	}
	.safe-zone {
		transition: r 0.9s cubic-bezier(0.3, 0.7, 0.2, 1);
	}
	.ring {
		fill: none;
		stroke: color-mix(in srgb, var(--text-3) 45%, transparent);
		stroke-width: 1;
		transition: stroke 0.4s;
	}
	.ring.past {
		stroke: color-mix(in srgb, var(--danger) 35%, transparent);
		stroke-dasharray: 2 3;
	}
	.ring.now {
		stroke: var(--danger);
		stroke-width: 2.6;
		filter: drop-shadow(0 0 5px color-mix(in srgb, var(--danger) 70%, transparent));
	}
	.over .ring.now {
		stroke: var(--gold);
		filter: drop-shadow(0 0 5px color-mix(in srgb, var(--gold) 70%, transparent));
	}
	.ring.next {
		stroke: var(--line);
		stroke-width: 1.6;
		stroke-dasharray: 5 4;
	}
	.dot {
		stroke: var(--stage-bg);
		stroke-width: 1.6;
		transition:
			cx 0.9s cubic-bezier(0.3, 0.7, 0.2, 1),
			cy 0.9s cubic-bezier(0.3, 0.7, 0.2, 1);
	}
	.dot.dropped {
		stroke: var(--line);
	}
	.dot.me {
		stroke: #fff;
		stroke-width: 2.2;
	}
	.dot.win {
		stroke: var(--gold);
		stroke-width: 2.6;
	}
	.centre {
		position: absolute;
		left: 50%;
		bottom: 6%;
		transform: translateX(-50%);
		pointer-events: none;
	}
	.cap {
		display: block;
		padding: 0.05rem 0.45rem;
		border-radius: 999px;
		background: color-mix(in srgb, var(--stage-bg) 85%, transparent);
		font-family: var(--display);
		font-size: 0.95rem;
		font-weight: 900;
		color: var(--danger);
		white-space: nowrap;
	}
	.over .cap {
		color: var(--gold);
	}
	.rungs {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		align-content: start;
		gap: 0.2rem;
		min-height: 0;
		overflow: hidden;
	}
	.rungs li {
		display: grid;
		grid-template-columns: 1.6rem 4.3rem 2.4rem minmax(0, 1fr);
		align-items: center;
		gap: 0.35rem;
		min-height: 1.75rem;
		padding: 0.1rem 0.35rem;
		border-radius: var(--radius-sm);
		border: 1px solid transparent;
	}
	.icon {
		display: grid;
		place-items: center;
		width: 1.5rem;
		height: 1.5rem;
		color: var(--text-3);
	}
	.icon i {
		display: block;
		border-radius: 50%;
		background: color-mix(in srgb, var(--text-3) 40%, transparent);
	}
	.size {
		font-weight: 800;
		font-size: 0.92rem;
		white-space: nowrap;
	}
	.tag {
		font-size: 0.62rem;
		font-weight: 850;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.who {
		display: flex;
		flex-wrap: wrap;
		gap: 0.15rem;
		min-width: 0;
	}
	.pip {
		display: inline-grid;
	}
	/* Seats on one rung stay on one line, overlapping when there are many. */
	.who.tight {
		flex-wrap: nowrap;
		gap: 0;
	}
	/* Each pip may shrink below the avatar's width; the avatar overflows onto its neighbour, so
	   any number of seats fits the row. */
	.who.tight .pip {
		flex: 0 1 17px;
		min-width: 5px;
		overflow: visible;
	}
	.who.tight .pip:last-child {
		flex-shrink: 0;
	}
	.past {
		opacity: 0.45;
	}
	.past .size {
		text-decoration: line-through;
		text-decoration-color: color-mix(in srgb, var(--danger) 70%, transparent);
	}
	li.now {
		background: color-mix(in srgb, var(--danger) 14%, transparent);
		border-color: color-mix(in srgb, var(--danger) 60%, transparent);
	}
	li.now .icon i {
		background: var(--danger);
		box-shadow: 0 0 8px var(--danger);
	}
	li.now .size,
	li.now .tag {
		color: #fff;
	}
	.over li.now {
		background: color-mix(in srgb, var(--gold) 14%, transparent);
		border-color: color-mix(in srgb, var(--gold) 60%, transparent);
	}
	.over li.now .icon i {
		background: var(--gold);
		box-shadow: 0 0 8px var(--gold);
	}
	li.next {
		border-color: color-mix(in srgb, var(--line) 50%, transparent);
		border-style: dashed;
	}
	li.next .tag,
	li.next .size {
		color: var(--line);
	}
	li.dark {
		color: var(--danger);
	}
	@media (prefers-reduced-motion: reduce) {
		.safe-zone,
		.dot,
		.ring {
			transition: none;
		}
	}
	@container sq (max-width: 700px) {
		.gauge {
			grid-template-columns: 9rem minmax(0, 1fr);
			grid-template-rows: auto auto;
			column-gap: 0.6rem;
		}
		header {
			grid-column: 1 / -1;
		}
		.disc {
			width: 9rem;
			align-self: start;
		}
	}
</style>
