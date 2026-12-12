<script lang="ts">
	// What a spectator sees before the first stage: the game, who is in, and how to take part.
	import { gameMeta } from '../meta.ts';
	import SeatBadge from '../../show/SeatBadge.svelte';
	import type { LobbyProps } from '../types.ts';

	let { match, game }: LobbyProps = $props();

	const meta = $derived(gameMeta(match.game));
	const seats = $derived(match.seats.filter((s) => s.kind !== 'baseline'));
	const words: Record<string, string> = {
		draft: 'The organizer is still setting this match up.',
		registration: 'Seats are filling up. The first stage starts when the organizer starts it.',
		locked: 'Entries are locked. The first stage is about to start.',
		intermission: 'Between stages.',
		finished: 'The match is over.',
		cancelled: 'The match was cancelled.'
	};
</script>

<section class="lobby" style:--accent-game={meta?.accent ?? 'var(--accent)'}>
	<div class="hero">
		{#if meta}
			<svg class="glyph" viewBox="0 0 24 24" width="56" height="56" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html meta.glyph}</svg>
		{/if}
		<div>
			<div class="eyebrow">{meta?.number ? `Format ${meta.number}` : 'Sandbox'} · {game?.name ?? meta?.name ?? match.game}</div>
			<h2>{game?.tagline ?? meta?.tagline}</h2>
			<p class="muted">{words[match.phase] ?? ''}</p>
			{#if game?.crowd}<p class="crowd small"><strong>The crowd plays too.</strong> {game.crowd.summary}</p>{/if}
		</div>
	</div>
	{#if seats.length}
		<h3>At the table <span class="muted small">{seats.length}</span></h3>
		<ul class="seats">
			{#each seats as s (s.id)}<li><SeatBadge seatId={s.id} name={s.name} size={30} sub={s.kind === 'house' ? 'built-in' : s.has_entry ? 'entry in' : 'no entry yet'} /></li>{/each}
		</ul>
	{/if}
</section>

<style>
	.lobby {
		border-radius: var(--radius);
		padding: 1.5rem;
		background:
			radial-gradient(100% 120% at 0% 0%, color-mix(in srgb, var(--accent-game) 20%, transparent), transparent 60%),
			var(--stage-bg);
		border: 1px solid var(--stage-line);
	}
	.hero {
		display: flex;
		gap: 1.25rem;
		align-items: flex-start;
		margin-bottom: 1.25rem;
	}
	.glyph {
		color: var(--accent-game);
		flex: none;
	}
	.eyebrow {
		font-size: 0.75rem;
		font-weight: 750;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--accent-game);
	}
	h2 {
		font-family: var(--display);
		font-size: 1.6rem;
		margin: 0.25rem 0 0.4rem;
	}
	.crowd {
		border-left: 3px solid var(--accent-game);
		padding-left: 0.6rem;
	}
	.seats {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(12rem, 1fr));
		gap: 0.6rem;
	}
	.seats li {
		padding: 0.5rem 0.65rem;
		border-radius: var(--radius-sm);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
	}
</style>
