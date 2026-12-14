<script lang="ts">
	// Before the first round: the format in a few lines, the bracket's shape (its seats placed when
	// the seeding keeps seat order; otherwise drawn when round 1 starts), and every team's two files
	// with their sizes against the cap and their digests.
	import type { ModuleEntry } from '../../api/types.ts';
	import { shortHash } from '../../format.ts';
	import { showClock } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { assignSeats, seatColor } from '../../show/seats.ts';
	import type { LobbyProps } from '../types.ts';
	import { chips, kib, readSettings, roundMs, roundName, roundsFor, wholeCredits } from './view.ts';

	let { match, game }: LobbyProps = $props();

	const settings = $derived(readSettings(match.settings));
	const seats = $derived(match.seats.filter((s) => s.kind !== 'baseline'));
	$effect(() => assignSeats(seats.map((s) => s.id)));
	const entryOf = (id: string) => match.entries.filter((e) => e.seat_id === id && e.kind === 'module').at(-1) as ModuleEntry | undefined;
	const slots = $derived(game?.entry?.files ?? []);
	const capOf = (slot: string) => slots.find((f) => f.slot === slot)?.max_bytes ?? 0;
	const houseLabel = (id: string) => game?.house.find((h) => h.id === id)?.label ?? id;
	const rounds = $derived(roundsFor(Math.max(2, seats.length)));
	const size = $derived(2 ** rounds);
	const byes = $derived(Math.max(0, size - seats.length));
	const length = $derived(rounds * roundMs(settings));
	const words: Record<string, string> = {
		draft: 'The organizer is setting this match up.',
		registration: 'Teams are entering their two models.',
		locked: 'Entries are locked and their digests recorded. The bracket is drawn when the first round starts.'
	};
</script>

<section class="lobby" aria-label="Before the bracket">
	<div class="intro">
		<p class="lead">
			A knockout bracket. Each team brings a <b>Trader</b>, which holds a leveraged position in its own market, and a <b>Hunter</b>, which trades in the opponent’s market to push the price through that Trader’s stop. A liquidation is a knockout; otherwise the higher equity at the bell goes through.
		</p>
		<p class="small muted">{words[match.phase] ?? ''}</p>
		<dl class="facts">
			<div><dt>Teams</dt><dd class="num">{seats.length}</dd></div>
			<div><dt>Rounds</dt><dd class="num">{rounds}{byes ? ` · ${byes} bye${byes === 1 ? '' : 's'}` : ''}</dd></div>
			<div><dt>Bout</dt><dd class="num">{settings.bout_steps} steps · {showClock(settings.bout_steps * settings.step_ms)}</dd></div>
			<div><dt>Start</dt><dd class="num">{wholeCredits(settings.start_equity)} at {settings.start_leverage}×</dd></div>
			<div><dt>Hunter budget</dt><dd class="num">{wholeCredits(settings.hunter_notional)} · loss cap {wholeCredits(settings.hunter_loss)}</dd></div>
			<div><dt>Crowd</dt><dd class="num">{chips(settings.crowd_start)} chips · bracket {chips(settings.bracket_fee)}</dd></div>
			<div><dt>Length</dt><dd class="num">about {showClock(length)}</dd></div>
		</dl>
	</div>

	<div class="cols">
		<div class="field">
			<h3>The field <span class="muted small">{seats.length} team{seats.length === 1 ? '' : 's'}</span></h3>
			{#if seats.length}
				<ol>
					{#each seats as s, i (s.id)}
						{@const e = entryOf(s.id)}
						<li style:--c={seatColor(s.id)}>
							<span class="no num">{settings.seeding === 'seat_order' ? i + 1 : ''}</span>
							<SeatAvatar seatId={s.id} size={28} />
							<span class="who">
								<b title={s.name}>{s.name}</b>
								<small class="muted">{e?.house_id ? `Built-in: ${houseLabel(e.house_id)}` : e ? e.summary : 'no entry yet'}</small>
							</span>
							<span class="files">
								{#each slots as f (f.slot)}
									{@const file = e?.files.find((x) => x.slot === f.slot)}
									<span class="file">
										<span class="fl">{f.slot === 'trader' ? 'Trader' : f.slot === 'hunter' ? 'Hunter' : f.label}</span>
										{#if file}
											<span class="meter" aria-hidden="true"><i style:width="{Math.min(100, (file.bytes / Math.max(1, capOf(f.slot))) * 100)}%"></i></span>
											<span class="num fs">{kib(file.bytes)}</span>
											<code title={file.digest}>{shortHash(file.digest, 12)}</code>
										{:else}
											<span class="muted small">{e?.house_id ? 'built in' : 'missing'}</span>
										{/if}
									</span>
								{/each}
							</span>
							{#if e}<span class={['chk', e.check.status]}>{e.check.status === 'passed' ? '✓' : e.check.status === 'failed' ? '✕' : '…'}</span>{/if}
						</li>
					{/each}
				</ol>
			{:else}
				<p class="muted">No teams yet.</p>
			{/if}
			<p class="tiny muted">Files are capped at {slots.map((f) => `${kib(f.max_bytes)} (${f.slot})`).join(' and ')}. Digests are public as soon as a file is posted; the files themselves are published with the result.</p>
		</div>

		<div class="shape">
			<h3>The bracket <span class="muted small">{size} slots</span></h3>
			<div class="rounds">
				{#each Array.from({ length: rounds }, (_, r) => r) as r (r)}
					<div class="col">
						<span class="rl">{roundName(r + 1, rounds)}</span>
						{#each Array.from({ length: size / 2 ** (r + 1) }, (_, k) => k) as k (k)}
							<span class="slot"><i></i><i></i></span>
						{/each}
					</div>
				{/each}
			</div>
			<p class="small muted">
				{settings.seeding === 'seat_order' ? 'Seeded in the order teams joined: 1 meets the last seed.' : 'Seeds are drawn when the first round starts: 1 meets the last seed.'}
				{byes ? ` The top ${byes} seed${byes === 1 ? ' gets a bye' : 's get byes'}.` : ''} Every match of a round runs at once.
			</p>
		</div>
	</div>
</section>

<style>
	/* Its own panel, so on a broadcast screen nothing runs to the edge. */
	.lobby {
		display: grid;
		align-content: start;
		gap: 1.2rem;
		min-width: 0;
		min-height: 100%;
		padding: 1.3rem 1.5rem;
		border-radius: var(--radius);
		background: radial-gradient(55% 60% at 0% 0%, color-mix(in srgb, var(--bad) 11%, transparent), transparent 70%), var(--stage-bg);
		border: 1px solid var(--stage-line);
	}
	.intro {
		display: grid;
		gap: 0.6rem;
	}
	.intro p {
		margin: 0;
	}
	.lead {
		font-size: 1.05rem;
		max-width: 60rem;
	}
	.facts {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 1.6rem;
		margin: 0;
	}
	dt {
		font-size: 0.66rem;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--text-3);
	}
	dd {
		margin: 0;
		font-weight: 800;
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1.6fr) minmax(0, 1fr);
		gap: 1.2rem;
	}
	h3 {
		margin: 0 0 0.5rem;
		display: flex;
		align-items: baseline;
		gap: 0.6rem;
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.35rem;
	}
	li {
		display: grid;
		grid-template-columns: 1.4rem auto minmax(0, 1fr) minmax(0, 1.25fr) 1.2rem;
		align-items: center;
		gap: 0.6rem;
		padding: 0.45rem 0.6rem;
		border-radius: var(--radius);
		background: var(--surface);
		border: 1px solid var(--border);
		border-left: 4px solid var(--c);
	}
	.no {
		font-weight: 900;
		color: var(--text-3);
		text-align: center;
	}
	.who {
		display: grid;
		min-width: 0;
	}
	.who b,
	.who small {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.files {
		display: grid;
		gap: 0.15rem;
		min-width: 0;
	}
	.file {
		display: grid;
		grid-template-columns: 3.4rem minmax(2rem, 1fr) 4.2rem auto;
		align-items: center;
		gap: 0.45rem;
		font-size: 0.8rem;
	}
	.fl {
		font-weight: 700;
		color: var(--text-2);
	}
	.meter {
		height: 0.4rem;
		border-radius: 999px;
		background: var(--surface-3);
		overflow: hidden;
	}
	.meter i {
		display: block;
		height: 100%;
		background: var(--c);
	}
	.fs {
		text-align: right;
	}
	.chk {
		font-weight: 900;
		text-align: center;
	}
	.chk.passed {
		color: var(--good);
	}
	.chk.failed {
		color: var(--bad);
	}
	.rounds {
		display: grid;
		grid-auto-flow: column;
		grid-auto-columns: minmax(0, 1fr);
		gap: 0.6rem;
	}
	.col {
		display: grid;
		align-content: space-around;
		gap: 0.4rem;
	}
	.rl {
		font-size: 0.68rem;
		font-weight: 800;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--text-3);
	}
	.slot {
		display: grid;
		gap: 2px;
		padding: 2px;
		border-radius: 6px;
		background: var(--border);
	}
	.slot i {
		height: 1.1rem;
		border-radius: 4px;
		background: var(--surface);
	}
	.shape p {
		margin: 0.6rem 0 0;
	}
	@media (max-width: 900px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	@media (max-width: 560px) {
		.lobby {
			padding: 0.9rem 0.8rem;
		}
		li {
			grid-template-columns: 1.2rem auto minmax(0, 1fr) 1.2rem;
		}
		.files {
			grid-column: 1 / -1;
		}
	}
</style>
