<script lang="ts">
	// A team's console: the prompt editor with a byte counter that turns red past the cap, the
	// window's countdown and the posts left, a live diff of the draft against what is playing,
	// the game's refusals in plain words, and each copy's last raw answer and memo.
	import { onMount } from 'svelte';
	import { byteBudget } from '../../bytes.ts';
	import { loadCatalog } from '../../catalog.ts';
	import type { GameAction, Json } from '../../api/types.ts';
	import Countdown from '../../show/Countdown.svelte';
	import DiffLines from './DiffLines.svelte';
	import HouseText from '../../components/HouseText.svelte';
	import { sendAs } from './send.ts';
	import type { FpPublic, SeatMine, SeatView } from './types.ts';
	import { bytesText, diffCounts, lineDiff, pct, postProblem } from './view.ts';

	let {
		mine,
		seat,
		pub,
		matchId,
		act,
		enabled,
		since,
		rate,
		ticking
	}: {
		mine: SeatMine;
		seat: SeatView | null;
		pub: FpPublic;
		matchId: string;
		act: (action: GameAction) => Promise<Json>;
		enabled: boolean;
		since: number;
		rate: number;
		ticking: boolean;
	} = $props();

	const uid = $props.id();
	let cap = $state<number | null>(null);
	let houseText = $state<string | null>(null);
	onMount(() => {
		loadCatalog().then(
			(c) => {
				const t = c.games.find((g) => g.id === 'fine_print_shared')?.entry?.text;
				cap = t?.max_bytes ?? null;
				houseText = t?.house_text ?? null;
			},
			() => {}
		);
	});

	const base = $derived(mine.next_text ?? mine.text ?? '');
	// svelte-ignore state_referenced_locally
	let draft = $state(mine.next_text ?? mine.text ?? '');
	let touched = $state(false);
	// Until the team types, the draft follows what the seat holds (a post from another tab).
	$effect(() => {
		const b = base;
		if (!touched) draft = b;
	});
	let busy = $state(false);
	let note = $state<{ text: string; tone: 'good' | 'bad' } | null>(null);

	const budget = $derived(cap != null ? byteBudget(draft, cap) : null);
	const problem = $derived(postProblem(pub, mine, draft, cap));
	const preview = $derived(mine.text != null && draft !== mine.text ? lineDiff(mine.text, draft) : null);
	const counts = $derived(preview ? diffCounts(preview) : null);
	const inWindow = $derived(pub.clock.phase === 'window');
	const leftMs = $derived(pub.clock.ends_in_ms != null ? Math.max(0, pub.clock.ends_in_ms - since) : null);

	async function post() {
		if (problem) return;
		busy = true;
		note = null;
		const r = await sendAs(matchId, 'seat', { type: 'post_prompt', text: draft }, act);
		busy = false;
		if (r.ok) {
			const res = r.result as { version?: number; bytes?: number; plays_from_heat?: number } | null;
			note = { text: `Posted v${res?.version ?? '?'} (${res?.bytes ?? 0} bytes). It plays from heat ${res?.plays_from_heat ?? '?'}; everyone can read it now.`, tone: 'good' };
			touched = false;
		} else note = { text: r.message, tone: 'bad' };
	}
</script>

<section class="console" aria-labelledby="{uid}-h">
	<header>
		<h3 id="{uid}-h">Your prompt{#if seat}{' · '}{seat.name}{/if}</h3>
		<div class="state">
			{#if inWindow && leftMs != null}
				<Countdown ms={leftMs} label="left" running={ticking} {rate} size={54} urgentBelow={15_000} />
				<span class="posts num"><b>{mine.posts_left}</b> {mine.posts_left === 1 ? 'post' : 'posts'} left</span>
			{:else}
				<span class="closed">{pub.clock.phase === 'over' ? 'The match is over.' : 'Rewrites open in the next window. You can draft now.'}</span>
			{/if}
		</div>
	</header>

	{#if houseText}<HouseText text={houseText} />{/if}

	<div class="grid">
		<div class="editor">
			<label for="{uid}-text">Draft <span class="muted small">· every model reads the house text, then this</span></label>
			<textarea
				id="{uid}-text"
				bind:value={draft}
				rows="12"
				spellcheck="false"
				dir="auto"
				aria-invalid={budget?.over ? 'true' : undefined}
				aria-describedby="{uid}-count"
				oninput={() => {
					touched = true;
					note = null;
				}}
			></textarea>
			<div class="foot">
				<span id="{uid}-count" class={['count', 'num', { over: budget?.over, near: budget?.near }]} aria-live="polite">
					{#if budget}{budget.used.toLocaleString('en-US')} / {budget.cap.toLocaleString('en-US')} bytes{#if budget.over}{' · '}{(budget.used - budget.cap).toLocaleString('en-US')} over{/if}{:else}…{/if}
				</span>
				<span class="row">
					{#if touched}<button type="button" class="small" onclick={() => ((draft = base), (touched = false), (note = null))}>Undo changes</button>{/if}
					<button type="button" class="primary" disabled={!enabled || busy || problem != null} title={problem ?? ''} onclick={post}>{busy ? 'Posting…' : 'Post rewrite'}</button>
				</span>
			</div>
			<p class={['why', note?.tone ?? (problem ? 'muted' : '')]} role={note?.tone === 'bad' ? 'alert' : 'status'}>
				{note?.text ?? (enabled ? (problem ?? 'Ready to post. It is public the moment it posts.') : 'Posting works while the match is running.')}
			</p>
		</div>
		<div class="preview">
			<h4>Against what is playing{#if counts}<span class="counts num"> · <span class="minus">−{counts.removed}</span> <span class="plus">+{counts.added}</span></span>{/if}</h4>
			<div class="diffbox">
				{#if preview}
					<DiffLines rows={preview} />
				{:else if mine.text == null}
					<p class="muted small">This seat plays the crowd's lines.</p>
				{:else}
					<p class="muted small">No changes yet. Edit the draft to see old against new.</p>
				{/if}
			</div>
			{#if mine.next_text != null}<p class="small muted">A newer version is posted and plays from the next heat; the preview compares with the one playing now.</p>{/if}
		</div>
	</div>

	<div class="copies">
		<h4>Your copies</h4>
		<ol>
			{#each mine.copies as c (c.k)}
				{@const live = seat?.copies.find((x) => x.k === c.k)}
				<li>
					<div class="ch">
						<b>Copy {c.k}</b>
						{#if live}<span class="num">{pct(live.ret)} · pos {Math.round(live.pos * 100)}%{#if live.target != null} → {Math.round(live.target * 100)}%{/if}{#if live.quote}{' · '}quoting{/if}</span>{/if}
						{#if c.last}<span class={['st', c.last.status]}>{c.last.status} · turn {c.last.turn}</span>{/if}
					</div>
					{#if c.last}
						<div class="raw"><span class="k">Raw answer</span><pre dir="auto">{c.last.raw || '(empty)'}</pre></div>
						<div class="memo"><span class="k">Memo</span> <span dir="auto">{c.last.memo || '—'}</span></div>
					{:else}
						<p class="muted small">No answer yet this heat.</p>
					{/if}
				</li>
			{:else}
				<li class="muted small">Your copies' answers show here while a heat runs.</li>
			{/each}
		</ol>
	</div>
	{#if seat}<p class="tiny muted">Playing v{seat.prompt.version} · {bytesText(seat.prompt.bytes)}{#if seat.next}{' · '}v{seat.next.version} posted for the next heat{/if}</p>{/if}
</section>

<style>
	.console {
		display: grid;
		gap: 0.8rem;
		container: fpconsole / inline-size;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 1rem;
		flex-wrap: wrap;
	}
	h3 {
		margin: 0;
		font-size: 1.1rem;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.state {
		display: flex;
		align-items: center;
		gap: 0.7rem;
	}
	.posts b {
		font-size: 1.3rem;
	}
	.closed {
		color: var(--text-2);
		font-size: 0.9rem;
	}
	.grid {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: 1rem;
	}
	@container fpconsole (max-width: 760px) {
		.grid {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	.editor {
		display: grid;
		gap: 0.35rem;
		align-content: start;
	}
	textarea {
		width: 100%;
		box-sizing: border-box;
		font: inherit;
		font-size: 0.95rem;
		line-height: 1.4;
		resize: vertical;
		min-height: 14rem;
	}
	.foot {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 0.6rem;
		flex-wrap: wrap;
	}
	.row {
		display: flex;
		gap: 0.4rem;
	}
	.count {
		font-size: 0.88rem;
		font-weight: 700;
		color: var(--text-2);
	}
	.count.near {
		color: var(--warn);
	}
	.count.over {
		color: var(--bad);
		font-weight: 850;
	}
	textarea[aria-invalid='true'] {
		border-color: var(--bad);
		box-shadow: 0 0 0 1px var(--bad);
	}
	.why {
		margin: 0;
		font-size: 0.88rem;
	}
	.why.bad {
		color: var(--bad);
	}
	.why.good {
		color: var(--good);
	}
	h4 {
		margin: 0 0 0.35rem;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.counts {
		letter-spacing: 0;
	}
	.minus {
		color: var(--down);
	}
	.plus {
		color: var(--up);
	}
	.diffbox {
		padding: 0.5rem 0.6rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		background: var(--stage-bg);
		font-size: 0.92rem;
		line-height: 1.35;
		max-height: 22rem;
		overflow: auto;
		--fp-window: #b48cff;
	}
	.copies ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 18rem), 1fr));
		gap: 0.6rem;
	}
	.copies li {
		display: grid;
		gap: 0.35rem;
		padding: 0.55rem 0.65rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		min-width: 0;
	}
	.ch {
		display: flex;
		gap: 0.5rem;
		align-items: baseline;
		flex-wrap: wrap;
		font-size: 0.88rem;
	}
	.st {
		font-size: 0.7rem;
		font-weight: 800;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		padding: 0 0.3rem;
		border-radius: 3px;
		background: var(--surface-3);
	}
	.st.ok {
		color: var(--good);
	}
	.st.invalid,
	.st.failed,
	.st.busted {
		color: var(--bad);
	}
	.st.late,
	.st.voided {
		color: var(--warn);
	}
	.k {
		font-size: 0.66rem;
		font-weight: 850;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	pre {
		margin: 0.15rem 0 0;
		padding: 0.35rem 0.45rem;
		max-height: 8rem;
		overflow: auto;
		font-size: 0.76rem;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		background: var(--stage-bg);
		border-radius: 4px;
	}
	.memo {
		font-size: 0.85rem;
		overflow-wrap: anywhere;
	}
	.muted {
		color: var(--text-3);
	}
	.small {
		font-size: 0.85rem;
	}
	.tiny {
		font-size: 0.75rem;
		margin: 0;
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
</style>
