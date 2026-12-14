<script lang="ts">
	// The bracket, always in view: drawn in round 1, filled in as matches end, the live round's
	// health bars on its games and the match on screen outlined.
	import Bracket, { type BracketRound } from '../../show/Bracket.svelte';
	import type { HuntPublic } from './types.ts';
	import { BY_SHORT, bracketView, champion, roundName, shortRoundName } from './view.ts';

	let {
		pub,
		seatName,
		mySeatId = null,
		title = true,
		mirror = false
	}: { pub: HuntPublic; seatName: (id: string | null) => string; mySeatId?: string | null; title?: boolean; mirror?: boolean } = $props();

	const rounds = $derived.by((): BracketRound[] =>
		bracketView(pub).map((games, i) => ({
			label: mirror ? roundName(i + 1, pub.rounds) : games.length > 1 || i < pub.rounds - 1 ? shortRoundName(i + 1, pub.rounds) : 'Final',
			current: i + 1 === pub.round && pub.clock.phase !== 'over',
			games: games.map((g) => ({
				key: `${g.round}-${g.match}`,
				live: g.live,
				featured: g.featured,
				tag: g.by ? BY_SHORT[g.by] : null,
				a: { seatId: g.a.seat_id, name: seatName(g.a.seat_id), seed: g.a.seed, won: g.a.won, health: g.a.health, bye: g.a.bye, mine: !!mySeatId && g.a.seat_id === mySeatId },
				b: { seatId: g.b.seat_id, name: seatName(g.b.seat_id), seed: g.b.seed, won: g.b.won, health: g.b.health, bye: g.b.bye, mine: !!mySeatId && g.b.seat_id === mySeatId }
			}))
		}))
	);
	const champ = $derived(champion(pub));
	const dense = $derived(pub.bracket.size > 8);
</script>

<section class="panel" aria-label="The bracket">
	{#if title}<h3>Bracket <span class="muted">{pub.bracket.size} slots · {pub.rounds} rounds</span></h3>{/if}
	<div class="b">
		<Bracket {rounds} champion={champ ? { seatId: champ, name: seatName(champ) } : null} {dense} {mirror} />
	</div>
</section>

<style>
	.panel {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.4rem;
		padding: 0.55rem 0.65rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-height: 0;
		min-width: 0;
	}
	h3 {
		margin: 0;
		font-size: 0.75rem;
		font-weight: 900;
		letter-spacing: 0.14em;
		text-transform: uppercase;
	}
	h3 .muted {
		font-weight: 600;
		letter-spacing: 0.02em;
		text-transform: none;
		color: var(--text-3);
	}
	.b {
		min-height: 0;
		min-width: 0;
	}
</style>
