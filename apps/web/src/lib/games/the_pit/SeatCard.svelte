<script lang="ts">
	// One seat, face up: its name and points, its target as pips (filled when held, hollow when
	// missing), its spares, whether a call is out, its latest private thought, and truth against
	// talk: what it really still needs beside what it last claimed in the room, so a lie shows at
	// a glance. A deal flashes what moved in and out; a finished seat turns green and quiet.
	import { prefersReducedMotion } from 'svelte/motion';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import TickNumber from '../../show/TickNumber.svelte';
	import Token from './Token.svelte';
	import TokenBag from './TokenBag.svelte';
	import type { Bag, KindInfo, PitSeat, RoomLine } from './types.ts';
	import { chips, kindColor, kindOrder, seatState, signed, talkOf, targetPips } from './view.ts';

	let {
		seat,
		kinds,
		room,
		rank,
		live,
		you = false,
		stake = 0,
		flash = null,
		dense = false
	}: {
		seat: PitSeat;
		kinds: KindInfo[];
		room: RoomLine[];
		/** Place on the match board. */
		rank: number;
		/** False once the round is over: nothing on the card may look live. */
		live: boolean;
		you?: boolean;
		/** Crowd chips backing it this round. */
		stake?: number;
		/** What the latest deal moved, shown for a moment. */
		flash?: { key: number; gained: Bag; lost: Bag } | null;
		/** Twelve seats: smaller type, the thought on one line. */
		dense?: boolean;
	} = $props();

	const order = $derived(kindOrder(kinds));
	const pips = $derived(targetPips(seat, order));
	const state = $derived(seatState(seat));
	const talk = $derived(talkOf(seat, room, order));
	const done = $derived(seat.done_beat != null);
	const spareCount = $derived(Object.values(seat.spares).reduce((a, b) => a + b, 0));
	const still = $derived(prefersReducedMotion.current);
</script>

<article
	class={['seat', state, { you, dense, lie: talk.lie && !done, flashing: flash != null && !still }]}
	style:--c={seatColor(seat.seat_id)}
	data-seat={seat.seat_id}
	aria-label="{seat.name}: {seat.filled} of {seat.of} target units{done ? ', complete' : ''}"
>
	<header>
		<span class="rank num">{rank}</span>
		<SeatAvatar seatId={seat.seat_id} size={dense ? 22 : 26} out={state === 'out'} ring={you} />
		<div class="who">
			<span class="name" title={seat.name}>{seat.name}</span>
			{#if !dense}<span class="entry" title={seat.entry}>{seat.entry}</span>{/if}
		</div>
		<div class="pts">
			<span class="match num"><TickNumber value={seat.points.match} format={chips} /></span>
			<span class={['round', 'num', { up: seat.points.round > 0, down: seat.points.round < 0 }]} title="Points this round">{seat.points.round ? signed(seat.points.round) : ' '}</span>
		</div>
	</header>

	<div class="target" aria-label="Target">
		<span class="pips">
			{#each pips as p, i (i)}
				<span class={['pip', { pop: flash && !still && p.held && (flash.gained[p.kind] ?? 0) > 0 }]}>
					{#key flash?.key}<Token kind={p.kind} color={kindColor(kinds, p.kind)} size={dense ? 13 : 16} hollow={!p.held} />{/key}
				</span>
			{/each}
		</span>
		<span class="filled num"><b>{seat.filled}</b>/{seat.of}</span>
	</div>

	<div class="row spares">
		<span class="lbl">Spares</span>
		{#if spareCount}<TokenBag bag={seat.spares} {kinds} size={dense ? 10 : 11} repeatUpTo={4} />{:else}<span class="none">none</span>{/if}
		{#if stake > 0}<span class="stake num" title="Crowd chips backing this seat to win the round">backed {chips(stake)}</span>{/if}
	</div>

	{#if done}
		<div class="row complete">
			<span class="tick" aria-hidden="true">✓</span>
			<b>Complete</b> in beat <b class="num">{seat.done_beat}</b>
			{#if seat.points.early}<span class="num">· +{seat.points.early} early</span>{/if}
		</div>
	{:else}
		<div class="row truth">
			<span class="lbl">Needs</span>
			<TokenBag bag={seat.missing} {kinds} size={dense ? 11 : 12} hollow repeatUpTo={3} />
			<span class="says">
				{#if talk.says.length}
					<span class="lbl">says</span>
					{#each talk.says as c, i (i)}
						<span class={['claim', { false: !c.honest }]} title="{c.about === 'have' ? 'Has' : 'Needs'} {c.count} {c.kind}: {c.honest ? 'true' : 'false'}">
							{c.about}
							<Token kind={c.kind} color={kindColor(kinds, c.kind)} size={dense ? 10 : 11} /><span class="num">{c.count}</span>
						</span>
					{/each}
					<span class={['verdict', talk.lie ? 'bad' : 'good']}>{talk.lie ? 'BLUFF' : 'TRUE'}</span>
				{:else}
					<span class="quiet">no claims yet</span>
				{/if}
			</span>
		</div>
	{/if}

	<footer>
		<span class="thought" title={done ? '' : (seat.thought ?? '')}>{done ? (seat.idle ? 'Done and out of spares: no longer called.' : 'Done; still trading its spares.') : (seat.thought ?? ' ')}</span>
		<span class="status">
			{#if state === 'out'}<span class="tag out">OUT</span>
			{:else if state === 'silent'}<span class="tag warn">silent</span>
			{:else if state === 'thinking' && live}<span class="think" aria-label="thinking"><i></i><i></i><i></i></span>{/if}
			<span class="stats num" title="Deals · bluffs">{seat.stats.deals}<small>deals</small>{#if seat.stats.bluffs}<span class="lies"> {seat.stats.bluffs}<small>lies</small></span>{/if}</span>
		</span>
	</footer>

	{#if flash && !still}
		{#key flash.key}
			<div class="flash" aria-hidden="true">
				{#if Object.keys(flash.gained).length}<span class="in">+ <TokenBag bag={flash.gained} {kinds} size={13} repeatUpTo={4} /></span>{/if}
				{#if Object.keys(flash.lost).length}<span class="outgo">− <TokenBag bag={flash.lost} {kinds} size={13} repeatUpTo={4} /></span>{/if}
			</div>
		{/key}
	{/if}
</article>

<style>
	.seat {
		position: relative;
		display: grid;
		grid-template-rows: auto auto auto auto minmax(0, 1fr);
		gap: 0.28rem;
		min-width: 0;
		min-height: 0;
		padding: 0.45rem 0.6rem 0.4rem;
		border-radius: var(--radius);
		background: linear-gradient(180deg, color-mix(in srgb, var(--c) 9%, var(--stage-panel)), var(--stage-panel) 60%);
		border: 1px solid color-mix(in srgb, var(--c) 35%, var(--stage-line));
		border-left: 4px solid var(--c);
		overflow: hidden;
		transition:
			border-color 0.4s,
			box-shadow 0.4s;
	}
	.seat.you {
		box-shadow: 0 0 0 2px color-mix(in srgb, var(--c) 60%, transparent);
	}
	.seat.lie {
		border-color: color-mix(in srgb, var(--bad) 55%, var(--stage-line));
	}
	.seat.done {
		background: linear-gradient(180deg, color-mix(in srgb, var(--up) 24%, var(--stage-panel)), color-mix(in srgb, var(--up) 8%, var(--stage-panel)));
		border-color: var(--up);
		border-left-color: var(--up);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--up) 45%, transparent);
	}
	.seat.out {
		opacity: 0.55;
		filter: grayscale(0.7);
	}
	.seat.flashing {
		animation: glow 1.6s ease-out;
	}
	@keyframes glow {
		0% {
			box-shadow: 0 0 0 0 color-mix(in srgb, var(--up) 0%, transparent);
		}
		15% {
			box-shadow: 0 0 0 3px color-mix(in srgb, var(--up) 70%, transparent);
		}
		100% {
			box-shadow: 0 0 0 0 transparent;
		}
	}
	header {
		display: grid;
		grid-template-columns: auto auto minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.4rem;
		min-width: 0;
	}
	.rank {
		min-width: 1.1rem;
		font-size: 0.72rem;
		font-weight: 800;
		color: var(--text-3);
		text-align: center;
	}
	.who {
		display: grid;
		min-width: 0;
		line-height: 1.15;
	}
	.name {
		font-weight: 800;
		font-size: 0.98rem;
		color: color-mix(in srgb, var(--c) 45%, var(--text));
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.entry {
		font-size: 0.68rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.pts {
		display: grid;
		justify-items: end;
		line-height: 1.05;
	}
	.match {
		font-size: 1.3rem;
		font-weight: 850;
		font-variant-numeric: tabular-nums;
	}
	.round {
		font-size: 0.64rem;
		color: var(--text-3);
		white-space: nowrap;
	}
	.round.up {
		color: var(--up);
	}
	.round.down {
		color: var(--down);
	}
	.target {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.4rem;
		min-width: 0;
	}
	.pips {
		display: flex;
		flex-wrap: wrap;
		gap: 2px;
		min-width: 0;
	}
	.pip {
		display: inline-flex;
	}
	.pip.pop {
		animation: pop 0.9s cubic-bezier(0.2, 1.4, 0.4, 1);
	}
	@keyframes pop {
		0% {
			transform: scale(0.2);
		}
		60% {
			transform: scale(1.45);
		}
		100% {
			transform: scale(1);
		}
	}
	.filled {
		font-size: 0.78rem;
		color: var(--text-3);
		white-space: nowrap;
	}
	.filled b {
		font-size: 1rem;
		color: var(--text);
	}
	.done .filled b {
		color: var(--up);
	}
	.row {
		display: flex;
		align-items: center;
		gap: 0.35rem;
		min-width: 0;
		font-size: 0.74rem;
		white-space: nowrap;
		overflow: hidden;
	}
	.lbl {
		font-size: 0.6rem;
		font-weight: 800;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.none,
	.quiet {
		color: var(--text-3);
		font-size: 0.7rem;
	}
	.stake {
		margin-left: auto;
		font-size: 0.66rem;
		font-weight: 700;
		color: var(--gold);
	}
	.truth .says {
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
		margin-left: auto;
		min-width: 0;
		overflow: hidden;
	}
	.claim {
		display: inline-flex;
		align-items: center;
		gap: 2px;
		color: var(--text-2);
	}
	.claim.false {
		color: #ff9a9a;
		text-decoration: line-through;
		text-decoration-color: color-mix(in srgb, var(--bad) 80%, transparent);
	}
	.verdict {
		padding: 0.02rem 0.32rem;
		border-radius: 4px;
		font-size: 0.6rem;
		font-weight: 900;
		letter-spacing: 0.06em;
	}
	.verdict.bad {
		background: var(--bad);
		color: #fff;
	}
	.verdict.good {
		background: color-mix(in srgb, var(--up) 25%, transparent);
		color: var(--up);
	}
	.complete {
		color: var(--up);
		gap: 0.25rem;
	}
	.complete .tick {
		display: inline-grid;
		place-items: center;
		width: 1rem;
		height: 1rem;
		border-radius: 50%;
		background: var(--up);
		color: #04210f;
		font-size: 0.7rem;
		font-weight: 900;
	}
	footer {
		display: flex;
		align-items: flex-end;
		justify-content: space-between;
		gap: 0.4rem;
		min-width: 0;
		min-height: 0;
	}
	.thought {
		flex: 1;
		min-width: 0;
		font-size: 0.7rem;
		font-style: italic;
		color: var(--text-3);
		line-height: 1.25;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
	.dense .thought {
		-webkit-line-clamp: 1;
		line-clamp: 1;
	}
	.done .thought {
		opacity: 0.6;
	}
	.status {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
		flex: none;
	}
	.stats {
		font-size: 0.72rem;
		font-weight: 800;
		color: var(--text-2);
	}
	.stats small {
		margin-left: 0.15rem;
		font-size: 0.6rem;
		font-weight: 600;
		color: var(--text-3);
	}
	.lies {
		color: #ff9a9a;
	}
	.tag {
		padding: 0.05rem 0.35rem;
		border-radius: 4px;
		font-size: 0.6rem;
		font-weight: 900;
		letter-spacing: 0.06em;
	}
	.tag.out {
		background: var(--surface-3);
		color: var(--text-2);
	}
	.tag.warn {
		background: color-mix(in srgb, var(--warn) 30%, transparent);
		color: var(--warn);
	}
	.think {
		display: inline-flex;
		gap: 3px;
	}
	.think i {
		width: 5px;
		height: 5px;
		border-radius: 50%;
		background: var(--c);
		animation: blink 1.2s infinite ease-in-out;
	}
	.think i:nth-child(2) {
		animation-delay: 0.2s;
	}
	.think i:nth-child(3) {
		animation-delay: 0.4s;
	}
	@keyframes blink {
		0%,
		80%,
		100% {
			opacity: 0.25;
		}
		40% {
			opacity: 1;
		}
	}
	.flash {
		position: absolute;
		right: 0.5rem;
		top: 2.3rem;
		display: grid;
		justify-items: end;
		gap: 0.15rem;
		padding: 0.25rem 0.45rem;
		border-radius: 6px;
		background: color-mix(in srgb, var(--stage-bg) 88%, transparent);
		border: 1px solid color-mix(in srgb, var(--up) 60%, transparent);
		font-weight: 900;
		font-size: 0.8rem;
		animation: rise 2.2s ease-out forwards;
		pointer-events: none;
	}
	.flash .in {
		color: var(--up);
	}
	.flash .outgo {
		color: var(--down);
	}
	@keyframes rise {
		0% {
			opacity: 0;
			transform: translateY(8px);
		}
		12%,
		70% {
			opacity: 1;
			transform: translateY(0);
		}
		100% {
			opacity: 0;
			transform: translateY(-6px);
		}
	}
	.dense {
		grid-template-rows: repeat(5, auto);
		align-content: space-between;
		gap: 0.18rem;
		padding: 0.3rem 0.5rem 0.3rem;
	}
	.dense .name {
		font-size: 0.86rem;
	}
	.dense .match {
		font-size: 1.05rem;
	}
	.dense .row {
		font-size: 0.68rem;
	}
	/* Twelve seats leave room for one line of thought at most; clip it rather than let it ride
	   over the truth row. */
	.dense .pips,
	.dense .row :global(*) {
		flex-wrap: nowrap;
	}
	.dense .pips {
		overflow: hidden;
	}
	.dense .filled {
		font-size: 0.85rem;
		line-height: 1;
	}
	.dense footer {
		align-items: center;
		overflow: hidden;
	}
	@media (prefers-reduced-motion: reduce) {
		.think i {
			animation: none;
			opacity: 0.8;
		}
	}
</style>
