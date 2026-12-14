<script lang="ts">
	// The bell on equity: no knockout, so both equities count up side by side and the higher one
	// goes through. The count follows the show clock, so a replay scrubbed into it shows the same.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { MatchView } from './types.ts';
	import { BY_WORDS, credits, type BellMoment } from './view.ts';

	let { bell, match }: { bell: BellMoment; match: MatchView } = $props();

	// Count over the first part of the hold, then rest on the result.
	const k = $derived(Math.min(1, bell.progress / 0.45));
	const ease = $derived(1 - (1 - k) ** 3);
	const sides = $derived(
		(['a', 'b'] as const).map((c) => ({ c, seat: match.seats[c], equity: bell.equity[c], won: match.seats[c]?.seat_id === bell.winner }))
	);
	const top = $derived(Math.max(bell.equity.a, bell.equity.b, 1));
</script>

<div class="bell" role="status">
	<div class="title">The bell</div>
	<div class="sub">{bell.by ? BY_WORDS[bell.by] : ''}: the higher equity goes through</div>
	<div class="sides">
		{#each sides as s (s.c)}
			<div class={['side', { won: s.won && k >= 1 }]} style:--c={seatColor(s.seat?.seat_id)}>
				{#if s.seat}<SeatAvatar seatId={s.seat.seat_id} size={34} ring={s.won && k >= 1} />{/if}
				<span class="nm" title={s.seat?.name}>{s.seat?.name ?? '—'}</span>
				<span class="eq num">{credits(s.equity * ease)}</span>
				<span class="bar"><i style:width="{((s.equity * ease) / top) * 100}%"></i></span>
				<span class="from num">from {credits(bell.e0)}</span>
			</div>
		{/each}
	</div>
</div>

<style>
	.bell {
		display: grid;
		justify-items: center;
		gap: 0.4rem;
		width: min(46rem, 92%);
		padding: 1rem 1.4rem 1.2rem;
		border-radius: 12px;
		background: color-mix(in srgb, var(--surface) 94%, transparent);
		border: 1px solid var(--border-strong);
		box-shadow: 0 18px 60px rgba(0, 0, 0, 0.5);
	}
	.title {
		font-size: 2.6rem;
		font-weight: 900;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		line-height: 1;
		color: var(--warn);
	}
	.sub {
		font-size: 0.85rem;
		color: var(--text-2);
	}
	.sides {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 1rem;
		width: 100%;
		margin-top: 0.4rem;
	}
	.side {
		display: grid;
		justify-items: center;
		gap: 0.25rem;
		padding: 0.6rem;
		border-radius: 8px;
		border: 1px solid var(--stage-line);
		border-top: 3px solid var(--c);
		background: var(--surface-2);
		min-width: 0;
	}
	.side.won {
		background: color-mix(in srgb, var(--good) 14%, var(--surface-2));
		border-color: var(--good);
	}
	.nm {
		max-width: 100%;
		font-weight: 800;
		font-size: 1.05rem;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.eq {
		font-size: 2rem;
		font-weight: 900;
		font-variant-numeric: tabular-nums;
		line-height: 1.1;
	}
	.won .eq {
		color: var(--good);
	}
	.bar {
		width: 100%;
		height: 0.45rem;
		border-radius: 99px;
		background: var(--surface-3);
		overflow: hidden;
	}
	.bar i {
		display: block;
		height: 100%;
		background: var(--c);
	}
	.from {
		font-size: 0.72rem;
		color: var(--text-3);
	}
	@container hunt (max-width: 760px) {
		.title {
			font-size: 1.7rem;
		}
		.eq {
			font-size: 1.25rem;
		}
	}
</style>
