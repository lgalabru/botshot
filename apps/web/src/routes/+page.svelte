<script lang="ts">
	import { onMount } from 'svelte';
	import { describeFailure, getStatus, listMatches } from '#lib/api/client.ts';
	import type { Catalog, MatchSummary, Status } from '#lib/api/types.ts';
	import { loadCatalog } from '#lib/catalog.ts';
	import { GAMES, SLATE, type GameMeta } from '#lib/games/meta.ts';
	import { Headlines } from '#lib/runs/headlines.svelte.ts';
	import RunCard from '#lib/runs/RunCard.svelte';
	import { isRun } from '#lib/runs/runs.ts';
	import Empty from '#lib/components/Empty.svelte';
	import HouseText from '#lib/components/HouseText.svelte';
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
	let catalog = $state.raw<Catalog | null>(null);
	const headlines = new Headlines();

	async function load() {
		matchesError = null;
		try {
			matches = await listMatches();
			headlines.want(recentRuns);
		} catch (error) {
			matchesError = error;
		}
	}

	onMount(() => {
		load();
		loadCatalog().then(
			(c) => (catalog = c),
			() => {}
		);
		getStatus().then(
			(s) => (status = s),
			(e) => (statusError = describeFailure(e))
		);
		const timer = setInterval(load, 10_000);
		return () => clearInterval(timer);
	});

	const order: Record<string, number> = { running: 0, paused: 0, locked: 1, intermission: 1, registration: 2, finished: 3, cancelled: 4 };
	const sorted = $derived([...(matches ?? [])].filter((m) => !isRun(m)).sort((a, b) => (order[a.phase] ?? 5) - (order[b.phase] ?? 5) || b.updated_at.localeCompare(a.updated_at)));
	const recentRuns = $derived([...(matches ?? [])].filter(isRun).sort((a, b) => b.created_at.localeCompare(a.created_at)).slice(0, 4));
	const built = $derived(new Set(catalog?.games.map((g) => g.id) ?? []));
	/** The newest match of a game that is worth watching: running first, then the latest. */
	function watchable(id: string) {
		return sorted.find((m) => m.game === id) ?? null;
	}
	const devGames = $derived(GAMES.filter((g) => g.family === 'dev' && built.has(g.id)));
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
		<h2 id="watch-h">Live and upcoming</h2>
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

	{#if recentRuns.length}
		<section class="runs" aria-labelledby="runs-h">
			<div class="spread">
				<h2 id="runs-h">Recent recorded runs</h2>
				<a class="small" href="/runs">All runs →</a>
			</div>
			<div class="run-grid">
				{#each recentRuns as run (run.id)}<RunCard {run} headline={headlines.map[run.id] ?? null} />{/each}
			</div>
		</section>
	{/if}

	<section class="slate" aria-labelledby="slate-h">
		<h2 id="slate-h">The slate</h2>
		<p class="muted small">Twelve formats. The ones this server can run are lit.</p>
		<ul class="cards">
			{#each [...SLATE, ...devGames] as g (g.id)}
				{@render card(g)}
			{/each}
		</ul>
	</section>

	<footer class="status tiny muted" aria-label="Server status">
		{#if status}
			Server {status.version}{status.revision ? ` (${status.revision.slice(0, 8)})` : ''} · {status.stage} · up {clock(status.uptime_seconds)}
			· {status.runs_matches ? 'runs matches' : 'does not run matches'} · MTX {revision(status.mtx_revision)}
			{#if status.models?.length}
				· models{#each status.models as m, i (m.id)}{i ? ', ' : ' '}<span class={['model', { down: !m.available }]} title={m.note ?? (m.input_price != null ? `$${m.input_price} in / $${m.output_price} out per million tokens` : m.label)}>{m.id}{m.default ? ' (default)' : ''}</span>{/each}
			{/if}
			{#if status.admin_auth === 'open'}· <span class="open">organizer access open to anyone</span>{/if}
		{:else if statusError}
			Server status unavailable: {statusError}
		{:else}
			Checking server…
		{/if}
	</footer>
</div>

{#snippet card(g: GameMeta)}
	{@const live = built.has(g.id)}
	{@const watch = live ? watchable(g.id) : null}
	{@const house = catalog?.games.find((x) => x.id === g.id)?.entry?.text?.house_text ?? null}
	<li class={['game', { live }]} style:--game={g.accent}>
		<div class="ghead">
			<span class="glyph" aria-hidden="true">
				<svg viewBox="0 0 24 24" width="30" height="30" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{@html g.glyph}</svg>
			</span>
			<span class="no" aria-label={g.number ? `Format ${g.number}` : 'Development'}>{g.number ? String(g.number).padStart(2, '0') : 'DEV'}</span>
		</div>
		<h3>{g.name}</h3>
		<p class="tagline">{g.tagline}</p>
		<p class="brings tiny">{g.brings}</p>
		{#if house}<HouseText text={house} title="The house text every model reads first" />{/if}
		<div class="gfoot">
			{#if live}
				<a class="button small primary" href={`/admin?new=${g.id}`} aria-label={`Create a ${g.name} match`}><Icon name="plus" size={14} /> Create</a>
				{#if watch}<a class="button small" href={`/watch/${watch.id}`} aria-label={`Watch ${watch.name}`}><Icon name="eye" size={14} /> Watch</a>{/if}
			{:else}
				<span class="soon tiny">Not built yet</span>
			{/if}
		</div>
	</li>
{/snippet}

<style>
	.runs,
	.slate {
		margin-top: 2.2rem;
	}
	.run-grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(14rem, 1fr));
		gap: 1rem;
	}
	.cards {
		list-style: none;
		padding: 0;
		margin: 0.8rem 0 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(15.5rem, 1fr));
		gap: 0.9rem;
	}
	.game {
		position: relative;
		display: grid;
		grid-template-rows: auto auto 1fr auto auto auto;
		gap: 0.3rem;
		padding: 0.95rem 1rem 0.9rem;
		border-radius: var(--radius);
		border: 1px solid var(--border);
		background: var(--surface);
		color: var(--text-3);
		overflow: hidden;
	}
	.game.live {
		color: var(--text);
		border-color: color-mix(in srgb, var(--game) 45%, var(--border));
		background:
			radial-gradient(140% 80% at 100% 0%, color-mix(in srgb, var(--game) 16%, transparent), transparent 55%),
			var(--surface);
		box-shadow: inset 0 3px 0 var(--game);
	}
	.ghead {
		display: flex;
		justify-content: space-between;
		align-items: flex-start;
	}
	.glyph {
		color: var(--text-3);
	}
	.live .glyph {
		color: var(--game);
	}
	.no {
		font: 800 1.5rem/1 var(--display);
		font-variant-numeric: tabular-nums;
		letter-spacing: -0.02em;
		opacity: 0.35;
	}
	.live .no {
		opacity: 0.6;
	}
	.game h3 {
		margin: 0.15rem 0 0;
		font-size: 1.08rem;
	}
	.tagline {
		margin: 0;
		font-size: 0.88rem;
		color: var(--text-2);
	}
	.game:not(.live) .tagline {
		color: var(--text-3);
	}
	.brings {
		margin: 0.2rem 0 0;
		color: var(--text-3);
	}
	.gfoot {
		display: flex;
		gap: 0.4rem;
		margin-top: 0.55rem;
		min-height: 1.9rem;
		align-items: center;
	}
	.soon {
		border: 1px dashed var(--border-strong);
		border-radius: 999px;
		padding: 0.1rem 0.55rem;
	}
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
	.model {
		font-family: var(--mono, ui-monospace, monospace);
	}
	.model.down {
		text-decoration: line-through;
		opacity: 0.7;
	}
</style>
