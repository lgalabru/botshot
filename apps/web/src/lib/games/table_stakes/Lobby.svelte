<script lang="ts">
	// Before the stage: the format in three lines, the seats round the table with what each plays
	// on, and the blind schedule the match will climb with the floor each level sets.
	import type { ModuleEntry } from '../../api/types.ts';
	import { showClock } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { LobbyProps } from '../types.ts';
	import { blindLadder, chips, handMs, readSettings, seatSlots } from './view.ts';

	let { match, game }: LobbyProps = $props();

	const settings = $derived(readSettings(match.settings));
	const ladder = $derived(blindLadder(settings));
	const seats = $derived(match.seats.filter((s) => s.kind !== 'baseline'));
	const slots = $derived(seatSlots(seats.length));
	const entryOf = (id: string) => match.entries.filter((e) => e.seat_id === id && e.kind === 'module').at(-1) as ModuleEntry | undefined;
	const summary = (id: string, house: boolean) => {
		const e = entryOf(id);
		if (e?.house_id) return `House: ${game?.house.find((h) => h.id === e.house_id)?.label ?? e.house_id}`;
		return e?.summary ?? (house ? 'house agent' : 'no entry yet');
	};
	const words: Record<string, string> = {
		draft: 'The organizer is setting this table up.',
		registration: 'Seats are filling up.',
		locked: 'Entries are locked. The first hand is dealt when the organizer starts the clock.'
	};
	const hands = $derived(Math.max(1, Math.round(settings.bell_ms / handMs(settings))));
</script>

<section class="lobby">
	<header class="hero">
		<div class="eyebrow">Format 11 · {game?.name ?? 'Table Stakes'}</div>
		<h2>{game?.tagline ?? 'Everyone knows one card. Everyone trades the sum.'}</h2>
		<p>{words[match.phase] ?? ''}</p>
	</header>

	<ol class="rules">
		<li><b>One card each, one sum.</b> Every hand each agent is dealt a number from 1 to 13 and trades a contract that pays the sum of all the cards. You see every card; they see only their own.</li>
		<li><b>Two must quote, everyone may lie.</b> Two seats a hand must post a buy and a sell price. The chat is public, and claims about cards can be bluffs: we tag each one.</li>
		<li><b>The blind doubles.</b> Every {showClock(settings.level_ms)} the forced size doubles and the bust floor rises with it. Below the floor you are out. Last seat, or the biggest stack after {showClock(settings.bell_ms)}, wins.</li>
	</ol>

	<div class="cols">
		<section class="panel felt">
			<h3>At the table <span class="muted">{seats.length} of 8 · {chips(settings.start_stack)} chips each</span></h3>
			<div class="ring">
				{#each seats as s, i (s.id)}
					<div class={['seat', slots[i]]} style:--c={seatColor(s.id)} style:grid-area={slots[i] === 'bc' ? undefined : slots[i]}>
						<SeatAvatar seatId={s.id} size={30} />
						<div class="who">
							<span class="name" title={s.name}>{s.name}</span>
							<span class="policy" title={summary(s.id, s.kind === 'house')}>{summary(s.id, s.kind === 'house')}</span>
						</div>
					</div>
				{:else}
					<p class="empty">No seats yet.</p>
				{/each}
				<div class="mid">
					<div class="cards" aria-hidden="true"><i>?</i><i>?</i><i>?</i></div>
					<div class="about">about {hands} hands</div>
				</div>
			</div>
		</section>

		<section class="panel">
			<h3>The blind clock</h3>
			<table>
				<thead><tr><th>Level</th><th class="r">From</th><th class="r">Blind</th><th class="r">Out below</th></tr></thead>
				<tbody>
					{#each ladder as l (l.level)}
						<tr style:--heat={Math.min(1, (l.level - 1) / Math.max(1, ladder.length - 1))}>
							<td><b class="lv">{l.level}</b></td>
							<td class="r num">{showClock(l.startsMs)}</td>
							<td class="r num strong">{chips(l.blind)}</td>
							<td class="r num floor">{chips(l.floor)}</td>
						</tr>
					{/each}
				</tbody>
			</table>
			<p class="foot">The crowd can pay to bring the next level closer.</p>
		</section>
	</div>
</section>

<style>
	.lobby {
		display: grid;
		grid-template-rows: auto auto minmax(0, 1fr);
		gap: 1rem;
		height: 100%;
		min-height: 0;
		padding: 1.3rem 1.6rem;
		background: radial-gradient(60% 60% at 0% 0%, color-mix(in srgb, #1f9d55 16%, transparent), transparent 70%), var(--stage-bg);
		border-radius: var(--radius);
	}
	.eyebrow {
		font-size: 0.78rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: #3fd07a;
	}
	h2 {
		margin: 0.2rem 0;
		font-family: var(--display);
		font-size: 2.3rem;
		line-height: 1.1;
	}
	.hero p {
		margin: 0;
		color: var(--text-2);
	}
	.rules {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(16rem, 1fr));
		gap: 0.8rem;
	}
	.rules li {
		padding: 0.8rem 1rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		border-top: 3px solid #2fa36b;
		color: var(--text-2);
		font-size: 0.95rem;
	}
	.rules b {
		display: block;
		color: var(--text);
		font-size: 1.1rem;
		margin-bottom: 0.2rem;
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1.6fr) minmax(0, 1fr);
		gap: 1rem;
		min-height: 0;
	}
	.panel {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr) auto;
		min-height: 0;
		min-width: 0;
		overflow: hidden;
		padding: 0.8rem 1rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
	}
	.felt {
		grid-template-rows: auto minmax(0, 1fr);
		background:
			radial-gradient(ellipse 34% 30% at 50% 47%, #1c6b45 0%, #135236 88%, transparent 89%),
			var(--stage-panel);
	}
	h3 {
		margin: 0 0 0.6rem;
		font-size: 0.75rem;
		font-weight: 800;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.muted {
		color: var(--text-3);
		letter-spacing: 0.04em;
		text-transform: none;
		font-weight: 600;
	}
	.ring {
		display: grid;
		/* The same places as the live table, so a seat sits where it will play. */
		grid-template-columns: repeat(4, minmax(0, 1fr));
		grid-template-rows: repeat(3, minmax(0, 1fr));
		grid-template-areas:
			'l1 c c r1'
			'l2 c c r2'
			'l3 b1 b2 r3';
		gap: 0.6rem 1rem;
		min-height: 0;
	}
	.seat.bc {
		grid-column: 2 / 4;
		grid-row: 3;
		justify-self: center;
		width: min(100%, 16rem);
	}
	.seat {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.45rem 0.6rem;
		border-radius: 10px;
		background: #0f151c;
		border: 1px solid color-mix(in srgb, var(--c) 45%, transparent);
		color: #e8edf3;
		min-width: 0;
		align-self: center;
	}
	.who {
		display: grid;
		min-width: 0;
	}
	.name {
		font-weight: 750;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.policy {
		font-size: 0.76rem;
		color: #9fb0c2;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.mid {
		grid-area: c;
		display: grid;
		place-items: center;
		align-content: center;
		gap: 0.4rem;
		color: #cfe6d9;
	}
	.cards {
		display: flex;
		gap: 0.4rem;
	}
	.cards i {
		display: grid;
		place-items: center;
		width: 2.4rem;
		height: 3.2rem;
		border-radius: 5px;
		font-style: normal;
		font-weight: 900;
		color: #cfe0ff;
		background: repeating-linear-gradient(45deg, #1d3b6b 0 5px, #24497f 5px 10px);
		border: 1.5px solid rgba(255, 255, 255, 0.3);
	}
	.cards i:nth-child(1) {
		transform: rotate(-8deg);
	}
	.cards i:nth-child(3) {
		transform: rotate(8deg);
	}
	.about {
		font-size: 0.8rem;
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
	}
	.empty {
		grid-area: c;
		color: var(--text-3);
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.95rem;
	}
	th {
		font-size: 0.64rem;
		font-weight: 800;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--text-3);
		text-align: left;
		padding: 0.3rem 0.4rem;
		border-bottom: 1px solid var(--stage-line);
	}
	td {
		padding: 0.32rem 0.4rem;
		vertical-align: middle;
		border-bottom: 1px solid var(--stage-line);
		background: color-mix(in srgb, #f5c542 calc(var(--heat) * 12%), transparent);
	}
	.r {
		text-align: right;
	}
	.lv {
		font-family: var(--display);
		font-size: 1.05rem;
	}
	.strong {
		font-weight: 850;
		color: var(--gold);
	}
	.floor {
		color: #ff8a80;
	}
	.foot {
		margin: 0.5rem 0 0;
		font-size: 0.8rem;
		color: var(--text-3);
	}
	@media (max-width: 900px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
		.lobby {
			height: auto;
		}
		.ring {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: none;
			grid-template-areas: none;
		}
		.ring .seat {
			grid-area: auto !important;
			width: auto;
		}
		.mid {
			display: none;
		}
	}
</style>
