<script lang="ts">
	// The crowd's bust pool: how much is in it, whether betting is open, and the stakes on each
	// seat still in with what a chip on it would return if that seat bust at the next settlement.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import TickNumber from '../../show/TickNumber.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { Crowd } from './types.ts';
	import { chips, type PoolRow } from './view.ts';

	let { crowd, rows, over, limit = 8 }: { crowd: Crowd; rows: PoolRow[]; over: boolean; limit?: number } = $props();

	const top = $derived(Math.max(1, ...rows.map((r) => r.stake)));
	const shown = $derived(rows.slice(0, limit));
</script>

<section class="pool" aria-label="Bust pool">
	<header>
		<div>
			<h3>Bust pool</h3>
			<div class="sub">
				{crowd.bettors} {crowd.bettors === 1 ? 'bettor' : 'bettors'}{#if crowd.carried > 0} · {chips(crowd.carried)} carried{/if}
			</div>
		</div>
		<div class="amt num"><TickNumber value={crowd.pool} format={chips} /></div>
	</header>
	<div class={['state', over ? 'shut' : crowd.betting_open ? 'open' : 'closed']}>
		{over ? 'Table finished · stakes refunded' : crowd.betting_open ? 'Betting open: who busts next?' : 'Betting closed until the next deal'}
	</div>
	<ol class="rows">
		{#each shown as r (r.seat_id)}
			<li class={['d-' + r.danger]} style:--c={seatColor(r.seat_id)}>
				<SeatAvatar seatId={r.seat_id} size={18} />
				<span class="name" title={r.name}>{r.name}</span>
				<span class="bar"><i style:width="{(r.stake / top) * 100}%"></i></span>
				<span class="stake num">{r.stake ? chips(r.stake) : '—'}</span>
				<span class="pays num">{r.pays != null ? `×${r.pays < 10 ? r.pays.toFixed(1) : Math.round(r.pays)}` : ''}</span>
			</li>
		{:else}
			<li class="none">Nobody is left to bet on.</li>
		{/each}
	</ol>
</section>

<style>
	.pool {
		display: grid;
		grid-template-rows: auto auto minmax(0, 1fr);
		gap: 0.4rem;
		min-height: 0;
		padding: 0.55rem 0.7rem;
		border-radius: var(--radius);
		background:
			radial-gradient(90% 80% at 100% 0%, rgba(229, 72, 77, 0.14), transparent 70%),
			var(--stage-panel);
		border: 1px solid var(--stage-line);
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: flex-start;
		gap: 0.6rem;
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
		font-size: 0.75rem;
		color: var(--text-3);
	}
	.amt {
		font-family: var(--display);
		font-size: 2rem;
		font-weight: 900;
		line-height: 1;
		color: #ff8a80;
	}
	.state {
		font-size: 0.74rem;
		font-weight: 800;
		letter-spacing: 0.04em;
		padding: 0.18rem 0.5rem;
		border-radius: 6px;
		text-align: center;
	}
	.open {
		background: rgba(63, 208, 122, 0.15);
		color: var(--up);
		border: 1px solid rgba(63, 208, 122, 0.4);
	}
	.closed,
	.shut {
		background: color-mix(in srgb, var(--text) 6%, transparent);
		color: var(--text-3);
		border: 1px solid var(--stage-line);
	}
	.rows {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		align-content: start;
		gap: 0.2rem;
		min-height: 0;
		overflow: hidden;
	}
	li {
		display: grid;
		grid-template-columns: auto minmax(0, 7.5rem) minmax(0, 1fr) 2.8rem 2.6rem;
		align-items: center;
		gap: 0.45rem;
		font-size: 0.8rem;
	}
	.name {
		font-weight: 700;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		color: color-mix(in srgb, var(--c) 55%, var(--text));
	}
	.d-critical .name::after {
		content: ' ●';
		color: #ff5a4f;
	}
	.bar {
		height: 0.55rem;
		border-radius: 3px;
		background: color-mix(in srgb, var(--text) 7%, transparent);
		overflow: hidden;
	}
	.bar i {
		display: block;
		height: 100%;
		background: var(--c);
		transition: width 0.5s ease;
	}
	.stake {
		text-align: right;
		font-weight: 800;
	}
	.pays {
		text-align: right;
		color: var(--text-3);
		font-size: 0.74rem;
	}
	.none {
		display: block;
		color: var(--text-3);
	}
</style>
