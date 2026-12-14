<script lang="ts">
	// A seat's entry: the house text every model reads first, then the prompt box with a counter of
	// bytes (an emoji is four), red past the cap, and the prompt as the models will see it, line by
	// line. Or a house team. The prompt is public the moment it is posted.
	import { describeFailure } from '../../api/client.ts';
	import { byteBudget } from '../../bytes.ts';
	import HouseText from '../../components/HouseText.svelte';
	import Icon from '../../components/Icon.svelte';
	import { ago, shortHash } from '../../format.ts';
	import EntryCheck from '../generic/EntryCheck.svelte';
	import { draftChanged, initialDraft } from '../generic/entry-form.ts';
	import type { EntryProps } from '../types.ts';
	import { numbered } from './view.ts';

	let { game, entry, open, author, save }: EntryProps = $props();

	const uid = $props.id();
	const spec = $derived(game.entry);
	// svelte-ignore state_referenced_locally
	let text = $state(game.entry ? initialDraft(game.entry, entry).text : '');
	let busy = $state<string | null>(null);
	let error = $state<string | null>(null);
	let saved = $state(false);
	// svelte-ignore state_referenced_locally
	let houseId = $state(entry?.house_id ?? '');

	const cap = $derived(spec?.text?.max_bytes ?? null);
	const budget = $derived(cap != null ? byteBudget(text, cap) : null);
	const changed = $derived(spec ? draftChanged(spec, { text, options: {} }, entry) : false);
	const bad = $derived(!text.trim() || (budget?.over ?? false));
	const lines = $derived(text.trim() ? numbered(text.replace(/\r\n?/g, '\n')) : []);

	async function run(label: string, task: () => Promise<void>) {
		busy = label;
		error = null;
		saved = false;
		try {
			await task();
			if (label === 'save') saved = true;
		} catch (e) {
			error = describeFailure(e);
		} finally {
			busy = null;
		}
	}

	function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!spec || bad) return;
		run('save', () => save({ kind: 'module', text, options: {} }));
	}
</script>

{#if !spec?.text}
	<p class="muted">There is no entry to write.</p>
{:else}
	<div class="entry stack">
		{#if entry}
			<div class="current">
				<div class="spread">
					<strong>{entry.house_id ? `House team: ${game.house.find((h) => h.id === entry.house_id)?.label ?? entry.house_id}` : entry.summary}</strong>
					<EntryCheck check={entry.check} />
				</div>
				<div class="tiny muted">saved {ago(entry.submitted_at)} · SHA-256 <code title={entry.digest}>{shortHash(entry.digest, 12)}</code>{#if entry.locked}{' '}· <span class="tag">locked</span>{/if}</div>
			</div>
		{/if}
		{#if !open}<p class="small muted">Entries are closed right now.</p>{/if}

		{#if spec.text.house_text}<HouseText text={spec.text.house_text} />{/if}

		<form class="grid" onsubmit={submit} aria-label={author === 'organizer' ? 'Entry for this seat' : 'Your entry'}>
			<div class="field">
				<label for="{uid}-text">{spec.text.label}</label>
				<textarea
					id="{uid}-text"
					bind:value={text}
					rows="14"
					placeholder={spec.text.placeholder}
					disabled={!open}
					dir="auto"
					spellcheck="false"
					aria-invalid={budget?.over ? 'true' : undefined}
					aria-describedby="{uid}-count {uid}-help"
					oninput={() => (saved = false)}
				></textarea>
				<div class="foot">
					<span id="{uid}-help" class="help">{spec.text.help}</span>
					<span id="{uid}-count" class={['count', { over: budget?.over, near: budget?.near }]} aria-live="polite">
						{budget?.used.toLocaleString('en-US')} / {cap?.toLocaleString('en-US')} bytes{#if budget?.over}{' · '}{(budget.used - budget.cap).toLocaleString('en-US')} over{/if}
					</span>
				</div>
				<div class="row">
					<button type="submit" class="primary" disabled={!open || busy != null || !changed || bad}>
						{busy === 'save' ? 'Posting…' : entry && !entry.house_id ? 'Post the new version' : 'Post the prompt'}
					</button>
					{#if saved}<span class="small" style="color: var(--good)" role="status"><Icon name="check" size={14} /> Posted. Everyone can read it now.</span>{/if}
				</div>
			</div>

			<aside class="preview">
				<h4>What the models read after the house text</h4>
				{#if lines.length}
					<ol class="lines">
						{#each lines as l (l.no)}<li><span class="no">{l.no}</span><span class="t" dir="auto">{l.text || ' '}</span></li>{/each}
					</ol>
				{:else}
					<p class="small muted">Your prompt, line by line, shows here.</p>
				{/if}
			</aside>
		</form>

		{#if game.house.length}
			<section class="box">
				<h4 id="{uid}-house">Or seat a house team</h4>
				<div class="houses" role="radiogroup" aria-labelledby="{uid}-house">
					{#each game.house as h (h.id)}
						<label class={['house', { on: houseId === h.id }]}>
							<input type="radio" name="{uid}-house" value={h.id} bind:group={houseId} disabled={!open || busy != null} />
							<b>{h.label}</b>
							<span class="tiny muted">{h.description}</span>
						</label>
					{/each}
				</div>
				<button type="button" class="small" disabled={!open || busy != null || !houseId || houseId === entry?.house_id} onclick={() => run('house', () => save({ kind: 'house', house_id: houseId }))}>Use this house team</button>
			</section>
		{/if}
		{#if error}<div class="notice bad" role="alert">{error}</div>{/if}
	</div>
{/if}

<style>
	.current {
		display: grid;
		gap: 0.3rem;
		padding: 0.6rem 0.75rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.grid {
		display: grid;
		grid-template-columns: minmax(0, 1.2fr) minmax(0, 1fr);
		gap: 1.2rem;
		align-items: start;
	}
	@media (max-width: 760px) {
		.grid {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	.field {
		display: grid;
		gap: 0.4rem;
	}
	textarea {
		width: 100%;
		box-sizing: border-box;
		font: inherit;
		line-height: 1.45;
		resize: vertical;
	}
	textarea[aria-invalid='true'] {
		border-color: var(--bad);
		box-shadow: 0 0 0 1px var(--bad);
	}
	.foot {
		display: flex;
		justify-content: space-between;
		gap: 1rem;
		align-items: baseline;
		flex-wrap: wrap;
	}
	.help {
		font-size: 0.8rem;
		color: var(--text-2);
		flex: 1 1 14rem;
	}
	.count {
		font-size: 0.9rem;
		font-weight: 700;
		font-variant-numeric: tabular-nums;
		color: var(--text-2);
		white-space: nowrap;
	}
	.count.near {
		color: var(--warn);
	}
	.count.over {
		color: var(--bad);
		font-weight: 850;
	}
	.preview,
	.box {
		padding: 0.75rem 0.9rem;
		border-radius: var(--radius);
		border: 1px solid var(--border);
		background: var(--surface-2);
		min-width: 0;
	}
	h4 {
		margin: 0 0 0.45rem;
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.lines {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.15rem;
		font-size: 0.92rem;
		line-height: 1.35;
	}
	.lines li {
		display: grid;
		grid-template-columns: 1.6em minmax(0, 1fr);
		gap: 0.45em;
		align-items: baseline;
	}
	.no {
		text-align: right;
		font-size: 0.75em;
		font-weight: 800;
		color: var(--text-3);
		font-variant-numeric: tabular-nums;
	}
	.t {
		min-width: 0;
		overflow-wrap: anywhere;
		unicode-bidi: plaintext;
		white-space: pre-wrap;
	}
	.house {
		position: relative;
		display: grid;
		gap: 0.3rem;
		padding: 0.55rem 0.7rem;
		border-radius: var(--radius);
		border: 1px solid var(--border);
		background: var(--surface);
		cursor: pointer;
	}
	.house input {
		position: absolute;
		opacity: 0;
		pointer-events: none;
	}
	.house.on {
		border-color: #4fb3a0;
		box-shadow: 0 0 0 1px #4fb3a0;
		background: color-mix(in srgb, #4fb3a0 12%, var(--surface));
	}
	.house:has(input:focus-visible) {
		outline: 2px solid var(--focus);
		outline-offset: 1px;
	}
	.houses {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(12rem, 1fr));
		gap: 0.4rem;
		margin-bottom: 0.5rem;
	}
</style>
