<script lang="ts">
	import { onMount } from 'svelte';
	import { describeFailure, getStatus, listMatches } from '#lib/api/client.ts';
	import type { MatchSummary, Status } from '#lib/api/types.ts';
	import Empty from '#lib/components/Empty.svelte';
	import ErrorBox from '#lib/components/ErrorBox.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import Loading from '#lib/components/Loading.svelte';
	import PhaseBadge from '#lib/components/PhaseBadge.svelte';
	import { ago, clock } from '#lib/format.ts';
	import { gameName } from '#lib/phase.ts';

	let matches = $state<MatchSummary[] | null>(null);
	let matchesError = $state<unknown>(null);
	let status = $state<Status | null>(null);
	/** Shortens a commit hash; anything else (a tag, or a note that there is none) is shown whole. */
	const revision = (r: string) => (/^[0-9a-f]{13,}$/i.test(r) ? r.slice(0, 12) : r);
	let statusError = $state<string | null>(null);

	async function load() {
		matchesError = null;
		try {
			matches = await listMatches();
		} catch (error) {
			matchesError = error;
		}
	}

	onMount(() => {
		load();
		getStatus().then(
			(s) => (status = s),
			(e) => (statusError = describeFailure(e))
		);
		const timer = setInterval(load, 10_000);
		return () => clearInterval(timer);
	});

	const order: Record<string, number> = { running: 0, paused: 0, locked: 1, intermission: 1, registration: 2, finished: 3, cancelled: 4 };
	const sorted = $derived([...(matches ?? [])].sort((a, b) => (order[a.phase] ?? 5) - (order[b.phase] ?? 5) || b.updated_at.localeCompare(a.updated_at)));
</script>

<svelte:head><title>botshot</title></svelte:head>

<div class="page">
	<section class="hero">
		<h1>Live AI trading competitions</h1>
		<p class="muted">Simulated markets, real entries, every decision on screen.</p>
	</section>

	<div class="doors">
		<a class="door card" href="/admin">
			<Icon name="flag" size={22} />
			<span><strong>Organize</strong><span class="muted small">Set up a match, seat teams, run it live.</span></span>
		</a>
		<a class="door card" href="/play">
			<Icon name="door" size={22} />
			<span><strong>Play</strong><span class="muted small">Join with a code and submit your entry.</span></span>
		</a>
	</div>

	<section class="watch" aria-labelledby="watch-h">
		<h2 id="watch-h">Matches to watch</h2>
		{#if matchesError && !matches}
			<ErrorBox error={matchesError} title="Could not load matches" retry={load} />
		{:else if !matches}
			<Loading label="Loading matches…" />
		{:else if sorted.length === 0}
			<Empty title="No matches yet">An organizer creates one and opens registration; it appears here.</Empty>
		{:else}
			<ul class="list">
				{#each sorted as m (m.id)}
					<li>
						<a class="match card" href={`/watch/${m.id}`}>
							<span class="name">{m.name}</span>
							<span class="meta small muted">{gameName(m.game)} · {m.seats} {m.seats === 1 ? 'team' : 'teams'} · stage {Math.min(m.stage + 1, m.stage_count)} of {m.stage_count}</span>
							<PhaseBadge phase={m.phase} />
							<span class="tiny muted when">updated {ago(m.updated_at)}</span>
						</a>
					</li>
				{/each}
			</ul>
		{/if}
	</section>

	<footer class="status tiny muted" aria-label="Server status">
		{#if status}
			Server {status.version}{status.revision ? ` (${status.revision.slice(0, 8)})` : ''} · {status.stage} · up {clock(status.uptime_seconds)}
			· {status.runs_matches ? 'runs matches' : 'does not run matches'} · MTX {revision(status.mtx_revision)}
			{#if status.admin_auth === 'open'}· <span class="open">organizer access open to anyone</span>{/if}
		{:else if statusError}
			Server status unavailable: {statusError}
		{:else}
			Checking server…
		{/if}
	</footer>
</div>

<style>
	.hero {
		padding: 1.5rem 0 1rem;
	}
	.hero h1 {
		font-size: 1.8rem;
		margin-bottom: 0.25rem;
	}
	.doors {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(16rem, 1fr));
		gap: 1rem;
		margin-bottom: 2rem;
	}
	/* Side by side, not stacked: drop the gap a card normally keeps from the card before it. */
	.door.card + .door.card {
		margin-top: 0;
	}
	.door {
		display: flex;
		gap: 0.9rem;
		align-items: center;
		color: var(--text);
		text-decoration: none;
		padding: 1.1rem 1.2rem;
		transition: border-color 0.15s;
	}
	.door:hover {
		border-color: var(--accent);
	}
	.door :global(.icon) {
		color: var(--accent);
	}
	.door > span {
		display: grid;
	}
	.door strong {
		font-size: 1.1rem;
	}
	.list {
		list-style: none;
		padding: 0;
		margin: 0;
		display: grid;
		gap: 0.5rem;
	}
	.match {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		grid-template-areas: 'name phase' 'meta when';
		gap: 0.15rem 1rem;
		text-decoration: none;
		color: var(--text);
		padding: 0.75rem 1rem;
	}
	.match:hover {
		border-color: var(--border-strong);
	}
	.name {
		grid-area: name;
		font-weight: 650;
	}
	.meta {
		grid-area: meta;
	}
	.match :global(.phase) {
		grid-area: phase;
		justify-self: end;
	}
	.when {
		grid-area: when;
		justify-self: end;
	}
	.status {
		margin-top: 2.5rem;
		border-top: 1px solid var(--border);
		padding-top: 0.75rem;
	}
	.open {
		color: var(--warn);
	}
</style>
