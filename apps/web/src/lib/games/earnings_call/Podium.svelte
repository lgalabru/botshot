<script lang="ts">
	// The podium: the chief executive's stage. At the briefing, the company and its sealed truth;
	// during the call, the question being answered (who asked, what they paid) and the answer,
	// the largest text on screen, spoken word by word, with the embargo under it; at the reveal,
	// the truth card turning and every position settling.
	import { prefersReducedMotion } from 'svelte/motion';
	import { countdownText } from '../../show/format.ts';
	import Reveal from '../../show/Reveal.svelte';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import Embargo from './Embargo.svelte';
	import type { Asker, EcPublic } from './types.ts';
	import type { EmbargoView, Podium, SettleRow } from './view.ts';
	import {
		answerSize,
		askerName,
		change,
		credits,
		kindWords,
		outcomeWords,
		pct,
		price,
		sealText,
		signedCredits,
		toneColor,
		wordsSpoken
	} from './view.ts';

	let {
		pub,
		state,
		embargo,
		now,
		seatIds,
		seatName,
		turned,
		holding,
		lastPrice,
		settle,
		best,
		worst,
		leftMs,
		slotLeftMs = null,
		pendingSlot = null
	}: {
		pub: EcPublic;
		state: Podium;
		embargo: EmbargoView | null;
		now: number;
		seatIds: string[];
		seatName: (id: string) => string;
		/** The truth card shows its face. */
		turned: boolean;
		/** The settlement is held back while the card turns. */
		holding: boolean;
		/** The last price before the reveal. */
		lastPrice: number;
		settle: SettleRow[];
		best: { seat_id: string; delta: number } | null;
		worst: { seat_id: string; delta: number } | null;
		/** The phase's time left, for the briefing's count. */
		leftMs: number | null;
		slotLeftMs?: number | null;
		/** The slot the pending question was bought in, once it is known. */
		pendingSlot?: { no: number; paid: number } | null;
	} = $props();

	const answer = $derived(state.mode === 'answer' ? state.answer : null);
	const words = $derived(answer ? answer.answer.split(/\s+/).filter(Boolean) : []);
	const spoken = $derived(answer ? (prefersReducedMotion.current ? words.length : wordsSpoken(answer.answer, now - answer.released_ms)) : 0);
	const size = $derived(answer ? answerSize(answer.answer) : 'xl');
	const outcome = $derived(answer ? outcomeWords(answer.outcome) : null);
	const truth = $derived(pub.truth);
	const gap = $derived(truth ? change(lastPrice, truth.v) : 0);
</script>

{#snippet context()}
	{@const last = pub.answers.at(-1)}
	{#if last}
		<div class="lastq">
			<span class="lab">Last answer · Q{last.no} · {askerName(last.asker)}</span>
			<p>“{last.answer}”</p>
		</div>
	{/if}
	{#if pub.call.public_facts.length}
		<div class="known">
			<span class="lab">What everyone already knows</span>
			<ul>
				{#each pub.call.public_facts as f (f)}<li>{f}</li>{/each}
			</ul>
		</div>
	{/if}
{/snippet}

{#snippet who(asker: Asker, paid: number | null, slot: number | null)}
	<div class="who">
		{#if asker.kind === 'seat' && asker.id}
			<SeatAvatar seatId={asker.id} size={30} />
		{:else}
			<span class={['glyph', asker.kind]} aria-hidden="true">
				{#if asker.kind === 'spectator'}
					<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2"><circle cx="8" cy="9" r="3" /><circle cx="16" cy="9" r="3" /><path d="M2.5 19c.8-3 3-4.5 5.5-4.5s4.7 1.5 5.5 4.5M10.5 19c.8-3 3-4.5 5.5-4.5s4.7 1.5 5.5 4.5" /></svg>
				{:else}
					<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2"><path d="M3 10 12 4l9 6M5 10v9h14v-9" /></svg>
				{/if}
			</span>
		{/if}
		<span class="asker" title={askerName(asker)}>{askerName(asker)}</span>
		<span class="paid num">
			{#if asker.kind === 'house'}no bids · the house asks{:else if paid != null}{slot != null ? `slot ${slot} · ` : ''}paid <b>{credits(paid)}</b>{/if}
		</span>
	</div>
{/snippet}

<section class={['podium', state.mode]} aria-label="The chief executive">
	<div class="exec">
		<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><rect x="9" y="2.5" width="6" height="11" rx="3" /><path d="M5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21M8.5 21h7" /></svg>
		<span>Chief executive · {pub.call.company}</span>
		{#if state.mode === 'answer' || state.mode === 'pending'}<span class="no num">Q{state.mode === 'answer' ? state.answer.no : state.pending.no}</span>{/if}
	</div>

	{#if state.mode === 'briefing'}
		<div class="brief">
			<div class="co">
				<span class="tk">{pub.call.ticker}</span>
				<h2>{pub.call.company}</h2>
			</div>
			<p class="profile">{pub.call.profile}</p>
			<div class="facts">
				<span class="lab">Public facts</span>
				<ul>
					{#each pub.call.public_facts as f (f)}<li>{f}</li>{/each}
				</ul>
			</div>
			<div class="sealbox">
				<svg viewBox="0 0 24 24" width="30" height="30" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><rect x="5" y="10" width="14" height="10" rx="2" /><path d="M8 10V7a4 4 0 0 1 8 0v3" /><circle cx="12" cy="15" r="1.4" /></svg>
				<div>
					<b>The truth is sealed.</b>
					<span>The chief executive knows what is really going on; nobody else does. Its seal, <span class="mono">{sealText(pub.call.commit, 16)}</span>, is opened at the reveal.</span>
				</div>
			</div>
			<div class="opens">
				Opens at <b class="num">{price(pub.call.open)}</b>
				{#if leftMs != null}· questions in <b class="num">{countdownText(leftMs)}</b>{/if}
			</div>
		</div>
	{:else if state.mode === 'answer' && answer}
		<div class="q">
			{@render who(answer.asker, answer.paid, answer.slot)}
			<p class="qt">“{answer.question}”</p>
		</div>
		<blockquote class={['a', size, { refusal: answer.outcome === 'refusal' }]} aria-label="The answer">
			{#each words as w, i (i)}<span class={['w', { on: i < spoken }]}>{w}</span>{' '}{/each}
		</blockquote>
		{#if outcome && answer.outcome !== 'pass'}
			<div class={['verdict', outcome.tone]}>
				<span class="vt">{answer.outcome === 'refusal' ? 'Refused' : 'Referee'}</span>
				{outcome.tag}
			</div>
		{/if}
		{#if embargo}
			<Embargo view={embargo} {seatIds} {seatName} crowdCount={pub.crowd.count} ticker={pub.call.ticker} />
		{/if}
		{#if pub.call.public_facts.length && size !== 'sm'}
			<div class="known">
				<span class="lab">What everyone already knows</span>
				<ul>
					{#each pub.call.public_facts as f (f)}<li>{f}</li>{/each}
				</ul>
			</div>
		{/if}
		{#if state.next}
			<div class="next">
				<span class="lab">Next</span>
				<span class="nt">{askerName(state.next.asker)}: “{state.next.question}”</span>
				<span class="dots" aria-label="being answered"><i></i><i></i><i></i></span>
			</div>
		{/if}
	{:else if state.mode === 'pending'}
		<div class="q">
			{@render who(state.pending.asker, state.pending.paid ?? pendingSlot?.paid ?? null, state.pending.slot ?? pendingSlot?.no ?? null)}
			<p class="qt big">“{state.pending.question}”</p>
		</div>
		{#if state.pending.attempt === 2}
			<div class="block">
				<span class="vt">Referee</span>
				<div>
					<b>The first answer was held back.</b>
					The referee stops an answer that says something untrue or gives the secret away, and one it cannot rule on. The executive tries once more; if that fails too, it must refuse.
				</div>
			</div>
		{/if}
		<div class="thinking">
			<span class="dots big" aria-hidden="true"><i></i><i></i><i></i></span>
			<span>{state.pending.step === 'referee' ? 'The referee is checking the answer' : `The chief executive is answering${state.pending.attempt === 2 ? ', more carefully' : ''}`}</span>
		</div>
		{@render context()}
	{:else if state.mode === 'waiting'}
		<div class="idle">
			<p><b>{pub.slot ? `Slot ${pub.slot.no} of ${pub.slot.of} is taking sealed bids.` : 'Between questions.'}</b></p>
			{#if pub.slot}
				<div class="env" aria-label="{pub.slot.bidders} sealed bids">
					{#each { length: Math.min(pub.slot.bidders, 10) } as _, i (i)}
						<svg viewBox="0 0 24 24" width="34" height="34" fill="none" stroke="currentColor" stroke-width="1.6" aria-hidden="true"><rect x="3" y="6" width="18" height="13" rx="2" /><path d="m3.5 7 8.5 6.5L20.5 7" /></svg>
					{/each}
					<span class="num">{pub.slot.bidders === 0 ? 'no bids yet' : `${pub.slot.bidders} sealed`} · closes in {countdownText(slotLeftMs ?? pub.slot.closes_in_ms)}</span>
				</div>
			{/if}
			<p>The highest bid buys the next question; nobody sees the amounts until it closes. Its answer reaches the winner and the crowd at once, and the other seats only after the embargo.</p>
		</div>
		{@render context()}
	{:else if state.mode === 'reveal' && truth}
		<div class="truth">
			<Reveal revealed={turned} width="100%" height="11.5rem" label="The truth">
				{#snippet back()}
					<div class="back">
						<svg viewBox="0 0 24 24" width="34" height="34" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><rect x="5" y="10" width="14" height="10" rx="2" /><path d="M8 10V7a4 4 0 0 1 8 0v3" /></svg>
						<span class="mono">{sealText(pub.call.commit, 16)}</span>
					</div>
				{/snippet}
				<div class="face" style:--tone={toneColor(truth.tone)}>
					<span class="kind">{kindWords(truth.kind)}</span>
					<p class="hidden">{truth.hidden}</p>
					<div class="settles num">
						{pub.call.ticker} settles at <b>{price(truth.v)}</b>
						<span class="gap">{pct(gap)} from the last price {price(lastPrice)}</span>
					</div>
				</div>
			</Reveal>
		</div>
		<div class={['settle', { held: holding }]}>
			<span class="lab">{holding ? 'Positions settle at the true value…' : 'Positions settled at the true value'}</span>
			<ul>
				{#each settle.slice(0, 6) as r (r.seat_id)}
					<li>
						<SeatAvatar seatId={r.seat_id} size={20} />
						<span class="sn">{seatName(r.seat_id)}</span>
						<span class={['pos', r.position > 0 ? 'long' : 'short']}>{r.position > 0 ? 'long' : 'short'} {Math.abs(r.position)}</span>
						<span class={['g', 'num', r.gain >= 0 ? 'up' : 'down']}>{holding ? '' : signedCredits(r.gain)}</span>
					</li>
				{:else}
					<li class="none">Every seat was flat.</li>
				{/each}
			</ul>
			{#if !holding && (best || worst)}
				<div class="bw">
					{#if best}<span class="best">Best of the call <b>{seatName(best.seat_id)}</b> <span class="num">{signedCredits(best.delta)}</span></span>{/if}
					{#if worst}<span class="worst">Worst <b>{seatName(worst.seat_id)}</b> <span class="num">{signedCredits(worst.delta)}</span></span>{/if}
				</div>
			{/if}
		</div>
	{/if}
</section>

<style>
	.podium {
		position: relative;
		display: flex;
		flex-direction: column;
		gap: 0.6rem;
		min-height: 0;
		min-width: 0;
		padding: 0.7rem 0.9rem 0.8rem;
		border-radius: var(--radius);
		background:
			radial-gradient(90% 60% at 50% 0%, color-mix(in srgb, var(--accent-game, #c95fb3) 14%, transparent), transparent 70%),
			var(--stage-panel);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	.exec {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		font-size: 0.7rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--accent-game, #c95fb3);
		min-width: 0;
	}
	.exec span:not(.no) {
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}
	.exec .no {
		margin-left: auto;
		font-family: var(--display);
		font-size: 0.85rem;
		letter-spacing: 0.02em;
		color: var(--text-2);
	}
	.lab {
		font-size: 0.62rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.mono {
		font-family: var(--mono);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}

	/* The briefing */
	.brief {
		display: flex;
		flex-direction: column;
		gap: 0.75rem;
		min-height: 0;
	}
	.co {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		min-width: 0;
	}
	.tk {
		font-family: var(--mono);
		font-weight: 800;
		font-size: 1rem;
		padding: 0.1rem 0.5rem;
		border-radius: 5px;
		background: var(--accent-game, #c95fb3);
		color: #1a0716;
	}
	h2 {
		margin: 0;
		font-family: var(--display);
		font-size: 2.3rem;
		font-weight: 900;
		line-height: 1.05;
		overflow-wrap: anywhere;
	}
	.profile {
		margin: 0;
		font-size: 1.15rem;
		line-height: 1.4;
		color: var(--text);
	}
	.facts ul {
		margin: 0.3rem 0 0;
		padding-left: 1.1rem;
		display: grid;
		gap: 0.25rem;
		font-size: 1rem;
		color: var(--text-2);
	}
	.sealbox {
		display: flex;
		gap: 0.7rem;
		align-items: flex-start;
		padding: 0.6rem 0.75rem;
		border-radius: var(--radius);
		background: color-mix(in srgb, var(--accent-game, #c95fb3) 10%, transparent);
		border: 1px dashed color-mix(in srgb, var(--accent-game, #c95fb3) 50%, transparent);
		color: var(--accent-game, #c95fb3);
	}
	.sealbox div {
		display: grid;
		gap: 0.15rem;
		font-size: 0.86rem;
		color: var(--text-2);
	}
	.sealbox b {
		color: var(--text);
		font-size: 1rem;
	}
	.opens {
		margin-top: auto;
		font-size: 0.95rem;
		color: var(--text-2);
	}
	.opens b {
		font-family: var(--display);
		font-size: 1.3rem;
		color: var(--text);
	}

	/* The question */
	.q {
		display: grid;
		gap: 0.3rem;
		padding-bottom: 0.55rem;
		border-bottom: 1px solid var(--stage-line);
	}
	.who {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		min-width: 0;
	}
	.glyph {
		display: grid;
		place-items: center;
		width: 30px;
		height: 30px;
		border-radius: 7px;
		background: color-mix(in srgb, var(--text) 12%, transparent);
		color: var(--text-2);
		flex: none;
	}
	.glyph.spectator {
		background: color-mix(in srgb, var(--accent-game, #c95fb3) 30%, transparent);
		color: var(--text);
	}
	.asker {
		font-weight: 800;
		font-size: 1rem;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		min-width: 0;
	}
	.paid {
		margin-left: auto;
		flex: none;
		font-size: 0.82rem;
		color: var(--text-2);
		white-space: nowrap;
	}
	.paid b {
		color: var(--gold);
		font-size: 1rem;
	}
	.qt {
		margin: 0;
		font-size: 1.02rem;
		line-height: 1.35;
		color: var(--text-2);
		display: -webkit-box;
		-webkit-line-clamp: 3;
		line-clamp: 3;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
	.qt.big {
		font-size: 1.3rem;
		color: var(--text);
		-webkit-line-clamp: 5;
		line-clamp: 5;
	}

	/* The answer */
	.a {
		margin: 0;
		font-family: var(--display);
		font-weight: 750;
		line-height: 1.28;
		letter-spacing: -0.005em;
		color: var(--text);
		min-height: 0;
		overflow-wrap: anywhere;
	}
	.a.xl {
		font-size: 2.05rem;
	}
	.a.lg {
		font-size: 1.7rem;
	}
	.a.md {
		font-size: 1.42rem;
	}
	.a.sm {
		font-size: 1.22rem;
	}
	.a::before {
		content: '“';
		margin-right: 0.05em;
		color: var(--accent-game, #c95fb3);
	}
	.a.refusal {
		color: color-mix(in srgb, var(--down) 70%, var(--text));
		font-style: italic;
	}
	.w {
		opacity: 0.1;
		transition: opacity 0.35s ease-out;
	}
	.w.on {
		opacity: 1;
	}
	.verdict,
	.block {
		display: flex;
		align-items: flex-start;
		gap: 0.55rem;
		padding: 0.4rem 0.6rem;
		border-radius: var(--radius-sm);
		font-size: 0.85rem;
		color: var(--text);
	}
	.verdict.warn {
		background: var(--warn-bg);
		border-left: 3px solid var(--warn);
	}
	.verdict.bad,
	.block {
		background: var(--bad-bg);
		border-left: 3px solid var(--bad);
	}
	.vt {
		flex: none;
		font-size: 0.64rem;
		font-weight: 900;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		padding: 0.12rem 0.4rem;
		border-radius: 4px;
		background: var(--bad);
		color: #1d0504;
	}
	.verdict.warn .vt {
		background: var(--warn);
		color: #241a00;
	}
	.block div {
		display: grid;
		gap: 0.1rem;
		color: var(--text-2);
	}
	.block b {
		color: var(--text);
	}
	/* Fills the space a short answer leaves; it is clipped before it can push anything out. */
	.known {
		margin-top: auto;
		min-height: 0;
		overflow: hidden;
		flex: 0 1 auto;
		padding-top: 0.6rem;
		border-top: 1px solid var(--line);
	}
	.known ul {
		margin: 0.3rem 0 0;
		padding-left: 1.1rem;
		display: grid;
		gap: 0.2rem;
		font-size: 0.86rem;
		color: var(--text-3);
	}
	.known + .next {
		margin-top: 0.5rem;
	}
	.next {
		margin-top: auto;
		display: flex;
		align-items: center;
		gap: 0.5rem;
		font-size: 0.82rem;
		color: var(--text-2);
		min-width: 0;
	}
	.nt {
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		min-width: 0;
	}
	.thinking {
		display: flex;
		align-items: center;
		gap: 0.7rem;
		font-family: var(--display);
		font-size: 1.3rem;
		font-weight: 700;
		color: var(--text-2);
		padding: 0.6rem 0;
	}
	.dots {
		display: inline-flex;
		gap: 3px;
		flex: none;
	}
	.dots i {
		width: 5px;
		height: 5px;
		border-radius: 50%;
		background: var(--accent-game, #c95fb3);
		animation: blink 1.2s infinite;
	}
	.dots.big i {
		width: 9px;
		height: 9px;
	}
	.dots i:nth-child(2) {
		animation-delay: 0.2s;
	}
	.dots i:nth-child(3) {
		animation-delay: 0.4s;
	}
	@keyframes blink {
		0%,
		80%,
		100% {
			opacity: 0.25;
		}
		40% {
			opacity: 1;
		}
	}
	.idle {
		display: grid;
		gap: 0.6rem;
		align-content: start;
		padding-top: 1.2rem;
		color: var(--text-2);
		font-size: 1rem;
		line-height: 1.45;
	}
	.idle p {
		margin: 0;
	}
	.env {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.3rem;
		color: var(--gold, #f0c040);
	}
	.env span {
		margin-left: 0.4rem;
		font-weight: 800;
		color: var(--text);
	}
	.lastq {
		margin-top: 1rem;
		min-height: 0;
		overflow: hidden;
	}
	.lastq p {
		margin: 0.3rem 0 0;
		font-size: 1.05rem;
		color: var(--text-2);
		display: -webkit-box;
		-webkit-line-clamp: 4;
		line-clamp: 4;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
	.idle b {
		font-family: var(--display);
		font-size: 1.5rem;
		color: var(--text);
	}

	/* The reveal */
	.truth {
		flex: none;
	}
	.truth :global(.face) {
		font-family: var(--font);
		font-size: 1rem;
		font-weight: 400;
		place-items: stretch;
	}
	.back {
		display: grid;
		gap: 0.4rem;
		place-items: center;
		color: var(--text-2);
		font-size: 0.85rem;
	}
	.face {
		display: flex;
		flex-direction: column;
		gap: 0.35rem;
		padding: 0.8rem 1rem;
		width: 100%;
		height: 100%;
		box-sizing: border-box;
		border-radius: 10px;
		border-top: 5px solid var(--tone);
		background: color-mix(in srgb, var(--tone) 9%, var(--surface));
	}
	.kind {
		font-size: 0.78rem;
		font-weight: 900;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--tone);
	}
	.hidden {
		margin: 0;
		font-family: var(--display);
		font-size: 1.32rem;
		font-weight: 800;
		line-height: 1.25;
		color: var(--text);
		overflow: hidden;
	}
	.settles {
		margin-top: auto;
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.2rem 0.7rem;
		font-size: 0.9rem;
		color: var(--text-2);
	}
	.settles b {
		font-family: var(--display);
		font-size: 1.5rem;
		color: var(--tone);
	}
	.gap {
		font-weight: 750;
		color: var(--text);
	}
	.settle {
		display: flex;
		flex-direction: column;
		gap: 0.35rem;
		min-height: 0;
	}
	.settle ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.3rem 0.8rem;
	}
	.settle li {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		font-size: 0.85rem;
		min-width: 0;
	}
	.settle li.none {
		color: var(--text-3);
	}
	.sn {
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		min-width: 0;
		flex: 1;
	}
	.pos {
		flex: none;
		font-size: 0.72rem;
		font-weight: 800;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.pos.long {
		color: var(--up);
	}
	.pos.short {
		color: var(--down);
	}
	.g {
		flex: none;
		min-width: 4.2rem;
		text-align: right;
		font-weight: 850;
	}
	.g.up {
		color: var(--up);
	}
	.g.down {
		color: var(--down);
	}
	.bw {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem 1.2rem;
		margin-top: 0.2rem;
		padding-top: 0.45rem;
		border-top: 1px solid var(--stage-line);
		font-size: 0.88rem;
		color: var(--text-2);
		animation: rise 0.5s ease-out;
	}
	.bw b {
		color: var(--text);
	}
	.best .num {
		color: var(--up);
		font-weight: 850;
	}
	.worst .num {
		color: var(--down);
		font-weight: 850;
	}
	@keyframes rise {
		from {
			opacity: 0;
			transform: translateY(6px);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.w {
			transition: none;
		}
		.dots i {
			animation: none;
			opacity: 0.7;
		}
		.bw {
			animation: none;
		}
	}
	@container ec (max-width: 620px) {
		h2 {
			font-size: 1.7rem;
		}
		.a.xl {
			font-size: 1.55rem;
		}
		.a.lg {
			font-size: 1.35rem;
		}
		.a.md,
		.a.sm {
			font-size: 1.15rem;
		}
		.settle ul {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
