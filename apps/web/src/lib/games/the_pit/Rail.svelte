<script lang="ts">
	// The right-hand rail: the offers open now, soonest to expire first, and every deal of the
	// round, newest first. Deals are never dropped: in the broadcast the oldest run off the foot of
	// the panel (each seat card keeps its count), and the other views scroll to them.
	import { seatColor } from '../../show/seats.ts';
	import OfferCard from './OfferCard.svelte';
	import TokenBag from './TokenBag.svelte';
	import type { Deal, PitPublic } from './types.ts';
	import { dealRows, openOffers, type OfferView } from './view.ts';

	let {
		pub,
		seatName,
		live,
		scroll,
		freshDeal = null
	}: {
		pub: PitPublic;
		seatName: (id: string | null) => string;
		live: boolean;
		scroll: boolean;
		/** The newest deal's id while its moment lasts. */
		freshDeal?: number | null;
	} = $props();

	const offers = $derived(openOffers(pub));
	const deals = $derived(dealRows(pub.deals));
	const kinds = $derived(pub.kinds);
	const asView = (o: (typeof offers)[number]): OfferView => ({ ...o, at_ms: 0, state: 'open', deal: null });
	const doneWords = (d: Deal) => d.done.map((id) => seatName(id)).join(', ');
</script>

<section class="panel offers" aria-label="Open offers">
	<h3>Open offers <span class="count num">{offers.length}</span></h3>
	<ul class={{ scroll }}>
		{#each offers as o (o.id)}
			<li><OfferCard offer={asView(o)} {kinds} {seatName} beat={pub.beat} {live} compact /></li>
		{:else}
			<li class="none">{live ? 'No offer is open.' : 'Every offer is closed.'}</li>
		{/each}
	</ul>
</section>

<section class="panel deals" aria-label="Deals this round">
	<h3>Deals <span class="count num">{deals.length}</span><span class="sub">gives ⇄ gets</span></h3>
	<ol class={{ scroll }}>
		{#each deals as d (d.id)}
			<li class={{ fresh: d.id === freshDeal, completes: d.done.length > 0 }}>
				<span class="beat num">b{d.beat}</span>
				<span class="pair">
					<b style:color="color-mix(in srgb, {seatColor(d.maker)} 50%, var(--text))">{seatName(d.maker)}</b>
					<span class="x" aria-hidden="true">⇄</span>
					<b style:color="color-mix(in srgb, {seatColor(d.taker)} 50%, var(--text))">{seatName(d.taker)}</b>
				</span>
				<span class="moved">
					<TokenBag bag={d.gave} {kinds} size={11} repeatUpTo={3} />
					<span class="x" aria-hidden="true">⇄</span>
					<TokenBag bag={d.got} {kinds} size={11} repeatUpTo={3} />
				</span>
				{#if d.done.length}<span class="done" title="{doneWords(d)} complete">✓ {doneWords(d)} complete</span>{/if}
			</li>
		{:else}
			<li class="none">No deal yet this round.</li>
		{/each}
	</ol>
</section>

<style>
	.panel {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.35rem;
		min-height: 0;
		padding: 0.5rem 0.6rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	h3 {
		display: flex;
		align-items: baseline;
		gap: 0.45rem;
		margin: 0;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.count {
		color: var(--text);
		font-size: 0.9rem;
		letter-spacing: 0;
	}
	.sub {
		margin-left: auto;
		font-size: 0.62rem;
		font-weight: 600;
		letter-spacing: 0;
		text-transform: none;
		color: var(--text-3);
	}
	ul,
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 0.3rem;
		min-height: 0;
		overflow: hidden;
	}
	.scroll {
		overflow-y: auto;
		scrollbar-width: thin;
	}
	li {
		flex: none;
	}
	.none {
		color: var(--text-3);
		font-size: 0.8rem;
	}
	.deals li:not(.none) {
		display: grid;
		grid-template-columns: 2rem minmax(0, 1fr);
		grid-template-areas: 'beat pair' 'beat moved' 'beat done';
		column-gap: 0.35rem;
		padding: 0.22rem 0.4rem;
		border-radius: 6px;
		background: color-mix(in srgb, var(--up) 6%, transparent);
		border-left: 3px solid color-mix(in srgb, var(--up) 60%, transparent);
		font-size: 0.74rem;
	}
	.deals li.fresh {
		animation: fresh 2.4s ease-out;
	}
	@keyframes fresh {
		0%,
		30% {
			background: color-mix(in srgb, var(--up) 30%, transparent);
		}
	}
	.deals li.completes {
		border-left-color: var(--up);
	}
	.beat {
		grid-area: beat;
		color: var(--text-3);
		font-weight: 700;
	}
	.pair {
		grid-area: pair;
		display: flex;
		gap: 0.3rem;
		min-width: 0;
		white-space: nowrap;
	}
	.pair b {
		flex: 0 1 auto;
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 2rem;
	}
	.x {
		color: var(--text-3);
	}
	.moved {
		grid-area: moved;
		display: flex;
		align-items: center;
		gap: 0.3rem;
	}
	.done {
		grid-area: done;
		color: var(--up);
		font-weight: 800;
		font-size: 0.68rem;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	@media (prefers-reduced-motion: reduce) {
		.deals li.fresh {
			animation: none;
		}
	}
</style>
