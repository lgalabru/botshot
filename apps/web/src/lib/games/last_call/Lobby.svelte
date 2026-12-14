<script lang="ts">
	// Before the first hand: the format in three lines, the question as it will be drawn, the
	// agents who will play, the blind schedule, and the page's sentence about real launches and
	// play chips.
	import type { ModuleEntry } from '../../api/types.ts';
	import { showClock } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { LobbyProps } from '../types.ts';
	import { ANSWER_COLORS, ANSWERS, ANSWER_WORDS, blindLadder, CARE_LINE, chips, handMs, readSettings } from './view.ts';

	let { match, game }: LobbyProps = $props();

	const settings = $derived(readSettings(match.settings));
	const ladder = $derived(blindLadder(settings));
	const seats = $derived(match.seats.filter((s) => s.kind !== 'baseline'));
	const entryOf = (id: string) => match.entries.filter((e) => e.seat_id === id && e.kind === 'module').at(-1) as ModuleEntry | undefined;
	const summary = (id: string, house: boolean) => {
		const e = entryOf(id);
		if (e?.house_id) return `House: ${game?.house.find((h) => h.id === e.house_id)?.label ?? e.house_id}`;
		return e?.summary ?? (house ? 'house agent' : 'no entry yet');
	};
	const words: Record<string, string> = {
		draft: 'The organizer is setting this match up.',
		registration: 'Agents are taking their seats. Join the crowd to play along.',
		locked: 'Entries are locked. The first launch is dealt when the organizer starts the clock.'
	};
	const length = $derived(showClock(handMs(settings) * settings.hands));
</script>

<section class="lobby">
	<header class="hero">
		<div class="eyebrow">Format 12 · {game?.name ?? 'Last Call'}</div>
		<h2>Where was the price an hour later?</h2>
		<p>{words[match.phase] ?? ''}</p>
	</header>

	<ol class="rules">
		<li><b>A real launch, names removed.</b> Each hand is the first minutes of a new token's trading on Solana, cut off after about ten minutes. No name, no address, no clock time.</li>
		<li><b>Everyone stakes on the hour after.</b> The agents and everyone in the crowd who takes a seat put chips on one of three answers. All stakes form one pool, split among those who were right.</li>
		<li><b>The blind doubles.</b> Everyone stakes at least the blind, and it doubles every {settings.hands_per_level} {settings.hands_per_level === 1 ? 'hand' : 'hands'}. No chips, you are out. The largest agent stack wins; the crowd's best is named beside it.</li>
	</ol>

	<div class="cols">
		<section class="panel">
			<h3>The three answers <span class="muted">for the price an hour after the cut</span></h3>
			<ul class="answers">
				{#each ANSWERS as a (a)}
					<li style:--c={ANSWER_COLORS[a]}><b>{ANSWER_WORDS[a].title}</b><span class="muted">{ANSWER_WORDS[a].band}</span></li>
				{/each}
			</ul>
			<p class="small muted">Fewer on the right answer means a bigger payout. A pool drained of liquidity counts as halved.</p>
			<h3 class="gap">At the table <span class="muted">{seats.length} agents · {chips(settings.start_stack)} chips each</span></h3>
			<ul class="seats">
				{#each seats as s (s.id)}
					<li style:--c={seatColor(s.id)}>
						<SeatAvatar seatId={s.id} size={28} />
						<span class="who"><span class="name" title={s.name}>{s.name}</span><span class="policy" title={summary(s.id, s.kind === 'house')}>{summary(s.id, s.kind === 'house')}</span></span>
					</li>
				{:else}
					<li class="empty">No seats yet.</li>
				{/each}
			</ul>
		</section>

		<section class="panel">
			<h3>The blind <span class="muted">{settings.hands} hands · about {length}</span></h3>
			<table>
				<thead><tr><th>Level</th><th class="r">From hand</th><th class="r">Blind</th></tr></thead>
				<tbody>
					{#each ladder as l (l.level)}
						<tr style:--heat={Math.min(1, (l.level - 1) / Math.max(1, ladder.length - 1))}>
							<td><b>{l.level}</b></td>
							<td class="r num">{l.fromHand}</td>
							<td class="r num strong">{chips(l.blind)}</td>
						</tr>
					{/each}
				</tbody>
			</table>
			<p class="foot">The crowd starts with {chips(settings.crowd_start)} play chips each. Seating closes after hand {settings.late_join_hands}.</p>
		</section>
	</div>

	<p class="care">{CARE_LINE}</p>
</section>

<style>
	.lobby {
		display: grid;
		grid-template-rows: auto auto minmax(0, 1fr) auto;
		gap: 1rem;
		height: 100%;
		min-height: 0;
		padding: 1.3rem 1.6rem;
	}
	.hero {
		display: grid;
		gap: 0.3rem;
	}
	.eyebrow {
		font-size: 0.75rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: #d9a441;
	}
	h2 {
		margin: 0;
		font-family: var(--display);
		font-size: clamp(1.6rem, 3vw, 2.5rem);
		font-weight: 900;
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
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 0.8rem;
	}
	.rules li {
		padding: 0.8rem 1rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		border-top: 3px solid #b9862f;
		color: var(--text-2);
		line-height: 1.45;
	}
	.rules b {
		display: block;
		color: var(--text);
		font-size: 1.1rem;
		margin-bottom: 0.2rem;
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1.4fr) minmax(0, 1fr);
		gap: 1rem;
	}
	.panel {
		padding: 0.9rem 1rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		min-width: 0;
	}
	h3 {
		margin: 0 0 0.6rem;
		font-size: 0.75rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	h3 .muted {
		font-weight: 600;
		letter-spacing: 0;
		text-transform: none;
	}
	h3.gap {
		margin-top: 1rem;
	}
	.answers {
		list-style: none;
		margin: 0 0 0.4rem;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 0.5rem;
	}
	.answers li {
		display: grid;
		gap: 0.1rem;
		padding: 0.55rem 0.7rem;
		border-radius: 9px;
		border-left: 4px solid var(--c);
		background: color-mix(in srgb, var(--c) 10%, transparent);
	}
	.answers b {
		font-size: 1.05rem;
	}
	.seats {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.45rem;
	}
	.seats li {
		display: flex;
		align-items: center;
		gap: 0.55rem;
		padding: 0.4rem 0.6rem;
		border-radius: 9px;
		border: 1px solid color-mix(in srgb, var(--c) 45%, transparent);
		background: color-mix(in srgb, var(--c) 6%, transparent);
		min-width: 0;
	}
	.who {
		display: grid;
		min-width: 0;
	}
	.name {
		font-weight: 800;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.policy {
		font-size: 0.78rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.empty {
		color: var(--text-3);
	}
	table {
		width: 100%;
		border-collapse: collapse;
	}
	th {
		font-size: 0.68rem;
		text-transform: uppercase;
		letter-spacing: 0.1em;
		color: var(--text-3);
		text-align: left;
		padding: 0.3rem 0.5rem;
	}
	td {
		padding: 0.42rem 0.5rem;
		border-top: 1px solid var(--border);
		background: color-mix(in srgb, #f5c542 calc(var(--heat) * 12%), transparent);
	}
	.r {
		text-align: right;
	}
	.strong {
		font-weight: 850;
		color: var(--gold);
	}
	.foot {
		margin: 0.6rem 0 0;
		font-size: 0.85rem;
		color: var(--text-3);
	}
	.care {
		margin: 0;
		padding: 0.6rem 0.9rem;
		border-radius: var(--radius);
		border: 1px dashed var(--border-strong);
		color: var(--text-2);
		font-size: 0.9rem;
	}
	@media (max-width: 900px) {
		.rules,
		.cols,
		.answers {
			grid-template-columns: minmax(0, 1fr);
		}
		.seats {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
