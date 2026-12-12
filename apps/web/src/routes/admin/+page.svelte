<script lang="ts">
	import { admin } from '#lib/api/client.ts';
	import type { Catalog, MatchSummary } from '#lib/api/types.ts';
	import NewMatch from '#lib/admin/NewMatch.svelte';
	import { loadCatalog } from '#lib/catalog.ts';
	import AdminGate from '#lib/components/AdminGate.svelte';
	import Empty from '#lib/components/Empty.svelte';
	import ErrorBox from '#lib/components/ErrorBox.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import Loading from '#lib/components/Loading.svelte';
	import PhaseBadge from '#lib/components/PhaseBadge.svelte';
	import { ago } from '#lib/format.ts';
	import { gameName } from '#lib/phase.ts';
	import { page } from '$app/state';
	import { onMount } from 'svelte';

	let matches = $state<MatchSummary[] | null>(null);
	let error = $state<unknown>(null);
	let catalog = $state<Catalog | null>(null);
	let catalogError = $state<unknown>(null);
	let creating = $state(false);
	// `/admin?new=<game id>`: the home page's "Create" opens the form on that game.
	const preselect = page.url.searchParams.get('new');
	onMount(() => {
		if (preselect) openNew();
	});

	async function load(key: string | null) {
		error = null;
		try {
			matches = await admin.list(key);
		} catch (e) {
			error = e;
		}
	}

	async function openNew() {
		creating = true;
		catalogError = null;
		try {
			catalog = await loadCatalog();
		} catch (e) {
			catalogError = e;
		}
	}

	function start(key: string | null) {
		load(key);
		const timer = setInterval(() => load(key), 10_000);
		return () => clearInterval(timer);
	}
</script>

<svelte:head><title>Organize · botshot</title></svelte:head>

<div class="page">
	<h1>Organize</h1>
	<AdminGate>
		{#snippet children({ key })}
			<div {@attach () => start(key)}></div>
			{#if creating}
				<section class="card">
					{#if catalog}
						<NewMatch {catalog} adminKey={key} initialGame={preselect} oncancel={() => (creating = false)} />
					{:else if catalogError}
						<ErrorBox error={catalogError} title="Could not load the games" retry={openNew} />
					{:else}
						<Loading label="Loading games…" />
					{/if}
				</section>
			{/if}

			<section class="card matches" aria-labelledby="matches-h">
				<div class="spread">
					<h2 id="matches-h">Matches</h2>
					{#if !creating}<button class="primary" onclick={openNew}><Icon name="plus" /> New match</button>{/if}
				</div>
				{#if error && !matches}
					<ErrorBox {error} title="Could not load matches" retry={() => load(key)} />
				{:else if !matches}
					<Loading />
				{:else if matches.length === 0}
					<Empty title="No matches yet">Create one with New match. It starts as a draft only organizers can see.</Empty>
				{:else}
					<div class="table-wrap">
						<table>
							<thead>
								<tr><th>Name</th><th>Game</th><th>Phase</th><th class="r">Stage</th><th class="r">Teams</th><th>Updated</th></tr>
							</thead>
							<tbody>
								{#each matches as m (m.id)}
									<tr>
										<td><a href={`/admin/matches/${m.id}`}>{m.name}</a></td>
										<td>{gameName(m.game)}</td>
										<td><PhaseBadge phase={m.phase} /></td>
										<td class="r num">{Math.min(m.stage + 1, m.stage_count)} / {m.stage_count}</td>
										<td class="r num">{m.seats}</td>
										<td class="muted small">{ago(m.updated_at)}</td>
									</tr>
								{/each}
							</tbody>
						</table>
					</div>
				{/if}
			</section>
		{/snippet}
	</AdminGate>
</div>

<style>
	.matches {
		margin-top: 1rem;
	}
</style>
