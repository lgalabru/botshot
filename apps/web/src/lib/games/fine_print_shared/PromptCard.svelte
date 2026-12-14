<script lang="ts">
	// One prompt, full text with numbered lines, as large as its box allows: the text shrinks to
	// fit rather than scroll, so a 1,024-byte prompt and a one-liner both read from the back of a
	// room. A copy names its original. While a rewrite is fresh, or on demand, the card shows old
	// against new: struck lines in red, added in green, a changed pair word by word.
	// Prompts are strangers' text: drawn as plain text only, wrapped inside the box whatever its
	// script or length.
	import { prefersReducedMotion } from 'svelte/motion';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import DiffLines from './DiffLines.svelte';
	import { fit } from './fit.ts';
	import type { SeatView } from './types.ts';
	import { bytesText, byWords, diffCounts, DIFF_HOLD_MS, lineDiff, numbered, type PromptCard } from './view.ts';

	let {
		card,
		seat,
		seatName,
		toggleDiff = null,
		unpin = null,
		live = true,
		fitMax = 28
	}: {
		card: PromptCard;
		seat: SeatView | null;
		seatName: (id: string | null) => string;
		/** Shows or hides this card's diff on demand; null where there are no controls. */
		toggleDiff?: (() => void) | null;
		unpin?: (() => void) | null;
		/** False once the match is over: nothing looks live. */
		live?: boolean;
		/** The largest text size, in pixels: smaller on a phone, where the box grows instead. */
		fitMax?: number;
	} = $props();

	const v = $derived(card.version);
	const text = $derived(v?.text ?? null);
	const rows = $derived(card.diffFrom && text != null && card.diffFrom.text != null ? lineDiff(card.diffFrom.text, text) : null);
	const counts = $derived(rows ? diffCounts(rows) : null);
	const lines = $derived(text != null ? numbered(text) : []);
	const playing = $derived(seat != null && v != null && seat.prompt.version === v.version);
	const bytes = $derived(v && seat && seat.prompt.version === v.version ? seat.prompt.bytes : text != null ? new TextEncoder().encode(text).length : (seat?.prompt.bytes ?? 0));
	const whyWord: Record<PromptCard['why'], string> = { leader: 'Leader', latest: 'Latest post', pinned: 'Pinned', second: 'Second' };
	const fresh = $derived(card.diffLeftMs > 0);

</script>

<article class={['card', { diff: rows != null, fresh, still: prefersReducedMotion.current }]} style:--c={seatColor(card.seat_id)} aria-label={`${seatName(card.seat_id)}’s prompt`}>
	<header>
		<SeatAvatar seatId={card.seat_id} size={30} out={seat?.status === 'out'} />
		<div class="title">
			<div class="line1">
				<span class={['why', card.why]}>{whyWord[card.why]}</span>
				{#if card.copyOf}<span class="copytag">Copy</span>{/if}
				{#if v}
					<span class="ver num">v{v.version} · {bytesText(bytes)}</span>
					<span class="state">{playing ? (live ? 'playing' : 'played last') : 'plays next heat'} · {byWords(v.by)}</span>
				{/if}
				{#if toggleDiff || unpin}
					<span class="tools">
						{#if toggleDiff}<button type="button" class="tool" onclick={toggleDiff} aria-pressed={rows != null}>{rows != null && !fresh ? 'Hide changes' : 'Changes'}</button>{/if}
						{#if unpin}<button type="button" class="tool" onclick={unpin} aria-label="Unpin">Unpin</button>{/if}
					</span>
				{/if}
			</div>
			<h3 dir="auto">{seatName(card.seat_id)}</h3>
		</div>
	</header>

	{#if card.copyOf}
		<p class="copyof">Copy of <b>{seatName(card.copyOf)}</b>’s prompt, word for word</p>
	{/if}
	{#if rows && counts && card.diffFrom}
		<div class="diffhead">
			<span class="label">Rewrite v{card.diffFrom.version} → v{v?.version}</span>
			<span class="counts num">{#if counts.removed}<span class="minus">−{counts.removed} struck</span>{/if}{#if counts.removed && counts.added}{' '}{/if}{#if counts.added}<span class="plus">+{counts.added} added</span>{/if}{#if !counts.removed && !counts.added}<span>no line changed</span>{/if}</span>
			{#if fresh}<span class="hold" style:--ms="{card.diffLeftMs}ms" style:--from={card.diffLeftMs / DIFF_HOLD_MS}></span>{/if}
		</div>
	{:else if v?.note && v.version > 1}
		<p class="note" dir="auto">“{v.note}”</p>
	{/if}

	<div class="box">
		<div class="inner" use:fit={{ max: fitMax, min: rows ? 8 : 10, key: [text, rows, card.copyOf, card.diffFrom?.version] }}>
			{#if text == null}
				<p class="withheld">{v?.copy_of ? 'This prompt is a copy of the crowd’s lines as they stood; its text is not repeated here.' : 'No text yet.'}</p>
			{:else if rows}
				<DiffLines {rows} clampDel />
			{:else}
				<ol class="lines">
					{#each lines as l (l.no)}
						<li><span class="no num">{l.no}</span><span class="t" dir="auto">{l.text || ' '}</span></li>
					{/each}
				</ol>
			{/if}
		</div>
	</div>
</article>

<style>
	.card {
		/* Header, then any of the copy line, the diff head or the note, then the text taking the rest. */
		display: flex;
		flex-direction: column;
		min-height: 0;
		min-width: 0;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		border-top: 3px solid var(--c);
		overflow: hidden;
	}
	.card.fresh {
		border-color: color-mix(in srgb, var(--fp-window) 55%, var(--stage-line));
		border-top-color: var(--fp-window);
		box-shadow: 0 0 0 1px color-mix(in srgb, var(--fp-window) 35%, transparent), 0 12px 40px rgba(0, 0, 0, 0.4);
	}
	header {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		align-items: center;
		gap: 0.55rem;
		padding: 0.5rem 0.7rem 0.45rem;
		background: color-mix(in srgb, var(--c) 9%, transparent);
	}
	.title {
		min-width: 0;
		display: grid;
		gap: 0.1rem;
	}
	.line1 {
		display: flex;
		flex-wrap: wrap;
		gap: 0.1rem 0.45rem;
		align-items: baseline;
		min-width: 0;
	}
	.why,
	.copytag {
		font-size: 0.62rem;
		font-weight: 900;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		padding: 0.05rem 0.35rem;
		border-radius: 3px;
		background: color-mix(in srgb, var(--text) 10%, transparent);
		color: var(--text-2);
	}
	.why.leader {
		background: color-mix(in srgb, var(--gold) 22%, transparent);
		color: var(--gold);
	}
	.why.latest {
		background: color-mix(in srgb, var(--fp-window) 22%, transparent);
		color: var(--fp-window);
	}
	.why.pinned {
		background: color-mix(in srgb, var(--fp) 22%, transparent);
		color: var(--fp);
	}
	.copytag {
		background: color-mix(in srgb, var(--warn) 22%, transparent);
		color: var(--warn);
	}
	h3 {
		margin: 0;
		font-family: var(--display);
		font-size: 1.2rem;
		font-weight: 850;
		line-height: 1.1;
		min-width: 0;
		overflow: hidden;
		overflow-wrap: break-word;
		display: -webkit-box;
		-webkit-box-orient: vertical;
		-webkit-line-clamp: 2;
		line-clamp: 2;
	}
	.ver {
		font-weight: 850;
		font-size: 0.85rem;
		white-space: nowrap;
	}
	.state {
		font-size: 0.72rem;
		color: var(--text-2);
		white-space: nowrap;
	}
	.tools {
		display: flex;
		gap: 0.3rem;
		margin-left: auto;
	}
	.tool {
		font-size: 0.72rem;
		padding: 0.2rem 0.45rem;
	}
	.copyof {
		margin: 0;
		padding: 0.3rem 0.75rem;
		font-size: 0.85rem;
		color: var(--warn);
		background: color-mix(in srgb, var(--warn) 9%, transparent);
		border-bottom: 1px solid color-mix(in srgb, var(--warn) 25%, transparent);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.copyof + .box,
	.copyof + .note,
	.copyof + .diffhead {
		border-top: none;
	}
	.note {
		margin: 0;
		padding: 0.3rem 0.75rem;
		font-size: 0.82rem;
		font-style: italic;
		color: var(--text-2);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		border-bottom: 1px solid var(--stage-line);
	}
	.diffhead {
		position: relative;
		display: flex;
		align-items: baseline;
		gap: 0.7rem;
		padding: 0.35rem 0.75rem 0.4rem;
		background: color-mix(in srgb, var(--fp-window) 12%, transparent);
		border-bottom: 1px solid color-mix(in srgb, var(--fp-window) 30%, transparent);
		flex-wrap: wrap;
		row-gap: 0.1rem;
	}
	.label {
		font-size: 0.72rem;
		font-weight: 900;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--fp-window);
	}
	.counts {
		font-weight: 800;
		font-size: 0.85rem;
	}
	.minus {
		color: var(--down);
	}
	.plus {
		color: var(--up);
	}
	/* How long the fresh diff holds the screen: a bar that drains. */
	.hold {
		position: absolute;
		left: 0;
		bottom: 0;
		height: 2px;
		width: 100%;
		background: var(--fp-window);
		transform-origin: left;
		animation: drain var(--ms) linear forwards;
	}
	.still .hold {
		animation: none;
		transform: scaleX(var(--from));
	}
	@keyframes drain {
		from {
			transform: scaleX(var(--from));
		}
		to {
			transform: scaleX(0);
		}
	}
	.card > :not(.box) {
		flex: none;
	}
	/* Fills what the card has; where the card's height is its content's (a phone), the text's own. */
	.box {
		flex: 1 1 auto;
		min-height: 0;
		overflow: hidden;
		padding: 0.5rem 0.75rem 0.6rem 0.4rem;
	}
	.inner {
		line-height: 1.32;
	}
	.lines {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.18em;
	}
	.lines li {
		display: grid;
		grid-template-columns: 1.7em minmax(0, 1fr);
		gap: 0.45em;
		align-items: baseline;
	}
	.no {
		text-align: right;
		font-size: 0.72em;
		font-weight: 800;
		color: var(--text-3);
	}
	.t {
		min-width: 0;
		overflow-wrap: anywhere;
		word-break: break-word;
		unicode-bidi: plaintext;
		white-space: pre-wrap;
	}
	.withheld {
		margin: 0;
		font-size: 0.8em;
		color: var(--text-2);
		font-style: italic;
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	.box:global([data-cut]) {
		mask-image: linear-gradient(to bottom, #000 calc(100% - 2.2rem), transparent);
	}
	@media (prefers-reduced-motion: reduce) {
		:global([data-fit]),
		:global([data-fit] *) {
			transition: none !important;
		}
	}
</style>
