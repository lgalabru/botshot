<script lang="ts">
	import { goto } from '$app/navigation';
	import { describeFailure, join } from '../api/client.ts';
	import { saveSeat } from '../credentials.ts';

	let { code: initialCode = '' }: { code?: string } = $props();

	// svelte-ignore state_referenced_locally
	let code = $state(initialCode.toUpperCase());
	let team = $state('');
	let busy = $state(false);
	let error = $state<string | null>(null);
	const uid = $props.id();

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!code.trim() || !team.trim()) return;
		busy = true;
		error = null;
		try {
			const joined = await join({ code: code.trim().toUpperCase(), team_name: team.trim() });
			saveSeat({
				match_id: joined.match_id,
				seat_id: joined.seat_id,
				token: joined.token,
				team_name: team.trim(),
				match_name: null,
				saved_at: new Date().toISOString()
			});
			await goto(`/play/${joined.match_id}`);
		} catch (e) {
			error = describeFailure(e);
			busy = false;
		}
	}
</script>

<form class="card join" onsubmit={submit} aria-labelledby="{uid}-h">
	<h2 id="{uid}-h">Join a match</h2>
	<div class="field">
		<label for="{uid}-code">Join code</label>
		<input id="{uid}-code" bind:value={code} autocomplete="off" autocapitalize="characters" spellcheck="false" class="code" maxlength="16" />
	</div>
	<div class="field">
		<label for="{uid}-team">Team name</label>
		<input id="{uid}-team" bind:value={team} maxlength="40" autocomplete="organization" />
		<span class="help">Shown on the leaderboard. Everyone in the match sees it.</span>
	</div>
	{#if error}<div class="notice bad" role="alert">{error}</div>{/if}
	<div><button class="primary" type="submit" disabled={busy || !code.trim() || !team.trim()}>{busy ? 'Joining…' : 'Join'}</button></div>
	<p class="tiny muted">Joining keeps your seat’s sign-in in this browser. To play from another device, ask the organizer for your seat’s sign-in link.</p>
</form>

<style>
	.join {
		display: grid;
		gap: 0.8rem;
	}
	.join h2 {
		margin: 0;
	}
	.code {
		font-family: var(--mono);
		letter-spacing: 0.15em;
		text-transform: uppercase;
		font-size: 1.1rem;
	}
</style>
