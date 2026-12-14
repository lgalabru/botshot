<script lang="ts">
	// Two file slots, the Trader and the Hunter, each with its cap, the file's size against it, its
	// digest and what the check said about it; then the built-in teams. Both slots are required:
	// a team with one file is not entered.
	import { describeFailure } from '../../api/client.ts';
	import Icon from '../../components/Icon.svelte';
	import { ago, shortHash } from '../../format.ts';
	import EntryCheck from '../generic/EntryCheck.svelte';
	import { checkFile } from '../generic/entry-form.ts';
	import type { EntryProps } from '../types.ts';
	import { failParts, kib, passText, slotRows } from './view.ts';

	let { match, game, entry, open, author, save, upload, remove }: EntryProps = $props();

	const uid = $props.id();
	const spec = $derived(game.entry);
	let busy = $state<string | null>(null);
	let error = $state<string | null>(null);
	// svelte-ignore state_referenced_locally
	let houseId = $state(entry?.house_id ?? '');

	const rows = $derived(spec ? slotRows(spec, entry?.house_id ? null : entry) : []);
	const total = $derived(rows.reduce((n, r) => n + (r.file?.bytes ?? 0), 0));
	const failing = $derived(rows.filter((r) => r.state === 'failed' || r.state === 'missing').length);
	const ROLE: Record<string, string> = {
		trader: 'Holds a leveraged position in its own market and must not be pushed through its stop.',
		hunter: 'Trades in the opponent’s market, within a budget, to push the price through the opposing Trader’s stop.'
	};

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

		<section class="slots" aria-labelledby="{uid}-files">
			<div class="lh">
				<h4 id="{uid}-files">Your two models</h4>
				<span class="tiny muted">
					{#if entry?.house_id}You are playing a built-in team; upload both files to enter your own.{:else}{rows.filter((r) => r.file).length} of {rows.length} files · {kib(total)}{failing ? ` · ${failing} to fix` : ''}{/if}
				</span>
			</div>
			<p class="small muted">Two ONNX files, each no larger than its cap. Their digests are public as soon as they are posted; the files themselves are published with the result.</p>
			<ol>
				{#each rows as r (r.slot)}
					{@const slot = spec.files.find((f) => f.slot === r.slot)!}
					{@const fail = r.state === 'failed' || r.state === 'missing' ? failParts(r.message) : null}
					<li class={r.state}>
						<span class="role">
							<b>{r.label}</b>
							<small class="num">cap {kib(r.cap)}</small>
						</span>
						<span class="what">
							<span class="tiny muted">{ROLE[r.slot] ?? r.help}</span>
							{#if r.file}
								<span class="fn" title={r.file.filename}>{r.file.filename || 'file'}</span>
								<span class="meter" aria-hidden="true"><i style:width="{Math.min(100, (r.file.bytes / r.cap) * 100)}%"></i></span>
								<span class="tiny muted num">{r.file.bytes.toLocaleString('en-US')} bytes of {r.cap.toLocaleString('en-US')} · <code title={r.file.digest}>{shortHash(r.file.digest, 12)}</code></span>
							{:else}
								<span class="fn muted">Empty: required</span>
							{/if}
							{#if fail}
								<span class="problem"><b>{fail.title}.</b> {fail.text || 'Upload a file for this slot.'}</span>
							{:else if r.state === 'ok' && r.message}
								<span class="tiny ok">Passed · {passText(r.message)}</span>
							{:else if r.state === 'pending'}
								<span class="tiny muted">{entry?.check.status === 'pending' ? 'Checking…' : 'Not checked: the check stopped before this slot.'}</span>
							{/if}
						</span>
						<span class="state" aria-label={r.state}>{r.state === 'ok' ? '✓' : r.state === 'pending' ? '…' : '✕'}</span>
						<span class="btns">
							<label class={['button', 'small', { disabled: !open || busy != null }]}>
								<Icon name="upload" size={14} />
								{busy === `file:${r.slot}` ? 'Uploading…' : r.file ? 'Replace' : 'Upload'}
								<input class="visually-hidden" type="file" accept={slot.accept || undefined} disabled={!open || busy != null} onchange={(e) => pick(slot, e.currentTarget)} />
							</label>
							{#if r.file}
								<button class="small danger" disabled={!open || busy != null} onclick={() => run(`rm:${r.slot}`, () => remove(r.slot))} aria-label="Remove the {r.label}">
									<Icon name="trash" size={14} />
								</button>
							{/if}
						</span>
					</li>
				{/each}
			</ol>
		</section>

		{#if game.house.length}
			<section class="house" aria-labelledby="{uid}-house">
				<h4 id="{uid}-house">Or play a built-in team</h4>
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
		{#if author === 'organizer'}<p class="tiny muted">You are entering for this seat, as the organizer.</p>{/if}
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
	.slots,
	.house {
		display: grid;
		gap: 0.55rem;
	}
	.slots > p {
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
		gap: 0.5rem;
	}
	li {
		display: grid;
		grid-template-columns: 7.5rem minmax(0, 1fr) 1.4rem auto;
		align-items: center;
		gap: 0.8rem;
		padding: 0.7rem 0.8rem;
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
	li.pending {
		--st: var(--info);
	}
	.role {
		display: grid;
		line-height: 1.2;
		align-self: start;
	}
	.role small {
		color: var(--text-3);
		font-weight: 700;
	}
	.meter {
		height: 0.45rem;
		max-width: 22rem;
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
		gap: 0.2rem;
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
		overflow-wrap: anywhere;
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
			grid-template-columns: minmax(0, 1fr) 1.2rem;
			grid-template-areas: 'role st' 'what what' 'btns btns';
		}
		.role {
			grid-area: role;
		}
		.what {
			grid-area: what;
		}
		.state {
			grid-area: st;
		}
		.btns {
			grid-area: btns;
		}
	}
</style>
