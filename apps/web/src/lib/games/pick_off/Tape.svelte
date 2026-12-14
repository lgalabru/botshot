<script lang="ts">
	// The tape, newest first: who took which way, how many at what price, and from which maker.
	// People by name; backfill bots greyed, so the crowd's own trades stand out.
	import { showClock } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import { px, type TapeLine } from './view.ts';

	let { lines, seatName, over = false }: { lines: TapeLine[]; seatName: (id: string | null) => string; over?: boolean } = $props();
</script>

<section class="tape" aria-label="The tape: every fill, newest first">
	<h3>Tape <span class="sub">newest first</span></h3>
	{#if lines.length}
		<ol>
			{#each lines as t (t.key)}
				<li class={{ bot: !t.person, fresh: t.fresh && !over }} style:--c={seatColor(t.seat_id)}>
					<span class="at num">{showClock(t.at_ms)}</span>
					<span class="who" title={t.who}>{t.who}</span>
					<span class={['side', t.side]}>{t.side === 'buy' ? 'buys' : 'sells'}</span>
					<span class="sz num">{t.size}</span>
					<span class="px num">{px(t.price)}</span>
					<span class="mk" title="from {seatName(t.seat_id)}"><SeatAvatar seatId={t.seat_id} size={15} name={seatName(t.seat_id)} /></span>
				</li>
			{/each}
		</ol>
	{:else}
		<p class="empty">No trades yet.</p>
	{/if}
</section>

<style>
	.tape {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.3rem;
		padding: 0.5rem 0.65rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-height: 0;
		overflow: hidden;
	}
	h3 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
		overflow: hidden;
	}
	.sub {
		margin-left: 0.35rem;
		font-size: 0.64rem;
		font-weight: 600;
		letter-spacing: 0;
		text-transform: none;
		color: var(--text-3);
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		align-content: start;
		gap: 1px;
		min-height: 0;
		overflow: hidden;
	}
	li {
		display: grid;
		grid-template-columns: 2.3rem minmax(0, 1fr) 2.75rem 1.2rem 3.1rem 1rem;
		align-items: center;
		gap: 0.3rem;
		padding: 0.08rem 0.25rem;
		border-radius: 3px;
		font-size: 0.8rem;
	}
	li.fresh {
		background: color-mix(in srgb, var(--c) 22%, transparent);
	}
	.at {
		font-size: 0.7rem;
		color: var(--text-3);
	}
	.who {
		font-weight: 750;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.bot .who {
		font-weight: 500;
		font-style: italic;
		color: var(--text-3);
	}
	.bot .sz,
	.bot .px {
		color: var(--text-3);
	}
	.side {
		font-size: 0.68rem;
		font-weight: 900;
		letter-spacing: 0.06em;
		text-transform: uppercase;
	}
	.side.buy {
		color: var(--up);
	}
	.side.sell {
		color: var(--down);
	}
	.bot .side {
		opacity: 0.6;
	}
	.sz,
	.px {
		text-align: right;
		font-weight: 700;
	}
	.mk {
		display: flex;
		align-items: center;
		gap: 0.25rem;
		min-width: 0;
		font-size: 0.72rem;
		color: var(--text-2);
	}
	.empty {
		margin: 0;
		font-size: 0.75rem;
		color: var(--text-3);
	}
</style>
