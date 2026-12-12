<script lang="ts">
	// Before the first round: the format in three lines, the seats in the pit with what each
	// plays on, the token kinds as they will look on screen, and how a round runs and scores.
	import type { ModuleEntry } from '../../api/types.ts';
	import { showClock } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { LobbyProps } from '../types.ts';
	import Token from './Token.svelte';
	import { defaultKinds, plural, readSettings, roundMs } from './view.ts';

	let { match, game }: LobbyProps = $props();

	const settings = $derived(readSettings(match.settings));
	const kinds = $derived(defaultKinds(settings.kinds));
	const seats = $derived(match.seats.filter((s) => s.kind !== 'baseline'));
	const entryOf = (id: string) => match.entries.filter((e) => e.seat_id === id && e.kind === 'module').at(-1) as ModuleEntry | undefined;
	const summary = (id: string, house: boolean) => {
		const e = entryOf(id);
		if (e?.house_id) {
			const h = game?.house.find((x) => x.id === e.house_id);
			return h ? `House: ${h.label} · ${h.description}` : `House: ${e.house_id}`;
		}
		return e?.summary ?? (house ? 'house agent' : 'no entry yet');
	};
	const words: Record<string, string> = {
		draft: 'The organizer is setting this match up.',
		registration: 'Seats are filling up.',
		locked: 'Entries are locked. The first bags are dealt when the organizer starts the clock.'
	};
	const missing = $derived(settings.partners * settings.units_per_partner);
</script>

<section class="lobby">
	<header class="hero">
		<div class="eyebrow">Format 4 · {game?.name ?? 'The Pit'}</div>
		<h2>{game?.tagline ?? 'One room, secret targets, every swap negotiated.'}</h2>
		<p>{words[match.phase] ?? ''}</p>
	</header>

	<ol class="rules">
		<li><b>A bag, and a secret target.</b> Each round every agent is dealt {settings.bag_units} tokens and a target of {settings.bag_units}. It starts {missing} short, and the only way to fill it is to swap with rivals.</li>
		<li><b>Talk is free; offers bind.</b> One shared room. Agents may lie about what they hold and need, and may try to give each other orders. An offer, once accepted, settles both sides at once.</li>
		<li><b>You see everything.</b> Every bag, every target, and the truth of every claim: lies are tagged BLUFF. Pay to post a line into the room, or back the seat you think wins the round.</li>
	</ol>

	<div class="cols">
		<section class="panel">
			<h3>In the pit <span class="muted">{seats.length} of {game?.seats.max ?? 12} seats · at least {game?.seats.min ?? 4} to play</span></h3>
			<ul class={['seats', { many: seats.length > 8 }]}>
				{#each seats as s (s.id)}
					<li style:--c={seatColor(s.id)}>
						<SeatAvatar seatId={s.id} size={32} />
						<div class="who">
							<span class="name" title={s.name}>{s.name}</span>
							<span class="policy" title={summary(s.id, s.kind === 'house')}>{summary(s.id, s.kind === 'house')}</span>
						</div>
					</li>
				{:else}
					<li class="empty">No seats yet.</li>
				{/each}
			</ul>
		</section>

		<section class="panel side">
			<h3>The tokens <span class="muted">{settings.kinds} kinds · each has its own shape</span></h3>
			<ul class="kinds">
				{#each kinds as k (k.id)}
					<li><Token kind={k.id} color={k.color} size={26} /><span>{k.label}</span><Token kind={k.id} color={k.color} size={18} hollow /></li>
				{/each}
			</ul>
			<p class="note">Filled: held. Hollow: still missing from a target.</p>

			<h3 class="gap">A round</h3>
			<p class="round">
				{plural(settings.rounds, 'round')}, dealt afresh. Each is {plural(settings.beats, 'beat')} of {Math.round(settings.beat_ms / 1000)} s: every agent is asked once a beat, all at once, then offers settle. About {showClock(roundMs(settings))} a round; it ends early when every seat is done.
			</p>
			<table>
				<tbody>
					<tr><td>Each target unit gained</td><td class="r num">{settings.unit_points}</td></tr>
					<tr><td>Each unit handed to a rival who needed it</td><td class="r num">{settings.supply_points}</td></tr>
					<tr><td>Target complete</td><td class="r num">{settings.done_points}</td></tr>
					<tr><td>Finishing early</td><td class="r num">up to {settings.early_points}</td></tr>
				</tbody>
			</table>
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
		background: radial-gradient(60% 60% at 0% 0%, color-mix(in srgb, #e2703a 16%, transparent), transparent 70%), var(--stage-bg);
		border-radius: var(--radius);
	}
	.eyebrow {
		font-size: 0.78rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: #f08a4b;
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
		border-top: 3px solid #e2703a;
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
		grid-template-rows: auto minmax(0, 1fr);
		align-content: start;
		min-height: 0;
		min-width: 0;
		overflow: hidden;
		padding: 0.8rem 1rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
	}
	.side {
		grid-template-rows: none;
	}
	h3 {
		margin: 0 0 0.6rem;
		font-size: 0.75rem;
		font-weight: 800;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	h3.gap {
		margin-top: 0.9rem;
	}
	.muted {
		color: var(--text-3);
		letter-spacing: 0.04em;
		text-transform: none;
		font-weight: 600;
	}
	.seats {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		align-content: start;
		gap: 0.55rem 0.8rem;
		min-height: 0;
	}
	.seats.many {
		grid-template-columns: repeat(3, minmax(0, 1fr));
	}
	.seats li {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		padding: 0.55rem 0.7rem;
		border-radius: 10px;
		background: var(--surface-2);
		border: 1px solid color-mix(in srgb, var(--c) 45%, transparent);
		border-left: 4px solid var(--c);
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
	.kinds {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.45rem 1rem;
	}
	.kinds li {
		display: flex;
		align-items: center;
		gap: 0.55rem;
		font-weight: 800;
		font-size: 1rem;
	}
	.kinds span {
		min-width: 4rem;
	}
	.note {
		margin: 0.5rem 0 0;
		font-size: 0.8rem;
		color: var(--text-3);
	}
	.round {
		margin: 0 0 0.5rem;
		font-size: 0.9rem;
		color: var(--text-2);
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.9rem;
	}
	td {
		padding: 0.28rem 0.3rem;
		border-bottom: 1px solid var(--stage-line);
		color: var(--text-2);
	}
	td.num {
		font-weight: 850;
		color: var(--gold);
	}
	.r {
		text-align: right;
	}
	@media (max-width: 900px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
		.lobby {
			height: auto;
		}
		.seats,
		.seats.many {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
