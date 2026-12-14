<script lang="ts">
	// Fine Print, live. One layout for the spectator, the broadcast, a seat and the organizer: the
	// heat, the time left, the leader and the money across the top; the board on the left; two
	// prompts side by side in the middle (the leader's and the latest post's, or one a viewer
	// pinned), a fresh rewrite drawn as a diff, the market as a strip under them; the crowd's ten
	// lines with the pot and the picks on the right; what the models said along the bottom. Below
	// the stage a spectator gets the overwrite form and the picks, a seat its console and the
	// organizer the admin panel.
	import { untrack } from 'svelte';
	import { assignSeats } from '../../show/seats.ts';
	import type { LiveProps } from '../types.ts';
	import AdminPanel from './AdminPanel.svelte';
	import Board from './Board.svelte';
	import CrowdColumn from './CrowdColumn.svelte';
	import MarketStrip from './MarketStrip.svelte';
	import Moments from './Moments.svelte';
	import PromptCard from './PromptCard.svelte';
	import SayStrip from './SayStrip.svelte';
	import SeatConsole from './SeatConsole.svelte';
	import SpectatorConsole from './SpectatorConsole.svelte';
	import TopBar from './TopBar.svelte';
	import {
		boardLines,
		crowdNotice,
		crowdRows,
		featured,
		marketStrip,
		nameOrFan,
		pickRows,
		readAdmin,
		readMine,
		readPrompts,
		readPublic,
		readSettings,
		sayings,
		spectatorNames,
		topLine
	} from './view.ts';

	let { match, doc, viewer, act, replay, seatName, rate, broadcast }: LiveProps = $props();

	const pub = $derived(readPublic(doc.public));
	const mine = $derived(readMine(doc.mine));
	const admin = $derived(viewer.tier === 'admin' ? readAdmin(doc.admin) : null);
	const settings = $derived(readSettings(match.settings));
	const prompts = $derived(readPrompts(doc.series));
	const now = $derived(doc.clock_ms);
	const over = $derived(pub.clock.phase === 'over');
	const ticking = $derived(match.phase === 'running' && !over && rate > 0);
	$effect(() => assignSeats(pub.seats.map((s) => s.seat_id)));

	// Show time since the document was last written, so countdowns drawn as text (a line's hold,
	// the picks closing) move between updates. Countdown components keep their own time.
	let since = $state(0);
	let docAt = 0;
	$effect(() => {
		void now;
		untrack(() => {
			docAt = performance.now();
			since = 0;
		});
	});
	$effect(() => {
		if (!ticking) return;
		const r = rate;
		const timer = setInterval(() => (since = (performance.now() - docAt) * r), 250);
		return () => clearInterval(timer);
	});

	// A viewer's own choices: a seat pinned beside the leader, and diffs asked for on demand.
	let pinned = $state<string | null>(null);
	let diffFor = $state<Set<string>>(new Set());
	const togglePin = (id: string) => (pinned = pinned === id ? null : id);
	const toggleDiff = (id: string) => {
		const next = new Set(diffFor);
		if (next.has(id)) next.delete(id);
		else next.add(id);
		diffFor = next;
	};

	const cards = $derived(featured(pub, prompts, now + since, { pinned, diffFor }));
	const top = $derived(topLine(pub, settings, since));
	const lines = $derived(boardLines(pub));
	const names = $derived(spectatorNames(doc.events));
	const fanName = (id: string) => nameOrFan(names, id) ?? id;
	const me = $derived(mine?.kind === 'spectator' ? mine : null);
	const rows = $derived(pub.crowd ? crowdRows(pub.crowd, now + since, names, me?.spectator_id ?? null) : []);
	const picks = $derived(pickRows(pub));
	const notice = $derived(over ? null : crowdNotice(doc.events, now + since));
	const strip = $derived(marketStrip(doc.series, pub.heat?.n ?? null));
	const said = $derived(sayings(pub));
	const crowdSeat = $derived(pub.crowd ? (pub.seats.find((s) => s.seat_id === pub.crowd!.seat_id) ?? null) : null);
	const crowdRank = $derived(pub.crowd ? (pub.board.find((r) => r.seat_id === pub.crowd!.seat_id)?.rank ?? null) : null);
	const mySeat = $derived(viewer.seat_id ? (pub.seats.find((s) => s.seat_id === viewer.seat_id) ?? null) : null);

	const controls = $derived(!replay && !broadcast && match.phase === 'running');
	// Choosing is the viewer's own business, so it works in a replay too; the broadcast has no
	// pointer.
	const choosing = $derived(!broadcast);
	let chosenLine = $state<number | null>(null);
	// On a phone the boxes grow with their text, so text stays at reading size instead of filling.
	let width = $state(1600);
	const narrow = $derived(!broadcast && width < 700);
</script>

<div class={['frame', { broadcast }]} bind:clientWidth={width}>
	<div class={['fp', { broadcast, over, nocrowd: !pub.crowd, dense: pub.seats.length > 9 }]}>
		<TopBar {top} {pub} {settings} {ticking} {rate} {since} />

		<div class="body">
			<div class="board">
				<Board {lines} phase={pub.clock.phase} {pinned} onpin={choosing ? togglePin : null} mySeatId={viewer.seat_id} {seatName} leaderId={cards[0]?.seat_id ?? null} />
			</div>

			<div class="prompts">
				{#each cards as card (card.why === 'leader' ? `L:${card.seat_id}` : `R:${card.seat_id}`)}
					<PromptCard
						{card}
						seat={pub.seats.find((s) => s.seat_id === card.seat_id) ?? null}
						{seatName}
						toggleDiff={choosing && card.version && card.version.version > 1 ? () => toggleDiff(card.seat_id) : null}
						unpin={choosing && card.why === 'pinned' ? () => (pinned = null) : null}
						live={!over}
						fitMax={narrow ? 17 : 28}
					/>
				{:else}
					<p class="none">The prompts appear when the match starts.</p>
				{/each}
			</div>

			<div class="market">
				<MarketStrip {strip} {pub} heatMs={settings.heat_ms} {seatName} {over} />
			</div>

			{#if pub.crowd}
				<div class="crowd">
					<CrowdColumn
						crowd={pub.crowd}
						seat={crowdSeat}
						{rows}
						{picks}
						rank={crowdRank}
						phase={pub.clock.phase}
						{over}
						chosen={me ? chosenLine : null}
						onchoose={me && controls ? (l) => (chosenLine = l) : null}
						fitMax={narrow ? 16 : 21}
						{notice}
					/>
				</div>
			{/if}
		</div>

		<SayStrip items={said} {over} />
		<Moments events={doc.events} stage={doc.stage} {now} />
	</div>
</div>

{#if !broadcast && (mine || admin)}
	<div class="dock">
		{#if me}
			<section class="card"><SpectatorConsole {me} {pub} {settings} {rows} matchId={match.id} {act} enabled={controls} {now} {since} bind:chosen={chosenLine} /></section>
		{:else if mine?.kind === 'seat'}
			<section class="card"><SeatConsole {mine} seat={mySeat} {pub} matchId={match.id} {act} enabled={controls} {since} {rate} {ticking} /></section>
		{/if}
		{#if admin}
			<section class="card"><AdminPanel {admin} {pub} {rows} {act} enabled={controls} {seatName} {fanName} {now} {since} /></section>
		{/if}
	</div>
{/if}

<style>
	/* The layout follows the space the page gives the stage, not the window: the same view sits in
	   a narrow page column, a full-width page and the 1600×900 broadcast. */
	.frame {
		container: fp / inline-size;
	}
	.frame.broadcast {
		height: 100%;
		min-height: 0;
		display: grid;
	}
	.frame,
	.dock {
		--fp: #4fb3a0;
		--fp-window: #b48cff;
		--fp-crowd: #f2a33c;
	}
	.fp {
		position: relative;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr) auto;
		gap: 0.55rem;
		padding: 0.65rem;
		height: 880px;
		border-radius: var(--radius);
		background:
			radial-gradient(50% 55% at 50% 0%, color-mix(in srgb, var(--fp) 8%, transparent), transparent 70%),
			radial-gradient(40% 50% at 100% 100%, color-mix(in srgb, var(--fp-crowd) 6%, transparent), transparent 70%),
			var(--stage-bg);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	.fp.broadcast {
		height: 100%;
		border: none;
		border-radius: 0;
		padding: 0.6rem 0.85rem 0.7rem;
	}
	.body {
		display: grid;
		grid-template-columns: minmax(0, 20.5rem) minmax(0, 1fr) minmax(0, 23rem);
		grid-template-rows: minmax(0, 1fr) 8.6rem;
		grid-template-areas:
			'board prompts crowd'
			'board market crowd';
		gap: 0.55rem;
		min-height: 0;
	}
	.nocrowd .body {
		grid-template-columns: minmax(0, 20.5rem) minmax(0, 1fr);
		grid-template-areas:
			'board prompts'
			'board market';
	}
	.board,
	.prompts,
	.market,
	.crowd {
		display: grid;
		min-height: 0;
		min-width: 0;
	}
	.board {
		grid-area: board;
	}
	.prompts {
		grid-area: prompts;
		grid-template-columns: repeat(auto-fit, minmax(0, 1fr));
		gap: 0.55rem;
	}
	.market {
		grid-area: market;
	}
	.crowd {
		grid-area: crowd;
	}
	.none {
		margin: 0;
		align-self: center;
		justify-self: center;
		color: var(--text-2);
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
	/* A laptop: the board and the crowd's column narrow. */
	@container fp (max-width: 1400px) {
		.fp:not(.broadcast) .body {
			grid-template-columns: minmax(0, 16.5rem) minmax(0, 1fr) minmax(0, 20rem);
		}
		.fp.nocrowd:not(.broadcast) .body {
			grid-template-columns: minmax(0, 16.5rem) minmax(0, 1fr);
		}
	}
	/* A small laptop or a tablet: the crowd's column goes under the prompts. */
	@container fp (max-width: 1100px) {
		.fp:not(.broadcast) {
			height: auto;
		}
		.fp:not(.broadcast) .body,
		.fp.nocrowd:not(.broadcast) .body {
			grid-template-columns: minmax(0, 16rem) minmax(0, 1fr);
			grid-template-rows: minmax(30rem, auto) 8.6rem auto;
			grid-template-areas:
				'board prompts'
				'board market'
				'crowd crowd';
		}
	}
	/* A phone: one column, every panel at its own height, the prompts first. */
	@container fp (max-width: 700px) {
		.fp:not(.broadcast) {
			padding: 0.4rem;
			gap: 0.45rem;
		}
		.fp:not(.broadcast) .body,
		.fp.nocrowd:not(.broadcast) .body {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: auto auto auto auto;
			grid-template-areas: 'prompts' 'market' 'crowd' 'board';
		}
		.fp:not(.broadcast) .prompts {
			grid-template-columns: minmax(0, 1fr);
		}
		.fp:not(.broadcast) .market {
			height: 8.6rem;
		}
	}
</style>
