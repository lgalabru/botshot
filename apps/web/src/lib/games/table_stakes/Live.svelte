<script lang="ts">
	// Table Stakes, live. One layout for the spectator, the broadcast, a seat and the organizer:
	// the hand and the blind clock across the top, the card table in the middle with the book
	// against the true sum, the bust pool, table talk and the tape down the right, and stacks by
	// hand underneath. Below the stage a spectator gets the betting controls, a seat its own
	// orders and limit, and the organizer the admin panel.
	import { prefersReducedMotion } from 'svelte/motion';
	import ChatFeed from '../../show/ChatFeed.svelte';
	import { assignSeats } from '../../show/seats.ts';
	import Moments from '../generic/Moments.svelte';
	import type { LiveProps } from '../types.ts';
	import AdminPanel from './AdminPanel.svelte';
	import CrowdPanel from './CrowdPanel.svelte';
	import Finish from './Finish.svelte';
	import PoolPanel from './PoolPanel.svelte';
	import SeatDock from './SeatDock.svelte';
	import Strip from './Strip.svelte';
	import Table from './Table.svelte';
	import Tape from './Tape.svelte';
	import TopBar from './TopBar.svelte';
	import {
		blindClock,
		chatLines,
		finalResult,
		flipStepMs,
		handHistory,
		heldEvents,
		liveSettlement,
		nextFloor,
		poolRows,
		readAdmin,
		readMine,
		readPublic,
		readSettings,
		seatPlaces,
		stackLines,
		tableMoments,
		tapeRows
	} from './view.ts';

	let { match, doc, viewer, act, replay, seatName, rate, broadcast }: LiveProps = $props();

	const pub = $derived(readPublic(doc.public));
	const mine = $derived(readMine(doc.mine));
	const admin = $derived(viewer.tier === 'admin' ? readAdmin(doc.admin) : null);
	const settings = $derived(readSettings(match.settings));
	const now = $derived(doc.clock_ms);
	const over = $derived(pub.clock.phase === 'over');
	const ticking = $derived(match.phase === 'running' && !over);
	$effect(() => assignSeats(pub.seats.map((s) => s.seat_id)));

	const places = $derived(seatPlaces(pub, settings));
	const blind = $derived(blindClock(pub, settings, doc.events, now));
	const floor = $derived(nextFloor(pub, settings.max_width));
	const pool = $derived(poolRows(pub.crowd, places));
	const tape = $derived(tapeRows(pub.tape, pub.sum, 9));
	const chat = $derived(chatLines(doc.events, seatName, 40));
	const ids = $derived(pub.seats.map((s) => s.seat_id));
	// Banners, the hand list and the stacks chart wait until a settlement's cards have turned, so
	// they do not give the sum away.
	// Derived, not set in an effect, so the moments never see the settlement before the hold.
	const settling = $derived(liveSettlement(pub));
	let releasedHand = $state<number | null>(null);
	const holdHand = $derived(settling && !prefersReducedMotion.current && settling.hand !== releasedHand ? settling.hand : null);
	const holdCards = $derived(settling ? Object.keys(settling.numbers).length : 0);
	const holdMs = $derived(flipStepMs(settings.settle_ms, holdCards) * holdCards + 900);
	$effect(() => {
		const hand = holdHand;
		if (hand == null) return;
		const timer = setTimeout(() => (releasedHand = hand), holdMs);
		return () => clearTimeout(timer);
	});
	const stacks = $derived.by(() => {
		const byId = stackLines(doc.series, ids);
		const shown = (points: [number, number][]) => (holdHand == null ? points : points.filter(([hand]) => hand !== holdHand));
		return pub.seats.map((s) => ({ seat_id: s.seat_id, name: s.name, points: shown(byId.get(s.seat_id) ?? []) }));
	});
	const hands = $derived(handHistory(doc.series, 5).filter((h) => h.hand !== holdHand).slice(0, 4));
	const result = $derived(finalResult(match.module_results));
	const ended = $derived.by(() => {
		const e = doc.events.findLast((x) => x.kind === 'stage_ended');
		const d = (e?.data ?? null) as { winner?: string | null; by?: string; hands?: number } | null;
		return d ? { winner: d.winner ?? null, by: d.by ?? 'bell', hands: d.hands ?? pub.hand, text: e?.text ?? '' } : null;
	});

	const controls = $derived(!replay && !broadcast && match.phase === 'running');
	const momentEvents = $derived(heldEvents(doc.events, holdHand));
	const pick = (events: typeof doc.events, afterId: number) => tableMoments(events, afterId, seatName, pub.seats, settings.max_width);
</script>

<div class={['frame', { broadcast }]}>
	<div class={['ts', { broadcast, over }]}>
		<TopBar {pub} {settings} {blind} {ticking} {rate} />

		{#if over}
			<Finish {pub} {stacks} {ended} {result} {seatName} mySeatId={viewer.seat_id} />
		{:else}
			<div class="body">
				<div class="main">
					<div class="tablewrap">
						<Table {pub} {places} {now} settleMs={settings.settle_ms} {floor} mySeatId={viewer.seat_id} {seatName} />
					</div>
					<Strip lines={stacks} {hands} floor={blind.floor} height={84} />
				</div>
				<aside class="rail">
					<PoolPanel crowd={pub.crowd} rows={pool} {over} />
					<section class="chat" aria-label="Table talk">
						<h3>Table talk <span class="sub">claims are checked against the cards</span></h3>
						<ChatFeed messages={chat} mySeatId={viewer.seat_id} limit={30} label="Table talk" />
					</section>
					<Tape rows={tape} {seatName} hand={pub.hand} />
				</aside>
			</div>
		{/if}

		<Moments events={momentEvents} stage={doc.stage} {seatName} {pick} />
	</div>
</div>

{#if !broadcast && (mine || admin)}
	<div class="dock">
		{#if mine?.kind === 'spectator'}
			<section class="card"><CrowdPanel me={mine} {pub} {settings} matchId={match.id} {act} enabled={controls} {rate} /></section>
		{:else if mine?.kind === 'seat'}
			<section class="card"><SeatDock {mine} seat={pub.seats.find((s) => s.seat_id === mine.seat_id) ?? null} {pub} events={doc.events} /></section>
		{/if}
		{#if admin}
			<section class="card"><AdminPanel {admin} {pub} {settings} {act} enabled={controls} {seatName} /></section>
		{/if}
	</div>
{/if}

<style>
	/* The layout follows the space the page gives the stage, not the window: the same view sits
	   in a narrow page column, a full-width page and the 1600×900 broadcast. */
	.frame {
		container: ts / inline-size;
	}
	.frame.broadcast {
		height: 100%;
		min-height: 0;
		display: grid;
	}
	.ts {
		position: relative;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.6rem;
		padding: 0.7rem;
		height: 860px;
		border-radius: var(--radius);
		background:
			radial-gradient(60% 50% at 30% 40%, color-mix(in srgb, #1f9d55 10%, transparent), transparent 70%),
			var(--stage-bg);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	.ts.broadcast {
		height: 100%;
		border: none;
		border-radius: 0;
		padding: 0.6rem 0.9rem 0.8rem;
	}
	.body {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 25rem);
		gap: 0.7rem;
		min-height: 0;
	}
	.main {
		display: grid;
		grid-template-rows: minmax(0, 1fr) 7.4rem;
		gap: 0.6rem;
		min-height: 0;
		min-width: 0;
	}
	.tablewrap {
		display: grid;
		min-height: 0;
	}
	.rail {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr) 15rem;
		gap: 0.6rem;
		min-height: 0;
		min-width: 0;
	}
	.chat {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.3rem;
		min-height: 0;
		padding: 0.5rem 0.6rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	.chat h3 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.chat .sub {
		margin-left: 0.4rem;
		font-size: 0.66rem;
		font-weight: 600;
		letter-spacing: 0;
		text-transform: none;
		color: var(--text-3);
	}
	.chat :global(.chat) {
		gap: 0.3rem;
	}
	.chat :global(.text) {
		font-size: 0.82rem;
	}
	.chat :global(.from) {
		font-size: 0.68rem;
	}
	.chat :global(.bubble) {
		padding: 0.25rem 0.5rem 0.3rem;
	}
	.dock {
		margin-top: 1rem;
		display: grid;
		gap: 1rem;
	}
	/* The grid gap spaces the cards; the site's stacked-card margin would double it. */
	.dock > .card {
		margin-top: 0;
	}
	/* A laptop: the right column folds under the table. */
	@container ts (max-width: 1340px) {
		.ts:not(.broadcast) {
			height: auto;
		}
		.ts:not(.broadcast) .body {
			grid-template-columns: minmax(0, 1fr);
		}
		.ts:not(.broadcast) .main {
			grid-template-rows: 40rem 8.4rem;
		}
		.ts:not(.broadcast) .rail {
			grid-template-columns: repeat(3, minmax(0, 1fr));
			grid-template-rows: 18rem;
		}
	}
	/* A phone: seats stack in two columns around the book; panels at their own height. */
	@container ts (max-width: 760px) {
		.ts:not(.broadcast) {
			padding: 0.45rem;
		}
		.ts:not(.broadcast) .main {
			grid-template-rows: auto auto;
		}
		.ts:not(.broadcast) .rail {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: auto 18rem 15rem;
		}
	}
</style>
