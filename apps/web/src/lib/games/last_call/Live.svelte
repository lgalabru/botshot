<script lang="ts">
	// Last Call, live. One layout for the spectator, the broadcast, a seat and the organizer: the
	// hand, the clock, the blind and who is still in across the top; the agents' race and their
	// calls on the left; the launch's chart in the middle with the question drawn on it and the
	// history of hands beneath; the three answers and the boards on the right. A seated spectator
	// gets the stake control in the right column, a seat its own dock and the organizer the admin
	// panel below the stage.
	import { assignSeats } from '../../show/seats.ts';
	import Moments from '../generic/Moments.svelte';
	import type { LiveProps } from '../types.ts';
	import AdminPanel from './AdminPanel.svelte';
	import AgentsPanel from './AgentsPanel.svelte';
	import AnswersPanel from './AnswersPanel.svelte';
	import Boards from './Boards.svelte';
	import ChartCard from './ChartCard.svelte';
	import Finish from './Finish.svelte';
	import HistoryStrip from './HistoryStrip.svelte';
	import SeatDock from './SeatDock.svelte';
	import StakePanel from './StakePanel.svelte';
	import TopBar from './TopBar.svelte';
	import {
		agentRows,
		answerRows,
		CARE_LINE,
		chartModel,
		finalResult,
		heldEvents,
		historyTiles,
		lcMoments,
		readAdmin,
		readMine,
		readPublic,
		readSettings,
		revealFor,
		tally
	} from './view.ts';

	let { match, doc, viewer, act, replay, seatName, rate, broadcast }: LiveProps = $props();

	const pub = $derived(readPublic(doc.public));
	const mine = $derived(readMine(doc.mine));
	const admin = $derived(viewer.tier === 'admin' ? readAdmin(doc.admin) : null);
	const settings = $derived(readSettings(match.settings));
	const phase = $derived(pub.clock.phase);
	const over = $derived(phase === 'over' || match.phase === 'finished');
	const ticking = $derived(match.phase === 'running' && !over);
	$effect(() => assignSeats(pub.agents.map((a) => a.seat_id)));

	const chart = $derived(pub.hand ? chartModel(pub.hand, revealFor(doc.series, pub.hand.number)) : null);
	// The answer is drawn only once the hour has played: during playback the chart tells it.
	const settled = $derived(phase === 'payout' || phase === 'break' ? pub.payout : null);
	const rows = $derived(answerRows(pub.prior, pub.pool, settled && !settled.returned ? settled.answer : null));
	const agents = $derived(agentRows(pub));
	const tiles = $derived(historyTiles(pub.history));
	const result = $derived(finalResult(match.module_results));
	const ended = $derived.by(() => {
		const e = doc.events.findLast((x) => x.kind === 'stage_ended');
		return e ? { text: e.text, data: (e.data ?? {}) as { winner?: string | null; best_human?: string | null; by?: string; hands?: number } } : null;
	});

	const controls = $derived(!replay && !broadcast && match.phase === 'running');
	const spectator = $derived(mine?.kind === 'spectator' ? mine : null);
	const momentEvents = $derived(heldEvents(doc.events, phase));
	const pick = (events: typeof doc.events, afterId: number) => lcMoments(events, afterId, pub.agents);
</script>

<div class={['frame', { broadcast }]}>
	<div class={['lc', { broadcast, over, playing: !!spectator && !broadcast }]}>
		<TopBar {pub} {settings} {ticking} {rate} {over} />

		{#if over}
			<Finish {pub} {agents} {ended} {result} {seatName} mySeatId={viewer.seat_id} {tiles} count={tally(doc.series)} />
		{:else}
			<div class="body">
				<div class="left">
					<AgentsPanel {agents} {phase} hand={pub.hand?.number ?? 0} mySeatId={viewer.seat_id} counts={pub.counts} />
				</div>
				<div class="center">
					<ChartCard hand={pub.hand} {chart} {phase} prior={pub.prior} payout={settled} played={pub.history.at(-1)?.hand ?? 0} />
					<HistoryStrip {tiles} prior={pub.prior} count={tally(doc.series)} />
				</div>
				<aside class="right">
					{#if spectator && !broadcast}
						<StakePanel me={spectator} {pub} matchId={match.id} {act} enabled={controls} />
					{/if}
					<AnswersPanel {rows} {pub} {phase} payout={settled} {chart} compact={!!spectator && !broadcast && phase === 'betting'} />
					<Boards crowd={pub.crowd_board} field={pub.field} counts={pub.counts} me={spectator} />
				</aside>
			</div>
		{/if}

		<p class="care">{CARE_LINE}</p>
		<Moments events={momentEvents} stage={doc.stage} {seatName} {pick} />
	</div>
</div>

{#if !broadcast && ((mine && mine.kind === 'seat') || admin)}
	<div class="dock">
		{#if mine?.kind === 'seat'}
			<section class="card"><SeatDock {mine} {match} agent={pub.agents.find((a) => a.seat_id === mine.seat_id) ?? null} {pub} events={doc.events} /></section>
		{/if}
		{#if admin}
			<section class="card"><AdminPanel {admin} {pub} {settings} {act} enabled={controls} {seatName} /></section>
		{/if}
	</div>
{/if}

<style>
	/* The layout follows the space the page gives the stage, not the window: the same view sits in
	   a narrow page column, a full-width page, a phone and the 1600×900 broadcast. */
	.frame {
		container: lc / inline-size;
	}
	.frame.broadcast {
		height: 100%;
		min-height: 0;
		display: grid;
	}
	.lc {
		position: relative;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr) auto;
		gap: 0.6rem;
		padding: 0.7rem;
		height: 880px;
		border-radius: var(--radius);
		background:
			radial-gradient(55% 45% at 50% 35%, color-mix(in srgb, #b9862f 9%, transparent), transparent 70%),
			var(--stage-bg);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	.lc.broadcast {
		height: 100%;
		border: none;
		border-radius: 0;
		padding: 0.6rem 0.9rem 0.4rem;
	}
	.body {
		display: grid;
		grid-template-columns: minmax(0, 23rem) minmax(0, 1fr) minmax(0, 26rem);
		gap: 0.7rem;
		min-height: 0;
	}
	.left,
	.center,
	.right {
		display: grid;
		gap: 0.6rem;
		min-height: 0;
		min-width: 0;
	}
	.center {
		grid-template-rows: minmax(0, 1fr) auto;
	}
	.right {
		grid-template-rows: auto auto minmax(0, 1fr);
		align-content: start;
	}
	.lc:not(.playing) .right {
		grid-template-rows: auto minmax(0, 1fr);
	}
	.care {
		margin: 0;
		font-size: 0.72rem;
		color: var(--text-3);
		text-align: center;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.dock {
		margin-top: 1rem;
		display: grid;
		gap: 1rem;
	}
	.dock > .card {
		margin-top: 0;
	}
	/* A laptop: the agents fold under the chart. */
	@container lc (max-width: 1360px) {
		.lc:not(.broadcast) {
			height: auto;
		}
		.lc:not(.broadcast) .body {
			grid-template-columns: minmax(0, 1fr) minmax(0, 24rem);
			grid-template-areas: 'center right' 'left left';
		}
		.lc:not(.broadcast) .center {
			grid-area: center;
			grid-template-rows: 34rem auto;
		}
		.lc:not(.broadcast) .right {
			grid-area: right;
		}
		.lc:not(.broadcast) .left {
			grid-area: left;
		}
	}
	/* A phone: one column. The stake control comes right after the chart, under the thumb. */
	@container lc (max-width: 760px) {
		/* One column on a phone: the page scrolls, so nothing is held to the desktop height. */
		.lc:not(.broadcast) {
			height: auto;
			padding: 0.4rem;
			gap: 0.45rem;
		}
		.lc:not(.broadcast) .body {
			display: flex;
			flex-direction: column;
			gap: 0.45rem;
		}
		.lc:not(.broadcast) .body :global(> *),
		.lc:not(.broadcast) .center > :global(*),
		.lc:not(.broadcast) .right > :global(*) {
			flex: none;
		}
		.lc:not(.broadcast) .center,
		.lc:not(.broadcast) .right {
			display: contents;
		}
		.lc:not(.broadcast) .center > :global(:first-child) {
			order: 1;
		}
		.lc:not(.broadcast) .right > :global(:nth-child(1)) {
			order: 2;
		}
		.lc:not(.broadcast) .right > :global(:nth-child(2)) {
			order: 3;
		}
		.lc:not(.broadcast) .center > :global(:nth-child(2)) {
			order: 4;
		}
		.lc:not(.broadcast) .left {
			order: 5;
		}
		.lc:not(.broadcast) .right > :global(:nth-child(3)) {
			order: 6;
		}
		.care {
			white-space: normal;
		}
	}
</style>
