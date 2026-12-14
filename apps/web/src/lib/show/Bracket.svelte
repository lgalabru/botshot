<script lang="ts" module>
	/** One team in one slot of a bracket. */
	export interface BracketTeam {
		seatId: string | null;
		name: string;
		seed: number | null;
		/** True: won this match. False: lost it. Null: not decided. */
		won: boolean | null;
		/** A live match's health, 0..1, drawn as a thin bar; null when not live. */
		health?: number | null;
		/** An empty first-round slot: the other team goes through. */
		bye?: boolean;
		/** The viewer's own team. */
		mine?: boolean;
	}
	export interface BracketGame {
		key: string;
		a: BracketTeam;
		b: BracketTeam;
		/** A short word for how it was decided: "KO", "EQ". */
		tag?: string | null;
		live?: boolean;
		/** The match on screen: outlined. */
		featured?: boolean;
	}
	export interface BracketRound {
		label: string;
		games: BracketGame[];
		/** The round being played: its column is lit. */
		current?: boolean;
	}
</script>

<script lang="ts">
	// A single-elimination bracket, left to right, champion last. Each round's games sit centred
	// between the two games that feed them, joined by lines, so it reads as a bracket at any size.
	// In a narrow container the rounds stack instead, each a short list. Teams carry their seat
	// colour and glyph; a decided game strikes its loser; a live one shows both health bars.
	// `mirror` draws it as a broadcast does across a wide, short space: the top half of the draw
	// from the left, the bottom half from the right, the final and the champion in the middle.
	import SeatAvatar from './SeatAvatar.svelte';
	import { seatColor } from './seats.ts';

	let {
		rounds,
		champion = null,
		dense = false,
		mirror = false
	}: {
		rounds: BracketRound[];
		/** Shown in a last column once the final is decided. */
		champion?: { seatId: string; name: string } | null;
		/** Tighter rows, for sixteen teams in a small panel. */
		dense?: boolean;
		/** Two halves facing the final in the middle. */
		mirror?: boolean;
	} = $props();

	const rows = $derived(Math.max(1, (rounds[0]?.games.length ?? 1) * 2));
	const sides = $derived.by(() => {
		if (!mirror || rounds.length < 2) return null;
		const early = rounds.slice(0, -1);
		const half = (r: BracketRound, top: boolean) => {
			const n = Math.ceil(r.games.length / 2);
			return { ...r, games: top ? r.games.slice(0, n) : r.games.slice(n) };
		};
		return {
			left: early.map((r) => half(r, true)),
			right: early.map((r) => half(r, false)).reverse(),
			final: rounds[rounds.length - 1],
			rows: Math.max(1, rounds[0].games.length)
		};
	});
</script>

{#snippet box(game: BracketGame)}
<div class={['game', { live: game.live, featured: game.featured }]}>
	{#each [game.a, game.b] as team, i (i)}
		<div class={['team', { won: team.won === true, lost: team.won === false, bye: team.bye, tbd: !team.seatId && !team.bye, mine: team.mine }]} style:--c={seatColor(team.seatId)}>
			<span class="seed num">{team.seed ?? ''}</span>
			{#if team.seatId}
				<SeatAvatar seatId={team.seatId} size={dense ? 14 : 18} out={team.won === false} />
			{:else}
				<span class="ph" aria-hidden="true"></span>
			{/if}
			<span class="name" title={team.name}>{team.bye ? 'bye' : team.seatId ? team.name : '—'}</span>
			{#if team.health != null && game.live}
				<span class="hb" aria-label="health {Math.round(team.health * 100)} %"><i style:width="{Math.max(0, Math.min(1, team.health)) * 100}%" class:low={team.health < 0.25} class:mid={team.health >= 0.25 && team.health <= 0.5}></i></span>
			{:else if team.won === true && game.tag}
				<span class="tag">{game.tag}</span>
			{/if}
		</div>
	{/each}
</div>
{/snippet}

{#snippet crown(c: { seatId: string; name: string })}
	<div class="crown" style:--c={seatColor(c.seatId)}>
		<SeatAvatar seatId={c.seatId} size={dense ? 22 : 30} ring />
		<span class="name" title={c.name}>{c.name}</span>
	</div>
{/snippet}

{#snippet column(round: BracketRound, r: number, rowCount: number, rev: boolean)}
	<div class={['round', { current: round.current, rev }]} role="list" aria-label={round.label}>
		<div class="rlabel">{round.label}</div>
		<div class="games" style:--rows={rowCount}>
			{#each round.games as game, k (game.key)}
				{@const span = 2 ** (r + 1)}
				<div class={['slot', { first: r === 0 }]} style:grid-row="{k * span + 1} / span {span}" role="listitem">
					{@render box(game)}
				</div>
			{/each}
		</div>
	</div>
{/snippet}

<div class="bwrap">
{#if sides}
	<div class={['bracket', 'mirror', { dense }]} style:--side={sides.left.length}>
		{#each sides.left as round, r (r)}
			{@render column(round, r, sides.rows, false)}
		{/each}
		<div class={['round', 'final', { current: sides.final.current }]} role="list" aria-label={sides.final.label}>
			<div class="rlabel">{sides.final.label}</div>
			<div class="center">
				{#each sides.final.games as game (game.key)}
					<div class="slot" role="listitem">{@render box(game)}</div>
				{/each}
				{#if champion}{@render crown(champion)}{/if}
			</div>
		</div>
		{#each sides.right as round, i (i)}
			{@render column(round, sides.right.length - 1 - i, sides.rows, true)}
		{/each}
	</div>
{:else}
<div class={['bracket', { dense }]} style:--rows={rows} style:--cols={rounds.length + (champion ? 1 : 0)}>
	{#each rounds as round, r (r)}
		<div class={['round', { current: round.current }]} role="list" aria-label={round.label}>
			<div class="rlabel">{round.label}</div>
			<div class="games">
				{#each round.games as game, k (game.key)}
					{@const span = 2 ** (r + 1)}
					<div class={['slot', { first: r === 0 }]} style:grid-row="{k * span + 1} / span {span}" role="listitem">
						{@render box(game)}
					</div>
				{/each}
			</div>
		</div>
	{/each}
	{#if champion}
		<div class="round champ">
			<div class="rlabel">Champion</div>
			<div class="games">
				<div class="slot" style:grid-row="1 / span {rows}">
					{@render crown(champion)}
				</div>
			</div>
		</div>
	{/if}
</div>
{/if}
</div>

<style>
	.bwrap {
		height: 100%;
		min-width: 0;
		container: bracket / inline-size;
	}
	.bracket {
		--row: 1.75rem;
		--gap: 0.9rem;
		display: grid;
		grid-template-columns: minmax(0, 1.35fr) repeat(calc(var(--cols) - 1), minmax(0, 1fr));
		gap: var(--gap);
		min-width: 0;
		height: 100%;
	}
	.bracket.dense {
		--row: 1.32rem;
		--gap: 0.55rem;
	}
	.round {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.3rem;
		min-width: 0;
	}
	.rlabel {
		font-size: 0.64rem;
		font-weight: 800;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.round.current .rlabel {
		color: var(--accent-hot, var(--bad));
	}
	.games {
		display: grid;
		grid-template-rows: repeat(var(--rows), minmax(0, 1fr));
		min-height: 0;
	}
	.slot {
		position: relative;
		display: grid;
		align-items: center;
		min-width: 0;
	}
	/* The joining lines: from each feeder's middle (a quarter and three quarters down this slot)
	   to the game, drawn in the gap on the slot's left. */
	.slot:not(.first)::before {
		content: '';
		position: absolute;
		left: calc(var(--gap) * -0.5);
		top: 25%;
		bottom: 25%;
		width: calc(var(--gap) * 0.5);
		border: 1.5px solid var(--stage-line-strong, rgba(255, 255, 255, 0.16));
		border-left: none;
		border-radius: 0 4px 4px 0;
		pointer-events: none;
	}
	.round:not(.champ) .slot .game::after {
		content: '';
		position: absolute;
		right: calc(var(--gap) * -0.5);
		top: 50%;
		width: calc(var(--gap) * 0.5);
		border-top: 1.5px solid var(--stage-line-strong, rgba(255, 255, 255, 0.16));
	}
	.round:last-child:not(.champ) .slot .game::after {
		display: none;
	}
	.bracket:has(.champ) .round:nth-last-child(2) .slot .game::after {
		display: block;
	}
	.game {
		position: relative;
		display: grid;
		gap: 1px;
		border-radius: 6px;
		background: var(--stage-line);
		border: 1px solid var(--stage-line);
		min-width: 0;
	}
	.game.live {
		border-color: color-mix(in srgb, var(--bad) 45%, transparent);
	}
	.game.featured {
		outline: 2px solid var(--accent-hot, var(--bad));
		outline-offset: 1px;
	}
	.team {
		display: grid;
		grid-template-columns: 1.1rem auto minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.32rem;
		height: var(--row);
		padding: 0 0.4rem 0 0.25rem;
		background: var(--stage-panel);
		font-size: 0.8rem;
		min-width: 0;
		border-left: 3px solid var(--c);
	}
	.team:first-child {
		border-radius: 5px 5px 0 0;
	}
	.team:last-child {
		border-radius: 0 0 5px 5px;
	}
	.dense .team {
		font-size: 0.72rem;
		gap: 0.25rem;
		grid-template-columns: 0.9rem auto minmax(0, 1fr) auto;
	}
	.seed {
		font-size: 0.68rem;
		color: var(--text-3);
		text-align: right;
		font-variant-numeric: tabular-nums;
	}
	.name {
		font-weight: 700;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.team.won {
		background: color-mix(in srgb, var(--good) 13%, var(--stage-panel));
	}
	.team.lost .name {
		color: var(--text-3);
		text-decoration: line-through;
		text-decoration-thickness: 1.5px;
	}
	.team.bye,
	.team.tbd {
		border-left-color: transparent;
	}
	.team.bye .name,
	.team.tbd .name {
		color: var(--text-3);
		font-weight: 500;
		font-style: italic;
	}
	.team.mine {
		box-shadow: inset 0 0 0 1px var(--info);
	}
	.ph {
		width: 14px;
	}
	.tag {
		font-size: 0.6rem;
		font-weight: 900;
		letter-spacing: 0.06em;
		color: var(--good);
	}
	.hb {
		width: 2.2rem;
		height: 0.32rem;
		border-radius: 99px;
		background: var(--surface-3);
		overflow: hidden;
	}
	.dense .hb {
		width: 1.5rem;
	}
	.hb i {
		display: block;
		height: 100%;
		background: var(--good);
		transition: width 0.4s ease;
	}
	.hb i.mid {
		background: var(--warn);
	}
	.hb i.low {
		background: var(--bad);
	}
	.crown {
		display: grid;
		justify-items: center;
		gap: 0.3rem;
		padding: 0.6rem 0.4rem;
		border-radius: 8px;
		background: color-mix(in srgb, var(--c) 18%, var(--stage-panel));
		border: 1px solid color-mix(in srgb, var(--c) 60%, transparent);
		text-align: center;
		min-width: 0;
	}
	.crown .name {
		max-width: 100%;
		font-size: 0.85rem;
	}
	/* Mirrored: the right half's columns face left, the final has a line on each side. */
	.bracket.mirror {
		grid-template-columns: repeat(var(--side), minmax(0, 1fr)) minmax(0, 1.1fr) repeat(var(--side), minmax(0, 1fr));
	}
	.mirror .rlabel {
		text-align: center;
	}
	.mirror .round.rev .slot:not(.first)::before {
		left: auto;
		right: calc(var(--gap) * -0.5);
		border: 1.5px solid var(--stage-line-strong, rgba(255, 255, 255, 0.16));
		border-right: none;
		border-radius: 4px 0 0 4px;
	}
	.mirror .round.rev .slot .game::after {
		right: auto;
		left: calc(var(--gap) * -0.5);
	}
	.mirror .round.final .slot .game::after,
	.mirror .round.final .slot .game::before {
		content: '';
		display: block;
		position: absolute;
		top: 50%;
		width: calc(var(--gap) * 0.5);
		border-top: 1.5px solid var(--stage-line-strong, rgba(255, 255, 255, 0.16));
	}
	.mirror .round.final .slot .game::after {
		right: calc(var(--gap) * -0.5);
		left: auto;
	}
	.mirror .round.final .slot .game::before {
		left: calc(var(--gap) * -0.5);
	}
	.mirror .center {
		display: grid;
		align-content: center;
		gap: 0.6rem;
		min-height: 0;
	}
	.mirror .center .slot {
		display: block;
	}
	.mirror .center .slot::before {
		display: none;
	}
	.mirror .round.rev .slot .game::after {
		display: block;
	}
	@media (prefers-reduced-motion: reduce) {
		.hb i {
			transition: none;
		}
	}
	/* Narrow: each round is a list under the last, without the joining lines. */
	@container bracket (max-width: 520px) {
		.bracket,
		.bracket.mirror {
			grid-template-columns: minmax(0, 1fr);
			height: auto;
		}
		.round {
			grid-column: 1 / -1;
		}
		.games {
			grid-template-rows: none;
			gap: 0.35rem;
		}
		.slot {
			grid-row: auto !important;
		}
		.slot::before,
		.game::before,
		.game::after {
			display: none !important;
		}
	}
</style>
