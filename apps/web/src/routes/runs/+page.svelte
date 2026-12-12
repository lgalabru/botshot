<script lang="ts">
	// Recorded runs: every match the harness ran, by game, newest first.
	import { onMount } from 'svelte';
	import { listMatches } from '#lib/api/client.ts';
	import type { MatchSummary } from '#lib/api/types.ts';
	import Empty from '#lib/components/Empty.svelte';
	import ErrorBox from '#lib/components/ErrorBox.svelte';
	import Loading from '#lib/components/Loading.svelte';
	import { gameMeta } from '#lib/games/meta.ts';
	import { Headlines } from '#lib/runs/headlines.svelte.ts';
	import RunCard from '#lib/runs/RunCard.svelte';
	import { groupRuns, isRun } from '#lib/runs/runs.ts';

	let matches = $state.raw<MatchSummary[] | null>(null);
	let error = $state<unknown>(null);
	const headlines = new Headlines();

	async function load() {
		error = null;
		try {
			matches = await listMatches();
			headlines.want(matches.filter(isRun));
		} catch (e) {
			error = e;
		}
	}
	onMount(load);

	const groups = $derived(groupRuns(matches ?? []));
</script>

<svelte:head><title>Recorded runs · botshot</title></svelte:head>

<div class="page">
	<header class="head">
		<h1>Recorded runs</h1>
		<p class="muted">Matches the harness played end to end with simulated teams and crowd. Replay any of them, or watch the recording.</p>
	</header>
	{#if error && !matches}
		<ErrorBox {error} title="Could not load runs" retry={load} />
	{:else if !matches}
		<Loading label="Loading runs…" />
	{:else if groups.length === 0}
		<Empty title="No recorded runs yet">Run <code>bun run harness &lt;game&gt;</code> against this server and the run appears here.</Empty>
	{:else}
		{#each groups as group (group.game)}
			{@const meta = gameMeta(group.game)}
			<section class="group" aria-labelledby={`g-${group.game}`} style:--game={meta?.accent ?? 'var(--accent)'}>
				<h2 id={`g-${group.game}`}>
					{#if meta}<svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html meta.glyph}</svg>{/if}
					{group.name}
					<span class="count tiny muted">{group.runs.length} {group.runs.length === 1 ? 'run' : 'runs'}</span>
				</h2>
				<div class="grid">
					{#each group.runs as run (run.id)}
						<RunCard {run} headline={headlines.map[run.id] ?? null} />
					{/each}
				</div>
			</section>
		{/each}
	{/if}
</div>

<style>
	.head {
		padding: 1rem 0 0.5rem;
	}
	.head h1 {
		margin-bottom: 0.2rem;
	}
	.group {
		margin-top: 1.8rem;
	}
	.group h2 {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		font-size: 1.2rem;
	}
	.group h2 svg {
		color: var(--game);
	}
	.count {
		font-weight: 500;
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr));
		gap: 1rem;
	}
</style>
