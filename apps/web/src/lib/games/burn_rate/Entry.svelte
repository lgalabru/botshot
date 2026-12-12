<script lang="ts">
	// A seat's entry: the brief, the thinking policy as a row of choices per option, what the
	// policy does in plain words, and what one call can cost at the first and the last level,
	// so a team sees the price of thinking before it commits. Or a built-in entry.
	import { describeFailure } from '../../api/client.ts';
	import type { SettingValue } from '../../api/types.ts';
	import { byteBudget } from '../../bytes.ts';
	import Icon from '../../components/Icon.svelte';
	import { ago, shortHash } from '../../format.ts';
	import EntryCheck from '../generic/EntryCheck.svelte';
	import { checkDraft, draftChanged, initialDraft } from '../generic/entry-form.ts';
	import type { EntryProps } from '../types.ts';
	import { callCosts, credits, policyWords, priceLadder, TIER_COLOR } from './view.ts';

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

	const draft = $derived({ text, options });
	const problems = $derived(spec ? checkDraft(spec, draft, entry) : null);
	const changed = $derived(spec ? draftChanged(spec, draft, entry) : false);
	const budget = $derived(spec?.text ? byteBudget(text, spec.text.max_bytes) : null);
	const words = $derived(policyWords(options));
	const costs = $derived(callCosts(match.settings, String(options.context ?? 'standard')));
	const lastLevel = $derived(priceLadder(match.settings).at(-1));
	const UNIT: Record<string, string> = { move_trigger: '%' };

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
		if (!spec || problems?.text || Object.keys(problems?.options ?? {}).length) return;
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
					<strong>{entry.house_id ? `Built-in: ${game.house.find((h) => h.id === entry.house_id)?.label ?? entry.house_id}` : entry.summary}</strong>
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
						<textarea id="{uid}-text" bind:value={text} rows="6" placeholder={spec.text.placeholder} disabled={!open} aria-invalid={budget?.over ? 'true' : undefined} aria-describedby="{uid}-count" oninput={() => (saved = false)}></textarea>
						<div class="foot">
							<span class="help">{spec.text.help}</span>
							<span id="{uid}-count" class={['count', { over: budget?.over, near: budget?.near }]} aria-live="polite">{budget?.used.toLocaleString('en-US')} / {spec.text.max_bytes.toLocaleString('en-US')} bytes</span>
						</div>
						{#if problems?.text}<span class="problem" role="alert">{problems.text}</span>{/if}
					</div>
				{/if}

				<div class="options">
					{#each spec.options as f (f.key)}
						<div class="opt">
							<span class="olabel" id="{uid}-{f.key}">{f.label}</span>
							{#if f.kind === 'choice' && f.choices}
								<div class="seg" role="radiogroup" aria-labelledby="{uid}-{f.key}">
									{#each f.choices as c (c.value)}
										<label class={['segb', { on: options[f.key] === c.value, disabled: !open || !c.available }]} style:--t={TIER_COLOR[c.value as 'small'] ?? 'var(--accent)'}>
											<input type="radio" name="{uid}-{f.key}" value={c.value} bind:group={options[f.key]} disabled={!open || !c.available} oninput={() => (saved = false)} />
											{c.label}{c.value !== 'off' && UNIT[f.key] ? UNIT[f.key] : ''}
										</label>
									{/each}
								</div>
							{:else}
								<input class="numin" type="number" aria-labelledby="{uid}-{f.key}" min={f.min ?? undefined} max={f.max ?? undefined} step={f.step ?? undefined} bind:value={options[f.key]} disabled={!open} />
							{/if}
							<span class="tiny muted">{f.help}</span>
							{#if problems?.options[f.key]}<span class="problem">{problems.options[f.key]}</span>{/if}
						</div>
					{/each}
				</div>
			</div>

			<aside class="right stack">
				<section class="box">
					<h4>What your agent will do</h4>
					<ul class="words">
						{#each words as w (w)}<li>{w}</li>{/each}
					</ul>
				</section>
				<section class="box">
					<h4>The most one call can cost</h4>
					<table>
						<thead><tr><th>Tier</th><th class="r">Level 1</th><th class="r">Level {lastLevel?.n ?? 1} (×{lastLevel?.mult ?? 1})</th></tr></thead>
						<tbody>
							{#each costs as c (c.tier)}
								<tr><td><b style:color={TIER_COLOR[c.tier]}>{c.tier}</b></td><td class="r num">{credits(c.first)}</td><td class="r num">{credits(c.last)}</td></tr>
							{/each}
						</tbody>
					</table>
					<p class="tiny muted">With your context setting, before the tokens are counted. The desk fee is charged on top every second: {credits(lastLevel?.idleTotal ?? 0)} credits by the bell for an agent that never thinks.</p>
				</section>
				<div class="row">
					<button type="submit" class="primary" disabled={!open || busy != null || !changed || problems?.text != null || Object.keys(problems?.options ?? {}).length > 0}>
						{busy === 'save' ? 'Saving…' : entry && !entry.house_id ? 'Save changes' : 'Submit entry'}
					</button>
					{#if saved}<span class="small" style="color: var(--good)" role="status"><Icon name="check" size={14} /> Saved. The game is checking it.</span>{/if}
				</div>
				<p class="tiny muted">Others see your options as one line while the match runs, and your brief when it ends.</p>
				{#if game.house.length}
					<section class="box">
						<h4 id="{uid}-house">Or play a built-in entry</h4>
						<div class="row">
							<select bind:value={houseId} disabled={!open || busy != null} aria-labelledby="{uid}-house">
								<option value="">Choose one…</option>
								{#each game.house as h (h.id)}<option value={h.id}>{h.label}: {h.description}</option>{/each}
							</select>
							<button type="button" class="small" disabled={!open || busy != null || !houseId || houseId === entry?.house_id} onclick={() => run('house', () => save({ kind: 'house', house_id: houseId }))}>Use it</button>
						</div>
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
	.options {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(15rem, 1fr));
		gap: 0.9rem 1.2rem;
	}
	.opt {
		display: grid;
		gap: 0.3rem;
		align-content: start;
	}
	.olabel {
		font-weight: 700;
		font-size: 0.9rem;
	}
	.seg {
		display: flex;
		flex-wrap: wrap;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		overflow: hidden;
		width: fit-content;
		max-width: 100%;
	}
	.segb {
		position: relative;
		padding: 0.3rem 0.7rem;
		font-size: 0.85rem;
		font-weight: 650;
		cursor: pointer;
		border-right: 1px solid var(--border);
		color: var(--text-2);
	}
	.segb:last-child {
		border-right: none;
	}
	.segb input {
		position: absolute;
		opacity: 0;
		pointer-events: none;
	}
	.segb.on {
		color: var(--text);
		background: color-mix(in srgb, var(--t) 22%, var(--surface-2));
		box-shadow: inset 0 -2px 0 var(--t);
	}
	.segb:has(input:focus-visible) {
		outline: 2px solid var(--focus);
		outline-offset: -2px;
	}
	.segb.disabled {
		cursor: default;
		opacity: 0.6;
	}
	.numin {
		width: 9rem;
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
		gap: 0.2rem;
		font-size: 0.9rem;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.88rem;
	}
	th,
	td {
		padding: 0.25rem 0.3rem;
		text-align: left;
	}
	th {
		font-size: 0.68rem;
		color: var(--text-3);
		text-transform: uppercase;
		letter-spacing: 0.06em;
	}
	.r {
		text-align: right;
	}
	select {
		flex: 1;
		min-width: 0;
	}
	@media (max-width: 900px) {
		.grid {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
