<script lang="ts">
	// Before the match: the format in three lines, every seat's ladder of seven model sizes against
	// the seven caps, and the squeeze itself: each ring's cap, length and how many it cuts.
	import type { ModuleEntry } from '../../api/types.ts';
	import { showClock } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { assignSeats, seatColor } from '../../show/seats.ts';
	import type { LobbyProps } from '../types.ts';
	import { CAPS } from './types.ts';
	import { cutsPlan, kib, ladderSizes, matchLengthMs, multText, readSettings } from './view.ts';

	let { match, game }: LobbyProps = $props();

	const settings = $derived(readSettings(match.settings));
	const seats = $derived(match.seats.filter((s) => s.kind !== 'baseline'));
	$effect(() => assignSeats(seats.map((s) => s.id)));
	const entryOf = (id: string) => match.entries.filter((e) => e.seat_id === id && e.kind === 'module').at(-1) as ModuleEntry | undefined;
	const plan = $derived(cutsPlan(Math.max(4, seats.length)));
	const length = $derived(matchLengthMs(settings));
	const words: Record<string, string> = {
		draft: 'The organizer is setting this match up.',
		registration: 'Teams are entering their ladders.',
		locked: 'Ladders are locked and their digests recorded. The squeeze starts when the organizer starts the clock.'
	};
	const label = (id: string) => {
		const e = entryOf(id);
		if (e?.house_id) return `House: ${game?.house.find((h) => h.id === e.house_id)?.label ?? e.house_id}`;
		return e?.summary ?? 'no ladder yet';
	};
	let survivors = $derived.by(() => {
		let s = Math.max(4, seats.length);
		return plan.map((k) => {
			const before = s;
			s -= k;
			return before;
		});
	});
</script>

<section class="lobby">
	<header class="hero">
		<div class="eyebrow">Format {game?.number ?? 1} · {game?.name ?? 'The Squeeze'}</div>
		<h2>{game?.tagline ?? 'The models shrink. The weakest are cut.'}</h2>
		<p>{words[match.phase] ?? ''}</p>
	</header>

	<ol class="rules">
		<li><b>Seven models, smaller each ring.</b> Every team enters a ladder of seven model files, 128 KiB down to 2 KiB. The cap halves after each ring and every survivor's next, smaller model takes over.</li>
		<li><b>The bottom of the board is cut.</b> Everyone trades one market. At the end of each ring the lowest scores go. After ring 7 one seat is left.</li>
		<li><b>Drop early, score {multText(settings.drop_mult)}.</b> A team may switch to its smaller model early. What it makes after the drop counts for more, and so does what it loses. The crowd bets on who is cut next.</li>
	</ol>

	<div class="cols">
		<section class="panel">
			<h3>The ladders <span class="muted">{seats.length} {seats.length === 1 ? 'team' : 'teams'} · {settings.start_equity.toLocaleString('en-US')} credits each</span></h3>
			<div class="grid" style:--n={7}>
				<span class="hd who">Team</span>
				{#each CAPS as cap, i (i)}<span class="hd cap num">R{i + 1}<small>{kib(cap)}</small></span>{/each}
				{#each seats as s (s.id)}
					{@const sizes = ladderSizes(entryOf(s.id))}
					<span class="who" style:--c={seatColor(s.id)}>
						<SeatAvatar seatId={s.id} size={26} />
						<span class="nm">
							<b title={s.name}>{s.name}</b>
							<small title={label(s.id)}>{label(s.id)}</small>
						</span>
					</span>
					{#each CAPS as cap, i (i)}
						{@const b = sizes?.[i] ?? null}
						<span class={['cell', { empty: sizes != null && b == null, unknown: sizes == null }]} style:--c={seatColor(s.id)} title={b != null ? `${b.toLocaleString('en-US')} bytes of ${cap.toLocaleString('en-US')}` : sizes ? 'empty: falls back to a smaller rung' : 'not entered'}>
							{#if b != null}
								<i style:width="{Math.min(100, (b / cap) * 100)}%"></i>
								<span class="num">{kib(b)}</span>
							{:else}
								<span>{sizes ? 'empty' : '—'}</span>
							{/if}
						</span>
					{/each}
				{:else}
					<p class="none">No teams yet.</p>
				{/each}
			</div>
			<p class="foot">Each bar is the file against its ring's cap. A missing rung runs the next smaller one.</p>
		</section>

		<section class="panel">
			<h3>The squeeze <span class="muted">about {showClock(length)}</span></h3>
			<table>
				<thead><tr><th>Ring</th><th>Cap</th><th class="r">Playing</th><th class="r">Cut</th></tr></thead>
				<tbody>
					{#each CAPS as cap, i (i)}
						<tr style:--heat={i / 6}>
							<td><b>{i + 1}</b></td>
							<td>
								<span class="circle" aria-hidden="true"><i style:width="{Math.sqrt(cap / CAPS[0]) * 100}%"></i></span>
								<span class="num strong">{kib(cap)}</span>
							</td>
							<td class="r num">{survivors[i]}</td>
							<td class="r num cut">{plan[i] || '—'}</td>
						</tr>
					{/each}
				</tbody>
			</table>
			<p class="foot">Each ring is {showClock(settings.ring_ms)}. Drops and bets close halfway through.</p>
		</section>
	</div>
</section>

<style>
	.lobby {
		display: grid;
		align-content: start;
		gap: 1rem;
		min-height: 100%;
		padding: 1.4rem 1.6rem;
		background: radial-gradient(60% 60% at 0% 0%, color-mix(in srgb, #ff5a52 13%, transparent), transparent 70%), var(--stage-bg);
		border-radius: var(--radius);
		container: sqlobby / inline-size;
	}
	.hero .eyebrow {
		font-size: 0.75rem;
		font-weight: 850;
		letter-spacing: 0.18em;
		text-transform: uppercase;
		color: #ff5a52;
	}
	.hero h2 {
		margin: 0.2rem 0 0.1rem;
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
		background: var(--surface);
		border: 1px solid var(--border);
		border-top: 3px solid #ff5a52;
		color: var(--text-2);
		font-size: 0.95rem;
		line-height: 1.5;
	}
	.rules b {
		display: block;
		margin-bottom: 0.25rem;
		font-size: 1.1rem;
		color: var(--text);
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 23rem);
		gap: 1rem;
	}
	.panel {
		display: grid;
		align-content: start;
		gap: 0.6rem;
		padding: 0.9rem 1rem;
		border-radius: var(--radius);
		background: var(--surface);
		border: 1px solid var(--border);
		min-width: 0;
	}
	h3 {
		margin: 0;
		font-size: 0.8rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
	}
	h3 .muted {
		margin-left: 0.4rem;
		font-weight: 600;
		letter-spacing: 0.02em;
		text-transform: none;
	}
	.grid {
		display: grid;
		grid-template-columns: minmax(10rem, 1.6fr) repeat(var(--n), minmax(0, 1fr));
		gap: 0.35rem 0.3rem;
		align-items: center;
	}
	.hd {
		font-size: 0.68rem;
		font-weight: 850;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.hd.cap {
		display: grid;
		text-align: center;
	}
	.hd small {
		font-size: 0.72rem;
		letter-spacing: 0;
		text-transform: none;
		color: var(--text-2);
	}
	.who {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		min-width: 0;
		padding: 0.25rem 0;
	}
	.nm {
		display: grid;
		min-width: 0;
	}
	.nm b,
	.nm small {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.nm small {
		color: var(--text-3);
	}
	.cell {
		position: relative;
		display: grid;
		place-items: center;
		height: 2.1rem;
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		border: 1px solid var(--border);
		overflow: hidden;
		font-size: 0.82rem;
		font-weight: 750;
	}
	.cell i {
		position: absolute;
		inset: auto auto 0 0;
		height: 0.3rem;
		background: var(--c);
	}
	.cell.empty {
		color: var(--warn);
		border-style: dashed;
	}
	.cell.unknown {
		color: var(--text-3);
	}
	.cell span {
		position: relative;
	}
	.none {
		grid-column: 1 / -1;
		color: var(--text-3);
	}
	.foot {
		margin: 0;
		font-size: 0.82rem;
		color: var(--text-3);
	}
	table {
		width: 100%;
		border-collapse: collapse;
	}
	th {
		font-size: 0.68rem;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
		text-align: left;
		padding: 0.3rem 0.4rem;
	}
	td {
		padding: 0.45rem 0.4rem;
		border-top: 1px solid var(--border);
		background: color-mix(in srgb, #ff5a52 calc(var(--heat) * 12%), transparent);
	}
	.r {
		text-align: right;
	}
	.circle {
		display: inline-grid;
		place-items: center;
		width: 1.3rem;
		height: 1.3rem;
		margin-right: 0.4rem;
		vertical-align: middle;
	}
	.circle i {
		display: block;
		aspect-ratio: 1;
		border-radius: 50%;
		background: #ff5a52;
		min-width: 3px;
	}
	.strong {
		font-weight: 800;
	}
	.cut {
		color: #ff7a72;
		font-weight: 800;
	}
	@container sqlobby (max-width: 900px) {
		.rules,
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
		.grid {
			grid-template-columns: minmax(7rem, 1.2fr) repeat(var(--n), minmax(0, 1fr));
			font-size: 0.8rem;
		}
		.cell {
			font-size: 0.68rem;
		}
		.hd small {
			display: none;
		}
	}
</style>
