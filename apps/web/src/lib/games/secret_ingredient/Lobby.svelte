<script lang="ts">
	// Before the match: the format in three lines, the kitchens with their menu notes (house
	// kitchens with what they cook), and the match's clock: the reveal, training with its tastings,
	// the lock and service with its pit window. Every number is read from the settings.
	import type { ModuleEntry } from '../../api/types.ts';
	import { countdownText, showClock } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { assignSeats, seatColor } from '../../show/seats.ts';
	import type { LobbyProps } from '../types.ts';
	import { kib, matchLengthMs, readSettings } from './view.ts';

	let { match, game }: LobbyProps = $props();

	const s = $derived(readSettings(match.settings));
	const seats = $derived(match.seats.filter((x) => x.kind !== 'baseline'));
	$effect(() => assignSeats(seats.map((x) => x.id)));
	const entryOf = (id: string) => match.entries.filter((e) => e.seat_id === id && e.kind === 'module').at(-1) as ModuleEntry | undefined;
	const tastings = $derived(Math.max(1, Math.floor(s.training_ms / s.tasting_ms)));
	const words: Record<string, string> = {
		draft: 'The organizer is setting this match up.',
		registration: 'Kitchens are signing up. Nobody has seen the market yet.',
		locked: 'Entries are locked. The market is revealed when the organizer starts the clock.'
	};
	const house = (id: string | null | undefined) => (id ? game?.house.find((h) => h.id === id) : undefined);
	const line = (id: string) => {
		const e = entryOf(id);
		if (!e) return { title: 'no entry yet', sub: '' };
		const h = house(e.house_id);
		if (h) return { title: `House: ${h.label}`, sub: h.description };
		if (e.text) return { title: e.text, sub: e.summary };
		// The public entry carries only its summary, "note · no model": the note, then the model.
		const parts = (e.summary ?? '').split(' · ');
		if (parts.length < 2) return { title: 'No menu note', sub: e.summary ?? '' };
		const tail = parts.pop() ?? '';
		return { title: parts.join(' · '), sub: tail };
	};
	const phases = $derived([
		{ key: 'reveal', label: 'The reveal', ms: s.reveal_ms, note: 'The card and the dataset come out. Uploads wait.' },
		{ key: 'training', label: 'Training', ms: s.training_ms, note: `Uploads open. ${tastings} tastings, one every ${countdownText(s.tasting_ms)}.` },
		{ key: 'lock', label: 'The buzzer', ms: s.lock_ms, note: 'Each kitchen’s latest passing model is locked.' },
		{ key: 'service', label: 'Service', ms: s.service_ms, note: s.pit_stops > 0 ? `Locked models trade. A pit stop of ${countdownText(s.pit_ms)} is allowed from ${Math.round(s.pit_open * 100)} % to ${Math.round(s.pit_close * 100)} % of service.` : 'Locked models trade.' }
	]);
	const total = $derived(phases.reduce((a, p) => a + p.ms, 0));
</script>

<section class="lobby">
	<header class="hero">
		<div class="eyebrow">Format {game?.number ?? 5} · {game?.name ?? 'Secret Ingredient'}</div>
		<h2>{game?.tagline ?? 'The training is the show.'}</h2>
		<p>{words[match.phase] ?? ''}</p>
	</header>

	<ol class="rules">
		<li><b>A market nobody has seen.</b> The reveal publishes its rules, ten outside feeds and a dataset. Something in those feeds moves the price; nobody is told what.</li>
		<li><b>The board moves while teams cook.</b> Teams train on their own machines and upload models of at most {kib(s.max_model_bytes)}, one every {s.upload_gap_ms / 1000} s. Each tasting scores every model on a fresh slice of a hidden validation stream.</li>
		<li><b>Only service decides.</b> At the buzzer the models lock and trade one market for profit. {s.twist ? 'Partway through, something changes. ' : ''}{s.pit_stops > 0 ? 'A team may go dark once to retrain on what service has shown.' : ''}</li>
	</ol>

	<div class="cols">
		<section class="panel">
			<h3>The kitchens <span class="muted">{seats.length} {seats.length === 1 ? 'kitchen' : 'kitchens'} · {s.start_equity.toLocaleString('en-US')} credits each in service</span></h3>
			<ul class="kitchens">
				{#each seats as seat (seat.id)}
					{@const l = line(seat.id)}
					<li style:--c={seatColor(seat.id)}>
						<SeatAvatar seatId={seat.id} size={30} />
						<span class="nm">
							<b title={seat.name}>{seat.name}</b>
							<span title={l.title}>{l.title}</span>
							{#if l.sub && l.sub !== l.title}<small title={l.sub}>{l.sub}</small>{/if}
						</span>
					</li>
				{:else}
					<li class="none">No kitchens yet.</li>
				{/each}
			</ul>
		</section>

		<section class="panel">
			<h3>The clock <span class="muted">about {showClock(matchLengthMs(s))}</span></h3>
			<div class="bar" aria-hidden="true">
				{#each phases as p (p.key)}<i class={p.key} style:flex-grow={Math.max(p.ms / Math.max(1, total), 0.04)}></i>{/each}
			</div>
			<ol class="phases">
				{#each phases as p (p.key)}
					<li class={p.key}>
						<span class="when num">{countdownText(p.ms)}</span>
						<span><b>{p.label}</b><small>{p.note}</small></span>
					</li>
				{/each}
			</ol>
			<p class="foot">Profit decides; the validation score is for the show and the odds. Fees: {s.taker_fee_bps} bp a trade, {s.idle_fee} credits a minute while flat.</p>
		</section>
	</div>
</section>

<style>
	.lobby {
		--si-kitchen: #9b7cf0;
		--si-service: #3fc1c9;
		display: grid;
		align-content: start;
		gap: 1rem;
		min-height: 100%;
		padding: 1.4rem 1.6rem;
		background: radial-gradient(60% 60% at 0% 0%, color-mix(in srgb, var(--si-kitchen) 16%, transparent), transparent 70%), var(--stage-bg);
		border-radius: var(--radius);
		container: silobby / inline-size;
	}
	.eyebrow {
		font-size: 0.75rem;
		font-weight: 850;
		letter-spacing: 0.18em;
		text-transform: uppercase;
		color: var(--si-kitchen);
	}
	h2 {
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
		border-top: 3px solid var(--si-kitchen);
		color: var(--text-2);
		font-size: 0.95rem;
		line-height: 1.5;
	}
	.rules li:last-child {
		border-top-color: var(--si-service);
	}
	.rules b {
		display: block;
		margin-bottom: 0.25rem;
		font-size: 1.1rem;
		color: var(--text);
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 26rem);
		gap: 1rem;
	}
	.panel {
		display: grid;
		align-content: start;
		gap: 0.7rem;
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
	.kitchens {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.5rem;
	}
	.kitchens li {
		display: flex;
		gap: 0.6rem;
		align-items: center;
		padding: 0.5rem 0.65rem;
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		border-left: 3px solid var(--c);
		min-width: 0;
	}
	.kitchens li.none {
		border: none;
		color: var(--text-3);
	}
	.nm {
		display: grid;
		min-width: 0;
		line-height: 1.25;
	}
	.nm > * {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.nm b {
		font-size: 1rem;
	}
	.nm span {
		font-size: 0.85rem;
		color: var(--text-2);
	}
	.nm small {
		font-size: 0.75rem;
		color: var(--text-3);
	}
	.bar {
		display: flex;
		gap: 3px;
		height: 0.6rem;
	}
	.bar i {
		flex-basis: 0;
		border-radius: 999px;
		background: var(--si-kitchen);
	}
	.bar .reveal {
		background: color-mix(in srgb, var(--si-kitchen) 50%, var(--surface-3));
	}
	.bar .lock {
		background: var(--gold);
	}
	.bar .service {
		background: var(--si-service);
	}
	.phases {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.55rem;
	}
	.phases li {
		display: grid;
		grid-template-columns: 3.4rem minmax(0, 1fr);
		gap: 0.6rem;
		align-items: baseline;
	}
	.phases b {
		display: block;
	}
	.phases small {
		display: block;
		color: var(--text-2);
		font-size: 0.82rem;
		line-height: 1.4;
	}
	.when {
		font-weight: 800;
		color: var(--text-2);
		text-align: right;
	}
	.foot {
		margin: 0;
		font-size: 0.8rem;
		color: var(--text-3);
	}
	@container silobby (max-width: 900px) {
		.rules,
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	@container silobby (max-width: 560px) {
		.kitchens {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
