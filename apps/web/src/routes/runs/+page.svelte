<script lang="ts">
	// Recorded runs: every match the harness ran, by game, newest first. Each game opens with what
	// it is, and each run says what happened in it, from the harness summary stored with it.
	import { onMount } from 'svelte';
	import { listMatches } from '#lib/api/client.ts';
	import type { MatchSummary } from '#lib/api/types.ts';
	import Empty from '#lib/components/Empty.svelte';
	import ErrorBox from '#lib/components/ErrorBox.svelte';
	import Loading from '#lib/components/Loading.svelte';
	import { gameMeta } from '#lib/games/meta.ts';
	import { aboutOf } from '#lib/runs/about.ts';
	import { Headlines } from '#lib/runs/headlines.svelte.ts';
	import RunCard from '#lib/runs/RunCard.svelte';
	import { groupRuns, isRun } from '#lib/runs/runs.ts';
	import { Stories } from '#lib/runs/stories.svelte.ts';

	let matches = $state.raw<MatchSummary[] | null>(null);
	let error = $state<unknown>(null);
	const headlines = new Headlines();
	const stories = new Stories();

	async function load() {
		error = null;
		try {
			matches = await listMatches();
			headlines.want(matches.filter(isRun), 80);
			stories.want(matches.filter(isRun));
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
		<p class="muted">Matches the harness played end to end against this server with simulated teams and a simulated crowd, then checked from their records. Each game starts with what it is; each run says who won and what happened. Replay any of them, or watch the recording.</p>
		{#if groups.length > 1}
			<nav class="jump" aria-label="Games">
				{#each groups as group (group.game)}<a href={`#g-${group.game}`}>{group.name}</a>{/each}
			</nav>
		{/if}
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
			{@const about = aboutOf(group.game)}
			<section class="group" aria-labelledby={`g-${group.game}`} style:--game={meta?.accent ?? 'var(--accent)'}>
				<h2 id={`g-${group.game}`}>
					{#if meta}<svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html meta.glyph}</svg>{/if}
					{group.name}
					{#if about.retired}<span class="tag tiny">retired first version</span>{:else if about.reference}<span class="tag tiny">reference game</span>{/if}
					<span class="count tiny muted">{group.runs.length} {group.runs.length === 1 ? 'run' : 'runs'}</span>
				</h2>
				{#if about.about}<p class="about muted">{about.about}</p>{/if}
				<div class="grid">
					{#each group.runs as run (run.id)}
						<RunCard {run} headline={headlines.map[run.id] ?? null} story={stories.map[run.id] ?? null} />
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
	.head p {
		max-width: 80ch;
	}
	.jump {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
		margin-top: 0.8rem;
	}
	.jump a {
		padding: 0.15rem 0.6rem;
		border: 1px solid var(--border);
		border-radius: 999px;
		background: var(--surface);
		font-size: 0.82rem;
		color: var(--text-2);
		text-decoration: none;
	}
	.jump a:hover {
		color: var(--text);
		border-color: var(--accent);
	}
	.group h2 {
		scroll-margin-top: 4.5rem;
	}
	.tag {
		padding: 0.05rem 0.4rem;
		border: 1px solid var(--border);
		border-radius: 4px;
		font-weight: 600;
		letter-spacing: 0.04em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.about {
		max-width: 90ch;
		margin: 0.1rem 0 0.9rem;
		font-size: 0.92rem;
		line-height: 1.5;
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
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 20rem), 1fr));
		gap: 1rem;
	}
</style>
