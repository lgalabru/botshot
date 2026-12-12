<script lang="ts">
	// The entry form any module game gets, built from its `EntrySpec` (docs/platform.md,
	// section 3): text with a live byte counter, options through the settings form, file slots
	// with upload, replace and remove, a built-in entry when the game offers them, and the check.
	import type { SettingValue } from '../../api/types.ts';
	import { describeFailure } from '../../api/client.ts';
	import { byteBudget } from '../../bytes.ts';
	import Icon from '../../components/Icon.svelte';
	import SettingsForm from '../../components/SettingsForm.svelte';
	import { bytes, shortHash, ago } from '../../format.ts';
	import type { EntryProps } from '../types.ts';
	import EntryCheck from './EntryCheck.svelte';
	import { checkDraft, checkFile, draftChanged, initialDraft } from './entry-form.ts';

	let { match, game, entry, open, author, save, upload, remove }: EntryProps = $props();

	const uid = $props.id();
	const spec = $derived(game.entry);
	// The form starts from the entry in force and is then the writer's own draft.
	// svelte-ignore state_referenced_locally
	let text = $state(initialDraft(game.entry!, entry).text);
	// svelte-ignore state_referenced_locally
	let options = $state<Record<string, SettingValue>>(initialDraft(game.entry!, entry).options);
	let busy = $state<string | null>(null);
	let error = $state<string | null>(null);
	let saved = $state(false);
	// svelte-ignore state_referenced_locally
	let houseId = $state(entry?.house_id ?? '');

	const draft = $derived({ text, options });
	const problems = $derived(spec ? checkDraft(spec, draft, entry) : null);
	const changed = $derived(spec ? draftChanged(spec, draft, entry) : false);
	const budget = $derived(spec?.text ? byteBudget(text, spec.text.max_bytes) : null);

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
		if (!spec || (problems && (problems.text || Object.keys(problems.options).length))) return;
		run('save', () => save({ kind: 'module', ...(spec.text ? { text } : {}), options }));
	}

	function pick(slot: (typeof spec & object)['files'][number], input: HTMLInputElement) {
		const file = input.files?.[0];
		input.value = '';
		if (!file) return;
		const refusal = checkFile(slot, file);
		if (refusal) {
			error = refusal;
			return;
		}
		run(`file:${slot.slot}`, () => upload(slot.slot, file));
	}
</script>

{#if !spec}
	<p class="muted">Seats bring nothing to {game.name}: there is no entry to write.</p>
{:else}
	<div class="entry stack">
		{#if entry}
			<div class="current">
				<div class="spread">
					<strong>{entry.house_id ? `Built-in: ${game.house.find((h) => h.id === entry.house_id)?.label ?? entry.house_id}` : entry.summary}</strong>
					<EntryCheck check={entry.check} />
				</div>
				<div class="tiny muted">
					{match.stage_label} {entry.stage + 1} · saved {ago(entry.submitted_at)} · SHA-256 <code title={entry.digest}>{shortHash(entry.digest, 12)}</code>
					{#if entry.locked}· <span class="tag">locked</span>{/if}
				</div>
			</div>
		{/if}

		{#if !open}
			<p class="small muted">Entries are closed right now.{#if spec.rewrite_between_stages}{' '}They open again between stages.{/if}</p>
		{/if}

		<form class="stack" onsubmit={submit} aria-labelledby="{uid}-h">
			<h3 id="{uid}-h" class="visually-hidden">{author === 'organizer' ? 'Entry for this seat' : 'Your entry'}</h3>
			{#if spec.text}
				<div class="field">
					<label for="{uid}-text">{spec.text.label}</label>
					<textarea
						id="{uid}-text"
						bind:value={text}
						rows="5"
						placeholder={spec.text.placeholder}
						disabled={!open}
						aria-invalid={budget?.over ? 'true' : undefined}
						aria-describedby="{uid}-count {uid}-help"
						oninput={() => (saved = false)}
					></textarea>
					<div class="foot">
						<span class="help" id="{uid}-help">{spec.text.help}</span>
						<span id="{uid}-count" class={['count', { over: budget?.over, near: budget?.near }]} aria-live="polite">
							{budget?.used.toLocaleString('en-US')} / {spec.text.max_bytes.toLocaleString('en-US')} bytes
						</span>
					</div>
					{#if problems?.text}<span class="problem" role="alert">{problems.text}</span>{/if}
				</div>
			{/if}

			{#if spec.options.length}
				<SettingsForm fields={spec.options} bind:values={options} disabled={!open} />
			{/if}

			{#if spec.text || spec.options.length}
				<div class="row">
					<button type="submit" class="primary" disabled={!open || busy != null || !changed || (problems?.text != null) || Object.keys(problems?.options ?? {}).length > 0}>
						{busy === 'save' ? 'Saving…' : entry && !entry.house_id ? 'Save changes' : 'Submit entry'}
					</button>
					{#if saved}<span class="small" style="color: var(--good)" role="status"><Icon name="check" size={14} /> Saved. The game is checking it.</span>{/if}
					{#if !spec.public}<span class="tiny muted">Others see your entry when the match ends.</span>{:else}<span class="tiny muted">Entries are public the moment they are posted.</span>{/if}
				</div>
			{/if}
		</form>

		{#if spec.files.length}
			<section class="files" aria-labelledby="{uid}-files">
				<h4 id="{uid}-files">Files</h4>
				<ul>
					{#each spec.files as slot (slot.slot)}
						{@const held = entry?.files.find((f) => f.slot === slot.slot)}
						<li>
							<div class="slot">
								<strong>{slot.label}</strong>{#if slot.required}{' '}<span class="tag">required</span>{/if}
								<div class="tiny muted">{slot.help} Up to {bytes(slot.max_bytes)}{slot.accept ? ` · ${slot.accept}` : ''}.</div>
								{#if held}
									<div class="small held"><Icon name="check" size={13} /> {held.filename || 'hidden'} <span class="muted num">{bytes(held.bytes)} · {shortHash(held.digest, 10)}</span></div>
								{:else if problems?.files[slot.slot]}
									<div class="tiny problem">{problems.files[slot.slot]}</div>
								{/if}
							</div>
							<div class="row">
								<label class={['button', 'small', { disabled: !open || busy != null }]}>
									<Icon name="upload" size={14} />
									{busy === `file:${slot.slot}` ? 'Uploading…' : held ? 'Replace' : 'Upload'}
									<input class="visually-hidden" type="file" accept={slot.accept || undefined} disabled={!open || busy != null} onchange={(e) => pick(slot, e.currentTarget)} />
								</label>
								{#if held}
									<button class="small danger" disabled={!open || busy != null} onclick={() => run(`rm:${slot.slot}`, () => remove(slot.slot))}>
										<Icon name="trash" size={14} /> Remove
									</button>
								{/if}
							</div>
						</li>
					{/each}
				</ul>
			</section>
		{/if}

		{#if game.house.length}
			<section class="house" aria-labelledby="{uid}-house">
				<h4 id="{uid}-house">Or play a built-in entry</h4>
				<div class="row">
					<select bind:value={houseId} disabled={!open || busy != null} aria-labelledby="{uid}-house">
						<option value="">Choose one…</option>
						{#each game.house as h (h.id)}<option value={h.id}>{h.label}: {h.description}</option>{/each}
					</select>
					<button class="small" disabled={!open || busy != null || !houseId || houseId === entry?.house_id} onclick={() => run('house', () => save({ kind: 'house', house_id: houseId }))}>Use it</button>
				</div>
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
	}
	.foot {
		display: flex;
		justify-content: space-between;
		gap: 1rem;
		align-items: baseline;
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
	.count.over {
		color: var(--bad);
		font-weight: 700;
	}
	h4 {
		margin-bottom: 0.4rem;
	}
	.files ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.5rem;
	}
	.files li {
		display: flex;
		justify-content: space-between;
		gap: 1rem;
		align-items: center;
		flex-wrap: wrap;
		padding: 0.55rem 0.7rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
	}
	.slot {
		display: grid;
		gap: 0.15rem;
		min-width: 0;
	}
	.held {
		color: var(--good);
	}
	.problem {
		color: var(--bad);
	}
	label.button {
		cursor: pointer;
	}
	label.button:focus-within {
		outline: 2px solid var(--focus);
		outline-offset: 2px;
	}
	label.disabled {
		opacity: 0.55;
		cursor: not-allowed;
	}
	.house select {
		max-width: 28rem;
	}
</style>
