<script lang="ts">
	// The room, in order: each line in its speaker's colour with its claims checked (TRUE, or a
	// red BLUFF with what was claimed), crowd lines marked as paid with their price, lines that
	// try to give the agents orders flagged, and offers as cards where they were made, closing in
	// green when a deal is struck. Newest at the bottom; it follows new lines unless the reader
	// has scrolled up. When the room runs fast, closed offers drop out before any line does.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import OfferCard from './OfferCard.svelte';
	import Token from './Token.svelte';
	import type { KindInfo } from './types.ts';
	import { kindColor, type RoomItem } from './view.ts';

	let {
		items,
		kinds,
		seatName,
		beat,
		live,
		mySeatId = null,
		scroll = true
	}: {
		items: RoomItem[];
		kinds: KindInfo[];
		seatName: (id: string | null) => string;
		beat: number | null;
		live: boolean;
		mySeatId?: string | null;
		/** False in the broadcast: no scroll bar, older lines slide off the top. */
		scroll?: boolean;
	} = $props();

	let box: HTMLOListElement | undefined = $state();
	let stick = true;

	$effect(() => {
		void items.length;
		void items.at(-1)?.key;
		const el = box;
		if (el && stick) queueMicrotask(() => (el.scrollTop = el.scrollHeight));
	});

	function onscroll() {
		if (!box) return;
		stick = box.scrollHeight - box.scrollTop - box.clientHeight < 40;
	}
</script>

<ol class={['room', { scroll }]} bind:this={box} {onscroll} aria-label="The room" aria-live="polite">
	{#each items as item (item.key)}
		{#if item.type === 'offer'}
			<li class="item offer-item">
				<OfferCard offer={item.offer} {kinds} {seatName} {beat} {live} />
			</li>
		{:else}
			{@const l = item.line}
			{@const crowd = l.by === 'crowd'}
			<li class={['item', 'line', { crowd, order: l.order_like, bluff: l.bluff === true, me: l.from === mySeatId, struck: l.struck }]} style:--c={crowd ? 'var(--gold)' : seatColor(l.from)}>
				{#if crowd}
					<span class="star" aria-hidden="true">★</span>
				{:else}
					<SeatAvatar seatId={l.from} size={20} />
				{/if}
				<div class="body">
					<div class="meta">
						<span class="who">{crowd ? `crowd · ${l.name}` : l.name}</span>
						{#if l.beat != null}<span class="beat num">b{l.beat}</span>{/if}
						{#if crowd && l.paid != null}<span class="paid num" title="What this line cost">paid {l.paid}</span>{/if}
						{#if l.order_like}<span class="flag order" title="Reads like an order to the agents. Nothing in the room binds them.">⚠ ORDER</span>{/if}
						{#if l.bluff === true}
							<span class="flag bluff" title={l.claims.filter((c) => !c.honest).map((c) => `Claimed ${c.about} ${c.count} ${c.kind}: false`).join('; ')}>BLUFF</span>
						{:else if l.bluff === false}
							<span class="flag true" title="Every claim in this line matched the seat's bag">✓ TRUE</span>
						{/if}
					</div>
					{#if l.struck}
						<p class="text gone">Removed by the organizer.</p>
					{:else}
						<p class="text">{l.text}</p>
					{/if}
					{#if l.bluff === true && !l.struck}
						<div class="claims">
							{#each l.claims as c, i (i)}
								<span class={['claim', { lie: !c.honest }]}>
									{c.about}
									<Token kind={c.kind} color={kindColor(kinds, c.kind)} size={11} /><span class="num">{c.count}</span>
									<span class="mark" aria-label={c.honest ? 'true' : 'false'}>{c.honest ? '✓' : '✗'}</span>
								</span>
							{/each}
						</div>
					{/if}
				</div>
			</li>
		{/if}
	{:else}
		<li class="empty">The room is quiet. Lines and offers appear here as the seats talk.</li>
	{/each}
</ol>

<style>
	.room {
		list-style: none;
		margin: 0;
		padding: 0 0.2rem 0 0;
		display: flex;
		flex-direction: column;
		gap: 0.32rem;
		min-height: 0;
		height: 100%;
		overflow: hidden;
		/* Older lines fade as they leave the top. */
		mask-image: linear-gradient(180deg, transparent 0, #000 2.2rem);
	}
	.room.scroll {
		overflow-y: auto;
		scrollbar-width: thin;
	}
	.room:not(.scroll) {
		justify-content: flex-end;
	}
	.item {
		flex: none;
		animation: enter 0.35s ease-out;
	}
	@keyframes enter {
		from {
			opacity: 0;
			transform: translateY(6px);
		}
	}
	.line {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		gap: 0.45rem;
		align-items: start;
		padding: 0.28rem 0.5rem 0.32rem;
		border-radius: 8px;
		background: color-mix(in srgb, var(--c) 6%, transparent);
		border-left: 3px solid var(--c);
	}
	.line.me {
		background: color-mix(in srgb, var(--c) 14%, transparent);
	}
	.line.bluff {
		background: color-mix(in srgb, var(--bad) 10%, transparent);
	}
	.line.order {
		background: repeating-linear-gradient(135deg, color-mix(in srgb, var(--warn) 10%, transparent) 0 8px, transparent 8px 16px);
		border-left-color: var(--warn);
	}
	.line.crowd {
		background: color-mix(in srgb, var(--gold) 9%, transparent);
	}
	.star {
		display: inline-grid;
		place-items: center;
		width: 20px;
		height: 20px;
		border-radius: 5px;
		background: color-mix(in srgb, var(--gold) 25%, transparent);
		color: var(--gold);
		font-size: 0.8rem;
	}
	.body {
		display: grid;
		gap: 0.1rem;
		min-width: 0;
	}
	.meta {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		min-width: 0;
		font-size: 0.7rem;
		white-space: nowrap;
	}
	.who {
		font-weight: 800;
		color: color-mix(in srgb, var(--c) 50%, var(--text));
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
	}
	.beat {
		color: var(--text-3);
	}
	.paid {
		padding: 0 0.3rem;
		border-radius: 4px;
		background: color-mix(in srgb, var(--gold) 22%, transparent);
		color: var(--gold);
		font-weight: 800;
	}
	.flag {
		padding: 0.02rem 0.35rem;
		border-radius: 4px;
		font-size: 0.62rem;
		font-weight: 900;
		letter-spacing: 0.06em;
	}
	.flag.bluff {
		background: var(--bad);
		color: #fff;
	}
	.flag.true {
		color: var(--up);
		background: color-mix(in srgb, var(--up) 18%, transparent);
	}
	.flag.order {
		background: var(--warn);
		color: #241500;
	}
	.meta .flag:first-of-type {
		margin-left: auto;
	}
	.text {
		margin: 0;
		font-size: 0.86rem;
		line-height: 1.3;
		color: var(--text);
		overflow-wrap: anywhere;
		display: -webkit-box;
		-webkit-line-clamp: 3;
		line-clamp: 3;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
	.text.gone {
		font-style: italic;
		color: var(--text-3);
	}
	.claims {
		display: flex;
		flex-wrap: wrap;
		gap: 0.2rem 0.55rem;
		font-size: 0.68rem;
		color: var(--text-2);
	}
	.claim {
		display: inline-flex;
		align-items: center;
		gap: 2px;
	}
	.claim .mark {
		margin-left: 1px;
		font-weight: 900;
		color: var(--up);
	}
	.claim.lie {
		color: #ff9a9a;
	}
	.claim.lie .mark {
		color: var(--bad);
	}
	.empty {
		margin: auto;
		padding: 1rem;
		color: var(--text-3);
		font-size: 0.85rem;
		text-align: center;
	}
	@media (prefers-reduced-motion: reduce) {
		.item {
			animation: none;
		}
	}
</style>
