<script lang="ts">
	// The sealed auction: the slot taking bids now with its countdown and how many sealed bids are
	// in (never an amount), and the slots already sold with who won and what they paid. A slot won
	// for over twice the one before it is marked.
	import { countdownText } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import type { EcPublic } from './types.ts';
	import type { SlotRow } from './view.ts';
	import { credits } from './view.ts';

	let {
		slot,
		closesMs,
		rows,
		phase,
		totalSlots,
		slotMs
	}: {
		slot: EcPublic['slot'];
		/** Time left on the open slot, counted down between documents. */
		closesMs: number;
		rows: SlotRow[];
		phase: EcPublic['clock']['phase'];
		totalSlots: number;
		slotMs: number;
	} = $props();

	const share = $derived(slot && slotMs > 0 ? Math.max(0, Math.min(1, closesMs / slotMs)) : 0);
	const envelopes = $derived(slot ? Math.min(slot.bidders, 12) : 0);
</script>

<section class="auction" aria-label="The question auction">
	<div class={['open', { live: slot != null }]}>
		<div class="top">
			<h3>Auction</h3>
			{#if slot}
				<span class="sl">Slot <b>{slot.no}</b> of {slot.of}</span>
				<span class="cd num">closes in <b>{countdownText(closesMs)}</b></span>
			{:else}
				<span class="sl muted">
					{phase === 'briefing' ? `${totalSlots} slots open after the briefing` : phase === 'call' ? 'Next slot opening' : 'No more slots this call'}
				</span>
			{/if}
		</div>
		{#if slot}
			<div class="bids">
				<span class="env" aria-label="{slot.bidders} sealed bids">
					{#each Array.from({ length: envelopes }, (_, i) => i) as i (i)}
						<svg viewBox="0 0 24 18" width="22" height="16" aria-hidden="true"><rect x="1" y="1" width="22" height="16" rx="2" fill="color-mix(in srgb, var(--gold) 22%, transparent)" stroke="var(--gold)" stroke-width="1.4" /><path d="M1.5 2 12 10l10.5-8" fill="none" stroke="var(--gold)" stroke-width="1.4" /></svg>
					{/each}
					{#if slot.bidders > envelopes}<b>+{slot.bidders - envelopes}</b>{/if}
				</span>
				<span class="count num">{slot.bidders === 0 ? 'no bids yet' : `${slot.bidders} sealed bid${slot.bidders === 1 ? '' : 's'}`}</span>
			</div>
			<div class="track" aria-hidden="true"><i style:transform="scaleX({share})"></i></div>
		{/if}
	</div>
	<ol class="sold" aria-label="Slots sold">
		{#each rows.slice(0, 4) as r (r.slot)}
			<li class={{ big: r.big, house: r.kind === 'house' }}>
				<span class="sn num">{r.slot}</span>
				{#if r.seatId}
					<SeatAvatar seatId={r.seatId} size={18} />
				{:else}
					<span class={['g', r.kind]} aria-hidden="true"></span>
				{/if}
				<span class="nm">{r.kind === 'house' ? 'No bids: the house asks' : r.kind === 'spectator' ? `${r.name} (crowd)` : r.name}</span>
				{#if r.kind !== 'house'}
					<span class="amt num">{credits(r.amount)}</span>
					<span class="of num">{r.bidders} bid{r.bidders === 1 ? '' : 's'}</span>
				{/if}
			</li>
		{:else}
			<li class="none">No slot sold yet.</li>
		{/each}
	</ol>
</section>

<style>
	.auction {
		display: grid;
		grid-template-columns: minmax(0, 13.5rem) minmax(0, 1fr);
		gap: 0.7rem;
		min-height: 0;
		padding: 0.5rem 0.6rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	h3 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.open {
		display: grid;
		align-content: start;
		gap: 0.4rem;
		padding: 0.4rem 0.55rem;
		border-radius: var(--radius-sm);
		background: color-mix(in srgb, var(--text) 4%, transparent);
		min-width: 0;
	}
	.open.live {
		background: color-mix(in srgb, var(--gold) 8%, transparent);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--gold) 30%, transparent);
	}
	.top {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.2rem 0.6rem;
	}
	.sl {
		font-size: 0.85rem;
		color: var(--text-2);
	}
	.sl b {
		font-family: var(--display);
		font-size: 1.15rem;
		color: var(--text);
	}
	.muted {
		color: var(--text-3);
		font-size: 0.8rem;
	}
	.cd {
		font-size: 0.78rem;
		color: var(--text-2);
	}
	.cd b {
		font-family: var(--display);
		font-size: 1.05rem;
		color: var(--gold);
	}
	.bids {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5rem;
		min-width: 0;
	}
	.env {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 3px;
		min-height: 16px;
		min-width: 0;
	}
	.env b {
		font-size: 0.75rem;
		color: var(--gold);
	}
	.env svg {
		animation: drop 0.4s ease-out;
	}
	@keyframes drop {
		from {
			opacity: 0;
			transform: translateY(-6px);
		}
	}
	.count {
		flex: none;
		font-size: 0.78rem;
		font-weight: 700;
		color: var(--text-2);
	}
	.track {
		height: 4px;
		border-radius: 2px;
		background: color-mix(in srgb, var(--text) 10%, transparent);
		overflow: hidden;
	}
	.track i {
		display: block;
		height: 100%;
		background: var(--gold);
		transform-origin: left;
		transition: transform 0.25s linear;
	}
	.sold {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		grid-auto-rows: min-content;
		gap: 0.25rem 0.6rem;
		min-width: 0;
		min-height: 0;
		overflow: hidden;
	}
	.sold li {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		padding: 0.22rem 0.4rem;
		border-radius: var(--radius-sm);
		background: color-mix(in srgb, var(--text) 4%, transparent);
		font-size: 0.8rem;
		min-width: 0;
	}
	.sold li.big {
		background: color-mix(in srgb, var(--gold) 16%, transparent);
		box-shadow: inset 0 0 0 1px var(--gold);
	}
	.sold li.house {
		color: var(--text-3);
	}
	.sold li.none {
		grid-column: 1 / -1;
		color: var(--text-3);
		background: none;
	}
	.sn {
		flex: none;
		width: 1.2rem;
		font-weight: 850;
		color: var(--text-3);
		text-align: right;
	}
	.g {
		flex: none;
		width: 18px;
		height: 18px;
		border-radius: 5px;
		background: color-mix(in srgb, var(--text) 14%, transparent);
	}
	.g.spectator {
		background: color-mix(in srgb, var(--accent-game, #c95fb3) 45%, transparent);
	}
	.nm {
		flex: 1;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		min-width: 0;
		font-weight: 650;
	}
	.amt {
		flex: none;
		font-weight: 850;
		color: var(--gold);
	}
	.of {
		flex: none;
		font-size: 0.7rem;
		color: var(--text-3);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	@media (prefers-reduced-motion: reduce) {
		.env svg {
			animation: none;
		}
		.track i {
			transition: none;
		}
	}
	@container ec (max-width: 620px) {
		.auction {
			grid-template-columns: minmax(0, 1fr);
		}
		.sold {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
