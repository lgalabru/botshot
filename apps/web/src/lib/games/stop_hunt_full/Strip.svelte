<script lang="ts">
	// Every other match of the round as a mini bar: both Traders' health, who won and how. A
	// knockout flashes the card for a few seconds, so a switch of the featured match makes sense.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import type { Corner, MatchView } from './types.ts';
	import { BY_SHORT, flashing, healthTone } from './view.ts';

	let { matches, now, over }: { matches: MatchView[]; now: number; over: boolean } = $props();

	const health = (m: MatchView, c: Corner) => {
		const t = m.markets?.[c]?.trader;
		return t ? (t.knocked_out ? 0 : t.health) : 1;
	};
</script>

<div class="strip" style:--n={Math.max(1, matches.length)} aria-label="The other matches">
	{#each matches as m (m.match)}
		<div class={['card', { flash: flashing(m, now) && !over, done: m.status === 'over' }]}>
			<span class="no num">{m.match}</span>
			{#each ['a', 'b'] as const as c (c)}
				{@const s = m.seats[c]}
				{@const hp = health(m, c)}
				{@const won = m.winner != null && s?.seat_id === m.winner}
				{@const lost = m.winner != null && !won}
				<div class={['side', c, { won, lost }]}>
					{#if s}<SeatAvatar seatId={s.seat_id} size={16} out={lost} />{/if}
					<span class="nm" title={s?.name ?? 'bye'}>{s?.name ?? 'bye'}</span>
					{#if m.status === 'over'}
						<span class="out num">{won ? (m.by ? BY_SHORT[m.by] : '✓') : m.markets?.[c]?.trader.knocked_out ? 'KO' : ''}</span>
					{:else}
						<span class="out num">{Math.round(hp * 100)}</span>
					{/if}
					<span class={['hb', healthTone(hp, lost && m.by === 'knockout')]}><i style:width="{hp * 100}%"></i></span>
				</div>
			{/each}
		</div>
	{/each}
</div>

<style>
	.strip {
		display: grid;
		grid-template-columns: repeat(var(--n), minmax(0, 1fr));
		gap: 0.5rem;
		min-width: 0;
	}
	.card {
		position: relative;
		display: grid;
		grid-template-columns: 1.2rem minmax(0, 1fr);
		grid-template-rows: auto auto;
		column-gap: 0.4rem;
		row-gap: 0.3rem;
		align-items: center;
		padding: 0.4rem 0.55rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
	}
	.no {
		grid-row: 1 / span 2;
		font-size: 0.85rem;
		font-weight: 900;
		color: var(--text-3);
		text-align: center;
	}
	.side {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) 1.9rem;
		grid-template-rows: auto 0.28rem;
		column-gap: 0.35rem;
		row-gap: 0.12rem;
		align-items: center;
		min-width: 0;
	}
	.nm {
		font-size: 0.8rem;
		font-weight: 700;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.out {
		font-size: 0.75rem;
		font-weight: 800;
		text-align: right;
		font-variant-numeric: tabular-nums;
	}
	.won .out {
		color: var(--good);
	}
	.lost .nm {
		color: var(--text-3);
		text-decoration: line-through;
	}
	.lost .out {
		color: var(--bad);
	}
	.hb {
		grid-column: 1 / -1;
		height: 0.28rem;
		border-radius: 99px;
		background: var(--surface-3);
		overflow: hidden;
	}
	.hb i {
		display: block;
		height: 100%;
		background: var(--good);
		transition: width 0.45s ease;
	}
	.hb.warn i {
		background: var(--warn);
	}
	.hb.bad i,
	.hb.out i {
		background: var(--bad);
	}
	.flash {
		animation: flash 0.5s ease-in-out 6 alternate;
		border-color: var(--bad);
	}
	.flash::after {
		content: 'KO';
		position: absolute;
		right: 0.4rem;
		top: -0.55rem;
		padding: 0 0.35rem;
		border-radius: 4px;
		background: var(--bad);
		color: #fff;
		font-size: 0.65rem;
		font-weight: 900;
		letter-spacing: 0.1em;
	}
	@keyframes flash {
		to {
			background: color-mix(in srgb, var(--bad) 30%, var(--stage-panel));
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.flash {
			animation: none;
			background: color-mix(in srgb, var(--bad) 22%, var(--stage-panel));
		}
		.hb i {
			transition: none;
		}
	}
	@container hunt (max-width: 760px) {
		.strip {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
