<script lang="ts">
	// An offer as a card: who offers whom, what is given and what is asked, how long it lasts,
	// the offer it answers. It closes in green when a deal is struck; one that expired, was
	// withdrawn or replaced fades to a single line.
	import { seatColor } from '../../show/seats.ts';
	import TokenBag from './TokenBag.svelte';
	import type { KindInfo } from './types.ts';
	import { lastsWords, toWords, type OfferView } from './view.ts';

	let {
		offer,
		kinds,
		seatName,
		beat,
		live,
		compact = false
	}: {
		offer: OfferView;
		kinds: KindInfo[];
		seatName: (id: string | null) => string;
		/** The beat now, for how long an open offer has left. */
		beat: number | null;
		live: boolean;
		/** The rail's list: no "offer" label. */
		compact?: boolean;
	} = $props();

	const dead = $derived(offer.state !== 'open' && offer.state !== 'deal');
	const left = $derived(offer.expires_beat != null && beat != null ? offer.expires_beat - beat : null);
	const closedWords: Record<string, string> = { expired: 'expired', withdrawn: 'withdrawn', replaced: 'replaced', void: 'void: its maker came up short', gone: 'closed' };
</script>

<div class={['offer', offer.state, { dead, compact }]} style:--c={seatColor(offer.from)} style:--t={seatColor(offer.to)}>
	{#snippet sides(size: number)}
		<span class="sides">
			<TokenBag bag={offer.give} {kinds} {size} repeatUpTo={4} />
			<span class="for">for</span>
			<TokenBag bag={offer.get} {kinds} {size} repeatUpTo={4} />
		</span>
	{/snippet}
	{#snippet state()}
		{#if offer.state === 'deal' && offer.deal}
			<span class="dealt">DEAL ✓</span>
		{:else if offer.state === 'open'}
			<span class={['left', 'num', { soon: left != null && left <= 1 }]}>{live ? (left != null ? lastsWords(left) : 'open') : 'unanswered'}</span>
		{:else}
			<span class="closed">{closedWords[offer.state]}</span>
		{/if}
	{/snippet}
	<div class="head">
		<span class="id num">#{offer.id}</span>
		<span class="from">{seatName(offer.from)}</span>
		<span class="arrow" aria-hidden="true">→</span>
		<span class={['to', { room: !offer.to }]}>{toWords(offer.to, seatName)}</span>
		{#if !compact}
			{#if offer.reply_to != null}<span class="reply" title="A counter to offer #{offer.reply_to}">answers #{offer.reply_to}</span>{/if}
			{@render sides(dead ? 11 : 14)}
			<span class="state">{@render state()}</span>
		{/if}
	</div>
	{#if compact}
		<div class="row2">
			{@render sides(13)}
			<span class="tail">
				{#if offer.reply_to != null}<span class="reply" title="A counter to offer #{offer.reply_to}">answers #{offer.reply_to}</span>{/if}
				{@render state()}
			</span>
		</div>
	{/if}
	{#if offer.state === 'deal' && offer.deal}
		<div class="deal">{seatName(offer.deal.taker)} took it in beat {offer.deal.beat}{offer.deal.done.length ? ` · ${offer.deal.done.map((d) => seatName(d)).join(' and ')} complete` : ''}</div>
	{/if}
</div>

<style>
	.offer {
		display: grid;
		gap: 0.15rem;
		padding: 0.3rem 0.55rem;
		border-radius: 8px;
		background: color-mix(in srgb, var(--c) 7%, var(--surface));
		border: 1px solid color-mix(in srgb, var(--c) 45%, var(--stage-line));
		border-left: 3px solid var(--c);
		min-width: 0;
		transition:
			background 0.5s,
			border-color 0.5s;
	}
	.offer.deal {
		background: color-mix(in srgb, var(--up) 16%, var(--surface));
		border-color: var(--up);
		border-left-color: var(--up);
	}
	.offer.dead {
		padding: 0.1rem 0.5rem;
		background: transparent;
		border-style: dashed;
		border-color: var(--stage-line);
		border-left: 3px solid var(--stage-line);
		opacity: 0.6;
	}
	.head,
	.row2 {
		display: flex;
		align-items: center;
		gap: 0.35rem;
		min-width: 0;
		font-size: 0.78rem;
		white-space: nowrap;
	}
	.dead .head {
		font-size: 0.68rem;
	}
	.id {
		font-weight: 900;
		color: var(--text-2);
	}
	.from,
	.to {
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 2.5rem;
		flex: 0 1 auto;
	}
	.from {
		font-weight: 800;
		color: color-mix(in srgb, var(--c) 45%, var(--text));
	}
	.arrow {
		color: var(--text-3);
	}
	.to {
		font-weight: 700;
		color: color-mix(in srgb, var(--t) 45%, var(--text));
	}
	.to.room {
		color: var(--text-2);
		font-style: italic;
	}
	.reply {
		flex: none;
		padding: 0 0.3rem;
		border-radius: 4px;
		font-size: 0.64rem;
		font-weight: 700;
		color: var(--info);
		border: 1px solid color-mix(in srgb, var(--info) 50%, transparent);
	}
	.sides {
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
		flex: none;
		margin-left: 0.4rem;
	}
	.row2 .sides {
		margin-left: 0;
	}
	.state,
	.tail {
		margin-left: auto;
		flex: none;
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
	}
	.dealt {
		padding: 0.05rem 0.4rem;
		border-radius: 4px;
		background: var(--up);
		color: #04210f;
		font-size: 0.66rem;
		font-weight: 900;
		letter-spacing: 0.06em;
	}
	.left {
		font-size: 0.68rem;
		font-weight: 700;
		color: var(--text-2);
	}
	.left.soon {
		color: var(--warn);
	}
	.closed {
		font-size: 0.64rem;
		color: var(--text-3);
	}
	.for {
		color: var(--text-3);
		font-size: 0.72rem;
	}
	.deal {
		font-size: 0.72rem;
		font-weight: 700;
		color: var(--up);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.compact .head {
		font-size: 0.74rem;
	}
</style>
