<script lang="ts">
	// The spectator's page for one match: live, results, the replay and the recording, and for a
	// game with a crowd, the way in. `?broadcast=1` draws only the stage at exactly 1600×900 for
	// recording; `?replay=1&t=…&speed=…&autoplay=1` opens the replay at a moment.
	import { onDestroy, onMount } from 'svelte';
	import { page } from '$app/state';
	import { admin, getMatch } from '../api/client.ts';
	import type { Catalog, GameInfo, MatchView } from '../api/types.ts';
	import { loadCatalog } from '../catalog.ts';
	import ErrorBox from '../components/ErrorBox.svelte';
	import FeedBadge from '../components/FeedBadge.svelte';
	import Loading from '../components/Loading.svelte';
	import PhaseBadge from '../components/PhaseBadge.svelte';
	import Tabs from '../components/Tabs.svelte';
	import { getAdminKey, spectatorFor, type HeldSpectator } from '../credentials.ts';
	import { LiveFeed } from '../feed/feed.svelte.ts';
	import { makeAct, watchOnly } from '../games/act.ts';
	import { gameMeta } from '../games/meta.ts';
	import { uiFor } from '../games/registry.ts';
	import LiveView from '../live/LiveView.svelte';
	import { gameName, isLivePhase, stageName } from '../phase.ts';
	import { replayParams } from '../replay/replay.ts';
	import ReplayPlayer from '../replay/ReplayPlayer.svelte';
	import CrowdJoin from './CrowdJoin.svelte';
	import MediaPanel from './MediaPanel.svelte';

	let { matchId }: { matchId: string } = $props();
	let match = $state.raw<MatchView | null>(null);
	let catalog = $state.raw<Catalog | null>(null);
	let error = $state<unknown>(null);
	let feed = $state.raw<LiveFeed | null>(null);
	// `?tab=recording` (or results, replay) opens that tab.
	let tab = $state<string | null>(page.url.searchParams.get('tab'));
	let spectator = $state<HeldSpectator | null>(null);
	let organizer = $state(false);

	const params = $derived(page.url.searchParams);
	const broadcast = $derived(params.get('broadcast') === '1');
	const deep = replayParams(page.url.searchParams);
	// A replay's header names the round being played, not the one the match ended on.
	let replayedAt = $state<MatchView | null>(null);

	async function load() {
		error = null;
		try {
			const [m, c] = await Promise.all([getMatch(matchId), loadCatalog().catch(() => null)]);
			match = m;
			catalog = c;
		} catch (e) {
			error = e;
		}
	}

	function connect(token: string | null) {
		feed?.close();
		feed = new LiveFeed(matchId, () => ({ type: 'hello', token }));
	}

	onMount(() => {
		load();
		spectator = spectatorFor(matchId);
		connect(spectator?.token ?? null);
		// Organizers may switch the replay to the admin tier; ask quietly whether this is one. Not
		// in the broadcast view, which has no such switch, and not without a key: a 401 is noise
		// in every visitor's console.
		const key = getAdminKey();
		if (!broadcast && key)
			admin.session(key).then(
			() => (organizer = true),
			() => {}
		);
	});
	onDestroy(() => feed?.close());

	$effect(() => {
		const m = feed?.data.match;
		if (m && (!match || m.updated_at >= match.updated_at || m.phase !== match.phase)) match = m;
	});

	function crowdChanged(next: HeldSpectator | null) {
		spectator = next;
		connect(next?.token ?? null);
	}

	const game = $derived<GameInfo | null>(catalog?.games.find((g) => g.id === match?.game) ?? null);
	const meta = $derived(match ? gameMeta(match.game) : null);
	const ui = $derived(match ? uiFor(match.game) : null);
	const videos = $derived(match?.media.filter((m) => m.content_type.startsWith('video/')) ?? []);
	const resultCount = $derived(match ? match.results.length + (match.module_results?.length ?? 0) : 0);
	const act = $derived(spectator ? makeAct(matchId, spectator.token) : watchOnly);
	const shown = $derived(
		tab ??
			(deep.replay && match?.has_replay
				? 'replay'
				: match && !isLivePhase(match.phase) && resultCount
					? 'results'
					: 'live')
	);
	const tabs = $derived(
		match
			? [
					{ id: 'live', label: 'Live', live: isLivePhase(match.phase) },
					{ id: 'results', label: 'Results', badge: resultCount ? String(resultCount) : null },
					...(match.has_replay ? [{ id: 'replay', label: 'Replay' }] : []),
					...(match.media.length ? [{ id: 'recording', label: videos.length ? 'Recording' : 'Files', badge: String(match.media.length) }] : [])
				]
			: []
	);
</script>

<svelte:head><title>{match ? `${match.name} · ` : ''}botshot</title></svelte:head>

{#if error && !match}
	<ErrorBox {error} title="Could not load this match" retry={load} />
{:else if !match}
	<Loading label="Loading the match…" />
{:else if broadcast}
	<!-- The recorded view: exactly 1600×900, nothing but the show. -->
	<div class="broadcast" style:--accent-game={ui?.accent}>
		<header class="bhead">
			{#if meta}<svg class="glyph" viewBox="0 0 24 24" width="30" height="30" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html meta.glyph}</svg>{/if}
			<div class="titles">
				<div class="game">{gameName(match.game)}{#if meta?.number}<span class="no">#{meta.number}</span>{/if}</div>
				<div class="name">{match.name}</div>
			</div>
			<div class="right">
				{#if deep.replay}<span class="tag info">REPLAY</span>{:else if match.phase === 'paused'}<span class="onair held">PAUSED</span>{:else if isLivePhase(match.phase)}<span class="onair">LIVE</span>{:else}<PhaseBadge phase={match.phase} />{/if}
				<span class="stage">{stageName(deep.replay && replayedAt ? replayedAt : match)}</span>
			</div>
		</header>
		<div class="bstage">
			{#if deep.replay && match.has_replay}
				<ReplayPlayer {match} {game} start={deep.t} speed={deep.speed} autoplay broadcast bind:at={replayedAt} />
			{:else if feed}
				<LiveView {feed} {match} {game} broadcast showStatus={false} {act} />
			{/if}
		</div>
	</div>
{:else}
	<div class="page">
		<header class="head">
			<div>
				<div class="tiny muted crumbs">
					<a href="/">Matches</a> /
					{#if meta}<svg class="mini" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke={meta.accent} stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{@html meta.glyph}</svg>{/if}
					{gameName(match.game)}
					{#if match.tags.includes('harness') && !isLivePhase(match.phase)}<span class="tag">recorded run</span>{/if}
				</div>
				<h1>{match.name}</h1>
			</div>
			<div class="row">
				{#if feed && shown === 'live'}<FeedBadge status={feed.status} problem={feed.problem} />{/if}
				<PhaseBadge phase={match.phase} large />
				<span class="small">{stageName(shown === 'replay' && replayedAt ? replayedAt : match)}</span>
			</div>
		</header>
		{#if game?.crowd}
			<div class="crowd-row"><CrowdJoin {matchId} crowd={game.crowd} phase={match.phase} held={spectator} onchange={crowdChanged} /></div>
		{/if}
		<Tabs label="Match" {tabs} selected={shown} onselect={(id) => (tab = id)}>
			{#if shown === 'live' && feed}
				<LiveView {feed} {match} {game} {act} showStatus={false} />
			{:else if shown === 'replay'}
				<ReplayPlayer {match} {game} {organizer} adminKey={getAdminKey()} start={deep.t} speed={deep.speed} autoplay={deep.autoplay} adminTier={deep.admin} bind:at={replayedAt} />
			{:else if shown === 'recording'}
				<MediaPanel {matchId} media={match.media} />
			{:else if ui}
				<ui.Results {match} />
			{/if}
		</Tabs>
	</div>
{/if}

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
	.crumbs {
		display: flex;
		align-items: center;
		gap: 0.35rem;
	}
	.mini {
		vertical-align: -2px;
	}
	.crowd-row {
		margin-top: 0.9rem;
	}
	.broadcast {
		width: 1600px;
		height: 900px;
		overflow: hidden;
		display: grid;
		grid-template-rows: 64px minmax(0, 1fr);
		background: var(--stage-bg);
	}
	.bhead {
		display: flex;
		align-items: center;
		gap: 0.9rem;
		padding: 0 1.5rem;
		background: linear-gradient(90deg, color-mix(in srgb, var(--accent-game, var(--accent)) 30%, var(--surface)), var(--surface) 55%);
		border-bottom: 2px solid var(--accent-game, var(--accent));
	}
	.glyph {
		color: var(--accent-game, var(--accent));
	}
	.titles {
		line-height: 1.15;
	}
	.game {
		font-size: 0.75rem;
		font-weight: 800;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.no {
		margin-left: 0.5rem;
		color: var(--accent-game, var(--accent));
	}
	.name {
		font-family: var(--display);
		font-size: 1.35rem;
		font-weight: 800;
	}
	.bhead .right {
		margin-left: auto;
		display: flex;
		align-items: center;
		gap: 0.9rem;
	}
	.stage {
		font-weight: 700;
		font-size: 1.05rem;
	}
	.onair {
		background: var(--live);
		color: #fff;
		font-weight: 800;
		letter-spacing: 0.16em;
		font-size: 0.8rem;
		padding: 0.25rem 0.6rem;
		border-radius: 4px;
		animation: onair 2s ease-in-out infinite;
	}
	.onair.held {
		background: var(--warn);
		color: #1a1200;
		animation: none;
	}
	.bstage {
		min-height: 0;
		display: grid;
		grid-template-rows: minmax(0, 1fr);
		overflow: hidden;
	}
	@keyframes onair {
		50% {
			opacity: 0.65;
		}
	}
</style>
