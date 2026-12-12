<script lang="ts">
	// The live view shared by organizers, players and spectators, fed by the WebSocket.
	import type { MatchView, SeatId } from '../api/types.ts';
	import Empty from '../components/Empty.svelte';
	import FeedBadge from '../components/FeedBadge.svelte';
	import Loading from '../components/Loading.svelte';
	import type { LiveFeed } from '../feed/feed.svelte.ts';
	import { stageName } from '../phase.ts';
	import FinePrintLive from './FinePrintLive.svelte';
	import StopHuntLive from './StopHuntLive.svelte';

	let {
		feed,
		match,
		mySeatId = null,
		showStatus = true
	}: {
		feed: LiveFeed;
		match: MatchView;
		mySeatId?: SeatId | null;
		/** Off where the page header already shows the feed's state. */
		showStatus?: boolean;
	} = $props();

	let now = $state(Date.now());
	$effect(() => {
		const timer = setInterval(() => (now = Date.now()), 500);
		return () => clearInterval(timer);
	});

	const data = $derived(feed.data);
	const live = $derived(data.live);
</script>

<div class="live-view">
	<div class="spread status-row">
		{#if showStatus}<FeedBadge status={feed.status} problem={feed.problem} />{/if}
		{#if feed.status !== 'live' && feed.problem}
			<span class="small muted">{feed.problem}</span>
			{#if feed.status === 'stopped'}<button class="small" onclick={() => feed.reconnect()}>Try again</button>{/if}
		{/if}
		{#if match.phase === 'paused'}<span class="tag warn">Clock held by the organizer</span>{/if}
	</div>

	{#if feed.status === 'connecting' && data.seq == null}
		<Loading label="Connecting to the live feed…" />
	{:else if live}
		<div class={{ stale: feed.status !== 'live' }}>
			{#if match.game === 'fine_print'}
				<FinePrintLive {live} events={data.events} {match} version={data.version} epoch={data.epoch} {mySeatId} />
			{:else}
				<StopHuntLive {live} events={data.events} {match} version={data.version} epoch={data.epoch} {now} {mySeatId} />
			{/if}
		</div>
	{:else}
		<Empty title="Nothing is live right now">
			{#if match.phase === 'draft' || match.phase === 'registration'}
				The first {match.stage_label.toLowerCase()} has not started. This view fills in when it does.
			{:else if match.phase === 'locked'}
				Entries are locked; {stageName(match)} starts when the organizer starts it.
			{:else if match.phase === 'intermission'}
				{stageName(match)} is next. Results so far are in Results.
			{:else if match.phase === 'finished'}
				The match is over. See the results.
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
	.status-row {
		justify-content: flex-start;
		gap: 0.75rem;
	}
	.stale {
		opacity: 0.6;
		transition: opacity 0.3s;
	}
</style>
