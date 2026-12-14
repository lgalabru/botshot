<script lang="ts">
	// Stop Hunt, live. One layout for the spectator, the broadcast, a seat and the organizer: the
	// round and the bout's clock across the top; the featured match as two corners, one market
	// each; every other match of the round in a strip below; the bracket and the crowd's pools on
	// the right. Before the bout the round's card takes the corners' place, after it the round's
	// results, and at the end the champion. A knockout, the bell and the corner tags come from the
	// show clock, so a late joiner or a scrubbed replay sees the same frame. Below the stage a
	// spectator gets the picks, a seat its two models and the organizer the admin panel.
	import { onDestroy, untrack } from 'svelte';
	import { assignSeats } from '../../show/seats.ts';
	import type { LiveProps } from '../types.ts';
	import AdminPanel from './AdminPanel.svelte';
	import Bell from './Bell.svelte';
	import BracketPanel from './BracketPanel.svelte';
	import Champion from './Champion.svelte';
	import Corner from './Corner.svelte';
	import FightCard from './FightCard.svelte';
	import KoBanner from './KoBanner.svelte';
	import PickPanel from './PickPanel.svelte';
	import Pools from './Pools.svelte';
	import RoundResults from './RoundResults.svelte';
	import SeatDock from './SeatDock.svelte';
	import Strip from './Strip.svelte';
	import TopBar from './TopBar.svelte';
	import {
		bellAt,
		bellHold,
		boutClock,
		champion,
		cornerTags,
		cornerView,
		featuredMatch,
		myMatch,
		fills,
		knockoutsAt,
		marketTrace,
		payoutText,
		poolOf,
		readAdmin,
		readMine,
		readPublic,
		readSettings,
		roundEndedAt,
		showResults,
		stepClock,
		stepPoints
	} from './view.ts';

	let { match, doc, viewer, act, replay, seatName, rate, broadcast }: LiveProps = $props();

	const pub = $derived(readPublic(doc.public));
	const mine = $derived(readMine(doc.mine));
	const admin = $derived(viewer.tier === 'admin' ? readAdmin(doc.admin) : null);
	const settings = $derived(readSettings(match.settings));
	const over = $derived(pub.clock.phase === 'over');
	const paused = $derived(match.phase === 'paused');
	const ticking = $derived((match.phase === 'running' || replay) && !over && !paused);
	$effect(() => assignSeats(pub.bracket.seeds.filter((s): s is string => s != null)));

	// The show clock runs on between updates at the replay's rate (0 while a replay is held), never
	// past the phase's end: in the result phase the game publishes nothing, and the bell and the
	// results need the clock moving. A change of rate keeps the time already run.
	let wall = $state(0);
	let base = $state({ at: 0, ms: 0, rate: 1 });
	$effect(() => {
		const ms = doc.clock_ms;
		const at = performance.now();
		base = { at, ms, rate };
		wall = at;
	});
	$effect(() => {
		const r = rate;
		untrack(() => {
			if (r === base.rate) return;
			const at = performance.now();
			base = { at, ms: base.ms + Math.max(0, (at - base.at) * base.rate), rate: r };
			wall = at;
		});
	});
	const timer = setInterval(() => {
		if (ticking) wall = performance.now();
	}, 200);
	onDestroy(() => clearInterval(timer));
	const ahead = $derived(ticking ? Math.max(0, Math.min(base.ms - doc.clock_ms + (wall - base.at) * base.rate, pub.clock.ends_in_ms ?? 0)) : 0);
	const now = $derived(doc.clock_ms + ahead);

	const clock = $derived(boutClock(pub, settings));
	const leftMs = $derived(clock.leftMs == null ? null : Math.max(0, clock.leftMs - ahead));
	// A team watches its own fight; everyone else, the match the game or the organizer puts on.
	const own = $derived(broadcast || replay ? null : myMatch(pub, viewer.seat_id));
	const feat = $derived(own?.match ?? featuredMatch(pub));
	const k = $derived(feat?.match ?? 0);
	const points = $derived(stepPoints(doc.series, k));
	const allFills = $derived(fills(doc.series, k));
	const corners = $derived((['a', 'b'] as const).map((c) => ({ v: cornerView(feat, c), trace: marketTrace(points, allFills, c) })));
	const kos = $derived(knockoutsAt(pub, now));
	const ko = $derived(kos.find((x) => x.match === k) ?? null);
	const hold = $derived(bellHold(settings.result_s * 1000));
	const bell = $derived(ko ? null : bellAt(feat, points, now, hold));
	const tags = $derived(ko || bell ? [] : cornerTags(doc.events, k, now));
	const endedAt = $derived(roundEndedAt(pub, doc.series));
	const champ = $derived(champion(pub));
	const view = $derived.by((): 'card' | 'fight' | 'results' | 'champion' => {
		if (over && champ) return 'champion';
		if (showResults(pub, endedAt, now, hold)) return 'results';
		if (pub.clock.phase === 'picks' || !feat?.markets) return 'card';
		return 'fight';
	});
	const others = $derived(pub.matches.filter((m) => m.match !== k));
	const pool = $derived(poolOf(pub, feat));
	const settled = $derived(feat ? payoutText(doc.events, feat.match) : null);
	const many = $derived(pub.matches.length > 4);
	let frameWidth = $state(1600);
	const wide = $derived(broadcast || frameWidth >= 900);
	const docked = $derived(!broadcast && (mine != null || admin != null));
	// The same width at which the layout below goes to one column.
	const inline = $derived(frameWidth <= 1000);

	const controls = $derived(!replay && !broadcast && match.phase === 'running');
</script>

<div class={['frame', { broadcast }]} bind:clientWidth={frameWidth}>
	<div class={['hunt', { broadcast, over, many }]}>
		<TopBar {pub} {clock} {leftMs} matchNo={view === 'fight' ? k : null} matchCount={pub.matches.length} {over} {paused} />

		<div class="body">
			<div class="stage" data-view={view}>
				{#if view === 'champion' && champ}
					<Champion {pub} seatId={champ} {seatName} />
				{:else if view === 'results'}
					<RoundResults {pub} stepMs={settings.step_ms} />
				{:else if view === 'card'}
					<FightCard {pub} leftMs={pub.clock.phase === 'picks' ? leftMs : null} fee={settings.bracket_fee} />
				{:else}
					<div class="corners">
						{#each corners as c, i (c.v.corner)}
							<Corner
								v={c.v}
								trace={c.trace}
								boutSteps={pub.bout_steps}
								step={pub.step}
								over={feat?.status === 'over'}
								tag={tags.find((t) => t.corner === c.v.corner) ?? null}
								ko={ko?.corner === c.v.corner ? ko : null}
								side={i === 0 ? 'left' : 'right'}
							/>
						{/each}
					</div>
					{#if ko}
						<!-- Over the other corner's chart, so the replay stays in view. -->
						<div class={['moment', ko.corner === 'a' ? 'on-right' : 'on-left']}><KoBanner {ko} {seatName} stepClock={stepClock(ko.step, settings.step_ms)} /></div>
					{:else if bell && feat}
						<div class="moment"><Bell {bell} match={feat} /></div>
					{/if}
				{/if}
			</div>

			{#if docked && inline}
				<!-- On a phone the picks come straight after the fight, not below a long bracket. -->
				<div class="dock inbody">{@render dockCards()}</div>
			{/if}

			<aside class="rail">
				<Pools {pool} crowd={pub.crowd} {seatName} {over} settled={settled} leaders={others.length && view !== 'card' ? (others.length > 5 ? 1 : 3) : 6} />
				{#if others.length && view !== 'card'}<Strip matches={others} {now} {over} />{/if}
			</aside>

			<div class="bracket">
				<BracketPanel {pub} {seatName} mySeatId={viewer.seat_id} mirror={wide} />
			</div>
		</div>
	</div>
</div>

{#snippet dockCards()}
	{#if mine?.kind === 'spectator'}
		<section class="card"><PickPanel me={mine} {pub} {settings} matchId={match.id} {act} enabled={controls} {seatName} /></section>
	{:else if mine?.kind === 'seat'}
		<section class="card"><SeatDock {mine} {pub} seatId={viewer.seat_id} timing={admin?.timing ?? null} {seatName} /></section>
	{/if}
	{#if admin}
		<section class="card"><AdminPanel {admin} {pub} {settings} {act} enabled={controls} {seatName} /></section>
	{/if}
{/snippet}

{#if docked && !inline}
	<div class="dock">{@render dockCards()}</div>
{/if}

<style>
	/* The layout follows the space the page gives the stage, not the window. */
	.frame {
		container: hunt / inline-size;
	}
	.frame.broadcast {
		height: 100%;
		min-height: 0;
		display: grid;
	}
	.hunt {
		position: relative;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.6rem;
		padding: 0.7rem;
		height: 880px;
		border-radius: var(--radius);
		background:
			radial-gradient(45% 55% at 25% 45%, color-mix(in srgb, var(--bad) 7%, transparent), transparent 70%),
			radial-gradient(45% 55% at 70% 45%, color-mix(in srgb, #6c8cff 6%, transparent), transparent 70%),
			var(--stage-bg);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	.hunt.broadcast {
		height: 100%;
		border: none;
		border-radius: 0;
		padding: 0.65rem 0.9rem 0.8rem;
	}
	.body {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 21rem);
		grid-template-rows: minmax(0, 1fr) 14rem;
		grid-template-areas:
			'stage rail'
			'bracket bracket';
		gap: 0.6rem;
		min-height: 0;
	}
	.many .body {
		grid-template-rows: minmax(0, 1fr) 16.5rem;
	}
	.stage {
		grid-area: stage;
		position: relative;
		display: grid;
		min-height: 0;
		min-width: 0;
	}
	.corners {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: 0.6rem;
		min-height: 0;
	}
	.moment {
		position: absolute;
		inset: 0;
		display: grid;
		place-items: center;
		padding-top: 9rem;
		pointer-events: none;
		z-index: 2;
	}
	.moment.on-left,
	.moment.on-right {
		padding-top: 12rem;
	}
	.moment.on-left {
		right: 50%;
	}
	.moment.on-right {
		left: 50%;
	}
	.rail {
		grid-area: rail;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.6rem;
		min-height: 0;
		min-width: 0;
	}
	.bracket {
		grid-area: bracket;
		display: grid;
		min-height: 0;
		min-width: 0;
	}
	.dock {
		margin-top: 1rem;
		display: grid;
		gap: 1rem;
		container: huntdock / inline-size;
	}
	.dock.inbody {
		grid-area: dock;
		margin-top: 0;
		min-width: 0;
	}
	.dock > .card {
		margin-top: 0;
	}
	/* A laptop: the rail narrows. */
	@container hunt (max-width: 1400px) {
		.hunt:not(.broadcast) .body {
			grid-template-columns: minmax(0, 1fr) minmax(0, 18rem);
		}
	}
	/* A tablet or a phone: one column; each panel takes its own height. */
	@container hunt (max-width: 1000px) {
		.hunt:not(.broadcast) {
			height: auto;
			padding: 0.45rem;
		}
		.hunt:not(.broadcast) .body {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: auto;
			grid-template-areas: 'stage' 'dock' 'rail' 'bracket';
		}
		.hunt:not(.broadcast) .stage {
			min-height: 34rem;
		}
		.hunt:not(.broadcast) .rail {
			grid-template-rows: auto auto;
		}
		.hunt:not(.broadcast) .bracket {
			min-height: 15rem;
		}
	}
	@container hunt (max-width: 760px) {
		.hunt:not(.broadcast) .corners {
			grid-template-columns: minmax(0, 1fr);
			grid-auto-rows: minmax(31rem, auto);
		}
		.hunt:not(.broadcast) .moment,
		.hunt:not(.broadcast) .moment.on-left,
		.hunt:not(.broadcast) .moment.on-right {
			left: 0;
			right: 0;
			padding-top: 4rem;
			place-items: start center;
		}
	}
</style>
