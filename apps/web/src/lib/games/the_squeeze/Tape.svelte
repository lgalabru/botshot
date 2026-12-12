<script lang="ts">
	// The seats' trades, newest first: when, who, which way, how many at what price.
	import { showClock } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { TapeRow } from './types.ts';

	let { rows, seatName, over = false, limit = 18 }: { rows: TapeRow[]; seatName: (id: string | null) => string; over?: boolean; limit?: number } = $props();

	const shown = $derived(rows.slice(0, limit));
</script>

<section class="tape" aria-label="The tape: seats' trades">
	<h3>Tape <span class="sub">seats' trades in SQZ, newest first</span></h3>
	{#if shown.length}
		<ol>
			{#each shown as t, i (`${t.at_ms}-${t.seat_id}-${t.side}-${t.price}-${t.size}-${i}`)}
				<li style:--c={seatColor(t.seat_id)} class={{ fresh: i === 0 && !over }}>
					<span class="at num">{showClock(t.at_ms)}</span>
					<SeatAvatar seatId={t.seat_id} size={16} />
					<span class="who" title={seatName(t.seat_id)}>{seatName(t.seat_id)}</span>
					<span class={['side', t.side]}>{t.side === 'buy' ? 'buys' : 'sells'}</span>
					<span class="sz num">{t.size}</span>
					<span class="px num">@ {t.price.toFixed(2)}</span>
				</li>
			{/each}
		</ol>
	{:else}
		<p class="empty">No seat has traded yet.</p>
	{/if}
</section>

<style>
	.tape {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.35rem;
		padding: 0.55rem 0.65rem;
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
	}
	.sub {
		margin-left: 0.35rem;
		font-size: 0.68rem;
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
		gap: 0.12rem;
		min-height: 0;
		overflow: hidden;
	}
	li {
		display: grid;
		grid-template-columns: 2.6rem auto minmax(0, 1fr) 2.6rem 2.3rem 4rem;
		align-items: center;
		gap: 0.35rem;
		padding: 0.1rem 0.3rem;
		border-radius: var(--radius-sm);
		font-size: 0.84rem;
	}
	li.fresh {
		background: color-mix(in srgb, var(--c) 14%, transparent);
	}
	.at {
		color: var(--text-3);
		font-size: 0.75rem;
	}
	.who {
		font-weight: 700;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.side {
		font-weight: 850;
		font-size: 0.72rem;
		text-transform: uppercase;
		letter-spacing: 0.06em;
	}
	.side.buy {
		color: var(--up);
	}
	.side.sell {
		color: var(--down);
	}
	.sz {
		text-align: right;
		font-weight: 800;
	}
	.px {
		text-align: right;
		color: var(--text-2);
	}
	.empty {
		margin: 0;
		font-size: 0.85rem;
		color: var(--text-3);
	}
</style>
