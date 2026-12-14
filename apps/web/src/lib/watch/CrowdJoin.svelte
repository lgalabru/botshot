<script lang="ts">
	// "Join the crowd": a name, no account. The spectator token is kept in this browser per match,
	// as seat tokens are, and the feed reconnects with it.
	import { describeFailure, joinCrowd } from '../api/client.ts';
	import type { CrowdSpec, Phase } from '../api/types.ts';
	import Icon from '../components/Icon.svelte';
	import { forgetSpectator, saveSpectator, type HeldSpectator } from '../credentials.ts';

	let {
		matchId,
		crowd,
		phase,
		held,
		onchange
	}: { matchId: string; crowd: CrowdSpec; phase: Phase; held: HeldSpectator | null; onchange: (s: HeldSpectator | null) => void } = $props();

	const uid = $props.id();
	let name = $state('');
	let busy = $state(false);
	let error = $state<string | null>(null);
	const open = $derived(phase !== 'draft' && phase !== 'finished' && phase !== 'cancelled');
	// Another sentence follows the game's summary here, and some summaries end without a full stop.
	const summary = $derived(/[.!?]$/.test(crowd.summary.trim()) ? crowd.summary.trim() : `${crowd.summary.trim()}.`);

	async function join(event: SubmitEvent) {
		event.preventDefault();
		if (!name.trim()) return;
		busy = true;
		error = null;
		try {
			const r = await joinCrowd(matchId, name.trim());
			const spectator: HeldSpectator = { match_id: r.match_id, spectator_id: r.spectator_id, token: r.token, name: r.name, saved_at: new Date().toISOString() };
			saveSpectator(spectator);
			onchange(spectator);
		} catch (e) {
			error = describeFailure(e);
		} finally {
			busy = false;
		}
	}

	function leave() {
		forgetSpectator(matchId);
		onchange(null);
	}
</script>

{#if held || open}
<section class="crowd" aria-labelledby="{uid}-h">
	{#if held}
		<div class="in">
			<Icon name="eye" />
			<span id="{uid}-h">In the crowd as <strong>{held.name}</strong>.</span>
			<span class="small muted">{crowd.summary}</span>
			<button class="ghost small" onclick={leave}>Leave</button>
		</div>
	{:else if open}
		<form class="join" onsubmit={join}>
			<div>
				<strong id="{uid}-h">Join the crowd</strong>
				<span class="small muted">{summary}{crowd.start_balance != null ? ` You start with ${crowd.start_balance.toLocaleString('en-US')} play chips.` : ''}</span>
			</div>
			<div class="row">
				<input aria-label="Your name in the crowd" placeholder="Your name" maxlength="32" bind:value={name} />
				<button type="submit" class="primary" disabled={busy || !name.trim()}>{busy ? 'Joining…' : 'Join'}</button>
			</div>
			{#if error}<span class="problem" role="alert">{error}</span>{/if}
		</form>
	{/if}
</section>
{/if}

<style>
	.crowd {
		border-radius: var(--radius);
		border: 1px solid color-mix(in srgb, var(--info) 40%, var(--border));
		background: var(--info-bg);
		padding: 0.6rem 0.8rem;
	}
	.in,
	.join {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		flex-wrap: wrap;
	}
	.join > div:first-child {
		display: grid;
		flex: 1 1 18rem;
	}
	.join input {
		width: 14rem;
	}
	/* Grows into the row, and on a phone takes a line of its own rather than a sliver beside the name. */
	.in span.small {
		flex: 1 1 14rem;
	}
	.problem {
		color: var(--bad);
		font-size: 0.85rem;
		width: 100%;
	}
</style>
