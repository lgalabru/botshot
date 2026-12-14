<script lang="ts">
	// Before the match: the format in three lines, every reader with its file's size against the
	// cap, its digest and its check, and the show's numbers from the settings: rounds, phases,
	// insiders, the line and its hold, the crowd's credits and taps.
	import type { ModuleEntry } from '../../api/types.ts';
	import { showClock } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { assignSeats, seatColor } from '../../show/seats.ts';
	import type { LobbyProps } from '../types.ts';
	import { CHECK_WORDS, checkWords, credits, kib, prob, readerFile, readSettings } from './view.ts';

	let { match, game }: LobbyProps = $props();

	const settings = $derived(readSettings(match.settings));
	const seats = $derived(match.seats.filter((s) => s.kind !== 'baseline'));
	$effect(() => assignSeats(seats.map((s) => s.id)));
	const entryOf = (id: string) => match.entries.filter((e) => e.seat_id === id && e.kind === 'module').at(-1) as ModuleEntry | undefined;
	const num = (k: string, d: number) => (typeof match.settings?.[k] === 'number' ? (match.settings[k] as number) : d);
	const rounds = $derived(num('rounds', 6));
	const insiders = $derived(num('insiders', 3));
	const line = $derived(num('bust_threshold', 0.14));
	const holdS = $derived(num('bust_hold_s', 5));
	const length = $derived(settings.warmup_ms + rounds * (settings.trading_ms + settings.reveal_ms + settings.break_ms));
	const cap = $derived(settings.max_model_bytes);
	const words: Record<string, string> = {
		draft: 'The organizer is setting this match up.',
		registration: 'Teams are entering their readers.',
		locked: 'Readers are locked and their digests recorded. The tape starts when the organizer starts the clock.'
	};
</script>

<section class="lobby" style:--pt-ink="#8f7cff">
	<header class="hero">
		<div class="eyebrow">Format {game?.number ?? 6} · {game?.name ?? 'Paper Trail'}</div>
		<h2>{game?.tagline ?? 'Somebody knows. The tape says who.'}</h2>
		<p>{words[match.phase] ?? ''}</p>
	</header>

	<ol class="rules">
		<li><b>A few traders know the news.</b> Each round a sealed lottery makes up to {insiders} traders insiders. Each picks a company and the news that will move it at the reveal, then trades on it.</li>
		<li><b>The readers watch the tape.</b> Every team's small model reads every order and fill and says how likely each company's news is. Readers score on how early and how sure they were right.</li>
		<li><b>Too sure for too long, and the insider is busted.</b> When the readers together hold {prob(line)} or more on an insider's news for {holdS} s, the story breaks at once and the insider's profit goes to the crowd's pot.</li>
	</ol>

	<div class="cols">
		<section class="panel">
			<h3>The readers <span class="muted">{seats.length} {seats.length === 1 ? 'team' : 'teams'} · cap {kib(cap)} each</span></h3>
			<ol class="seats">
				{#each seats as s (s.id)}
					{@const e = entryOf(s.id)}
					{@const f = readerFile(e)}
					{@const failed = e?.check.status === 'failed'}
					{@const cw = checkWords(e?.check.detail)}
					<li style:--c={seatColor(s.id)} class={{ failed }}>
						<SeatAvatar seatId={s.id} size={28} />
						<span class="nm">
							<b title={s.name}>{s.name}</b>
							<small>{e?.house_id ? `Built-in: ${game?.house.find((h) => h.id === e.house_id)?.label ?? e.house_id}` : e ? (f?.filename ?? e.summary) : 'no reader yet'}</small>
						</span>
						<span class="meter" title={f ? `${f.bytes.toLocaleString('en-US')} bytes of ${cap.toLocaleString('en-US')}` : 'no file'}>
							<i style:width="{f ? Math.max(1.5, Math.min(100, (f.bytes / cap) * 100)) : 0}%"></i>
						</span>
						<span class="sz num">{f ? kib(f.bytes) : '—'}</span>
						<span class="dg num">{f?.digest ? f.digest.slice(0, 10) : ''}</span>
						<span class={['ck', e?.check.status ?? 'none']}>{!e ? '' : failed ? (CHECK_WORDS[cw.name] ?? 'Failed') : e.check.status === 'passed' ? 'Passed' : 'Checking'}</span>
					</li>
				{:else}
					<li class="none">No teams yet.</li>
				{/each}
			</ol>
		</section>

		<section class="panel">
			<h3>The show</h3>
			<dl class="num">
				<div><dt>Length</dt><dd>{showClock(length)}</dd></div>
				<div><dt>Warm-up</dt><dd>{showClock(settings.warmup_ms)}</dd></div>
				<div><dt>Rounds</dt><dd>{rounds} × {showClock(settings.trading_ms)} trading</dd></div>
				<div><dt>Insiders</dt><dd>up to {insiders} a round · {Math.round(settings.choose_ms / 1000)} s to choose</dd></div>
				<div><dt>The line</dt><dd>{prob(line)} held {holdS} s</dd></div>
				<div><dt>Companies</dt><dd>six tokens</dd></div>
				<div><dt>The crowd</dt><dd>{credits(settings.start_balance, 0)} play credits · {settings.taps_per_10s} taps per 10 s</dd></div>
				<div><dt>Reader calls</dt><dd>every {(settings.call_ms / 1000).toFixed(1)} s · {settings.deadline_ms} ms each</dd></div>
			</dl>
		</section>
	</div>
</section>

<style>
	/* On a tall stage the readers' list takes the spare height, not the gaps between rows. */
	.lobby {
		display: grid;
		grid-template-rows: auto auto minmax(0, 1fr);
		align-content: start;
		gap: 1rem;
		padding: 1.2rem 1.4rem;
		border-radius: var(--radius);
		background:
			radial-gradient(60% 60% at 0% 0%, color-mix(in srgb, var(--pt-ink) 14%, transparent), transparent 70%),
			var(--stage-bg);
		border: 1px solid var(--stage-line);
		container: ptlobby / inline-size;
	}
	.eyebrow {
		font-size: 0.74rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--pt-ink);
	}
	h2 {
		margin: 0.2rem 0;
		font-family: var(--display);
		font-size: 2.2rem;
		font-weight: 900;
	}
	.hero p {
		margin: 0;
		color: var(--text-2);
	}
	.rules {
		margin: 0;
		padding: 0;
		list-style: none;
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 0.8rem;
	}
	.rules li {
		padding: 0.8rem 0.9rem;
		border-radius: var(--radius-sm);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		font-size: 0.92rem;
		color: var(--text-2);
	}
	.rules b {
		display: block;
		margin-bottom: 0.25rem;
		color: var(--text);
		font-size: 1rem;
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1.7fr) minmax(0, 1fr);
		gap: 1rem;
	}
	@container ptlobby (max-width: 900px) {
		.rules,
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	.panel {
		padding: 0.8rem 0.9rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
	}
	h3 {
		margin: 0 0 0.6rem;
		font-size: 0.82rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
		display: flex;
		justify-content: space-between;
		gap: 0.6rem;
	}
	.muted {
		color: var(--text-3);
		font-weight: 600;
		letter-spacing: 0;
		text-transform: none;
	}
	.seats {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.35rem;
	}
	.seats li {
		display: grid;
		grid-template-columns: auto minmax(0, 1.3fr) minmax(4rem, 1fr) 4.6rem 6rem 6.5rem;
		gap: 0.6rem;
		align-items: center;
		padding: 0.35rem 0.5rem;
		border-radius: var(--radius-sm);
		background: var(--surface-2);
	}
	@container ptlobby (max-width: 700px) {
		.seats li {
			grid-template-columns: auto minmax(0, 1fr) 4.6rem;
		}
		.seats .meter,
		.seats .dg {
			display: none;
		}
		.seats .ck {
			grid-column: 2 / -1;
		}
	}
	.seats li.failed {
		background: color-mix(in srgb, var(--bad) 12%, var(--surface-2));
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
		font-size: 0.74rem;
	}
	.meter {
		height: 0.55rem;
		border-radius: 99px;
		background: var(--surface-3);
		overflow: hidden;
	}
	.meter i {
		display: block;
		height: 100%;
		background: var(--c);
		border-radius: 99px;
	}
	.sz {
		text-align: right;
		font-weight: 800;
	}
	.dg {
		font-family: var(--mono);
		font-size: 0.74rem;
		color: var(--text-3);
	}
	.ck {
		font-size: 0.74rem;
		font-weight: 800;
		text-align: right;
	}
	.ck.passed {
		color: var(--good);
	}
	.ck.failed {
		color: var(--bad);
	}
	.ck.pending {
		color: var(--text-3);
	}
	.none {
		color: var(--text-3);
	}
	dl {
		margin: 0;
		display: grid;
		gap: 0.4rem;
	}
	dl div {
		display: flex;
		justify-content: space-between;
		gap: 1rem;
		padding-bottom: 0.3rem;
		border-bottom: 1px solid var(--stage-line);
	}
	dt {
		color: var(--text-3);
	}
	dd {
		margin: 0;
		font-weight: 700;
		text-align: right;
	}
</style>
