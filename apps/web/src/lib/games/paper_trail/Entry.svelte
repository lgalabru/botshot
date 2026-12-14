<script lang="ts">
	// The reader: one file slot with its cap, the file's size against it, its digest and what the
	// check said, in plain words. Then the built-in readers, which a team or the organizer can
	// play instead.
	import { describeFailure } from '../../api/client.ts';
	import Icon from '../../components/Icon.svelte';
	import { ago, shortHash } from '../../format.ts';
	import { checkFile } from '../generic/entry-form.ts';
	import type { EntryProps } from '../types.ts';
	import { CHECK_WORDS, checkWords, kib, readerFile } from './view.ts';

	let { match, game, entry, open, save, upload, remove }: EntryProps = $props();

	const uid = $props.id();
	const spec = $derived(game.entry);
	const slot = $derived(spec?.files.find((f) => f.slot === 'reader') ?? spec?.files[0] ?? null);
	const file = $derived(entry && !entry.house_id ? readerFile(entry) : null);
	const cap = $derived(slot?.max_bytes ?? 0);
	const status = $derived(!entry ? 'empty' : entry.check.status);
	const cw = $derived(checkWords(entry?.check.detail));
	let busy = $state<string | null>(null);
	let error = $state<string | null>(null);
	// svelte-ignore state_referenced_locally
	let houseId = $state(entry?.house_id ?? '');

	async function run(label: string, task: () => Promise<void>) {
		busy = label;
		error = null;
		try {
			await task();
		} catch (e) {
			error = describeFailure(e);
		} finally {
			busy = null;
		}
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

{#if !spec || !slot}
	<p class="muted">This game takes no entry.</p>
{:else}
	<div class="entry">
		<p class="small muted">{slot.help} The digest is recorded before the first round; the file is published with the result.</p>

		<section class={["slot", status]} aria-labelledby="{uid}-h">
			<div class="lh">
				<h4 id="{uid}-h">{slot.label}</h4>
				<span class="tiny muted num">at most {kib(cap)} · {cap.toLocaleString('en-US')} bytes</span>
			</div>
			{#if entry?.house_id}
				<p class="what"><b>Built-in: {game.house.find((h) => h.id === entry.house_id)?.label ?? entry.house_id}</b> <span class="small muted">Upload a file to enter your own reader.</span></p>
			{:else if file}
				<div class="file">
					<span class="fn" title={file.filename}>{file.filename || 'reader'}</span>
					<span class="meter" aria-hidden="true"><i style:width="{Math.max(1, Math.min(100, (file.bytes / cap) * 100))}%"></i></span>
					<span class="num sz">{kib(file.bytes)} <small class="muted">of {kib(cap)}</small></span>
				</div>
				<p class="tiny muted num">{file.bytes.toLocaleString('en-US')} bytes · SHA-256 <code title={file.digest}>{shortHash(file.digest, 16)}</code>{#if entry}&nbsp;· saved {ago(entry.submitted_at)}{/if}{#if entry?.locked}&nbsp;· <span class="tag">locked</span>{/if}</p>
			{:else}
				<p class="what muted">No reader yet. Upload an ONNX file.</p>
			{/if}

			{#if entry}
				<div class={["check", status]} role="status">
					{#if status === 'passed'}
						<Icon name="check" size={16} /> <span><b>Passed.</b> {entry.check.detail?.replace(/^\d+ bytes · /, '') ?? ''}</span>
					{:else if status === 'failed'}
						<span class="x">✕</span> <span><b>{CHECK_WORDS[cw.name] ?? 'Failed'}.</b> {cw.text}</span>
					{:else}
						<span class="muted">Checking: loading it and making 300 test calls…</span>
					{/if}
				</div>
			{/if}

			<div class="btns">
				<label class={['button', 'small', { disabled: !open || busy != null }]}>
					<Icon name="upload" size={14} />
					{busy === 'file' ? 'Uploading…' : file ? 'Replace' : 'Upload'}
					<input class="visually-hidden" type="file" accept={slot.accept || undefined} disabled={!open || busy != null} onchange={(e) => pick(e.currentTarget)} />
				</label>
				{#if file}
					<button class="small danger" disabled={!open || busy != null} onclick={() => run('rm', () => remove(slot.slot))}><Icon name="trash" size={14} /> Remove</button>
				{/if}
			</div>
		</section>

		{#if !open}<p class="small muted">Entries are closed right now.</p>{/if}

		{#if game.house.length}
			<section class="house" aria-labelledby="{uid}-house">
				<h4 id="{uid}-house">Or play a built-in reader</h4>
				<ul>
					{#each game.house as h (h.id)}<li><b>{h.label}</b> <span class="small muted">{h.description}</span></li>{/each}
				</ul>
				<div class="row">
					<select bind:value={houseId} disabled={!open || busy != null} aria-labelledby="{uid}-house">
						<option value="">Choose one…</option>
						{#each game.house as h (h.id)}<option value={h.id}>{h.label}</option>{/each}
					</select>
					<button class="small" disabled={!open || busy != null || !houseId || houseId === entry?.house_id} onclick={() => run('house', () => save({ kind: 'house', house_id: houseId }))}>Use it</button>
				</div>
			</section>
		{/if}

		{#if error}<div class="notice bad" role="alert">{error}</div>{/if}
		<p class="tiny muted">{match.name}</p>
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
	h4 {
		margin: 0;
	}
	.slot {
		display: grid;
		gap: 0.55rem;
		padding: 0.8rem 0.9rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
	}
	.slot.passed {
		border-color: color-mix(in srgb, var(--good) 50%, var(--border));
	}
	.slot.failed {
		border-color: var(--bad);
	}
	.lh {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.6rem;
		flex-wrap: wrap;
	}
	.what,
	.slot > p {
		margin: 0;
	}
	.file {
		display: grid;
		grid-template-columns: minmax(0, 14rem) minmax(4rem, 1fr) auto;
		gap: 0.7rem;
		align-items: center;
	}
	.fn {
		font-weight: 700;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.meter {
		height: 0.6rem;
		border-radius: 99px;
		background: var(--surface-3);
		overflow: hidden;
	}
	.meter i {
		display: block;
		height: 100%;
		background: var(--accent);
	}
	.failed .meter i {
		background: var(--bad);
	}
	.sz {
		font-weight: 800;
	}
	.check {
		display: flex;
		gap: 0.45rem;
		align-items: baseline;
		padding: 0.45rem 0.6rem;
		border-radius: var(--radius-sm);
		font-size: 0.9rem;
		overflow-wrap: anywhere;
	}
	.check.passed {
		background: var(--good-bg);
		color: var(--good);
	}
	.check.passed span {
		color: var(--text);
	}
	.check.failed {
		background: var(--bad-bg);
	}
	.check.failed .x,
	.check.failed b {
		color: var(--bad);
	}
	.btns,
	.row {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
		align-items: center;
	}
	.house {
		display: grid;
		gap: 0.45rem;
	}
	.house ul {
		margin: 0;
		padding-left: 1.1rem;
		display: grid;
		gap: 0.2rem;
	}
	.tag {
		padding: 0 0.3rem;
		border-radius: 0.25rem;
		background: var(--surface-3);
	}
</style>
