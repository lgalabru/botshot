<script lang="ts">
	// The live view shared by organizers, players and spectators, and by the replay player. It
	// draws whatever feed source it is handed (the WebSocket, or a replay through the same
	// reducer) with the game's components from the registry: a module game's `Live` from its doc,
	// an arena game's from its tick state, the `Lobby` before the first stage.
	import type { GameInfo, MatchView, SeatId } from '../api/types.ts';
	import Empty from '../components/Empty.svelte';
	import FeedBadge from '../components/FeedBadge.svelte';
	import Loading from '../components/Loading.svelte';
	import type { FeedSource } from '../feed/feed.svelte.ts';
	import { watchOnly, type Act, type Upload } from '../games/act.ts';
	import { isArenaGame } from '../games/meta.ts';
	import { uiFor } from '../games/registry.ts';
	import type { Viewer } from '../games/types.ts';
	import { stageName } from '../phase.ts';
	import type { Doc } from '../api/types.ts';
	import { assignSeats } from '../show/seats.ts';
	import BroadcastResult from './BroadcastResult.svelte';

	let {
		feed,
		match,
		mySeatId = null,
		showStatus = true,
		act = watchOnly,
		upload = undefined,
		replay = false,
		rate = 1,
		broadcast = false,
		game = null
	}: {
		feed: FeedSource;
		match: MatchView;
		mySeatId?: SeatId | null;
		/** Off where the page header already shows the feed's state. */
		showStatus?: boolean;
		/** How this viewer acts; spectators outside the crowd get a hint instead. */
		act?: Act;
		/** How this viewer sends a file to a live slot; absent for anyone who cannot. */
		upload?: Upload;
		replay?: boolean;
		/** Show time per wall second: a replay's speed (0 while paused). */
		rate?: number;
		/** The 1600×900 broadcast view: no status row, no controls. */
		broadcast?: boolean;
		game?: GameInfo | null;
	} = $props();

	const EMPTY_DOC: Doc = { stage: 0, clock_ms: 0, public: null, mine: null, admin: null, series: {}, events: [] };

	const data = $derived(feed.data);
	const ui = $derived(uiFor(match.game));
	const viewer = $derived<Viewer>({ tier: data.tier ?? 'public', seat_id: data.seatId ?? mySeatId, spectator_id: data.spectatorId });
	const arena = $derived(isArenaGame(match.game));
	const showing = $derived(arena ? data.live != null : data.doc != null);
	const preStage = $derived(match.phase === 'draft' || match.phase === 'registration' || (match.phase === 'locked' && match.stage === 0));
	// Give this match's seats distinct colours before anything draws them; redraw if the roster changes.
	const roster = $derived.by(() => {
		const ids = match.seats.map((s) => s.id);
		assignSeats(ids);
		return [...ids].sort().join(',');
	});
	const seatName = (id: string | null) => (id ? (match.seats.find((s) => s.id === id)?.name ?? id) : '');
</script>

<div class={['live-view', { broadcast }]}>
	{#if !broadcast && (showStatus || feed.status !== 'live' || match.phase === 'paused')}
		<div class="spread status-row">
			{#if showStatus && !replay}<FeedBadge status={feed.status} problem={feed.problem} />{/if}
			{#if feed.status !== 'live' && feed.problem}
				<span class="small muted">{feed.problem}</span>
				{#if feed.status === 'stopped'}<button class="small" onclick={() => feed.reconnect()}>Try again</button>{/if}
			{/if}
			{#if match.phase === 'paused'}<span class="tag warn">Clock held by the organizer</span>{/if}
		</div>
	{/if}

	{#if feed.status === 'connecting' && data.seq == null}
		<Loading label="Connecting to the live feed…" />
	{:else if showing}
		{#key roster}
			<div class={['stage-wrap', { stale: feed.status !== 'live' }]}>
				<ui.Live {match} doc={data.doc ?? EMPTY_DOC} {viewer} {act} {upload} {replay} feed={data} {seatName} {rate} {broadcast} />
			</div>
		{/key}
	{:else if !arena && preStage}
		<ui.Lobby {match} {game} {viewer} />
	{:else if arena && !preStage && match.standings.length && (match.phase === 'finished' || (broadcast && match.phase !== 'cancelled'))}
		<!-- Between rounds and at the end, a recording shows the standings, not an empty page. -->
		{#key roster}
			<BroadcastResult {match} {seatName} framed={!broadcast} />
		{/key}
	{:else}
		<Empty title="Nothing is live right now">
			{#if match.phase === 'draft' || match.phase === 'registration'}
				The first {match.stage_label.toLowerCase()} has not started. This view fills in when it does.
			{:else if match.phase === 'locked'}
				Entries are locked; {stageName(match)} starts when the organizer starts it.
			{:else if match.phase === 'intermission'}
				{stageName(match)} is next. Results so far are in Results.
			{:else if match.phase === 'finished'}
				The match is over. See the results{match.has_replay ? ', or watch the replay' : ''}.
			{:else if match.phase === 'cancelled'}
				The match was cancelled.
			{:else}
				Waiting for the feed to send the stage.
			{/if}
		</Empty>
	{/if}
</div>

<style>
	.live-view {
		display: grid;
		gap: 0.75rem;
	}
	/* The broadcast view is exactly the space it is given: every level is a one-track grid of
	   minmax(0, 1fr), so a long chat or event list scrolls inside its panel instead of growing the
	   stage past 900 px (which also pushed the banners, centred on the stage, out of frame). */
	.broadcast {
		height: 100%;
		min-height: 0;
		gap: 0;
		grid-template-rows: minmax(0, 1fr);
	}
	.broadcast .stage-wrap {
		height: 100%;
		min-height: 0;
		display: grid;
		grid-template-rows: minmax(0, 1fr);
	}
	.status-row {
		justify-content: flex-start;
		gap: 0.75rem;
	}
	.stale {
		opacity: 0.6;
		transition: opacity 0.3s;
	}
</style>
