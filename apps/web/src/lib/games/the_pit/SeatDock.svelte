<script lang="ts">
	// A seat's own view of itself, below the stage: its bag against its target, how its last
	// call went, what each part of its last answer did (accepts and offers, refused or not, in
	// words), the private notices it received, and what its calls have used.
	import type { DocEvent } from '../../api/types.ts';
	import TokenBag from './TokenBag.svelte';
	import type { PitPublic, PitSeat, SeatMine } from './types.ts';
	import { CALL_WORDS, chips, resultWords } from './view.ts';

	let {
		mine,
		seat,
		pub,
		events,
		seatName
	}: { mine: SeatMine; seat: PitSeat | null; pub: PitPublic; events: DocEvent[]; seatName: (id: string | null) => string } = $props();

	const notices = $derived(events.filter((e) => e.kind === 'rejected' && (e.seat_id === mine.seat_id || e.private)).slice(-6).reverse());
	const myOffers = $derived(pub.offers.filter((o) => o.from === mine.seat_id));
	const forMe = $derived(pub.offers.filter((o) => o.to === mine.seat_id));
	const call = $derived(mine.last_call);
</script>

<section class="dock" aria-label="Your seat">
	<header>
		<h3>Your seat · {seatName(mine.seat_id)}</h3>
		{#if seat}<span class="muted small">{seat.filled} of {seat.of} target units · {chips(seat.points.match)} points{seat.done_beat != null ? ` · complete in beat ${seat.done_beat}` : ''}</span>{/if}
	</header>

	<div class="cols">
		<div class="block">
			<h4>Your bag</h4>
			{#if seat}
				<dl class="bags">
					<div><dt>Holding</dt><dd><TokenBag bag={seat.bag} kinds={pub.kinds} size={14} repeatUpTo={4} /></dd></div>
					<div><dt>Target</dt><dd><TokenBag bag={seat.target} kinds={pub.kinds} size={14} repeatUpTo={4} /></dd></div>
					<div><dt>Missing</dt><dd><TokenBag bag={seat.missing} kinds={pub.kinds} size={14} hollow repeatUpTo={4} empty="nothing: complete" /></dd></div>
					<div><dt>Spares</dt><dd><TokenBag bag={seat.spares} kinds={pub.kinds} size={14} repeatUpTo={4} empty="none" /></dd></div>
				</dl>
				<p class="small muted">Your offers open now: {myOffers.length ? myOffers.map((o) => `#${o.id}`).join(', ') : 'none'} · made to you: {forMe.length ? forMe.map((o) => `#${o.id}`).join(', ') : 'none'}</p>
			{:else}
				<p class="small muted">You are not dealt into this round.</p>
			{/if}
		</div>

		<div class="block">
			<h4>Your last call</h4>
			{#if call}
				<p class={['call', call.status]}>
					<b>{call.status === 'ok' ? 'On time' : call.status === 'late' ? 'Late' : call.status === 'invalid' ? 'Unreadable' : 'Failed'}</b>: {CALL_WORDS[call.status]} · {(call.latency_ms / 1000).toFixed(1)} s
					{#if call.error}<br /><span class="small">{call.error}</span>{/if}
				</p>
			{:else}
				<p class="small muted">No call yet this round.</p>
			{/if}
			<h4>What your last answer did</h4>
			{#if mine.results.length}
				<ul class="results">
					{#each mine.results as r, i (i)}<li class={r.code === 'ok' ? 'ok' : 'bad'}>{resultWords(r)}</li>{/each}
				</ul>
			{:else}
				<p class="small muted">It accepted and offered nothing.</p>
			{/if}
		</div>

		<div class="block">
			<h4>Notices to you</h4>
			{#if notices.length}
				<ul class="results">
					{#each notices as n (n.id)}<li class="bad">{n.text}</li>{/each}
				</ul>
			{:else}
				<p class="small muted">No accept of yours has been refused.</p>
			{/if}
			<h4>Usage</h4>
			<p class="small num">{mine.usage.calls} calls · {chips(mine.usage.tokens)} tokens{mine.usage.cost_usd != null ? ` · $${mine.usage.cost_usd.toFixed(4)}` : ''}</p>
		</div>
	</div>
</section>

<style>
	.dock {
		display: grid;
		gap: 0.8rem;
	}
	header {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.4rem 1rem;
	}
	h3,
	h4 {
		margin: 0;
	}
	h4 {
		font-size: 0.9rem;
	}
	.cols {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(16rem, 1fr));
		gap: 1rem;
	}
	.block {
		display: grid;
		align-content: start;
		gap: 0.5rem;
		padding: 0.8rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		min-width: 0;
	}
	.bags {
		display: grid;
		gap: 0.35rem;
		margin: 0;
	}
	.bags div {
		display: grid;
		grid-template-columns: 4.5rem minmax(0, 1fr);
		align-items: center;
	}
	dt {
		font-size: 0.7rem;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--text-3);
	}
	dd {
		margin: 0;
	}
	p {
		margin: 0;
	}
	.call.ok b {
		color: var(--good);
	}
	.call.late b,
	.call.invalid b,
	.call.failed b {
		color: var(--bad);
	}
	.results {
		margin: 0;
		padding-left: 1.1rem;
		font-size: 0.86rem;
	}
	.results .ok {
		color: var(--good);
	}
	.results .bad {
		color: var(--text-2);
	}
</style>
