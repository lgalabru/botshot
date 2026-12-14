<script lang="ts">
	// Before the lock a kitchen gives a one-line menu note for the commentators and, if it wants, a
	// model trained ahead: that file is its first upload, tasted from the first tasting like any
	// other. An empty entry is fine: the real cooking is the uploads during training.
	import { describeFailure } from '../../api/client.ts';
	import Icon from '../../components/Icon.svelte';
	import { ago, shortHash } from '../../format.ts';
	import EntryCheck from '../generic/EntryCheck.svelte';
	import { checkFile } from '../generic/entry-form.ts';
	import type { EntryProps } from '../types.ts';
	import { kib, readSettings } from './view.ts';

	let { match, game, entry, open, author, save, upload, remove }: EntryProps = $props();

	const uid = $props.id();
	const spec = $derived(game.entry);
	const s = $derived(readSettings(match.settings));
	const slot = $derived(spec?.files[0] ?? null);
	const file = $derived(slot ? (entry?.files.find((f) => f.slot === slot.slot) ?? null) : null);
	// svelte-ignore state_referenced_locally
	let note = $state(entry?.text ?? '');
	let busy = $state<string | null>(null);
	let error = $state<string | null>(null);
	let saved = $state(false);
	const max = $derived(spec?.text?.max_bytes ?? 160);
	const bytes = $derived(new TextEncoder().encode(note).length);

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
		if (bytes > max) return;
		run('save', () => save({ kind: 'module', text: note.trim() }));
	}

	function pick(input: HTMLInputElement) {
		const f = input.files?.[0];
		input.value = '';
		if (!f || !slot) return;
		const refusal = checkFile(slot, f);
		if (refusal) {
			error = refusal;
			return;
		}
		run('file', () => upload(slot.slot, f));
	}
</script>

{#if !spec}
	<p class="muted">This game takes no entry.</p>
{:else}
	<div class="entry">
		{#if entry}
			<div class="current">
				<div class="spread">
					<strong>{entry.house_id ? `House kitchen: ${game.house.find((h) => h.id === entry.house_id)?.label ?? entry.house_id}` : entry.summary}</strong>
					<EntryCheck check={entry.check} />
				</div>
				<div class="tiny muted">saved {ago(entry.submitted_at)} · SHA-256 <code title={entry.digest}>{shortHash(entry.digest, 12)}</code>{#if entry.locked} · <span class="tag">locked</span>{/if}</div>
			</div>
		{/if}
		{#if !open}<p class="small muted">Entries are closed right now. During training, upload models from your seat's page.</p>{/if}

		<p class="small">
			Nobody has seen the market yet: it is revealed when the match starts. You train during the match and upload models from your seat's page while training runs, up to {s.max_uploads} of them, one every {s.upload_gap_ms / 1000} s,
			each at most {kib(s.max_model_bytes)}. All an entry needs is a name; the rest is optional.
		</p>

		<form class="note" onsubmit={submit}>
			<label for="{uid}-note"><b>{spec.text?.label ?? 'Menu note'}</b> <span class="tiny muted">{spec.text?.help ?? ''}</span></label>
			<div class="row">
				<input id="{uid}-note" type="text" bind:value={note} placeholder={spec.text?.placeholder ?? ''} disabled={!open || busy != null} />
				<button type="submit" class="primary" disabled={!open || busy != null || bytes > max || note.trim() === (entry?.text ?? '')}>{busy === 'save' ? 'Saving…' : 'Save'}</button>
			</div>
			<span class={['tiny', bytes > max ? 'bad' : 'muted']}>{bytes} of {max} bytes{bytes > max ? ': too long' : ''}</span>
			{#if saved}<span class="small ok" role="status"><Icon name="check" size={14} /> Saved.</span>{/if}
		</form>

		{#if slot}
			<section class="file">
				<h4>A model trained ahead <span class="tiny muted">optional</span></h4>
				<p class="small muted">
					It counts as your upload #0 and is tasted from the first tasting. Its size and shape are public at once; the file itself at the end. Above the {kib(s.max_model_bytes)} cap it will fail the check.
				</p>
				<div class="row">
					{#if file}
						<span class="fn">{file.filename}</span>
						<span class="tiny muted num">{kib(file.bytes)} · <code title={file.digest}>{shortHash(file.digest, 12)}</code></span>
					{:else}
						<span class="muted">No file</span>
					{/if}
					<label class={['button', 'small', { disabled: !open || busy != null }]}>
						<Icon name="upload" size={14} />
						{busy === 'file' ? 'Uploading…' : file ? 'Replace' : 'Upload'}
						<input class="visually-hidden" type="file" accept={slot.accept || undefined} disabled={!open || busy != null} onchange={(e) => pick(e.currentTarget)} />
					</label>
					{#if file}
						<button class="small danger" disabled={!open || busy != null} onclick={() => run('rm', () => remove(slot.slot))} aria-label="Remove the file">
							<Icon name="trash" size={14} />
						</button>
					{/if}
				</div>
			</section>
		{/if}

		{#if game.house.length && author === 'organizer'}
			<p class="tiny muted">House kitchens are seated from the console.</p>
		{/if}
		{#if error}<div class="notice bad" role="alert">{error}</div>{/if}
	</div>
{/if}

<style>
	.entry {
		display: grid;
		gap: 1rem;
	}
	.entry > p {
		margin: 0;
	}
	.current {
		padding: 0.7rem 0.9rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
	}
	.note,
	.file {
		display: grid;
		gap: 0.45rem;
	}
	.file p {
		margin: 0;
	}
	h4 {
		margin: 0;
	}
	.row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem;
	}
	.row input[type='text'] {
		flex: 1;
		min-width: 12rem;
	}
	.fn {
		font-weight: 700;
		overflow-wrap: anywhere;
	}
	.bad {
		color: var(--bad);
	}
	.ok {
		color: var(--good);
	}
</style>
