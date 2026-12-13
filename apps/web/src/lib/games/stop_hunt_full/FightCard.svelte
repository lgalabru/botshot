<script lang="ts">
	// Before each bout: the round's card, every match as two corners with seeds, and what the
	// crowd has on each. Round 1 opens with it as the drawn bracket's first look.
	import { countdownText } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { HuntPublic } from './types.ts';
	import { chips, oddsText, poolOf } from './view.ts';

	let { pub, leftMs, fee }: { pub: HuntPublic; leftMs: number | null; fee: number } = $props();

	const rows = $derived(pub.matches.map((m) => ({ m, pool: poolOf(pub, m) })));
	const dense = $derived(rows.length > 4);
</script>

<section class={['card', { dense }]} aria-label="The card for {pub.round_label}">
	<header>
		<div>
			<div class="eyebrow">{pub.round === 1 ? 'The draw' : 'Next up'} · {pub.round_label}</div>
			<h2>{rows.length === 1 ? 'One match. One champion.' : `${rows.length} matches, all at once`}</h2>
		</div>
		<div class="when">
			<span>Bout starts in</span>
			<b class="num">{leftMs != null ? countdownText(leftMs) : '—'}</b>
		</div>
	</header>
	<ol>
		{#each rows as { m, pool } (m.match)}
			<li>
				<span class="no num">{m.match}</span>
				{#each ['a', 'b'] as const as c, i (c)}
					{@const s = m.seats[c]}
					{@const side = pool ? pool[c] : null}
					{#if i === 1}<span class="vs">vs</span>{/if}
					<span class={['who', c]} style:--c={seatColor(s?.seat_id)}>
						{#if s}<SeatAvatar seatId={s.seat_id} size={dense ? 22 : 30} />{/if}
						<span class="nm">
							<b title={s?.name ?? 'bye'}>{s?.name ?? 'bye'}</b>
							<small>{s ? `Seed ${s.seed}` : 'goes through'}{side && side.stake > 0 ? ` · ${chips(side.stake)} on · ${oddsText(side.odds)}` : ''}</small>
						</span>
					</span>
				{/each}
			</li>
		{/each}
	</ol>
	<footer>
		{#if pub.crowd.bracket.open}Brackets are open: {pub.crowd.bracket.entries} in, {chips(fee)} chips each, {chips(pub.crowd.bracket.pool)} in the pool.{:else}Picks stay open into the bout. The crowd has {chips(pub.crowd.picks.reduce((n, p) => n + p.pool, 0))} chips on this round.{/if}
	</footer>
</section>

<style>
	.card {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr) auto;
		gap: 0.8rem;
		padding: 1.1rem 1.3rem;
		height: 100%;
		border-radius: var(--radius);
		background: radial-gradient(70% 60% at 50% 0%, color-mix(in srgb, var(--bad) 14%, transparent), transparent 70%), var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-height: 0;
		min-width: 0;
		overflow: hidden;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: end;
		gap: 1rem;
	}
	.eyebrow {
		font-size: 0.78rem;
		font-weight: 900;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--bad);
	}
	h2 {
		margin: 0;
		font-size: 2.1rem;
		font-weight: 900;
		line-height: 1.1;
	}
	.when {
		display: grid;
		justify-items: end;
		font-size: 0.75rem;
		font-weight: 800;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.when b {
		font-size: 2.4rem;
		line-height: 1;
		color: var(--text);
		font-variant-numeric: tabular-nums;
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		align-content: center;
		gap: 0.55rem;
		min-height: 0;
	}
	.dense ol {
		grid-template-columns: repeat(2, minmax(0, 1fr));
		column-gap: 1rem;
		gap: 0.4rem 1rem;
	}
	li {
		display: grid;
		grid-template-columns: 1.6rem minmax(0, 1fr) 2rem minmax(0, 1fr);
		align-items: center;
		gap: 0.6rem;
		padding: 0.6rem 0.8rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--stage-line);
	}
	.dense li {
		padding: 0.4rem 0.6rem;
		gap: 0.45rem;
	}
	.no {
		font-weight: 900;
		color: var(--text-3);
		text-align: center;
	}
	.vs {
		text-align: center;
		font-size: 0.8rem;
		font-weight: 900;
		text-transform: uppercase;
		color: var(--bad);
	}
	.who {
		display: flex;
		align-items: center;
		gap: 0.55rem;
		min-width: 0;
		padding-left: 0.5rem;
		border-left: 3px solid var(--c);
	}
	.who.b {
		flex-direction: row-reverse;
		text-align: right;
		padding-left: 0;
		padding-right: 0.5rem;
		border-left: none;
		border-right: 3px solid var(--c);
	}
	.nm {
		display: grid;
		min-width: 0;
	}
	.nm b {
		font-size: 1.15rem;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.dense .nm b {
		font-size: 0.95rem;
	}
	.nm small {
		font-size: 0.75rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		font-variant-numeric: tabular-nums;
	}
	footer {
		font-size: 0.85rem;
		color: var(--text-2);
	}
	@container hunt (max-width: 760px) {
		.dense ol {
			grid-template-columns: minmax(0, 1fr);
		}
		h2 {
			font-size: 1.3rem;
		}
		.when b {
			font-size: 1.6rem;
		}
		li {
			grid-template-columns: 1.2rem minmax(0, 1fr);
		}
		.vs {
			display: none;
		}
		.who.b {
			grid-column: 2;
			flex-direction: row;
			text-align: left;
			border-right: none;
			border-left: 3px solid var(--c);
			padding: 0 0 0 0.5rem;
		}
	}
</style>
