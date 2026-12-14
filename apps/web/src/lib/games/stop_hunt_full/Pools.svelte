<script lang="ts">
	// What the crowd has on each corner of the featured match and what a chip on each would pay,
	// then the bracket pool and its leaders.
	import { countdownText } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { CrowdView } from './types.ts';
	import { chips, oddsText, type PoolView } from './view.ts';

	let {
		pool,
		crowd,
		seatName,
		over,
		settled = null,
		leaders = 3
	}: {
		pool: PoolView | null;
		crowd: CrowdView;
		seatName: (id: string | null) => string;
		over: boolean;
		/** The game's sentence for how this match's pool was paid, once it is. */
		settled?: string | null;
		leaders?: number;
	} = $props();
</script>

<section class="panel" aria-label="The crowd's picks">
	<h3>
		Picks
		{#if pool}<span class="muted">match {pool.match} · {pool.pool > 0 || !settled ? `${chips(pool.pool)} in the pool` : 'settled'}</span>{/if}
	</h3>
	{#if pool && settled && pool.pool === 0}
		<p class="paid">{settled}</p>
	{:else if pool}
		<div class="split" aria-hidden="true">
			<i style:flex-grow={Math.max(0.0001, pool.a.stake)} style:background={seatColor(pool.a.seat_id)}></i>
			<i style:flex-grow={Math.max(0.0001, pool.b.stake)} style:background={seatColor(pool.b.seat_id)}></i>
		</div>
		{#each [pool.a, pool.b] as side, i (i)}
			<div class="row">
				{#if side.seat_id}<SeatAvatar seatId={side.seat_id} size={18} />{/if}
				<span class="nm" title={seatName(side.seat_id)}>{seatName(side.seat_id)}</span>
				<span class="st num">{chips(side.stake)}</span>
				<span class="od num">{oddsText(side.odds)}</span>
			</div>
		{/each}
		<div class="foot">
			{#if settled}
				{settled}
			{:else if over}
				Picks are settled.
			{:else if pool.open}
				Open{pool.closesInMs != null ? ` · close in ${countdownText(pool.closesInMs)}` : ''} · {crowd.bettors} picking
			{:else}
				Closed · {crowd.bettors} picked this round
			{/if}
		</div>
	{:else}
		<p class="foot">No picks on this match.</p>
	{/if}
	<div class="br">
		<div class="brh">
			<b>Brackets</b>
			<!-- The pool reads 0 once it is paid out at the end: say nothing then, not "0 pool". -->
			<span class="num">{crowd.bracket.entries} in{crowd.bracket.pool > 0 ? ` · ${chips(crowd.bracket.pool)} pool` : ''}</span>
		</div>
		{#each crowd.bracket.leaders.slice(0, leaders) as l, i (l.spectator_id)}
			<div class="lead">
				<span class="rk num">{i + 1}</span>
				<span class="nm" title={l.name}>{l.name}</span>
				<span class="num pts">{l.points} pts</span>
				<span class="num mx">of {l.max}</span>
			</div>
		{/each}
	</div>
</section>

<style>
	.panel {
		display: grid;
		gap: 0.35rem;
		padding: 0.55rem 0.65rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
	}
	h3 {
		margin: 0;
		font-size: 0.75rem;
		font-weight: 900;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	h3 .muted {
		font-weight: 600;
		letter-spacing: 0.02em;
		text-transform: none;
		color: var(--text-3);
	}
	.split {
		display: flex;
		gap: 2px;
		height: 0.4rem;
		border-radius: 99px;
		overflow: hidden;
		background: var(--surface-3);
	}
	.split i {
		flex-basis: 0;
		transition: flex-grow 0.5s ease;
	}
	.row,
	.lead {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto 3.2rem;
		align-items: center;
		gap: 0.45rem;
		font-size: 0.85rem;
	}
	.nm {
		font-weight: 700;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.st,
	.od,
	.pts,
	.mx {
		text-align: right;
		font-variant-numeric: tabular-nums;
	}
	.od {
		font-weight: 900;
		color: var(--warn);
	}
	.paid {
		margin: 0;
		font-size: 0.85rem;
		color: var(--text-2);
	}
	.foot {
		margin: 0;
		font-size: 0.72rem;
		color: var(--text-3);
	}
	.br {
		display: grid;
		gap: 0.2rem;
		padding-top: 0.35rem;
		border-top: 1px solid var(--stage-line);
	}
	.brh {
		display: flex;
		justify-content: space-between;
		font-size: 0.72rem;
		color: var(--text-3);
	}
	.brh b {
		color: var(--text);
		text-transform: uppercase;
		letter-spacing: 0.12em;
	}
	.lead {
		grid-template-columns: 1rem minmax(0, 1fr) auto 2.6rem;
		font-size: 0.78rem;
	}
	.rk,
	.mx {
		color: var(--text-3);
	}
	.pts {
		font-weight: 800;
	}
	@media (prefers-reduced-motion: reduce) {
		.split i {
			transition: none;
		}
	}
</style>
