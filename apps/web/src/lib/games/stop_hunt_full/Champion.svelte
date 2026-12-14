<script lang="ts">
	// The last screen: the champion, its road through the bracket, and the bracket pool's winner.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { HuntPublic } from './types.ts';
	import { BY_WORDS, bracketView, chips, roundName } from './view.ts';

	let { pub, seatId, seatName }: { pub: HuntPublic; seatId: string; seatName: (id: string | null) => string } = $props();

	const road = $derived(
		bracketView(pub)
			.map((games, i) => {
				const g = games.find((x) => x.a.seat_id === seatId || x.b.seat_id === seatId);
				if (!g) return null;
				const opp = g.a.seat_id === seatId ? g.b.seat_id : g.a.seat_id;
				return { round: roundName(i + 1, pub.rounds), opp, by: g.by };
			})
			.filter((x) => x != null)
	);
	const seed = $derived(pub.bracket.seeds.indexOf(seatId) + 1);
	const leader = $derived(pub.crowd.bracket.leaders[0] ?? null);
</script>

<section class="champ" style:--c={seatColor(seatId)} aria-label="Champion">
	<div class="eyebrow">Stop Hunt champion</div>
	<SeatAvatar {seatId} size={88} ring />
	<h2 title={seatName(seatId)}>{seatName(seatId)}</h2>
	<div class="seed">Seed {seed || '–'} · {road.length} {road.length === 1 ? 'round' : 'rounds'} won</div>
	<ol>
		{#each road as r, i (i)}
			<li>
				<span class="rd">{r.round}</span>
				<span class="op" title={seatName(r.opp)}>{r.opp ? `beat ${seatName(r.opp)}` : 'bye'}</span>
				<span class="by">{r.by ? BY_WORDS[r.by] : ''}</span>
			</li>
		{/each}
	</ol>
	{#if leader && pub.crowd.bracket.entries > 0}
		<p class="pool">Best bracket: <b>{leader.name}</b>, {leader.points} of {leader.max} points{pub.crowd.bracket.pool > 0 ? ` · ${chips(pub.crowd.bracket.pool)} chips in the pool` : ''}</p>
	{/if}
</section>

<style>
	.champ {
		display: grid;
		justify-items: center;
		align-content: center;
		gap: 0.55rem;
		height: 100%;
		padding: 1.2rem;
		border-radius: var(--radius);
		background: radial-gradient(60% 55% at 50% 30%, color-mix(in srgb, var(--c) 28%, transparent), transparent 75%), var(--stage-panel);
		border: 1px solid color-mix(in srgb, var(--c) 50%, transparent);
		text-align: center;
		min-height: 0;
		min-width: 0;
		overflow: hidden;
	}
	.eyebrow {
		font-size: 0.85rem;
		font-weight: 900;
		letter-spacing: 0.2em;
		text-transform: uppercase;
		color: var(--warn);
	}
	h2 {
		margin: 0;
		max-width: 100%;
		font-size: 3rem;
		font-weight: 900;
		line-height: 1.1;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.seed {
		color: var(--text-2);
		font-weight: 700;
	}
	ol {
		list-style: none;
		margin: 0.4rem 0 0;
		padding: 0;
		display: grid;
		gap: 0.3rem;
		width: min(34rem, 100%);
	}
	li {
		display: grid;
		grid-template-columns: 8.5rem minmax(0, 1fr) auto;
		gap: 0.6rem;
		align-items: baseline;
		padding: 0.35rem 0.7rem;
		border-radius: 6px;
		background: var(--surface-2);
		text-align: left;
	}
	.rd {
		font-size: 0.72rem;
		font-weight: 900;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.op {
		font-weight: 700;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.by {
		font-size: 0.75rem;
		font-weight: 800;
		color: var(--good);
		text-transform: uppercase;
	}
	.pool {
		margin: 0.3rem 0 0;
		color: var(--text-2);
		font-size: 0.9rem;
	}
	@container hunt (max-width: 760px) {
		/* The champion's whole name, on two lines if it must. */
		h2 {
			font-size: 1.8rem;
			white-space: normal;
			text-wrap: balance;
			text-align: center;
		}
		li {
			grid-template-columns: minmax(0, 1fr) auto;
		}
		.rd {
			grid-column: 1 / -1;
		}
	}
</style>
