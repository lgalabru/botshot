<script lang="ts">
	// The Pit, live. One layout for the spectator, the broadcast, a seat and the organizer: the
	// round and its beat clock across the top; the seats down the left, face up, each with its
	// target, spares and what it says against what it needs; the room in the centre with offers
	// as cards where they were made, and each seat's progress underneath; open offers, the deals
	// and the crowd down the right. At the reveal the room gives way to the dealer's solution;
	// when a round is over, to its finish. Below the stage a spectator gets the posting and
	// backing controls, a seat its own results and calls, and the organizer the admin panel.
	import { onDestroy } from 'svelte';
	import { prefersReducedMotion } from 'svelte/motion';
	import PriceChart, { type PriceLine } from '../../show/PriceChart.svelte';
	import { assignSeats, seatColor } from '../../show/seats.ts';
	import Moments from '../generic/Moments.svelte';
	import type { LiveProps } from '../types.ts';
	import AdminPanel from './AdminPanel.svelte';
	import CrowdBoard from './CrowdBoard.svelte';
	import CrowdPanel from './CrowdPanel.svelte';
	import DealFlight from './DealFlight.svelte';
	import Finish from './Finish.svelte';
	import Rail from './Rail.svelte';
	import RevealRing from './RevealRing.svelte';
	import Room from './Room.svelte';
	import SeatCard from './SeatCard.svelte';
	import SeatDock from './SeatDock.svelte';
	import Token from './Token.svelte';
	import TopBar from './TopBar.svelte';
	import type { Bag } from './types.ts';
	import { beatClock, extendTo, pitMoments, progressLines, readAdmin, readMine, readPublic, readSettings, roomItems, trimRoom } from './view.ts';

	let { match, doc, viewer, act, replay, seatName, rate, broadcast }: LiveProps = $props();

	const pub = $derived(readPublic(doc.public));
	const mine = $derived(readMine(doc.mine));
	const admin = $derived(viewer.tier === 'admin' ? readAdmin(doc.admin) : null);
	const settings = $derived(readSettings(match.settings));
	const phase = $derived(pub.clock.phase);
	const over = $derived(phase === 'over');
	const running = $derived(match.phase === 'running');
	const live = $derived((running || replay) && (phase === 'deal' || phase === 'trading'));
	const ticking = $derived(running && !over);
	$effect(() => assignSeats(pub.seats.map((s) => s.seat_id)));

	const clock = $derived(beatClock(pub, settings));
	const rank = $derived(new Map(pub.board.map((r) => [r.seat_id, r.rank])));
	const items = $derived(trimRoom(roomItems(pub, doc.events), broadcast ? 36 : 90));
	const dense = $derived(pub.seats.length > 8);
	const ids = $derived(pub.seats.map((s) => s.seat_id));
	const progress = $derived.by((): PriceLine[] => {
		const byId = progressLines(doc.series, ids);
		const to = phase === 'trading' ? (pub.beat ?? 0) : Math.max(0, ...[...byId.values()].map((l) => l.at(-1)?.[0] ?? 0));
		// Before the first beat there is no series yet: start each line at what the deal gave it,
		// one beat wide, so the axis does not fall back to an empty default range.
		return pub.seats.map((s) => {
			const have = byId.get(s.seat_id) ?? [];
			return { label: s.name, color: seatColor(s.seat_id), points: extendTo(have.length ? have : [[0, s.filled]], Math.max(1, to)) };
		});
	});
	const winnerId = $derived.by(() => {
		const e = doc.events.findLast((x) => x.kind === 'stage_ended');
		const w = (e?.data as { winner?: unknown } | null)?.winner;
		return typeof w === 'string' ? w : null;
	});
	const pick = (events: typeof doc.events, afterId: number) => pitMoments(events, afterId, seatName, settings.beat_ms);

	// A deal's moment on the two seat cards: what came in and went out, for a couple of seconds.
	let flashes = $state<Record<string, { key: number; gained: Bag; lost: Bag }>>({});
	let freshDeal = $state<number | null>(null);
	let seenDeal: number | null = null;
	const timers = new Set<ReturnType<typeof setTimeout>>();
	$effect(() => {
		const deals = pub.deals;
		const last = deals.reduce((m, d) => Math.max(m, d.id), 0);
		if (seenDeal == null || last < seenDeal) {
			seenDeal = last;
			return;
		}
		const fresh = deals.filter((d) => d.id > seenDeal!);
		seenDeal = last;
		if (!fresh.length || prefersReducedMotion.current) return;
		const next = { ...flashes };
		for (const d of fresh) {
			next[d.maker] = { key: d.id * 2, gained: d.got, lost: d.gave };
			next[d.taker] = { key: d.id * 2 + 1, gained: d.gave, lost: d.got };
		}
		flashes = next;
		freshDeal = last;
		const t = setTimeout(() => {
			flashes = {};
			freshDeal = null;
			timers.delete(t);
		}, 2400);
		timers.add(t);
	});
	onDestroy(() => {
		for (const t of timers) clearTimeout(t);
	});

	let stage: HTMLDivElement | undefined = $state();
	const controls = $derived(!replay && !broadcast && running);
	const mySeat = $derived(viewer.seat_id);
</script>

<div class={['frame', { broadcast }]}>
	<div class={['pit', { broadcast, over }]} bind:this={stage}>
		<TopBar {pub} {clock} {ticking} {rate} dealCount={pub.deals.length} />

		{#if over}
			<Finish {pub} {progress} results={match.module_results ?? []} {winnerId} events={doc.events} beatMs={settings.beat_ms} {seatName} mySeatId={mySeat} />
		{:else}
			<div class={['body', { dense }]}>
				<section class="seats" aria-label="Seats" style:--rows={Math.max(1, Math.ceil(pub.seats.length / 2))}>
					{#each pub.seats as s (s.seat_id)}
						<SeatCard
							seat={s}
							kinds={pub.kinds}
							room={pub.room}
							rank={rank.get(s.seat_id) ?? 0}
							{live}
							you={s.seat_id === mySeat}
							stake={pub.crowd.stakes[s.seat_id] ?? 0}
							flash={flashes[s.seat_id] ?? null}
							{dense}
						/>
					{/each}
				</section>

				<div class="centre">
					<section class={['roomwrap', { revealing: phase === 'reveal' && pub.solution }]} aria-label={phase === 'reveal' ? "The dealer's solution" : 'The room'}>
						{#if phase === 'reveal' && pub.solution}
							<RevealRing {pub} {seatName} />
						{:else}
							<header class="roomhead">
								<h3>The room</h3>
								<span class="sub">claims checked against the bags</span>
								<ul class="legend" aria-label="Token kinds">
									{#each pub.kinds as k (k.id)}
										<li title="{k.label}: {k.supply} in play"><Token kind={k.id} color={k.color} size={13} />{k.label}<small class="num">{k.supply}</small></li>
									{/each}
								</ul>
							</header>
							<Room {items} kinds={pub.kinds} {seatName} beat={pub.beat} {live} mySeatId={mySeat} scroll={!broadcast} />
						{/if}
					</section>
					<section class="progress" aria-label="Progress to target">
						<h3>Progress to target <span class="sub">target units held, beat by beat · {pub.seats[0]?.of ?? settings.bag_units} fills a target</span></h3>
						<PriceChart lines={progress} height={broadcast ? 112 : 120} label="Target units held by each seat, beat by beat" xFormat={(x) => (Number.isInteger(x) ? `b${x}` : '')} yFormat={(v) => (Number.isInteger(v) ? String(v) : '')} />
					</section>
				</div>

				<aside class="rail">
					<Rail {pub} {seatName} {live} scroll={!broadcast} {freshDeal} />
					<CrowdBoard {pub} {seatName} untilBeat={settings.back_until_beat} />
				</aside>
			</div>
		{/if}

		<DealFlight deals={pub.deals} kinds={pub.kinds} host={stage} />
		<Moments events={doc.events} stage={doc.stage} {seatName} {pick} />
	</div>
</div>

{#if !broadcast && (mine || admin)}
	<div class="dock">
		{#if mine?.kind === 'spectator'}
			<section class="card"><CrowdPanel me={mine} {pub} {settings} matchId={match.id} {act} enabled={controls} {rate} {seatName} /></section>
		{:else if mine?.kind === 'seat'}
			<section class="card"><SeatDock {mine} seat={pub.seats.find((s) => s.seat_id === mine.seat_id) ?? null} {pub} events={doc.events} {seatName} /></section>
		{/if}
		{#if admin}
			<section class="card"><AdminPanel {admin} {pub} {act} enabled={controls} {seatName} /></section>
		{/if}
	</div>
{/if}

<style>
	/* The layout follows the space the page gives the stage, not the window: the same view sits
	   in a narrow page column, a full-width page and the 1600×900 broadcast. */
	.frame {
		container: pit / inline-size;
	}
	.frame.broadcast {
		height: 100%;
		min-height: 0;
		display: grid;
	}
	.pit {
		position: relative;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.55rem;
		padding: 0.6rem;
		height: 880px;
		border-radius: var(--radius);
		background:
			radial-gradient(55% 45% at 50% 35%, color-mix(in srgb, #e2703a 8%, transparent), transparent 70%),
			var(--stage-bg);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	.pit.broadcast {
		height: 100%;
		border: none;
		border-radius: 0;
		padding: 0.55rem 0.8rem 0.7rem;
	}
	.body {
		display: grid;
		grid-template-columns: minmax(0, 36%) minmax(0, 1fr) minmax(0, 19.5rem);
		gap: 0.6rem;
		min-height: 0;
	}
	.seats {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		grid-template-rows: repeat(var(--rows), minmax(0, 1fr));
		gap: 0.45rem;
		min-height: 0;
		min-width: 0;
	}
	.centre {
		display: grid;
		grid-template-rows: minmax(0, 1fr) auto;
		gap: 0.55rem;
		min-height: 0;
		min-width: 0;
	}
	.roomwrap {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.4rem;
		min-height: 0;
		padding: 0.5rem 0.6rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	.roomwrap.revealing {
		grid-template-rows: minmax(0, 1fr);
		border-color: color-mix(in srgb, var(--gold) 50%, var(--stage-line));
	}
	.roomhead {
		display: flex;
		align-items: baseline;
		flex-wrap: wrap;
		gap: 0.2rem 0.5rem;
		min-width: 0;
	}
	h3 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
	}
	.sub {
		font-size: 0.66rem;
		font-weight: 600;
		letter-spacing: 0;
		text-transform: none;
		color: var(--text-3);
	}
	.legend {
		list-style: none;
		margin: 0 0 0 auto;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.15rem 0.6rem;
	}
	.legend li {
		display: inline-flex;
		align-items: center;
		gap: 0.2rem;
		font-size: 0.7rem;
		font-weight: 700;
		color: var(--text-2);
	}
	.legend small {
		color: var(--text-3);
		font-weight: 600;
	}
	.progress {
		display: grid;
		gap: 0.2rem;
		padding: 0.4rem 0.6rem 0.2rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
		overflow: hidden;
	}
	.progress h3 .sub {
		margin-left: 0.3rem;
	}
	.rail {
		display: grid;
		grid-template-rows: minmax(0, 1fr) minmax(0, 1.15fr) auto;
		gap: 0.55rem;
		min-height: 0;
		min-width: 0;
	}
	.dock {
		margin-top: 1rem;
		display: grid;
		gap: 1rem;
	}
	.dock > .card {
		margin-top: 0;
	}
	/* A laptop: the seats beside the room, the rail folds under them. */
	@container pit (max-width: 1340px) {
		.pit:not(.broadcast) {
			height: auto;
		}
		.pit:not(.broadcast) .body {
			grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
			grid-template-rows: auto auto;
		}
		.pit:not(.broadcast) .seats {
			grid-template-rows: none;
			grid-auto-rows: minmax(9.5rem, auto);
		}
		.pit:not(.broadcast) .centre {
			grid-template-rows: minmax(28rem, 1fr) auto;
		}
		/* The room's own length must not size the row, or a long round stretches every seat
		   card; the seats set the height and the room scrolls inside it. */
		.pit:not(.broadcast) .roomwrap {
			contain: size;
		}
		.pit:not(.broadcast) .rail {
			grid-column: 1 / -1;
			grid-template-columns: repeat(3, minmax(0, 1fr));
			grid-template-rows: 17rem;
		}
		.pit:not(.broadcast) :global(.rail > *) {
			grid-row: 1;
		}
	}
	/* A phone: one column, the room at a fixed height that scrolls. */
	@container pit (max-width: 760px) {
		.pit:not(.broadcast) {
			padding: 0.4rem;
		}
		.pit:not(.broadcast) .body {
			grid-template-columns: minmax(0, 1fr);
		}
		.pit:not(.broadcast) .seats {
			grid-template-columns: minmax(0, 1fr);
		}
		.pit:not(.broadcast) .centre {
			grid-template-rows: 30rem auto;
		}
		.pit:not(.broadcast) .rail {
			grid-column: auto;
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: auto;
		}
		.pit:not(.broadcast) :global(.rail > *) {
			grid-row: auto;
			max-height: 20rem;
		}
	}
</style>
