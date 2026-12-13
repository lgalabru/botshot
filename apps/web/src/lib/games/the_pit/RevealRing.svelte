<script lang="ts">
	// The reveal: the dealer's sealed solution opened as a ring of seats. Each planned swap is a
	// chord between two seats; a pair that actually dealt is drawn solid green, a planned swap
	// nobody made stays dashed, and deals made off the plan are thin lines of their own. Beside
	// the ring, the swaps themselves; above it, the seal and how the room did against the plan.
	import { shortHash } from '../../format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import TokenBag from './TokenBag.svelte';
	import type { PitPublic } from './types.ts';
	import { doneCount, revealEdges, ringPoints, sealWords } from './view.ts';

	let { pub, seatName }: { pub: PitPublic; seatName: (id: string | null) => string } = $props();

	// The ring is drawn in a 100 × 100 box stretched to the panel, so it is an ellipse that uses
	// all the room there is; strokes keep their width.
	const ids = $derived(pub.seats.filter((s) => Object.keys(s.target).length).map((s) => s.seat_id));
	const pts = $derived(ringPoints(ids, 50, 50, 1).map((p) => ({ ...p, x: 50 + (p.x - 50) * 39, y: 50 + (p.y - 50) * 40 })));
	const at = $derived(new Map(pts.map((p) => [p.seat_id, p])));
	const edges = $derived(revealEdges(pub.solution ?? [], pub.deals));
	const planned = $derived(edges.filter((e) => e.plan));
	const onPlan = $derived(planned.filter((e) => e.deals > 0).length);
	const offPlan = $derived(edges.filter((e) => !e.plan).length);
	const done = $derived(doneCount(pub.seats));
	// Nodes at the sides lean inward so their names stay inside the panel; nodes near the top and
	// bottom barely lean, or they would slide into their neighbours.
	const lean = (x: number) => {
		const d = x - 50;
		return -(50 + d * (Math.abs(d) > 25 ? 0.9 : 0.3));
	};
	const seatOf = (id: string) => pub.seats.find((s) => s.seat_id === id);
</script>

<section class={['reveal', { dense: ids.length > 8 }]} aria-label="The dealer's solution">
	<header>
		<div class="title">
			<div class="kicker">The dealer's solution</div>
			<p class="seal">Sealed before the first beat as <code title={pub.commitment}>{shortHash(pub.commitment, 10)}</code> and {sealWords(pub.seal_checked).text} now: swaps that complete every target.</p>
		</div>
		<dl>
			<div><dt>Planned swaps</dt><dd class="num">{planned.length}</dd></div>
			<div><dt>Deals made</dt><dd class="num">{pub.deals.length}</dd></div>
			<div><dt>Plan pairs traded</dt><dd class="num">{onPlan}<small>/{planned.length}</small></dd></div>
			<div><dt>Complete</dt><dd class="num good">{done.done}<small>/{done.of}</small></dd></div>
		</dl>
	</header>

	<div class="main">
		<div class="ring">
			<svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
				<ellipse cx="50" cy="50" rx="39" ry="40" class="orbit" />
				{#each edges as e, i (i)}
					{@const a = at.get(e.a)}
					{@const b = at.get(e.b)}
					{#if a && b}
						<line x1={a.x} y1={a.y} x2={b.x} y2={b.y} class={['edge', e.plan ? (e.deals ? 'made' : 'missed') : 'off']} />
					{/if}
				{/each}
			</svg>
			{#each pts as p (p.seat_id)}
				{@const s = seatOf(p.seat_id)}
				<div class={['node', { done: s?.done_beat != null }]} style:left="{p.x}%" style:top="{p.y}%" style:--ax="{lean(p.x)}%" style:--c={seatColor(p.seat_id)}>
					<SeatAvatar seatId={p.seat_id} size={22} />
					<span class="words">
						<span class="nm">{seatName(p.seat_id)}</span>
						<span class="st">{s?.done_beat != null ? `✓ complete b${s.done_beat}` : `${s ? s.of - s.filled : 0} short`}</span>
					</span>
				</div>
			{/each}
		</div>

		<aside class="swaps">
			<ul class="list">
				{#each planned as e, i (i)}
					{#if e.plan}
						<li class={{ made: e.deals > 0 }}>
							<span class="pair"><b style:color="color-mix(in srgb, {seatColor(e.plan.a)} 50%, var(--text))">{seatName(e.plan.a)}</b> ⇄ <b style:color="color-mix(in srgb, {seatColor(e.plan.b)} 50%, var(--text))">{seatName(e.plan.b)}</b></span>
							<span class="goods"><TokenBag bag={e.plan.a_gives} kinds={pub.kinds} size={11} repeatUpTo={3} /><span class="x">for</span><TokenBag bag={e.plan.b_gives} kinds={pub.kinds} size={11} repeatUpTo={3} /><span class="mark">{e.deals ? `✓ ${e.deals === 1 ? 'traded' : `${e.deals} deals`}` : 'never made'}</span></span>
						</li>
					{/if}
				{/each}
			</ul>
			<ul class="key">
				<li><i class="made"></i>planned and traded</li>
				<li><i class="missed"></i>planned, never made</li>
				{#if offPlan}<li><i class="off"></i>traded off the plan ({offPlan})</li>{/if}
			</ul>
		</aside>
	</div>
</section>

<style>
	.reveal {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.6rem;
		height: 100%;
		min-height: 0;
		animation: open 0.6s ease-out;
	}
	@keyframes open {
		from {
			opacity: 0;
			transform: scale(0.98);
		}
	}
	header {
		display: flex;
		align-items: flex-start;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.4rem 1rem;
	}
	.title {
		min-width: 0;
		flex: 1 1 16rem;
	}
	.kicker {
		font-size: 0.95rem;
		font-weight: 900;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--gold);
	}
	.seal {
		margin: 0.1rem 0 0;
		font-size: 0.76rem;
		color: var(--text-2);
	}
	dl {
		display: flex;
		gap: 1rem;
		margin: 0;
	}
	dt {
		font-size: 0.58rem;
		font-weight: 800;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
		white-space: nowrap;
	}
	dd {
		margin: 0;
		font-size: 1.5rem;
		font-weight: 900;
		line-height: 1.1;
	}
	dd small {
		font-size: 0.85rem;
		color: var(--text-3);
	}
	.good {
		color: var(--up);
	}
	.main {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 14rem);
		gap: 0.6rem;
		min-height: 0;
	}
	.ring {
		position: relative;
		min-height: 14rem;
		margin: 1.4rem 0.4rem;
	}
	/* More than eight seats: names only, smaller, so neighbours on the ring do not collide. */
	.dense .ring {
		margin: 0.9rem 0.4rem;
	}
	.dense .node {
		max-width: 5.6rem;
		padding: 0.1rem 0.35rem 0.1rem 0.15rem;
		gap: 0.25rem;
	}
	.dense .nm {
		font-size: 0.64rem;
	}
	.dense .st {
		display: none;
	}
	.dense .done .nm::before {
		content: '✓ ';
		color: var(--up);
	}
	svg {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		overflow: visible;
	}
	.orbit {
		fill: none;
		stroke: var(--stage-line);
		stroke-width: 1;
		stroke-dasharray: 2 6;
		vector-effect: non-scaling-stroke;
	}
	.edge {
		stroke-linecap: round;
		vector-effect: non-scaling-stroke;
	}
	.edge.made {
		stroke: var(--up);
		stroke-width: 3.5;
	}
	.edge.missed {
		stroke: var(--warn);
		stroke-width: 2;
		stroke-dasharray: 8 6;
		opacity: 0.9;
	}
	.edge.off {
		stroke: var(--info);
		stroke-width: 1.2;
		opacity: 0.55;
	}
	.node {
		position: absolute;
		transform: translate(var(--ax), -50%);
		display: flex;
		align-items: center;
		gap: 0.35rem;
		padding: 0.2rem 0.45rem 0.2rem 0.25rem;
		border-radius: 8px;
		background: var(--stage-panel);
		border: 1px solid color-mix(in srgb, var(--c) 55%, var(--stage-line));
		/* Without this, nodes near the right edge shrink to the space left of them. */
		width: max-content;
		max-width: 9.5rem;
		animation: pop 0.5s ease-out backwards;
	}
	@keyframes pop {
		from {
			opacity: 0;
			transform: translate(var(--ax), -50%) scale(0.8);
		}
	}
	.node.done {
		border-color: var(--up);
		background: color-mix(in srgb, var(--up) 16%, var(--stage-panel));
	}
	.words {
		display: grid;
		min-width: 0;
		line-height: 1.15;
	}
	.nm {
		font-size: 0.72rem;
		font-weight: 800;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.st {
		font-size: 0.6rem;
		color: var(--text-3);
	}
	.node.done .st {
		color: var(--up);
		font-weight: 700;
	}
	.swaps {
		display: grid;
		grid-template-rows: minmax(0, 1fr) auto;
		gap: 0.5rem;
		min-height: 0;
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 0.3rem;
		min-height: 0;
		overflow: hidden;
	}
	.list li {
		display: grid;
		gap: 0.1rem;
		padding: 0.2rem 0.45rem;
		border-radius: 6px;
		border-left: 3px dashed var(--warn);
		background: color-mix(in srgb, var(--warn) 6%, transparent);
		font-size: 0.7rem;
	}
	.list li.made {
		border-left: 3px solid var(--up);
		background: color-mix(in srgb, var(--up) 9%, transparent);
	}
	.pair {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		color: var(--text-3);
	}
	.goods {
		display: flex;
		align-items: center;
		gap: 0.3rem;
	}
	.x {
		color: var(--text-3);
	}
	.mark {
		margin-left: auto;
		font-weight: 800;
		color: var(--warn);
		white-space: nowrap;
	}
	.made .mark {
		color: var(--up);
	}
	.key {
		gap: 0.15rem;
		font-size: 0.66rem;
		color: var(--text-2);
	}
	.key i {
		display: inline-block;
		width: 1.4rem;
		height: 0;
		margin-right: 0.4rem;
		vertical-align: middle;
		border-top: 3px solid var(--up);
	}
	.key i.missed {
		border-top: 2px dashed var(--warn);
	}
	.key i.off {
		border-top: 1px solid var(--info);
	}
	@container pit (max-width: 760px) {
		.main {
			grid-template-columns: minmax(0, 1fr);
		}
		.ring {
			min-height: 20rem;
			margin: 1.2rem 2.6rem;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.reveal,
		.node {
			animation: none;
		}
	}
</style>
