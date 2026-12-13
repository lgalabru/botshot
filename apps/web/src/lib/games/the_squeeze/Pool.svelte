<script lang="ts">
	// The crowd's pool: what is staked on who is cut next, seat by seat, with what a chip on each
	// would pay back, whether betting is open and when it closes, and what the last cut paid.
	import { countdownText } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import TickNumber from '../../show/TickNumber.svelte';
	import type { CrowdView } from './types.ts';
	import { chips, type PoolRow, type RingClock } from './view.ts';

	let {
		crowd,
		rows,
		clock,
		payout,
		over,
		max = 8
	}: {
		crowd: CrowdView;
		rows: PoolRow[];
		clock: RingClock;
		payout: { ring: number; text: string } | null;
		over: boolean;
		max?: number;
	} = $props();

	const top = $derived(Math.max(1, ...rows.map((r) => r.stake)));
	const shown = $derived(rows.slice(0, max));
	const state = $derived(
		over ? 'Match over' : crowd.open ? 'Betting open' : clock.phase === 'ring' && clock.cuts === 0 ? 'Nobody is cut this ring' : clock.phase === 'ring' ? 'Bets closed' : 'Bets open with the next ring'
	);
</script>

<section class={['pool', { open: crowd.open, over }]} aria-label="Who goes next: the crowd's pool">
	<header>
		<div class="t">
			<h3>Who goes next?</h3>
			<span class="sub num">{crowd.bettors} {crowd.bettors === 1 ? 'bettor' : 'bettors'}{crowd.carried > 0 ? ` · ${chips(crowd.carried)} carried` : ''}</span>
		</div>
		<span class="total num"><TickNumber value={crowd.pool} format={chips} /></span>
	</header>

	<div class={['state', { open: crowd.open }]}>
		<span>{state}</span>
		{#if crowd.open && crowd.closes_in_ms != null && !over}
			<span class="cd">closes in <b class="num">{countdownText(crowd.closes_in_ms)}</b></span>
		{/if}
	</div>

	{#if shown.some((r) => r.stake > 0)}
		<ol class="rows">
			{#each shown as r (r.seat.seat_id)}
				<li class={r.seat.zone} style:--c={seatColor(r.seat.seat_id)}>
					<SeatAvatar seatId={r.seat.seat_id} size={18} />
					<span class="n" title={r.seat.name}>{r.seat.name}</span>
					<span class="b" aria-hidden="true"><i style:width="{(r.stake / top) * 100}%"></i></span>
					<span class="s num">{r.stake ? chips(r.stake) : '—'}</span>
					<span class="o num">{r.odds != null ? `×${r.odds < 10 ? r.odds.toFixed(1) : Math.round(r.odds)}` : ''}</span>
				</li>
			{/each}
		</ol>
	{:else}
		<p class="empty">{over ? 'The crowd is settled.' : crowd.open ? 'No stakes yet this ring.' : 'No stakes on this ring.'}</p>
	{/if}
	{#if payout}<p class="paid">Ring {payout.ring}: {payout.text}</p>{/if}
</section>

<style>
	.pool {
		display: grid;
		gap: 0.4rem;
		padding: 0.55rem 0.65rem 0.6rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: flex-start;
		gap: 0.6rem;
	}
	.t {
		display: grid;
		min-width: 0;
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
	.total {
		font-family: var(--display);
		font-size: 1.9rem;
		font-weight: 900;
		line-height: 1;
		color: var(--gold);
	}
	.state {
		display: flex;
		justify-content: center;
		align-items: center;
		gap: 0.5rem;
		min-height: 1.9rem;
		padding: 0.15rem 0.5rem;
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		color: var(--text-3);
		font-weight: 800;
		font-size: 0.85rem;
	}
	.state.open {
		background: color-mix(in srgb, var(--safe) 18%, transparent);
		border: 1px solid color-mix(in srgb, var(--safe) 50%, transparent);
		color: var(--safe);
	}
	.cd {
		font-weight: 650;
		color: var(--text-2);
	}
	.cd b {
		color: var(--text);
		font-size: 1rem;
	}
	.rows {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.2rem;
	}
	.rows li {
		display: grid;
		grid-template-columns: auto minmax(0, 2.2fr) minmax(0, 1fr) 3.2rem 2.8rem;
		align-items: center;
		gap: 0.4rem;
		font-size: 0.86rem;
	}
	.n {
		font-weight: 750;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	li.danger .n {
		color: var(--danger);
	}
	li.line .n {
		color: var(--line);
	}
	.b {
		height: 0.45rem;
		border-radius: 999px;
		background: color-mix(in srgb, var(--text-3) 14%, transparent);
		overflow: hidden;
	}
	.b i {
		display: block;
		height: 100%;
		background: var(--c);
		transition: width 0.5s;
	}
	.s {
		text-align: right;
		font-weight: 800;
	}
	.o {
		text-align: right;
		color: var(--text-3);
		font-size: 0.8rem;
	}
	.empty,
	.paid {
		margin: 0;
		font-size: 0.8rem;
		color: var(--text-3);
	}
	.paid {
		padding-top: 0.3rem;
		border-top: 1px solid var(--stage-line);
		color: var(--text-2);
	}
	@media (prefers-reduced-motion: reduce) {
		.b i {
			transition: none;
		}
	}
</style>
