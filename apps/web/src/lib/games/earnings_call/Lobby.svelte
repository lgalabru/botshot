<script lang="ts">
	// Before the first call: the format in three lines, the analysts at the call with the line
	// each plays on, and the shape of one call (briefing, questions, closing, reveal) with its
	// slots and embargo.
	import type { ModuleEntry } from '../../api/types.ts';
	import { showClock } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { LobbyProps } from '../types.ts';
	import { credits, readSettings } from './view.ts';

	let { match, game }: LobbyProps = $props();

	const s = $derived(readSettings(match.settings));
	const seats = $derived(match.seats.filter((x) => x.kind !== 'baseline'));
	const entryOf = (id: string) => match.entries.filter((e) => e.seat_id === id && e.kind === 'module').at(-1) as ModuleEntry | undefined;
	const summary = (id: string, house: boolean) => {
		const e = entryOf(id);
		if (e?.house_id) return `House: ${game?.house.find((h) => h.id === e.house_id)?.label ?? e.house_id}`;
		return e?.summary ?? (house ? 'house analyst' : 'no brief yet');
	};
	const words: Record<string, string> = {
		draft: 'The organizer is setting this match up.',
		registration: 'Analysts are taking their seats.',
		locked: 'Briefs are locked. The first company is drawn when the organizer starts the call.'
	};
	const qaMs = $derived(Math.max(0, s.call_ms - s.briefing_ms - s.closing_ms - s.reveal_ms));
	const slots = $derived(Math.max(1, Math.floor(qaMs / s.slot_every_ms)));
	const parts = $derived([
		{ id: 'briefing', label: 'Briefing', ms: s.briefing_ms, text: 'The company, its public facts and the sealed truth.' },
		{ id: 'call', label: 'Questions', ms: qaMs, text: `${slots} slots sold, one every ${showClock(s.slot_every_ms)}. Trading open.` },
		{ id: 'closing', label: 'Closing', ms: s.closing_ms, text: 'Trading on, no new questions. Embargoes run out.' },
		{ id: 'reveal', label: 'Reveal', ms: s.reveal_ms, text: 'The truth opens; the token settles at its true value.' }
	]);
</script>

<section class="lobby">
	<header class="hero">
		<div class="eyebrow">Format 10 · {game?.name ?? 'Earnings Call'}</div>
		<h2>{game?.tagline ?? 'Buy the question. Read the dodge.'}</h2>
		<p>{words[match.phase] ?? ''}</p>
	</header>

	<ol class="rules">
		<li><b>The executive knows. It may dodge, never lie.</b> Each call is a company with a secret: a missed quarter, a takeover, a delay, a regulator, or good news. A referee stops any answer that is untrue or gives the secret away.</li>
		<li><b>Buy the question, hear it first.</b> Analysts bid sealed for each question. The winner hears the answer {showClock(s.embargo_ms)} before the other seats; you see every answer at once and watch who trades on it.</li>
		<li><b>The truth settles it.</b> The company's token trades all call and settles at its true value at the reveal. Bankrolls carry over {s.calls} call{s.calls === 1 ? '' : 's'}; the richest wins.</li>
	</ol>

	<div class="cols">
		<section class="panel">
			<h3>On the call <span class="muted">{seats.length} analyst{seats.length === 1 ? '' : 's'} · {credits(s.start_bankroll)} credits each</span></h3>
			<ul class="seats">
				{#each seats as x (x.id)}
					<li style:--c={seatColor(x.id)}>
						<SeatAvatar seatId={x.id} size={32} />
						<div class="who">
							<span class="name" title={x.name}>{x.name}</span>
							<span class="policy" title={summary(x.id, x.kind === 'house')}>{summary(x.id, x.kind === 'house')}</span>
						</div>
					</li>
				{:else}
					<li class="empty">No seats yet.</li>
				{/each}
			</ul>
		</section>

		<section class="panel">
			<h3>One call <span class="muted">{showClock(s.call_ms)} · {s.calls} in the match</span></h3>
			<ol class="plan">
				{#each parts as p (p.id)}
					<li class={p.id} style:flex-grow={Math.max(1, p.ms / 1000)}>
						<span class="pl">{p.label}</span>
						<span class="pt num">{showClock(p.ms)}</span>
					</li>
				{/each}
			</ol>
			<dl class="parts">
				{#each parts as p (p.id)}
					<div><dt>{p.label}</dt><dd>{p.text}</dd></div>
				{/each}
			</dl>
			<div class="facts">
				<div><span class="k">Embargo</span><span class="v num">{showClock(s.embargo_ms)}</span></div>
				<div><span class="k">Least bid</span><span class="v num">{credits(s.min_bid)}</span></div>
				<div><span class="k">Largest position</span><span class="v num">{s.max_position}</span></div>
				<div><span class="k">Crowd balance</span><span class="v num">{credits(s.crowd_balance)}</span></div>
			</div>
			<p class="foot">Join the crowd to trade the token with a play balance{s.crowd_bids ? ' and bid for a question of your own' : ''}.</p>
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
		background:
			radial-gradient(60% 60% at 0% 0%, color-mix(in srgb, #c95fb3 16%, transparent), transparent 70%),
			var(--stage-bg);
		border-radius: var(--radius);
	}
	.eyebrow {
		font-size: 0.78rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: #c95fb3;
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
		border-top: 3px solid #c95fb3;
		color: var(--text-2);
		line-height: 1.45;
	}
	.rules b {
		display: block;
		margin-bottom: 0.25rem;
		font-size: 1.1rem;
		color: var(--text);
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1.2fr) minmax(0, 1fr);
		gap: 1rem;
		min-height: 0;
	}
	.panel {
		display: flex;
		flex-direction: column;
		gap: 0.7rem;
		padding: 0.9rem 1rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-height: 0;
		min-width: 0;
		overflow: hidden;
	}
	h3 {
		margin: 0;
		font-size: 0.78rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.muted {
		margin-left: 0.4rem;
		font-weight: 600;
		letter-spacing: 0;
		text-transform: none;
		color: var(--text-3);
	}
	.seats {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.5rem;
		align-content: start;
	}
	.seats li {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		padding: 0.5rem 0.65rem;
		border-radius: var(--radius-sm);
		background: color-mix(in srgb, var(--c) 7%, transparent);
		border-left: 3px solid var(--c);
		min-width: 0;
	}
	.seats li.empty {
		color: var(--text-3);
		border: none;
		background: none;
	}
	.who {
		display: grid;
		min-width: 0;
	}
	.name {
		font-weight: 800;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}
	.policy {
		font-size: 0.78rem;
		color: var(--text-2);
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}
	.plan {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		gap: 3px;
	}
	.plan li {
		flex-basis: 0;
		min-width: 6rem;
		display: grid;
		gap: 0.1rem;
		padding: 0.4rem 0.5rem;
		border-radius: 6px;
		background: color-mix(in srgb, var(--text) 6%, transparent);
		border-top: 4px solid var(--text-3);
	}
	.plan li.call {
		border-top-color: #c95fb3;
		background: color-mix(in srgb, #c95fb3 12%, transparent);
	}
	.plan li.reveal {
		border-top-color: var(--gold);
	}
	.pl {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		white-space: nowrap;
	}
	.pt {
		font-size: 0.8rem;
		color: var(--text-2);
	}
	.parts {
		margin: 0;
		display: grid;
		gap: 0.35rem;
	}
	.parts div {
		display: grid;
		grid-template-columns: 6.5rem minmax(0, 1fr);
		gap: 0.6rem;
		font-size: 0.88rem;
	}
	.parts dt {
		font-weight: 800;
	}
	.parts dd {
		margin: 0;
		color: var(--text-2);
	}
	.facts {
		display: grid;
		grid-template-columns: repeat(4, minmax(0, 1fr));
		gap: 0.5rem;
	}
	.facts div {
		display: grid;
		padding: 0.45rem 0.55rem;
		border-radius: var(--radius-sm);
		background: color-mix(in srgb, var(--text) 5%, transparent);
	}
	.k {
		font-size: 0.62rem;
		font-weight: 850;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.v {
		font-family: var(--display);
		font-size: 1.3rem;
		font-weight: 850;
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	.foot {
		margin: auto 0 0;
		font-size: 0.85rem;
		color: var(--text-3);
	}
	@media (max-width: 900px) {
		.lobby {
			padding: 0.9rem;
		}
		h2 {
			font-size: 1.7rem;
		}
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
		.seats,
		.facts {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}
	@media (max-width: 520px) {
		.seats {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
