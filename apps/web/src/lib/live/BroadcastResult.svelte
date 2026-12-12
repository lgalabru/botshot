<script lang="ts">
	// What an arena game shows when no stage is live: on the broadcast between rounds and at the end,
	// and on the ordinary page (and its replay) once the match is over. The standings as the show
	// kit's board, with the champion crowned and confetti at the end, instead of an empty "nothing is
	// live" page.
	import type { MatchView } from '../api/types.ts';
	import Board, { type BoardRow } from '../show/Board.svelte';
	import Confetti from '../show/Confetti.svelte';
	import SeatAvatar from '../show/SeatAvatar.svelte';
	import { seatColor } from '../show/seats.ts';
	import { stageName } from '../phase.ts';

	let {
		match,
		seatName,
		framed = false
	}: {
		match: MatchView;
		seatName: (id: string | null) => string;
		/** On an ordinary page rather than filling the 16:9 frame. */
		framed?: boolean;
	} = $props();

	const finished = $derived(match.phase === 'finished');
	const label = (points: number) =>
		match.game === 'stop_hunt' ? `${points} round${points === 1 ? '' : 's'} won` : `${Math.round(points * 10) / 10} pts`;
	const rows = $derived<BoardRow[]>(
		match.standings
			.filter((s) => s.ranked)
			.sort((a, b) => (a.rank ?? 99) - (b.rank ?? 99))
			.map((s) => ({
				seat_id: s.seat_id,
				rank: s.rank,
				value: s.points,
				label: label(s.points),
				status: finished && s.rank === 1 ? 'winner' : s.eliminated ? 'out' : 'in'
			}))
	);
	const champion = $derived(finished ? (rows.find((r) => r.rank === 1)?.seat_id ?? null) : null);
	const done = $derived(match.results.length);
	let fire = $state(0);
	let fired = false;
	$effect(() => {
		if (champion && !fired) {
			fired = true;
			fire = 1;
		}
	});
</script>

<div class={['result', { framed }]}>
	<div class="headline">
		{#if champion}
			<SeatAvatar seatId={champion} size={88} />
			<div>
				<div class="kicker">{match.game === 'stop_hunt' ? 'Champion' : 'Winner'}</div>
				<div class="name" style:color={seatColor(champion)}>{seatName(champion)}</div>
				<div class="sub">{match.stage_count} {match.stage_label.toLowerCase()}{match.stage_count === 1 ? '' : 's'} played</div>
			</div>
		{:else}
			<div>
				<div class="kicker">{match.stage_label} {done} of {match.stage_count} done</div>
				<div class="name">Standings</div>
				<div class="sub">Next: {stageName(match)}</div>
			</div>
		{/if}
	</div>
	<div class="board">
		<Board {rows} seatName={(id) => seatName(id)} title={finished ? 'Final standings' : 'Standings so far'} valueLabel={match.game === 'stop_hunt' ? 'Rounds' : 'Points'} />
	</div>
	<Confetti {fire} />
</div>

<style>
	.result {
		position: relative;
		height: 100%;
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1.1fr);
		align-items: center;
		gap: 3rem;
		padding: 2rem 4rem;
		background:
			radial-gradient(60% 70% at 25% 50%, color-mix(in srgb, var(--gold) 14%, transparent), transparent 70%),
			var(--stage-bg);
		overflow: hidden;
	}
	.framed {
		height: auto;
		min-height: 26rem;
		padding: 2rem;
		gap: 2rem;
		border: 1px solid var(--border);
		border-radius: var(--radius);
	}
	@media (max-width: 900px) {
		.framed {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	.headline {
		display: flex;
		align-items: center;
		gap: 1.5rem;
	}
	.kicker {
		font-size: 0.9rem;
		font-weight: 800;
		letter-spacing: 0.2em;
		text-transform: uppercase;
		color: var(--gold);
	}
	.name {
		font-family: var(--display);
		font-size: 3.4rem;
		font-weight: 900;
		line-height: 1.05;
	}
	.sub {
		color: var(--text-2);
		margin-top: 0.4rem;
	}
	.board {
		min-width: 0;
	}
</style>
