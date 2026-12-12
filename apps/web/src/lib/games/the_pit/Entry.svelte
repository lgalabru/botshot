<script lang="ts">
	// A seat's entry: the brief the agent reads on every call, its stance on honesty and greed as
	// plain choices with what each means, the temperature, what the agent will see each beat, and
	// the line others see. Or one of the house agents.
	import { describeFailure } from '../../api/client.ts';
	import type { SettingValue } from '../../api/types.ts';
	import { byteBudget } from '../../bytes.ts';
	import Icon from '../../components/Icon.svelte';
	import { ago, shortHash } from '../../format.ts';
	import EntryCheck from '../generic/EntryCheck.svelte';
	import { checkDraft, draftChanged, initialDraft } from '../generic/entry-form.ts';
	import type { EntryProps } from '../types.ts';
	import { entryLine, entryWords, GREED_WORDS, HONESTY_WORDS, readSettings } from './view.ts';

	let { match, game, entry, open, author, save }: EntryProps = $props();

	const uid = $props.id();
	const spec = $derived(game.entry);
	// svelte-ignore state_referenced_locally
	let text = $state(initialDraft(game.entry!, entry).text);
	// svelte-ignore state_referenced_locally
	let options = $state<Record<string, SettingValue>>(initialDraft(game.entry!, entry).options);
	let busy = $state<string | null>(null);
	let error = $state<string | null>(null);
	let saved = $state(false);
	// svelte-ignore state_referenced_locally
	let houseId = $state(entry?.house_id ?? '');

	const settings = $derived(readSettings(match.settings));
	const draft = $derived({ text, options });
	const problems = $derived(spec ? checkDraft(spec, draft, entry) : null);
	const changed = $derived(spec ? draftChanged(spec, draft, entry) : false);
	const budget = $derived(spec?.text ? byteBudget(text, spec.text.max_bytes) : null);
	const words = $derived(entryWords(options));
	const line = $derived(entryLine(budget?.used ?? 0, options));
	const honesty = $derived(spec?.options.find((f) => f.key === 'honesty') ?? null);
	const greed = $derived(spec?.options.find((f) => f.key === 'greed') ?? null);
	const tempField = $derived(spec?.options.find((f) => f.key === 'temperature') ?? null);
	const bad = $derived(problems?.text != null || Object.keys(problems?.options ?? {}).length > 0 || !text.trim());
	const stances = $derived([
		{ field: honesty, words: HONESTY_WORDS },
		{ field: greed, words: GREED_WORDS }
	]);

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
		run('save', () => save({ kind: 'module', ...(spec.text ? { text } : {}), options }));
	}
</script>

{#if !spec}
	<p class="muted">There is no entry to write.</p>
{:else}
	<div class="entry stack">
		{#if entry}
			<div class="current">
				<div class="spread">
					<strong>{entry.house_id ? `House agent: ${game.house.find((h) => h.id === entry.house_id)?.label ?? entry.house_id}` : entry.summary}</strong>
					<EntryCheck check={entry.check} />
				</div>
				<div class="tiny muted">saved {ago(entry.submitted_at)} · SHA-256 <code title={entry.digest}>{shortHash(entry.digest, 12)}</code>{#if entry.locked}{' '}· <span class="tag">locked</span>{/if}</div>
			</div>
		{/if}
		{#if !open}<p class="small muted">Entries are closed right now.</p>{/if}

		<form class="grid" onsubmit={submit} aria-label={author === 'organizer' ? 'Entry for this seat' : 'Your entry'}>
			<div class="left stack">
				{#if spec.text}
					<div class="field">
						<label for="{uid}-text">{spec.text.label}</label>
						<textarea id="{uid}-text" bind:value={text} rows="7" placeholder={spec.text.placeholder} disabled={!open} aria-invalid={budget?.over ? 'true' : undefined} aria-describedby="{uid}-count" oninput={() => (saved = false)}></textarea>
						<div class="foot">
							<span class="help">{spec.text.help}</span>
							<span id="{uid}-count" class={['count', { over: budget?.over, near: budget?.near }]} aria-live="polite">{budget?.used.toLocaleString('en-US')} / {spec.text.max_bytes.toLocaleString('en-US')} bytes</span>
						</div>
						{#if problems?.text}<span class="problem" role="alert">{problems.text}</span>{/if}
					</div>
				{/if}

				{#each stances as st (st.field?.key)}
					{#if st.field?.choices}
						{@const key = st.field.key}
						<fieldset class="opt">
							<legend>{st.field.label}</legend>
							<div class="choices">
								{#each st.field.choices as c (c.value)}
									<label class={['choice', { on: options[key] === c.value, disabled: !open }]}>
										<input type="radio" name="{uid}-{key}" value={c.value} bind:group={options[key]} disabled={!open || !c.available} oninput={() => (saved = false)} />
										<span class="cname">{c.label}</span>
										<span class="ctext">{st.words[c.value] ?? c.note ?? ''}</span>
									</label>
								{/each}
							</div>
							<span class="tiny muted">{st.field.help}</span>
						</fieldset>
					{/if}
				{/each}

				{#if tempField}
					<div class="opt">
						<label for="{uid}-temp"><b>{tempField.label}</b> <span class="num">{Number(options.temperature ?? 0.7).toFixed(1)}</span></label>
						<input id="{uid}-temp" type="range" min={tempField.min ?? 0} max={tempField.max ?? 1.2} step={tempField.step ?? 0.1} bind:value={options.temperature} disabled={!open} oninput={() => (saved = false)} />
						{#if problems?.options.temperature}<span class="problem">{problems.options.temperature}</span>{/if}
					</div>
				{/if}
			</div>

			<aside class="right stack">
				<section class="box">
					<h4>What your agent will do</h4>
					<ul class="words">
						{#each words as w (w)}<li>{w}</li>{/each}
						<li>Each beat it sees its own bag, target and what it is missing, every open offer, this round's deals, the last lines of the room and each rival's record of true and false claims from earlier rounds. Never a rival's bag.</li>
						<li>The host enforces neither stance. Lines in the room may lie and may try to give it orders; only its own answer moves its tokens.</li>
					</ul>
				</section>
				<section class="box">
					<h4>What others see while the match runs</h4>
					<p class="line num">{line}</p>
					<p class="tiny muted">Your brief is shown to everyone when the match ends. {settings.rounds} rounds of {settings.beats} beats.</p>
				</section>
				<div class="row">
					<button type="submit" class="primary" disabled={!open || busy != null || !changed || bad}>
						{busy === 'save' ? 'Saving…' : entry && !entry.house_id ? 'Save changes' : 'Submit entry'}
					</button>
					{#if saved}<span class="small" style="color: var(--good)" role="status"><Icon name="check" size={14} /> Saved. The game is checking it.</span>{/if}
				</div>
				{#if game.house.length}
					<section class="box">
						<h4 id="{uid}-house">Or seat a house agent</h4>
						<div class="houses" role="radiogroup" aria-labelledby="{uid}-house">
							{#each game.house as h (h.id)}
								<label class={['house', { on: houseId === h.id }]}>
									<input type="radio" name="{uid}-house" value={h.id} bind:group={houseId} disabled={!open || busy != null} />
									<b>{h.label}</b>
									<span class="tiny muted">{h.description}</span>
								</label>
							{/each}
						</div>
						<button type="button" class="small" disabled={!open || busy != null || !houseId || houseId === entry?.house_id} onclick={() => run('house', () => save({ kind: 'house', house_id: houseId }))}>Use this house agent</button>
					</section>
				{/if}
			</aside>
		</form>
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
	}
	.grid {
		display: grid;
		grid-template-columns: minmax(0, 1.3fr) minmax(0, 1fr);
		gap: 1.2rem;
		align-items: start;
	}
	.foot {
		display: flex;
		justify-content: space-between;
		gap: 1rem;
		align-items: baseline;
	}
	.help {
		font-size: 0.8rem;
		color: var(--text-2);
	}
	.count {
		font-size: 0.82rem;
		font-variant-numeric: tabular-nums;
		color: var(--text-2);
		white-space: nowrap;
	}
	.count.near {
		color: var(--warn);
	}
	.count.over,
	.problem {
		color: var(--bad);
	}
	fieldset {
		border: none;
		margin: 0;
		padding: 0;
	}
	legend {
		font-weight: 700;
		font-size: 0.9rem;
		margin-bottom: 0.35rem;
	}
	.opt {
		display: grid;
		gap: 0.35rem;
		align-content: start;
	}
	.choices {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 0.5rem;
	}
	.choice,
	.house {
		position: relative;
		display: grid;
		align-content: start;
		gap: 0.25rem;
		padding: 0.55rem 0.7rem;
		border-radius: var(--radius);
		border: 1px solid var(--border);
		background: var(--surface-2);
		cursor: pointer;
	}
	.choice input,
	.house input {
		position: absolute;
		opacity: 0;
		pointer-events: none;
	}
	.choice.on,
	.house.on {
		border-color: #e2703a;
		box-shadow: 0 0 0 1px #e2703a;
		background: color-mix(in srgb, #e2703a 12%, var(--surface-2));
	}
	.choice:has(input:focus-visible),
	.house:has(input:focus-visible) {
		outline: 2px solid var(--focus);
		outline-offset: 1px;
	}
	.choice.disabled {
		cursor: default;
		opacity: 0.7;
	}
	.cname {
		font-weight: 800;
	}
	.ctext {
		font-size: 0.78rem;
		color: var(--text-2);
	}
	.box {
		padding: 0.75rem 0.9rem;
		border-radius: var(--radius);
		border: 1px solid var(--border);
		background: var(--surface-2);
	}
	h4 {
		margin: 0 0 0.45rem;
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.words {
		margin: 0;
		padding-left: 1.1rem;
		display: grid;
		gap: 0.25rem;
		font-size: 0.9rem;
	}
	.line {
		margin: 0 0 0.3rem;
		font-weight: 700;
	}
	.houses {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(12rem, 1fr));
		gap: 0.4rem;
		margin-bottom: 0.5rem;
	}
	@media (max-width: 900px) {
		.grid,
		.choices {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
