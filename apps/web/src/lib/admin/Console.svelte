<script lang="ts">
	// The console for one match.
	import { onDestroy, onMount } from 'svelte';
	import { admin, describeFailure } from '../api/client.ts';
	import type { AdminAction, AdminSession, Catalog, MatchAdminView } from '../api/types.ts';
	import { loadCatalog } from '../catalog.ts';
	import ConfirmButton from '../components/ConfirmButton.svelte';
	import ErrorBox from '../components/ErrorBox.svelte';
	import FeedBadge from '../components/FeedBadge.svelte';
	import Icon, { type IconName } from '../components/Icon.svelte';
	import Loading from '../components/Loading.svelte';
	import PhaseBadge from '../components/PhaseBadge.svelte';
	import { LiveFeed } from '../feed/feed.svelte.ts';
	import LiveView from '../live/LiveView.svelte';
	import { ACTION_LABEL, actionConfirmation, DESTRUCTIVE, gameName, isLivePhase, stageName } from '../phase.ts';
	import JsonInspector from '../components/JsonInspector.svelte';
	import { makeAct, makeUpload } from '../games/act.ts';
	import { uiFor } from '../games/registry.ts';
	import ReplayPlayer from '../replay/ReplayPlayer.svelte';
	import MediaPanel from '../watch/MediaPanel.svelte';
	import EntriesPanel from './EntriesPanel.svelte';
	import SeatsPanel from './SeatsPanel.svelte';
	import SettingsPanel from './SettingsPanel.svelte';
	import Tabs from '../components/Tabs.svelte';

	let { matchId, adminKey, session }: { matchId: string; adminKey: string | null; session: AdminSession } = $props();

	let match = $state.raw<MatchAdminView | null>(null);
	let catalog = $state.raw<Catalog | null>(null);
	let loadError = $state<unknown>(null);
	let actionError = $state<string | null>(null);
	let acting = $state<AdminAction | null>(null);
	let feed = $state.raw<LiveFeed | null>(null);

	type Tab = 'seats' | 'entries' | 'live' | 'results' | 'replay' | 'media' | 'inspect' | 'settings';
	let tab = $state<Tab | null>(null);
	const TABS = $derived.by(() => {
		const list: { id: Tab; label: string }[] = [
			{ id: 'seats', label: 'Seats' },
			{ id: 'entries', label: 'Entries' },
			{ id: 'live', label: 'Live' },
			{ id: 'results', label: 'Results' }
		];
		if (match?.has_replay) list.push({ id: 'replay', label: 'Replay' });
		if (match?.media.length) list.push({ id: 'media', label: 'Files' });
		list.push({ id: 'inspect', label: 'Inspect' }, { id: 'settings', label: 'Settings' });
		return list;
	});

	function defaultTab(m: MatchAdminView): Tab {
		if (isLivePhase(m.phase)) return 'live';
		if (m.phase === 'finished' || m.phase === 'intermission') return 'results';
		return 'seats';
	}
	const shown = $derived(tab ?? (match ? defaultTab(match) : 'seats'));

	/** Keeps the newest copy: action responses and the feed both deliver the match. */
	function adopt(next: MatchAdminView) {
		if (!match || next.updated_at >= match.updated_at || next.phase !== match.phase) match = next;
	}

	async function load() {
		loadError = null;
		try {
			const [m, c] = await Promise.all([admin.get(adminKey, matchId), loadCatalog()]);
			match = m;
			catalog = c;
		} catch (e) {
			loadError = e;
		}
	}

	onMount(() => {
		load();
		// An organizer recognised by key shows it to the feed; one recognised by identity, or an
		// open server, asks for the admin tier by name.
		feed = new LiveFeed(matchId, () =>
			session.via === 'key' && adminKey ? { type: 'hello', token: adminKey } : { type: 'hello', as: 'admin' }
		);
	});
	onDestroy(() => feed?.close());

	// Follow the match through the feed. At the admin tier it is the full admin view; otherwise
	// (a server that did not grant the tier) the console asks again over HTTP.
	let lastFeedVersion = -1;
	$effect(() => {
		const data = feed?.data;
		if (!data || !data.match || data.version === lastFeedVersion) return;
		lastFeedVersion = data.version;
		if (data.tier === 'admin' && 'allowed_actions' in data.match) adopt(data.match as MatchAdminView);
		else if (match && data.match.updated_at > match.updated_at) admin.get(adminKey, matchId).then(adopt, () => {});
	});

	async function act(action: AdminAction) {
		if (!match) return;
		acting = action;
		actionError = null;
		try {
			const next = await admin.action(adminKey, match.id, action);
			match = next;
			if (action === 'start' || action === 'resume') tab = 'live';
		} catch (e) {
			actionError = describeFailure(e);
		} finally {
			acting = null;
		}
	}

	async function downloadRecord() {
		const blob = await admin.record(adminKey, matchId);
		const url = URL.createObjectURL(blob);
		const a = document.createElement('a');
		a.href = url;
		a.download = `${matchId}.record.jsonl`;
		document.body.append(a);
		a.click();
		a.remove();
		setTimeout(() => URL.revokeObjectURL(url), 10_000);
	}

	const ICON: Record<AdminAction, IconName> = {
		open_registration: 'door',
		lock: 'lock',
		unlock: 'unlock',
		start: 'play',
		pause: 'pause',
		resume: 'play',
		cancel_stage: 'x',
		cancel: 'x'
	};

	const blocked = $derived(match ? match.blockers.length > 0 : false);
	const primary = (a: AdminAction) => a === 'open_registration' || a === 'lock' || a === 'start' || a === 'resume';
	const isBlockable = (a: AdminAction) => a === 'lock' || a === 'start';
	const live = $derived(feed?.data.live ?? null);
	const game = $derived(catalog?.games.find((g) => g.id === match?.game) ?? null);
	const ui = $derived(match ? uiFor(match.game) : null);
	// Organizers act with their key; one recognised by identity sends none and the server knows them.
	const gameAct = $derived(makeAct(matchId, session.via === 'key' ? adminKey : null));
	const gameUpload = $derived(makeUpload(matchId, session.via === 'key' ? adminKey : null, { organizer: true }));
	const resultCount = $derived(match ? match.results.length + (match.module_results?.length ?? 0) : 0);
</script>

{#if loadError && !match}
	<ErrorBox error={loadError} title="Could not load the match" retry={load} />
{:else if !match || !catalog}
	<Loading label="Loading the match…" />
{:else}
	<header class="head card">
		<div class="title">
			<div>
				<div class="tiny muted"><a href="/admin">Matches</a> / {gameName(match.game)}</div>
				<h1>{match.name}</h1>
			</div>
			<div class="status">
				<PhaseBadge phase={match.phase} large />
				<span class="stage">
					{stageName(match)}{#if live && !live.segment_label.startsWith(match.stage_label)}{' · '}{live.segment_label}{/if}
				</span>
				{#if feed}<FeedBadge status={feed.status} problem={feed.problem} />{/if}
			</div>
		</div>

		<div class="actions" role="group" aria-label="Match actions">
			{#each match.allowed_actions as action (action)}
				{#if DESTRUCTIVE.has(action)}
					<ConfirmButton question={actionConfirmation(action, stageName(match, false))} confirmLabel={ACTION_LABEL[action]} onconfirm={() => act(action)} disabled={acting != null}>
						<Icon name={ICON[action]} />
						{ACTION_LABEL[action]}
					</ConfirmButton>
				{:else}
					<button
						class={{ primary: primary(action) }}
						disabled={acting != null || (isBlockable(action) && blocked)}
						aria-describedby={isBlockable(action) && blocked ? 'blockers' : undefined}
						onclick={() => act(action)}
					>
						<Icon name={ICON[action]} />
						{acting === action ? 'Working…' : ACTION_LABEL[action]}
					</button>
				{/if}
			{:else}
				<span class="small muted">No actions in this phase.</span>
			{/each}
			<a class="button ghost small watch" href={`/watch/${match.id}`} target="_blank" rel="noopener"><Icon name="eye" size={14} /> Public view</a>
		</div>

		{#if match.blockers.length && match.allowed_actions.some(isBlockable)}
			<div class="notice warn" id="blockers" role="status">
				<Icon name="alert" />
				<div>
					<strong>{match.allowed_actions.includes('lock') ? 'Cannot lock yet' : 'Cannot start yet'}:</strong>
					<ul>{#each match.blockers as b (b)}<li>{b}</li>{/each}</ul>
				</div>
			</div>
		{/if}
		{#if actionError}<div class="notice bad" role="alert"><Icon name="alert" /> {actionError}</div>{/if}
	</header>

	<Tabs
		label="Console sections"
		tabs={TABS.map((t) => ({
			...t,
			live: t.id === 'live' && isLivePhase(match!.phase),
			badge: t.id === 'results' && resultCount ? String(resultCount) : null
		}))}
		selected={shown}
		onselect={(id) => (tab = id as Tab)}
	>
		{#if shown === 'seats'}
			<SeatsPanel {match} {catalog} {adminKey} onchange={adopt} />
		{:else if shown === 'entries'}
			<EntriesPanel {match} {catalog} {adminKey} onchange={adopt} />
		{:else if shown === 'live' && feed}
			<LiveView {feed} {match} {game} act={gameAct} upload={gameUpload} showStatus={false} />
		{:else if shown === 'results' && ui}
			<ui.Results {match} download={downloadRecord} />
		{:else if shown === 'replay'}
			<ReplayPlayer {match} {game} organizer {adminKey} adminTier />
		{:else if shown === 'media'}
			<MediaPanel {matchId} media={match.media} />
		{:else if shown === 'inspect'}
			<section class="card stack" aria-label="Admin view of the feed">
				<p class="small muted">Everything the feed holds at the admin tier: the game's document (public, per-seat and admin parts) and the match. Read only.</p>
				<JsonInspector name="doc" value={feed?.data.doc ?? null} open />
				<JsonInspector name="match" value={match} />
			</section>
		{:else if shown === 'settings'}
			{#key match.id + match.phase}
				<SettingsPanel {match} {catalog} {adminKey} onchange={adopt} />
			{/key}
		{/if}
	</Tabs>
{/if}

<style>
	.head {
		display: grid;
		gap: 0.8rem;
	}
	.title {
		display: flex;
		justify-content: space-between;
		gap: 1rem;
		flex-wrap: wrap;
		align-items: flex-start;
	}
	.title h1 {
		margin: 0.1rem 0 0;
	}
	.status {
		display: flex;
		align-items: center;
		gap: 0.75rem;
		flex-wrap: wrap;
	}
	.stage {
		font-weight: 600;
	}
	.actions {
		display: flex;
		gap: 0.5rem;
		flex-wrap: wrap;
		align-items: center;
	}
	.watch {
		margin-left: auto;
	}
	.notice ul {
		margin: 0.2rem 0 0;
		padding-left: 1.1rem;
	}
</style>
