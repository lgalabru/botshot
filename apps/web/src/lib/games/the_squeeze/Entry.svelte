<script lang="ts">
	// The ladder: seven file slots, one per ring, each with its cap, the file's size against it,
	// its digest and what the check said; an empty or failing slot says which smaller rung runs in
	// its place. Then the auto-drop rule, and the built-in ladders.
	import type { SettingValue } from '../../api/types.ts';
	import { describeFailure } from '../../api/client.ts';
	import Icon from '../../components/Icon.svelte';
	import SettingsForm from '../../components/SettingsForm.svelte';
	import { ago, shortHash } from '../../format.ts';
	import EntryCheck from '../generic/EntryCheck.svelte';
	import { checkFile, draftChanged, initialDraft } from '../generic/entry-form.ts';
	import type { EntryProps } from '../types.ts';
	import { autoDropWords, kib, slotRows } from './view.ts';

	let { match, game, entry, open, author, save, upload, remove }: EntryProps = $props();

	const uid = $props.id();
	const spec = $derived(game.entry);
	// svelte-ignore state_referenced_locally
	let options = $state<Record<string, SettingValue>>(initialDraft(game.entry!, entry).options);
	let busy = $state<string | null>(null);
	let error = $state<string | null>(null);
	let saved = $state(false);
	// svelte-ignore state_referenced_locally
	let houseId = $state(entry?.house_id ?? '');

	const rows = $derived(spec ? slotRows(spec, entry?.house_id ? null : entry) : []);
	const changed = $derived(spec ? draftChanged(spec, { text: '', options }, entry) : false);
	const total = $derived(rows.reduce((n, r) => n + (r.file?.bytes ?? 0), 0));
	const failing = $derived(rows.filter((r) => r.state === 'failed' || r.state === 'missing').length);
	const words: Record<string, string> = { over_cap: 'Over the cap', not_a_model: 'Not a model', slow: 'Too slow', missing_r7: 'Required' };
	const failWord = (m: string) => words[/^([a-z_0-9]+):/.exec(m)?.[1] ?? ''] ?? 'Failed';
	const failText = (m: string) => m.replace(/^[a-z_0-9]+:\s*/, '');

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
		run('save', () => save({ kind: 'module', options }));
	}

	function pick(slot: NonNullable<typeof spec>['files'][number], input: HTMLInputElement) {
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
	<p class="muted">This game takes no entry.</p>
{:else}
	<div class="entry">
		{#if entry}
			<div class="current">
				<div class="spread">
					<strong>{entry.house_id ? `Built-in: ${game.house.find((h) => h.id === entry.house_id)?.label ?? entry.house_id}` : entry.summary}</strong>
					<!-- Each slot's line of the check is shown on its row below. -->
					<EntryCheck check={entry.house_id ? entry.check : { ...entry.check, detail: null }} />
				</div>
				<div class="tiny muted">
					saved {ago(entry.submitted_at)} · SHA-256 <code title={entry.digest}>{shortHash(entry.digest, 12)}</code>
					{#if entry.locked}· <span class="tag">locked</span>{/if}
				</div>
			</div>
		{/if}

		{#if !open}<p class="small muted">Entries are closed right now.</p>{/if}

		<section class="ladder" aria-labelledby="{uid}-ladder">
			<div class="lh">
				<h4 id="{uid}-ladder">Your ladder</h4>
				<span class="tiny muted">
					{#if entry?.house_id}You are playing a built-in ladder; upload a file to enter your own.{:else}{rows.filter((r) => r.file).length} of 7 files · {kib(total)}{failing ? ` · ${failing} to fix` : ''}{/if}
				</span>
			</div>
			<p class="small muted">One ONNX Trader per ring, each no larger than its ring's cap. Only ring 7's is required: an empty or failing slot runs the next smaller model that passes. Digests are recorded before the first step; the files are published with the result.</p>
			<ol>
				{#each rows as r (r.slot)}
					{@const slot = spec.files.find((f) => f.slot === r.slot)!}
					<li class={r.state}>
						<span class="ring"><b>R{r.ring}</b><small class="num">{kib(r.cap)}</small></span>
						<span class="meter" aria-hidden="true">
							<i style:width="{r.file ? Math.min(100, (r.file.bytes / r.cap) * 100) : 0}%"></i>
						</span>
						<span class="what">
							{#if r.file}
								<span class="fn" title={r.file.filename}>{r.file.filename || 'file'}</span>
								<span class="tiny muted num">{r.file.bytes.toLocaleString('en-US')} bytes of {r.cap.toLocaleString('en-US')} · <code title={r.file.digest}>{shortHash(r.file.digest, 12)}</code></span>
							{:else}
								<span class="fn muted">{r.required ? 'Ring 7 model: required' : 'Empty'}</span>
							{/if}
							{#if r.state === 'failed' || r.state === 'missing'}
								<span class="problem"><b>{failWord(r.message)}.</b> {failText(r.message) || (r.required ? 'Ring 7 runs last and is every other slot’s last fallback.' : '')}</span>
							{:else if r.state === 'ok' && r.message}
								<span class="tiny ok">Passed · {r.message.replace(/^\d+ bytes · /, '')}</span>
							{:else if r.state === 'pending'}
								<span class="tiny muted">Checking…</span>
							{/if}
							{#if (r.state === 'empty' || r.state === 'failed') && !r.required}
								<span class="tiny fb">{r.fallback ? `Ring ${r.ring} runs ring ${r.fallback}'s model.` : `Nothing smaller passes yet: ring ${r.ring} would run dark.`}</span>
							{/if}
						</span>
						<span class="state">{r.state === 'ok' ? '✓' : r.state === 'failed' || r.state === 'missing' ? '✕' : r.state === 'pending' ? '…' : '–'}</span>
						<span class="btns">
							<label class={['button', 'small', { disabled: !open || busy != null }]}>
								<Icon name="upload" size={14} />
								{busy === `file:${r.slot}` ? 'Uploading…' : r.file ? 'Replace' : 'Upload'}
								<input class="visually-hidden" type="file" accept={slot.accept || undefined} disabled={!open || busy != null} onchange={(e) => pick(slot, e.currentTarget)} />
							</label>
							{#if r.file}
								<button class="small danger" disabled={!open || busy != null} onclick={() => run(`rm:${r.slot}`, () => remove(r.slot))} aria-label="Remove ring {r.ring}'s file">
									<Icon name="trash" size={14} />
								</button>
							{/if}
						</span>
					</li>
				{/each}
			</ol>
		</section>

		<form class="opts" onsubmit={submit} aria-labelledby="{uid}-opts">
			<h4 id="{uid}-opts">Dropping early</h4>
			<p class="small muted">{autoDropWords(String(options.auto_drop ?? 'never'), Number(options.auto_drop_margin ?? 300), Number(options.auto_drop_after ?? 0.1))} A {author === 'organizer' ? 'seat' : 'team'} can always press Drop now during a ring.</p>
			<SettingsForm fields={spec.options} bind:values={options} disabled={!open} />
			<div class="row">
				<button type="submit" class="primary" disabled={!open || busy != null || !changed}>{busy === 'save' ? 'Saving…' : 'Save the rule'}</button>
				{#if saved}<span class="small" style="color: var(--good)" role="status"><Icon name="check" size={14} /> Saved.</span>{/if}
			</div>
		</form>

		{#if game.house.length}
			<section class="house" aria-labelledby="{uid}-house">
				<h4 id="{uid}-house">Or play a built-in ladder</h4>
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
		<p class="tiny muted">{match.name}</p>
	</div>
{/if}

<style>
	.entry {
		display: grid;
		gap: 1rem;
	}
	.current {
		padding: 0.7rem 0.9rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
	}
	h4 {
		margin: 0;
	}
	.ladder,
	.opts,
	.house {
		display: grid;
		gap: 0.55rem;
	}
	.ladder > p,
	.opts > p {
		margin: 0;
	}
	.lh {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.6rem;
		flex-wrap: wrap;
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.35rem;
	}
	li {
		display: grid;
		grid-template-columns: 4.2rem 6rem minmax(0, 1fr) 1.4rem auto;
		align-items: center;
		gap: 0.7rem;
		padding: 0.5rem 0.7rem;
		border-radius: var(--radius);
		background: var(--surface);
		border: 1px solid var(--border);
		border-left: 4px solid var(--st, var(--border));
	}
	li.ok {
		--st: var(--good);
	}
	li.failed,
	li.missing {
		--st: var(--bad);
		background: color-mix(in srgb, var(--bad) 8%, var(--surface));
	}
	li.empty {
		--st: var(--border-strong);
		border-style: dashed;
		border-left-style: solid;
	}
	li.pending {
		--st: var(--info);
	}
	.ring {
		display: grid;
		line-height: 1.15;
	}
	.ring small {
		color: var(--text-3);
		font-weight: 700;
	}
	.meter {
		height: 0.55rem;
		border-radius: 999px;
		background: var(--surface-3);
		overflow: hidden;
	}
	.meter i {
		display: block;
		height: 100%;
		background: var(--st);
	}
	.what {
		display: grid;
		gap: 0.1rem;
		min-width: 0;
	}
	.fn {
		font-weight: 700;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.problem {
		font-size: 0.86rem;
		color: var(--bad);
		overflow-wrap: anywhere;
	}
	.ok {
		color: var(--good);
	}
	.fb {
		color: var(--warn);
	}
	.state {
		font-weight: 900;
		text-align: center;
		color: var(--st);
	}
	.btns {
		display: flex;
		gap: 0.3rem;
	}
	.row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.6rem;
	}
	.house select {
		flex: 1 1 20rem;
		min-width: 0;
	}
	@media (max-width: 640px) {
		li {
			grid-template-columns: 3.6rem minmax(0, 1fr) 1.2rem;
			grid-template-areas: 'ring what st' 'meter meter meter' 'btns btns btns';
		}
		.ring {
			grid-area: ring;
		}
		.what {
			grid-area: what;
		}
		.state {
			grid-area: st;
		}
		.meter {
			grid-area: meter;
		}
		.btns {
			grid-area: btns;
		}
	}
</style>
