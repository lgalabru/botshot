<script lang="ts">
	// The end: the winning reader with its score, the top trader in the crowd, and the final
	// order of every reader with its round-by-round scores.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import type { PtPublic } from './types.ts';
	import { scoreText, signedWhole, type ReaderCard } from './view.ts';

	let { pub, cards, ended }: { pub: PtPublic; cards: ReaderCard[]; ended: { winner: string | null; score: number; people_winner: string | null } | null } = $props();

	const win = $derived(cards.find((c) => c.seat_id === ended?.winner) ?? cards[0] ?? null);
	const top = $derived(pub.crowd.people[0] ?? null);
	const seatOf = (id: string) => pub.seats.find((s) => s.seat_id === id);
</script>

<section class="finish" aria-label="The result">
	{#if win}
		<div class="win">
			<span class="eyebrow">The best reader</span>
			<div class="who">
				<SeatAvatar seatId={win.seat_id} name={win.name} size={56} />
				<span class="name">{win.name}</span>
			</div>
			<span class="score num">{scoreText(ended?.score ?? win.score)}</span>
		</div>
	{/if}
	{#if top}
		<div class="trader">
			<span class="eyebrow">Top trader</span>
			<span class="name">{ended?.people_winner ?? top.name}</span>
			<span class="num v">{signedWhole(top.profit)}</span>
		</div>
	{/if}
	<ol class="table">
		{#each cards as c (c.seat_id)}
			{@const s = seatOf(c.seat_id)}
			<li class={{ first: c.rank === 1, baseline: c.baseline }}>
				<span class="r num">{c.rank}</span>
				<span class="n">{c.name}{#if c.baseline}<small>&nbsp;· baseline</small>{/if}</span>
				<span class="rounds num">{#each s?.round_scores ?? [] as r, i (i)}<i class={r > 0 ? 'up' : r < 0 ? 'down' : ''}>{scoreText(r)}</i>{/each}</span>
				<b class="num">{scoreText(c.score)}</b>
			</li>
		{/each}
	</ol>
</section>

<style>
	.finish {
		display: grid;
		grid-template-columns: minmax(0, 1.4fr) minmax(0, 1fr);
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.6rem;
		min-height: 0;
		min-width: 0;
	}
	.win,
	.trader {
		display: grid;
		gap: 0.3rem;
		align-content: center;
		padding: 0.9rem 1rem;
		border-radius: var(--radius);
		min-width: 0;
	}
	.win {
		background: linear-gradient(135deg, color-mix(in srgb, var(--gold) 30%, var(--stage-panel)), var(--stage-panel));
		border: 2px solid var(--gold);
	}
	.trader {
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
	}
	.eyebrow {
		font-size: 0.68rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--gold);
	}
	.who {
		display: flex;
		align-items: center;
		gap: 0.7rem;
		min-width: 0;
	}
	/* Two lines before it gives up: a long team name is the whole point of this card. */
	.win .name {
		font-family: var(--display);
		font-size: 1.45rem;
		font-weight: 900;
		line-height: 1.1;
		display: -webkit-box;
		-webkit-box-orient: vertical;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		overflow: hidden;
		overflow-wrap: anywhere;
	}
	.score {
		font-family: var(--display);
		font-size: 2.6rem;
		font-weight: 900;
		color: var(--gold);
		line-height: 1;
	}
	.trader .name {
		font-size: 1.4rem;
		font-weight: 850;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.trader .v {
		font-size: 1.6rem;
		font-weight: 900;
		color: var(--up);
	}
	.table {
		grid-column: 1 / -1;
		list-style: none;
		margin: 0;
		padding: 0.5rem 0.6rem;
		display: grid;
		align-content: start;
		gap: 0.25rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		overflow: hidden;
		min-height: 0;
	}
	li {
		display: grid;
		grid-template-columns: 1.5rem minmax(0, 1fr) auto 4.2rem;
		gap: 0.6rem;
		align-items: baseline;
		padding: 0.2rem 0.4rem;
		border-radius: 0.3rem;
		font-size: 0.92rem;
	}
	li.first {
		background: color-mix(in srgb, var(--gold) 14%, transparent);
	}
	.r {
		color: var(--text-3);
		font-weight: 800;
	}
	.n {
		font-weight: 750;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.n small {
		color: var(--text-3);
		font-weight: 600;
	}
	.rounds {
		display: flex;
		gap: 0.4rem;
		font-size: 0.78rem;
		color: var(--text-3);
	}
	.rounds i {
		font-style: normal;
		min-width: 3rem;
		text-align: right;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--down);
	}
	li b {
		text-align: right;
		font-weight: 900;
	}
</style>
