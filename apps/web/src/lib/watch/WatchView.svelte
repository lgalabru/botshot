<script lang="ts">
	import { onDestroy, onMount } from 'svelte';
	import { getMatch } from '../api/client.ts';
	import type { MatchView } from '../api/types.ts';
	import ErrorBox from '../components/ErrorBox.svelte';
	import Loading from '../components/Loading.svelte';
	import PhaseBadge from '../components/PhaseBadge.svelte';
	import Tabs from '../components/Tabs.svelte';
	import { LiveFeed } from '../feed/feed.svelte.ts';
	import LiveView from '../live/LiveView.svelte';
	import { gameName, isLivePhase, stageName } from '../phase.ts';
	import Results from '../results/Results.svelte';

	let { matchId }: { matchId: string } = $props();
	let match = $state.raw<MatchView | null>(null);
	let error = $state<unknown>(null);
	let feed = $state.raw<LiveFeed | null>(null);
	let tab = $state<string | null>(null);

	async function load() {
		error = null;
		try {
			match = await getMatch(matchId);
		} catch (e) {
			error = e;
		}
	}

	onMount(() => {
		load();
		feed = new LiveFeed(matchId, () => ({ type: 'hello', token: null }));
	});
	onDestroy(() => feed?.close());

	$effect(() => {
		const m = feed?.data.match;
		if (m && (!match || m.updated_at >= match.updated_at || m.phase !== match.phase)) match = m;
	});

	const shown = $derived(tab ?? (match && !isLivePhase(match.phase) && match.results.length ? 'results' : 'live'));
</script>

<svelte:head><title>{match ? `${match.name} · ` : ''}botshot</title></svelte:head>

<div>
	{#if error && !match}
		<ErrorBox {error} title="Could not load this match" retry={load} />
	{:else if !match}
		<Loading label="Loading the match…" />
	{:else}
		<header class="head">
			<div>
				<div class="tiny muted"><a href="/">Matches</a> / {gameName(match.game)}</div>
				<h1>{match.name}</h1>
			</div>
			<div class="row">
				<PhaseBadge phase={match.phase} large />
				<span class="small">{stageName(match)}</span>
			</div>
		</header>
		<Tabs
			label="Match"
			tabs={[
				{ id: 'live', label: 'Live', live: isLivePhase(match.phase) },
				{ id: 'results', label: 'Results', badge: match.results.length ? String(match.results.length) : null }
			]}
			selected={shown}
			onselect={(id) => (tab = id)}
		>
			{#if shown === 'live' && feed}
				<LiveView {feed} {match} />
			{:else}
				<Results {match} />
			{/if}
		</Tabs>
	{/if}
</div>

<style>
	.head {
		display: flex;
		justify-content: space-between;
		align-items: flex-end;
		gap: 1rem;
		flex-wrap: wrap;
	}
	.head h1 {
		margin: 0.1rem 0 0;
	}
</style>
