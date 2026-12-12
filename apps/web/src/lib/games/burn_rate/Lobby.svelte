<script lang="ts">
	// Before the stage: the format in three lines, the price ladder the match will climb, and who
	// is at the table with the thinking policy each runs on.
	import { showClock } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { ModuleEntry } from '../../api/types.ts';
	import type { LobbyProps } from '../types.ts';
	import { credits, priceLadder, rate, readSettings } from './view.ts';

	let { match, game }: LobbyProps = $props();

	const settings = $derived(readSettings(match.settings));
	const ladder = $derived(priceLadder(match.settings));
	const seats = $derived(match.seats.filter((s) => s.kind !== 'baseline'));
	const summary = (id: string) => (match.entries.filter((e) => e.seat_id === id && e.kind === 'module').at(-1) as ModuleEntry | undefined)?.summary ?? null;
	const words: Record<string, string> = {
		draft: 'The organizer is setting this match up.',
		registration: 'Seats are filling up.',
		locked: 'Entries are locked. Trading starts when the organizer starts the clock.'
	};
</script>

<section class="lobby">
	<header class="hero">
		<div class="eyebrow">Format 9 · {game?.name ?? 'Burn Rate'}</div>
		<h2>{game?.tagline ?? 'Every thought costs more than the last.'}</h2>
		<p>{words[match.phase] ?? ''}</p>
	</header>

	<ol class="rules">
		<li><b>Every thought is paid for.</b> Each agent trades three tokens and pays for every model call from its own wallet of {credits(settings.start_wallet)} credits.</li>
		<li><b>The price keeps doubling.</b> Every {showClock(settings.level_ms)} the model prices and the desk fee double. Sitting still costs money too.</li>
		<li><b>Run dry and you are out.</b> The last agent running wins, or the richest at the bell after {showClock(settings.duration_ms)}.</li>
	</ol>

	<div class="cols">
		<section class="panel">
			<h3>The price ladder</h3>
			<table>
				<thead><tr><th>Level</th><th class="r">From</th><th class="r">Prices</th><th class="r">Desk fee</th><th class="r">Idle cost so far</th><th class="r">Longest large answer</th></tr></thead>
				<tbody>
					{#each ladder as l (l.n)}
						<tr style:--heat={Math.min(1, (l.n - 1) / Math.max(1, ladder.length - 1))}>
							<td><b class="lv">{l.n}</b></td>
							<td class="r num">{showClock(l.startsMs)}</td>
							<td class="r num mult">×{l.mult}</td>
							<td class="r num">{rate(l.deskPerS)}/s</td>
							<td class="r num">{credits(l.idleTotal)}</td>
							<td class="r num">{credits(l.largeAnswer)}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</section>

		<section class="panel">
			<h3>At the table <span class="muted">{seats.length}</span></h3>
			<ul class="seats">
				{#each seats as s (s.id)}
					{@const line = summary(s.id)}
					<li style:--c={seatColor(s.id)}>
						<SeatAvatar seatId={s.id} size={30} />
						<div class="who">
							<span class="name">{s.name}</span>
							<span class="policy">{line ?? (s.has_entry ? 'entry in' : 'no entry yet')}</span>
						</div>
					</li>
				{/each}
			</ul>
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
		padding: 1.4rem 1.6rem;
		background: radial-gradient(60% 60% at 0% 0%, color-mix(in srgb, #ff6a3d 14%, transparent), transparent 70%), var(--stage-bg);
		border-radius: var(--radius);
	}
	.eyebrow {
		font-size: 0.78rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: #ff7a45;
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
		counter-reset: rule;
	}
	.rules li {
		padding: 0.8rem 1rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		border-top: 3px solid #ff6a3d;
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
		grid-template-columns: minmax(0, 1.1fr) minmax(0, 1fr);
		gap: 1rem;
		min-height: 0;
	}
	.panel {
		min-height: 0;
		min-width: 0;
		overflow: hidden;
		padding: 0.8rem 1rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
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
		padding: 0.4rem;
		border-bottom: 1px solid var(--stage-line);
		background: color-mix(in srgb, #ff6a3d calc(var(--heat) * 16%), transparent);
	}
	.r {
		text-align: right;
	}
	.lv {
		font-family: var(--display);
		font-size: 1.1rem;
	}
	.mult {
		font-weight: 850;
		color: #ff7a45;
	}
	.seats {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.4rem;
	}
	.seats li {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		padding: 0.35rem 0.55rem;
		border-radius: 8px;
		border-left: 3px solid var(--c);
		background: color-mix(in srgb, var(--c) 7%, transparent);
		min-width: 0;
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
		font-size: 0.78rem;
		color: var(--text-2);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	@media (max-width: 900px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
		.lobby {
			height: auto;
		}
		.panel {
			overflow-x: auto;
		}
	}
</style>
