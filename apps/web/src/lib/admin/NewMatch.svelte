<script lang="ts">
	import { goto } from '$app/navigation';
	import { admin, describeFailure } from '../api/client.ts';
	import type { Catalog, GameId, Settings } from '../api/types.ts';
	import SettingsForm from '../components/SettingsForm.svelte';
	import { initialSettings, matchingPreset, validate } from '../settings-form.ts';

	let {
		catalog,
		adminKey,
		oncancel,
		initialGame = null
	}: { catalog: Catalog; adminKey: string | null; oncancel: () => void; initialGame?: string | null } = $props();

	// A retired version is not offered: its matches still open, but a new one is the later
	// version's (meta.ts).
	// svelte-ignore state_referenced_locally
	const offered = catalog.games.filter((g) => !g.retired);
	// svelte-ignore state_referenced_locally
	const first = offered.find((g) => g.id === initialGame) ?? offered[0];
	let gameId = $state<GameId>(first?.id ?? 'fine_print_shared');
	const game = $derived(catalog.games.find((g) => g.id === gameId)!);
	let presetId = $state<string | null>(null);
	let values = $state<Settings>(initialSettings(first));
	let tags = $state('');
	let name = $state('');
	let creating = $state(false);
	let error = $state<string | null>(null);
	let tried = $state(false);
	const uid = $props.id();

	function pickGame(id: GameId) {
		gameId = id;
		presetId = null;
		values = initialSettings(catalog.games.find((g) => g.id === id)!);
	}

	function pickPreset(id: string | null) {
		presetId = id;
		values = initialSettings(game, game.presets.find((p) => p.id === id) ?? null);
	}

	const problems = $derived(validate(game.settings, values));
	const problemCount = $derived(Object.keys(problems).length);
	const inForce = $derived(matchingPreset(game, values));
	const edited = $derived(presetId != null && inForce?.id !== presetId);

	async function create(event: SubmitEvent) {
		event.preventDefault();
		tried = true;
		if (!name.trim() || problemCount) return;
		creating = true;
		error = null;
		try {
			const tagList = tags.split(',').map((t) => t.trim()).filter(Boolean);
			const created = await admin.create(adminKey, { name: name.trim(), game: gameId, settings: values, ...(tagList.length ? { tags: tagList } : {}) });
			await goto(`/admin/matches/${created.id}`);
		} catch (e) {
			error = describeFailure(e);
			creating = false;
		}
	}
</script>

<form class="new stack" onsubmit={create} aria-labelledby="{uid}-h">
	<div class="spread">
		<h2 id="{uid}-h">New match</h2>
		<button type="button" class="ghost small" onclick={oncancel}>Close</button>
	</div>

	<fieldset class="games">
		<legend>Game</legend>
		{#each offered as g (g.id)}
			<label class={['game', { on: g.id === gameId }]}>
				<input type="radio" name="{uid}-game" value={g.id} checked={g.id === gameId} onchange={() => pickGame(g.id)} />
				<span><strong>{g.number ? `${g.number}. ` : ''}{g.name}</strong><span class="small muted">{g.tagline || g.summary}</span></span>
			</label>
		{/each}
	</fieldset>

	<fieldset class="presets">
		<legend>Start from</legend>
		<label class={['preset', { on: presetId == null }]}>
			<input type="radio" name="{uid}-preset" checked={presetId == null} onchange={() => pickPreset(null)} />
			<span><strong>Defaults</strong><span class="small muted">Every setting at its default.</span></span>
		</label>
		{#each game.presets as p (p.id)}
			<label class={['preset', { on: presetId === p.id }]}>
				<input type="radio" name="{uid}-preset" checked={presetId === p.id} onchange={() => pickPreset(p.id)} />
				<span><strong>{p.label}</strong><span class="small muted">{p.description}</span></span>
			</label>
		{/each}
	</fieldset>
	{#if edited}<p class="tiny muted">Edited from the preset.</p>{/if}

	<SettingsForm fields={game.settings} bind:values />

	<div class="field name">
		<label for="{uid}-name">Match name</label>
		<input id="{uid}-name" bind:value={name} maxlength="80" placeholder="Friday rehearsal" aria-invalid={tried && !name.trim()} />
		{#if tried && !name.trim()}<span class="problem">Give the match a name.</span>{/if}
	</div>
	<div class="field name">
		<label for="{uid}-tags">Tags <span class="muted">(optional, comma-separated)</span></label>
		<input id="{uid}-tags" bind:value={tags} maxlength="120" placeholder="rehearsal, harness" />
		<span class="help">Matches tagged <code>harness</code> are listed under Recorded runs.</span>
	</div>

	{#if error}<div class="notice bad" role="alert">{error}</div>{/if}
	<div class="row">
		<button class="primary" type="submit" disabled={creating || problemCount > 0}>{creating ? 'Creating…' : 'Create match'}</button>
		{#if problemCount}<span class="small" style="color: var(--bad)">Fix {problemCount} setting{problemCount === 1 ? '' : 's'} first.</span>{/if}
		<span class="tiny muted">It starts as a draft: nobody can join until you open registration.</span>
	</div>
</form>

<style>
	fieldset {
		border: none;
		padding: 0;
		margin: 0;
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(15rem, 1fr));
		gap: 0.5rem;
	}
	legend {
		font-weight: 650;
		margin-bottom: 0.4rem;
	}
	.game,
	.preset {
		display: flex;
		gap: 0.6rem;
		align-items: flex-start;
		padding: 0.6rem 0.75rem;
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		font-weight: 400;
		cursor: pointer;
	}
	.game > span,
	.preset > span {
		display: grid;
		gap: 0.1rem;
	}
	.on {
		border-color: var(--accent);
		background: color-mix(in srgb, var(--accent) 8%, transparent);
	}
	.game input,
	.preset input {
		margin-top: 0.2rem;
	}
	.name {
		max-width: 28rem;
	}
</style>
