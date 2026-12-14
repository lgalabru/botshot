<script lang="ts">
	// The maker: one model file, its size against the cap, its digest and what the check said (a
	// failure by name, in plain words), or one of the built-in makers instead.
	import { describeFailure } from '../../api/client.ts';
	import Icon from '../../components/Icon.svelte';
	import { ago, shortHash } from '../../format.ts';
	import { checkFile } from '../generic/entry-form.ts';
	import type { EntryProps } from '../types.ts';
	import { failWord, kib, readSettings, slotView } from './view.ts';

	let { match, game, entry, open, author, save, upload, remove }: EntryProps = $props();

	const uid = $props.id();
	const spec = $derived(game.entry);
	const slot = $derived(spec?.files[0] ?? null);
	const settings = $derived(readSettings(match.settings));
	const view = $derived(slotView(spec, entry, settings));
	let busy = $state<string | null>(null);
	let error = $state<string | null>(null);
	// svelte-ignore state_referenced_locally
	let houseId = $state(entry?.house_id ?? '');
	const house = $derived(entry?.house_id ? (game.house.find((h) => h.id === entry.house_id) ?? null) : null);
	const who = $derived(author === 'organizer' ? 'this seat' : 'your team');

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
		const file = input.files?.[0];
		input.value = '';
		if (!file || !slot) return;
		const refusal = checkFile(slot, file);
		if (refusal) {
			error = refusal;
			return;
		}
		run('upload', () => upload(slot.slot, file));
	}
</script>

{#if !spec || !slot}
	<p class="muted">This game takes no entry.</p>
{:else}
	<div class="entry">
		<section class={['slot', view.state]} aria-labelledby="{uid}-slot">
			<div class="lh">
				<h4 id="{uid}-slot">{slot.label}</h4>
				<span class="tiny muted">ONNX, layout maker/1 · at most {kib(view.cap)} ({view.cap.toLocaleString('en-US')} bytes)</span>
			</div>
			<p class="small muted">{slot.help} The model sees 32 numbers about the market and its own book every step and answers with four: how far out to quote each side and how much. Digests are public at once; the files are published with the result.</p>

			{#if view.state === 'house' && house}
				<div class="file">
					<span class="badge ok"><Icon name="check" size={16} /></span>
					<span class="what">
						<b>Built-in: {house.label}</b>
						<span class="small muted">{house.description}</span>
					</span>
				</div>
			{:else if view.file}
				<div class="file">
					<span class={['badge', view.state === 'passed' ? 'ok' : view.state === 'failed' ? 'bad' : 'wait']}>
						{#if view.state === 'passed'}<Icon name="check" size={16} />{:else if view.state === 'failed'}✕{:else}…{/if}
					</span>
					<span class="what">
						<b class="fn" title={view.file.filename}>{view.file.filename || 'model file'}</b>
						<span class="meter" aria-hidden="true"><i class={{ over: view.file.bytes > view.cap }} style:width="{Math.min(100, (view.file.bytes / view.cap) * 100)}%"></i></span>
						<span class="tiny muted num">{kib(view.file.bytes)} · {view.file.bytes.toLocaleString('en-US')} of {view.cap.toLocaleString('en-US')} bytes · SHA-256 <code title={view.file.digest}>{shortHash(view.file.digest, 12)}</code></span>
						{#if view.state === 'passed'}
							<span class="small ok">Passed{view.message ? ` · ${view.message}` : ''}</span>
						{:else if view.state === 'failed'}
							<span class="problem"><b>{failWord(view.code)}.</b> {view.message}</span>
						{:else}
							<span class="small muted">Checking: loading it and running 300 calls…</span>
						{/if}
					</span>
				</div>
			{:else if view.state === 'failed'}
				<p class="problem"><b>{failWord(view.code)}.</b> {view.message}</p>
			{:else}
				<p class="empty small">No model yet: {who} needs one to play.</p>
			{/if}

			<div class="row">
				<label class={['button', 'primary', 'small', { disabled: !open || busy != null }]}>
					<Icon name="upload" size={14} />
					{busy === 'upload' ? 'Uploading and checking…' : view.file ? 'Replace the model' : 'Upload a model'}
					<input class="visually-hidden" type="file" accept={slot.accept || undefined} disabled={!open || busy != null} onchange={(e) => pick(e.currentTarget)} />
				</label>
				{#if view.file}
					<button class="small danger" disabled={!open || busy != null} onclick={() => run('remove', () => remove(slot.slot))}>
						<Icon name="trash" size={14} /> Remove
					</button>
				{/if}
				{#if !open}<span class="small muted">Entries are closed right now.</span>{/if}
			</div>
		</section>

		{#if game.house.length}
			<section class="house" aria-labelledby="{uid}-house">
				<h4 id="{uid}-house">Or play a built-in maker</h4>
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
		{#if entry}
			<p class="tiny muted">
				Saved {ago(entry.submitted_at)} · entry digest <code title={entry.digest}>{shortHash(entry.digest, 12)}</code>{#if entry.locked} · <span class="tag">locked</span>{/if}
			</p>
		{/if}
	</div>
{/if}

<style>
	.entry {
		display: grid;
		gap: 1rem;
	}
	.slot {
		display: grid;
		gap: 0.6rem;
		padding: 0.9rem 1rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		border-left: 4px solid var(--border-strong);
	}
	.slot.passed,
	.slot.house {
		border-left-color: var(--good);
	}
	.slot.failed {
		border-left-color: var(--bad);
	}
	.lh {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.6rem;
		flex-wrap: wrap;
	}
	h4 {
		margin: 0;
	}
	p {
		margin: 0;
	}
	.file {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		gap: 0.8rem;
		align-items: start;
		padding: 0.7rem;
		border-radius: var(--radius-sm);
		background: var(--surface);
		border: 1px solid var(--border);
	}
	.badge {
		display: grid;
		place-items: center;
		width: 2rem;
		height: 2rem;
		border-radius: 50%;
		font-weight: 900;
	}
	.badge.ok {
		background: var(--good-bg);
		color: var(--good);
	}
	.badge.bad {
		background: var(--bad-bg);
		color: var(--bad);
	}
	.badge.wait {
		background: var(--surface-3);
		color: var(--text-2);
	}
	.what {
		display: grid;
		gap: 0.3rem;
		min-width: 0;
	}
	.fn {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.meter {
		position: relative;
		height: 8px;
		border-radius: 4px;
		background: var(--surface-3);
		overflow: hidden;
	}
	.meter i {
		position: absolute;
		inset: 0 auto 0 0;
		border-radius: 4px;
		background: var(--good);
	}
	.meter i.over {
		background: var(--bad);
	}
	.ok {
		color: var(--good);
	}
	.problem {
		padding: 0.45rem 0.6rem;
		border-radius: var(--radius-sm);
		background: var(--bad-bg);
		font-size: 0.88rem;
		overflow-wrap: anywhere;
	}
	.problem b {
		color: var(--bad);
	}
	.empty {
		color: var(--text-2);
	}
	.row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem;
	}
	.house {
		display: grid;
		gap: 0.5rem;
	}
	.house select {
		flex: 1 1 18rem;
		min-width: 0;
	}
	label.disabled {
		opacity: 0.5;
		pointer-events: none;
	}
</style>
