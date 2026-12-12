<script lang="ts">
	import { goto } from '$app/navigation';
	import { admin, describeFailure } from '../api/client.ts';
	import type { Catalog, MatchAdminView, Settings } from '../api/types.ts';
	import ConfirmButton from '../components/ConfirmButton.svelte';
	import Icon from '../components/Icon.svelte';
	import SettingsForm from '../components/SettingsForm.svelte';
	import { settingsFromMatch, validate } from '../settings-form.ts';

	let {
		match,
		catalog,
		adminKey,
		onchange
	}: { match: MatchAdminView; catalog: Catalog; adminKey: string | null; onchange: (m: MatchAdminView) => void } = $props();

	const uid = $props.id();
	const game = $derived(catalog.games.find((g) => g.id === match.game)!);
	const editable = $derived(match.phase === 'draft' || match.phase === 'registration');
	const deletable = $derived(match.phase !== 'running' && match.phase !== 'paused');

	// The form holds the organizer's edits; it starts from the match and resets after a save.
	// svelte-ignore state_referenced_locally
	let values = $state<Settings>(settingsFromMatch(game.settings, match.settings));
	// svelte-ignore state_referenced_locally
	let name = $state(match.name);
	let saving = $state(false);
	let error = $state<string | null>(null);
	let saved = $state(false);

	const problems = $derived(validate(game.settings, values));
	const dirty = $derived(name.trim() !== match.name || JSON.stringify(values) !== JSON.stringify(settingsFromMatch(game.settings, match.settings)));

	async function save(event: SubmitEvent) {
		event.preventDefault();
		saving = true;
		error = null;
		saved = false;
		try {
			const updated = await admin.update(adminKey, match.id, { name: name.trim(), settings: values });
			onchange(updated);
			values = settingsFromMatch(game.settings, updated.settings);
			name = updated.name;
			saved = true;
		} catch (e) {
			error = describeFailure(e);
		} finally {
			saving = false;
		}
	}

	function reset() {
		values = settingsFromMatch(game.settings, match.settings);
		name = match.name;
	}

	async function remove() {
		error = null;
		try {
			await admin.remove(adminKey, match.id);
			await goto('/admin');
		} catch (e) {
			error = describeFailure(e);
		}
	}
</script>

<div class="stack">
	<form class="card stack" onsubmit={save} aria-labelledby="{uid}-h">
		<h3 id="{uid}-h">Settings</h3>
		{#if !editable}
			<p class="small muted">Settings can change only in draft or registration. These are the settings this match runs with.</p>
		{/if}
		<div class="field name">
			<label for="{uid}-name">Match name</label>
			<input id="{uid}-name" bind:value={name} maxlength="80" disabled={!editable} />
		</div>
		<SettingsForm fields={game.settings} bind:values disabled={!editable} showProblems={editable} />
		{#if editable}
			<div class="row">
				<button class="primary" type="submit" disabled={saving || !dirty || Object.keys(problems).length > 0 || !name.trim()}>{saving ? 'Saving…' : 'Save settings'}</button>
				<button type="button" onclick={reset} disabled={!dirty}>Discard changes</button>
				{#if saved && !dirty}<span class="small" role="status" style="color: var(--good)">Saved.</span>{/if}
			</div>
		{/if}
		{#if error}<div class="notice bad" role="alert">{error}</div>{/if}
	</form>

	<section class="card danger-zone">
		<h3>Delete match</h3>
		<p class="small muted">Removes the match and its record from the server. {deletable ? '' : 'Not while a stage is live: cancel the stage first.'}</p>
		<ConfirmButton question={`Delete “${match.name}” and its record? This cannot be undone.`} confirmLabel="Delete match" onconfirm={remove} disabled={!deletable}>
			<Icon name="trash" /> Delete match
		</ConfirmButton>
	</section>
</div>

<style>
	.stack .card + .card {
		margin-top: 0;
	}
	.name {
		max-width: 28rem;
	}
	.danger-zone {
		border-color: color-mix(in srgb, var(--bad) 35%, var(--border));
	}
</style>
