<script lang="ts">
	import type { Bracket, MatchView, Pairing, SeatId } from '../api/types.ts';
	import Icon from '../components/Icon.svelte';
	import { seatName } from '../live/model.ts';

	let {
		bracket,
		match,
		current = null,
		mySeatId = null
	}: { bracket: Bracket; match: MatchView; current?: number | null; mySeatId?: SeatId | null } = $props();

	const DECIDED: Record<NonNullable<Pairing['decided_by']>, string> = {
		knockouts: 'on knockouts',
		value: 'on account value',
		sudden_death: 'in sudden death',
		earliest_entry: 'by earliest entry',
		bye: 'bye'
	};
</script>

<div class="bracket" role="list" aria-label="Bracket">
	{#each bracket.rounds as round (round.stage)}
		<div class={['round', { current: round.stage === current }]} role="listitem">
			<h4>{round.label}{#if round.stage === current}{' '}<span class="tag info">now</span>{/if}</h4>
			<ul>
				{#each round.pairings as p (p.index)}
					<li class="pairing">
						{#each p.seats as sid, i (i)}
							<div class={['slot', { winner: sid != null && sid === p.winner, loser: p.winner != null && sid !== p.winner, mine: sid != null && sid === mySeatId }]}>
								{#if sid}
									<span class="name">{seatName(match, sid)}</span>
									{#if sid === p.winner}<Icon name="check" size={14} label="won" />{/if}
								{:else if p.decided_by === 'bye'}
									<span class="muted">bye</span>
								{:else}
									<span class="muted">to be decided</span>
								{/if}
							</div>
						{/each}
						{#if p.decided_by && p.decided_by !== 'bye'}<div class="how tiny muted">won {DECIDED[p.decided_by]}</div>{/if}
					</li>
				{/each}
			</ul>
		</div>
	{/each}
	<div class="round champion" role="listitem">
		<h4>Champion</h4>
		{#if bracket.champion}
			<div class="crown"><Icon name="trophy" size={20} /> <strong>{seatName(match, bracket.champion)}</strong></div>
		{:else}
			<p class="muted small">Not decided yet.</p>
		{/if}
	</div>
</div>

<style>
	/* Rounds wrap onto a new row on narrow screens rather than scrolling sideways, so the champion
	   is never hidden off to the right of a phone. */
	.bracket {
		display: flex;
		flex-wrap: wrap;
		gap: 1rem;
	}
	.round {
		min-width: 10.5rem;
		flex: 1 0 10.5rem;
	}
	.round h4 {
		margin-bottom: 0.4rem;
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.6rem;
		height: calc(100% - 1.8rem);
		align-content: space-around;
	}
	.pairing {
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		overflow: hidden;
	}
	.current .pairing {
		border-color: var(--info);
	}
	.slot {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 0.4rem;
		padding: 0.3rem 0.55rem;
		font-size: 0.88rem;
	}
	.slot + .slot {
		border-top: 1px solid var(--border);
	}
	.winner {
		font-weight: 700;
		color: var(--good);
	}
	.winner .name {
		color: var(--text);
	}
	.loser .name {
		color: var(--text-3);
		text-decoration: line-through;
	}
	.mine {
		box-shadow: inset 3px 0 0 var(--info);
	}
	.how {
		padding: 0 0.55rem 0.3rem;
	}
	.crown {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		color: var(--warn);
		font-size: 1.05rem;
		padding: 0.5rem;
		border: 1px solid color-mix(in srgb, var(--warn) 50%, transparent);
		border-radius: var(--radius-sm);
		background: var(--warn-bg);
	}
	.crown strong {
		color: var(--text);
	}
</style>
