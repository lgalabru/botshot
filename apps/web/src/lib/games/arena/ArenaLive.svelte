<script lang="ts">
	// Fine Print and Stop Hunt in the registry: their live views are drawn from the feed's arena
	// state (`tick`/`event`), not a doc. On top they get the show kit's treatment: where the stage
	// is, a countdown to its end, and banners for stage starts and knockouts.
	import { onDestroy } from 'svelte';
	import FinePrintLive from '../../live/FinePrintLive.svelte';
	import { secondsLeft } from '../../live/model.ts';
	import StopHuntLive from '../../live/StopHuntLive.svelte';
	import Banner from '../../show/Banner.svelte';
	import Board, { type BoardRow } from '../../show/Board.svelte';
	import { pct } from '../../format.ts';
	import Ticker, { type TickerItem } from '../../show/Ticker.svelte';
	import Countdown from '../../show/Countdown.svelte';
	import { arenaMoment, freshMoments } from '../../show/moments.ts';
	import StageStrip from '../../show/StageStrip.svelte';
	import type { LiveProps } from '../types.ts';

	let { match, feed, viewer, seatName, rate, broadcast, replay }: LiveProps = $props();

	const live = $derived(feed.live);
	let now = $state(Date.now());
	const timer = setInterval(() => (now = Date.now()), 500);
	onDestroy(() => clearInterval(timer));

	let banner: ReturnType<typeof Banner> | undefined = $state();
	let seen: number | null = null;
	$effect(() => {
		const list = feed.events;
		const last = list.length ? list[list.length - 1].id : 0;
		if (seen == null || last < seen) {
			if (seen != null) banner?.clear();
			seen = last;
			return;
		}
		for (const m of freshMoments(list, seen, (e) => arenaMoment(e, seatName))) banner?.push(m);
		seen = last;
	});

	const leftMs = $derived.by(() => {
		if (!live) return null;
		if (live.resumes_at) return Math.max(0, Date.parse(live.resumes_at) - now);
		if (!live.steps) return null;
		return secondsLeft(live.step, live.steps, live.step_ms) * 1000;
	});
	const names = $derived(match.bracket?.rounds.map((r) => r.label) ?? []);

	// --- The broadcast frame: the show kit's board and crawl around the game's own view ---
	const isFp = $derived(match.game === 'fine_print');
	const baseline = (id: string) => match.seats.find((s) => s.id === id)?.kind === 'baseline';
	const knockedOut = $derived(new Set((live?.arenas ?? []).filter((a) => a.status === 'knocked_out').map((a) => a.seat_id)));
	const boardRows = $derived.by((): BoardRow[] => {
		void feed.version;
		const rows = (live?.leaderboard ?? []).filter((r) => !baseline(r.seat_id));
		return rows
			.map((r, i) => ({
				seat_id: r.seat_id,
				rank: r.rank ?? i + 1,
				value: r.value,
				label: isFp ? pct(r.value) : `$${Math.round(r.value).toLocaleString('en-US')}`,
				status: (knockedOut.has(r.seat_id) || match.seats.find((s) => s.id === r.seat_id)?.eliminated ? 'out' : 'in') as BoardRow['status']
			}))
			.sort((a, b) => (a.status === 'out' ? 1 : 0) - (b.status === 'out' ? 1 : 0) || b.value - a.value)
			.map((r, i) => ({ ...r, rank: r.status === 'out' ? null : i + 1 }));
	});
	// The crawl: what a viewer would want read out. Fine Print's models talk through `say`; the
	// stream of plain decisions, refusals and late answers stays in the event log.
	const tickerItems = $derived.by((): TickerItem[] => {
		const out: TickerItem[] = [];
		for (const e of feed.events) {
			if (e.kind === 'decision' || e.kind === 'rejected' || e.kind === 'late') {
				const say = e.decision?.say?.trim();
				if (e.kind === 'decision' && say) out.push({ id: e.id, kind: 'chat', text: `${seatName(e.seat_id)}: “${say}”`, seat_id: e.seat_id });
				continue;
			}
			out.push({ id: e.id, kind: e.kind === 'knockout' ? 'eliminated' : e.kind, text: e.text, seat_id: e.seat_id });
		}
		return out.slice(-40);
	});
	const tag = $derived(replay ? 'REPLAY' : match.phase === 'running' || match.phase === 'paused' ? 'LIVE' : match.phase === 'finished' ? 'FINAL' : 'LATEST');
</script>

{#if live}
	<div class={['arena', { broadcast }]}>
		<div class="strip">
			<StageStrip count={match.stage_count} current={live.stage} label={match.stage_label} phase={live.segment_label} {names} finished={match.phase === 'finished'} />
			<Countdown ms={leftMs} label={live.resumes_at ? 'break' : live.segment} size={broadcast ? 96 : 72} running={match.phase !== 'paused'} rate={live.resumes_at ? 1 : rate} />
		</div>
		{#if broadcast}
			<div class="bbody">
				<aside class="side">
					<Board rows={boardRows} seatName={(id) => seatName(id)} title={isFp ? 'Mean return' : 'Scores'} valueLabel={isFp ? 'Return' : 'Score'} dense={boardRows.length > 8} />
				</aside>
				<div class="main">
					{#if isFp}
						<FinePrintLive {live} events={feed.events} {match} version={feed.version} epoch={feed.epoch} mySeatId={viewer.seat_id} broadcast />
					{:else}
						<StopHuntLive {live} events={feed.events} {match} version={feed.version} epoch={feed.epoch} {now} mySeatId={viewer.seat_id} broadcast />
					{/if}
				</div>
			</div>
			<Ticker items={tickerItems} mode="crawl" label="Latest" {tag} />
		{:else}
			<div class="body">
				{#if match.game === 'fine_print'}
					<FinePrintLive {live} events={feed.events} {match} version={feed.version} epoch={feed.epoch} mySeatId={viewer.seat_id} />
				{:else}
					<StopHuntLive {live} events={feed.events} {match} version={feed.version} epoch={feed.epoch} {now} mySeatId={viewer.seat_id} />
				{/if}
			</div>
		{/if}
		<Banner bind:this={banner} />
	</div>
{/if}

<style>
	.arena {
		position: relative;
		display: grid;
		gap: 0.75rem;
	}
	.strip {
		display: flex;
		align-items: center;
		gap: 1rem;
		padding: 0.6rem 0.9rem;
		border-radius: var(--radius);
		background: var(--stage-bg);
		border: 1px solid var(--stage-line);
	}
	.strip > :global(:first-child) {
		flex: 1;
	}
	.broadcast {
		height: 100%;
		min-height: 0;
		padding: 1rem 1.25rem;
		grid-template-rows: auto minmax(0, 1fr) auto;
		background:
			radial-gradient(120% 90% at 0% 0%, color-mix(in srgb, var(--accent-game, var(--accent)) 8%, transparent), transparent 60%),
			var(--stage-bg);
		overflow: hidden;
	}
	.bbody {
		display: grid;
		grid-template-columns: 340px minmax(0, 1fr);
		grid-template-rows: minmax(0, 1fr);
		gap: 0.9rem;
		min-height: 0;
	}
	.side,
	.main {
		min-height: 0;
		min-width: 0;
		overflow: hidden;
	}
</style>
