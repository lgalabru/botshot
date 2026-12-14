<script lang="ts">
	// The crowd's pool: who the chips are on, kitchen by kitchen, and what a chip on each would pay
	// back if it wins. Backing is open from the reveal to the buzzer; after that the pool rides on
	// service.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import TickNumber from '../../show/TickNumber.svelte';
	import type { SiPublic } from './types.ts';
	import { chips, oddsText, type PoolRow } from './view.ts';

	let {
		pub,
		rows,
		payout,
		max = 12
	}: {
		pub: SiPublic;
		rows: PoolRow[];
		/** The payout's sentence once the match is over. */
		payout: string | null;
		max?: number;
	} = $props();

	const over = $derived(pub.clock.phase === 'over');
	const top = $derived(Math.max(1, ...rows.map((r) => r.stake)));
	// As many rows as the panel has room for, whole: a row cut in half reads as a glitch.
	// A wide, short panel (service) lays the rows out in columns.
	let listH = $state(0);
	let listW = $state(0);
	const ROW = 22;
	const GAP = 3.5;
	const COL = 260;
	const cols = $derived(listW > 0 ? Math.max(1, Math.floor((listW + 16) / (COL + 16))) : 1);
	const fits = $derived(listH > 0 ? Math.max(1, Math.floor((listH + GAP) / (ROW + GAP))) * cols : max);
	const room = $derived(Math.min(max, fits));
	const shown = $derived(rows.length > room ? rows.slice(0, Math.max(1, room - 1)) : rows);
	const hidden = $derived(rows.length - shown.length);
	const stateWords = $derived(over ? 'Settled' : pub.crowd.open ? 'Backing open until the buzzer' : 'Backing closed at the buzzer');
</script>

<section class={['pool', { open: pub.crowd.open, over }]} aria-label="Back a kitchen: the crowd's pool">
	<header>
		<div class="t">
			<h3>Back a kitchen</h3>
			<span class="sub num">{pub.crowd.backers} {pub.crowd.backers === 1 ? 'backer' : 'backers'}</span>
		</div>
		<span class="total num"><TickNumber value={pub.crowd.pool} format={chips} /></span>
	</header>
	<div class={['state', { open: pub.crowd.open }]}>{stateWords}</div>
	<div class="list" bind:clientHeight={listH} bind:clientWidth={listW}>
	{#if shown.some((r) => r.stake > 0)}
		<ol class="rows" style:grid-template-columns="repeat({cols}, minmax(0, 1fr))">
			{#each shown as r (r.seat.seat_id)}
				<li style:--c={seatColor(r.seat.seat_id)} class={{ none: r.stake === 0 }}>
					<SeatAvatar seatId={r.seat.seat_id} size={18} />
					<span class="n" title={r.seat.name}>{r.seat.name}</span>
					<span class="b" aria-hidden="true"><i style:width="{(r.stake / top) * 100}%"></i></span>
					<span class="s num">{r.stake ? chips(r.stake) : '—'}</span>
					<span class="o num" title="What one chip pays back if this kitchen wins">{r.odds != null ? oddsText(r.odds) : ''}</span>
				</li>
			{/each}
			{#if hidden > 0}<li class="more num">+{hidden} more {hidden === 1 ? 'kitchen' : 'kitchens'}</li>{/if}
		</ol>
	{:else}
		<p class="empty">{pub.crowd.open ? 'No chips down yet.' : 'Nobody backed a kitchen.'}</p>
	{/if}
	</div>
	{#if payout}<p class="paid">{payout}</p>{/if}
</section>

<style>
	.pool {
		display: grid;
		grid-template-rows: auto auto minmax(0, 1fr) auto;
		gap: 0.4rem;
		padding: 0.55rem 0.65rem 0.6rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
		min-height: 0;
		overflow: hidden;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 0.5rem;
	}
	.t {
		display: grid;
	}
	h3 {
		margin: 0;
		font-size: 0.75rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
	}
	.sub {
		font-size: 0.72rem;
		color: var(--text-3);
	}
	.total {
		font-family: var(--display);
		font-size: 1.7rem;
		font-weight: 900;
		color: var(--gold);
	}
	.state {
		padding: 0.25rem 0.5rem;
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		font-size: 0.78rem;
		font-weight: 750;
		color: var(--text-2);
		text-align: center;
	}
	.state.open {
		background: color-mix(in srgb, var(--good) 15%, transparent);
		color: var(--good);
	}
	.rows {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 3.5px 16px;
	}
	.list {
		min-height: 0;
		overflow: hidden;
	}
	li.more {
		display: block;
		font-size: 0.75rem;
		line-height: 22px;
		color: var(--text-3);
	}
	li {
		height: 22px;
		display: grid;
		grid-template-columns: 18px minmax(0, 1fr) 3.2rem 2.8rem 2.6rem;
		align-items: center;
		gap: 0.4rem;
		font-size: 0.86rem;
	}
	li.none {
		opacity: 0.6;
	}
	.n {
		font-weight: 750;
		color: var(--c);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.b {
		height: 0.4rem;
		border-radius: 999px;
		background: var(--surface-3);
		overflow: hidden;
	}
	.b i {
		display: block;
		height: 100%;
		background: var(--c);
		transition: width 0.5s ease-out;
	}
	.s {
		text-align: right;
		font-weight: 800;
	}
	.o {
		text-align: right;
		color: var(--text-2);
		font-size: 0.8rem;
	}
	.empty,
	.paid {
		margin: 0;
		font-size: 0.8rem;
		color: var(--text-3);
	}
	.paid {
		color: var(--gold);
		font-weight: 700;
	}
</style>
