<script lang="ts">
	// One seat at the table: its stack and place, its card face up (the audience sees every
	// number), its position and forced quote, a thinking indicator while a call is out, its latest
	// reasoning in small type and a speech bubble tagged BLUFF or TRUE. At settlement the card
	// turns over in its turn and the chips it won or lost slide in from the middle of the table.
	import { onDestroy } from 'svelte';
	import { prefersReducedMotion } from 'svelte/motion';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import TickNumber from '../../show/TickNumber.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { Phase } from './types.ts';
	import { chips, ordinal, positionText, signedChips, type SeatPlace, type SettleStep } from './view.ts';

	let {
		place,
		phase,
		hand,
		now,
		settle = null,
		you = false,
		floor,
		compact = false
	}: {
		place: SeatPlace;
		phase: Phase;
		hand: number;
		now: number;
		/** This seat's part of the settlement on show, with when its card turns. */
		settle?: { step: SettleStep; delayMs: number } | null;
		you?: boolean;
		/** The floor the next settlement checks, for the danger tag. */
		floor: number;
		/** Narrow screens: no reasoning line. */
		compact?: boolean;
	} = $props();

	const seat = $derived(place.seat);
	let turned = $state(true);
	// A seat busting this hand goes grey only once its card has turned.
	const out = $derived(seat.status === 'out' && (!settle || turned));
	const winner = $derived(seat.status === 'winner');
	const over = $derived(phase === 'over');
	const live = $derived(!over && !out);
	const thinking = $derived(live && seat.thinking);
	const quoting = $derived(live && phase === 'quotes' && seat.blind != null && seat.forced == null);
	const fresh = $derived(seat.say != null && now - seat.say.at_ms < 12_000);

	// The stack and the delta chip wait for the card to turn, so the settlement reads in order.
	let timer: ReturnType<typeof setTimeout> | null = null;
	let turnedFor = '';
	$effect(() => {
		const key = settle ? `${hand}:${settle.step.seat_id}` : '';
		if (key === turnedFor) return;
		turnedFor = key;
		if (timer) clearTimeout(timer);
		timer = null;
		if (!settle || prefersReducedMotion.current) {
			turned = true;
			return;
		}
		turned = false;
		timer = setTimeout(() => (turned = true), settle.delayMs + 420);
	});
	onDestroy(() => timer && clearTimeout(timer));

	const shownStack = $derived(settle && !turned ? seat.stack - settle.step.delta + settle.step.fee : seat.stack);
	const net = $derived(settle ? settle.step.delta - settle.step.fee : 0);
</script>

<article
	class={['seat', place.slot, `d-${place.danger}`, { out, winner, you, thinking, compact, lead: place.rank === 1 && !out && !over && hand > 1 }]}
	style:--c={seatColor(seat.seat_id)}
	style:--i={place.index}
	aria-label="{seat.name}, {chips(seat.stack)} chips{seat.number != null ? `, holds ${seat.number}` : ''}"
>
	{#if settle && turned && net !== 0}
		<div class={['delta', 'num', net > 0 ? 'up' : net < 0 ? 'down' : 'flat']}>{signedChips(net)}</div>
	{/if}

	<header>
		<span class="rank num" title="Place by stack">{out ? '×' : place.rank}</span>
		<SeatAvatar seatId={seat.seat_id} size={26} {out} ring={you || winner} />
		<span class="name" title={seat.name}>{seat.name}</span>
		{#if thinking}<span class="dots" aria-label="thinking"><i></i><i></i><i></i></span>{/if}
		{#if seat.blind && live}<span class={['blind', seat.blind]} title="Blind {seat.blind}: must post a forced quote">{seat.blind}</span>{/if}
	</header>

	<div class="body">
		<div class="cardslot">
			{#if seat.number != null}
				{#key `${hand}:${seat.seat_id}`}
					<div
						class={['pcard', { opening: settle != null, dealt: phase === 'deal', wide: seat.number >= 10 }]}
						style:--delay="{settle?.delayMs ?? place.index * 70}ms"
						aria-hidden="true"
					>
						<span class="pip tl">{seat.number}</span>
						<span class="big">{seat.number}</span>
					</div>
				{/key}
			{:else if out || over}
				<div class="pcard none" aria-hidden="true"></div>
			{:else}
				<div class="pcard back" aria-hidden="true"></div>
			{/if}
		</div>

		<div class="facts">
			{#if out}
				<div class="line out-line">Out{seat.busted_hand != null ? ` in hand ${seat.busted_hand}` : ''} · {ordinal(place.rank)}</div>
			{:else if winner}
				<div class="line win-line">Winner</div>
			{:else}
				<div class="line">
					<span class={['pos', seat.position > 0 ? 'long' : seat.position < 0 ? 'short' : 'flat']}>{positionText(seat.position, seat.avg_price, 0)}</span>
				</div>
				{#if quoting}
					<div class="line must">Must quote</div>
				{:else if seat.forced}
					<div class="line forced" title="Forced quote: bid / ask × size">
						<b>★ {seat.forced.bid} / {seat.forced.ask}</b> ×{seat.forced.size}{#if seat.forced.default}<span class="def">default</span>{/if}
					</div>
				{:else if place.danger === 'critical' && !over}
					<div class="line risk">Below floor {chips(floor)}</div>
				{:else if place.danger === 'low' && !over}
					<div class="line warn">Near floor {chips(floor)}</div>
				{:else}
					<div class="line muted entry" title={seat.entry}>{seat.entry}</div>
				{/if}
			{/if}
		</div>

		<div class="stackcol">
			<span class="stack num"><TickNumber value={shownStack} format={chips} duration={900} /></span>
			{#if live && !settle && seat.open_pnl != null && seat.position !== 0}
				<span class={['unit', 'pnl', seat.open_pnl >= 0 ? 'up' : 'down']} title="What its position makes at the true sum">at sum {signedChips(seat.open_pnl)}</span>
			{:else}
				<span class="unit">chips</span>
			{/if}
		</div>
	</div>

	{#if out && seat.busted_hand === hand && !over}
		<div class="stamp" aria-hidden="true">Bust</div>
	{/if}

	{#if !compact && live}
		<p class="reason" title={seat.reasoning ?? ''}>
			{#if thinking && !seat.reasoning}<span class="muted">thinking…</span>{:else if seat.reasoning}{seat.reasoning}{:else}<span class="muted">—</span>{/if}
		</p>
	{/if}

	{#if seat.say && live}
		<div class={['bubble', place.tag, { stale: !fresh }]} title={seat.say.text}>
			<span class="said">“{seat.say.text}”</span>
			{#if place.tag === 'bluff'}<span class="tag bluff">Bluff</span>{:else if place.tag === 'true'}<span class="tag true">True</span>{/if}
		</div>
	{/if}
</article>

<style>
	.seat {
		--from-x: 0px;
		--from-y: -150px;
		position: relative;
		display: grid;
		grid-template-rows: auto auto auto auto;
		align-content: start;
		gap: 0.28rem;
		min-width: 0;
		padding: 0.45rem 0.55rem 0.5rem;
		border-radius: 12px;
		background: linear-gradient(180deg, color-mix(in srgb, var(--c) 16%, #121820), #0e1319 70%);
		border: 1px solid color-mix(in srgb, var(--c) 40%, rgba(255, 255, 255, 0.08));
		box-shadow: 0 10px 26px rgba(0, 0, 0, 0.45);
		color: #e8edf3;
		transition:
			border-color 0.3s,
			box-shadow 0.3s,
			opacity 0.4s;
	}
	.l1,
	.l2,
	.l3 {
		--from-x: 220px;
		--from-y: 0px;
	}
	.r1,
	.r2,
	.r3 {
		--from-x: -220px;
		--from-y: 0px;
	}
	.seat.thinking {
		border-color: color-mix(in srgb, var(--c) 80%, #fff);
		box-shadow:
			0 0 0 1px color-mix(in srgb, var(--c) 60%, transparent),
			0 0 22px color-mix(in srgb, var(--c) 35%, transparent),
			0 10px 26px rgba(0, 0, 0, 0.45);
	}
	.seat.you {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.seat.d-critical {
		border-color: #ff5a4f;
		box-shadow:
			0 0 0 1px rgba(255, 90, 79, 0.5),
			0 0 24px rgba(255, 90, 79, 0.28),
			0 10px 26px rgba(0, 0, 0, 0.45);
	}
	.seat.winner {
		border-color: var(--gold);
		background: linear-gradient(180deg, color-mix(in srgb, var(--gold) 26%, #121820), #0e1319 75%);
		box-shadow:
			0 0 0 1px var(--gold),
			0 0 30px color-mix(in srgb, var(--gold) 40%, transparent);
	}
	.seat.out {
		box-shadow: none;
		background: #0e1319;
		border-color: rgba(255, 255, 255, 0.06);
	}
	.seat.out > :not(.stamp) {
		opacity: 0.45;
		filter: grayscale(0.9);
	}
	header {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		min-width: 0;
	}
	.rank {
		flex: none;
		width: 1.25rem;
		height: 1.25rem;
		display: grid;
		place-items: center;
		border-radius: 50%;
		font-size: 0.72rem;
		font-weight: 850;
		background: rgba(255, 255, 255, 0.1);
		color: #c9d2dc;
	}
	.lead .rank {
		background: var(--gold);
		color: var(--gold-ink);
	}
	.name {
		flex: 1 1 auto;
		min-width: 0;
		font-weight: 750;
		font-size: 0.95rem;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		color: color-mix(in srgb, var(--c) 45%, #fff);
	}
	.stackcol {
		display: grid;
		justify-items: end;
		line-height: 1;
	}
	.unit {
		font-size: 0.6rem;
		font-weight: 700;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: #7d8898;
		margin-top: 0.15rem;
	}
	.stack {
		flex: none;
		font-size: 1.5rem;
		font-weight: 850;
		letter-spacing: -0.01em;
		font-variant-numeric: tabular-nums;
	}
	.d-critical .stack {
		color: #ff8a80;
	}
	.blind {
		flex: none;
		width: 1.35rem;
		height: 1.35rem;
		display: grid;
		place-items: center;
		border-radius: 50%;
		font-size: 0.72rem;
		font-weight: 900;
		color: #1a1300;
		background: radial-gradient(circle at 35% 30%, #fff6cf, #f5c542 60%, #b8860b);
		box-shadow:
			0 0 0 2px rgba(0, 0, 0, 0.35),
			0 2px 6px rgba(0, 0, 0, 0.5);
	}
	.blind.B {
		background: radial-gradient(circle at 35% 30%, #e6f4ff, #8cc8ff 60%, #3b82c4);
		color: #051a2c;
	}
	.dots {
		display: inline-flex;
		gap: 3px;
		flex: none;
	}
	.dots i {
		width: 5px;
		height: 5px;
		border-radius: 50%;
		background: var(--c);
		animation: blink 1s infinite ease-in-out;
	}
	.dots i:nth-child(2) {
		animation-delay: 0.15s;
	}
	.dots i:nth-child(3) {
		animation-delay: 0.3s;
	}
	@keyframes blink {
		0%,
		100% {
			opacity: 0.25;
			transform: translateY(0);
		}
		50% {
			opacity: 1;
			transform: translateY(-2px);
		}
	}
	.body {
		position: relative;
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto;
		gap: 0.55rem;
		align-items: center;
		min-height: 3.6rem;
	}
	.cardslot {
		perspective: 400px;
	}
	.pcard {
		position: relative;
		width: 2.7rem;
		height: 3.6rem;
		border-radius: 6px;
		display: grid;
		place-items: center;
		/* Face up to the audience, still hidden from the table: a glassy face. */
		background: linear-gradient(160deg, rgba(255, 255, 255, 0.2), rgba(255, 255, 255, 0.07));
		border: 1.5px dashed rgba(255, 255, 255, 0.45);
		color: #fff;
		box-shadow: 0 4px 10px rgba(0, 0, 0, 0.4);
	}
	.pcard .big {
		font-size: 1.75rem;
		font-weight: 900;
		font-variant-numeric: tabular-nums;
		line-height: 1;
	}
	.pcard.wide .big {
		font-size: 1.4rem;
		letter-spacing: -0.04em;
	}
	.pcard .pip {
		position: absolute;
		top: 2px;
		left: 4px;
		font-size: 0.6rem;
		font-weight: 800;
		opacity: 0.8;
	}
	.pcard.back {
		border: 1.5px solid rgba(255, 255, 255, 0.25);
		background: repeating-linear-gradient(45deg, #1d3b6b 0 5px, #24497f 5px 10px);
	}
	.pcard.none {
		background: transparent;
		border: 1.5px dashed rgba(255, 255, 255, 0.12);
		box-shadow: none;
	}
	.pcard.dealt {
		animation: deal 0.55s calc(var(--i) * 80ms) cubic-bezier(0.2, 0.8, 0.25, 1) both;
	}
	/* Opened to the table: the card turns over and lands as a solid face. */
	.pcard.opening {
		animation: turn 0.5s var(--delay) ease-in-out both;
	}
	@keyframes deal {
		from {
			transform: translate(var(--from-x), var(--from-y)) rotate(-25deg) scale(0.6);
			opacity: 0;
		}
		to {
			transform: none;
			opacity: 1;
		}
	}
	@keyframes turn {
		0% {
			transform: rotateY(0);
		}
		49% {
			transform: rotateY(90deg);
			background: linear-gradient(160deg, rgba(255, 255, 255, 0.2), rgba(255, 255, 255, 0.07));
			border: 1.5px dashed rgba(255, 255, 255, 0.45);
			color: #fff;
		}
		51%,
		100% {
			background: linear-gradient(160deg, #fffdf6, #efe7d2);
			border: 1.5px solid #fff;
			color: #1b1f24;
		}
		51% {
			transform: rotateY(90deg);
		}
		80% {
			transform: rotateY(0) scale(1.12);
		}
		100% {
			transform: none;
			box-shadow: 0 0 0 2px var(--c), 0 6px 16px rgba(0, 0, 0, 0.5);
		}
	}
	.stamp {
		position: absolute;
		left: 50%;
		top: 50%;
		translate: -50% -50%;
		rotate: -12deg;
		padding: 0.1rem 0.9rem;
		border: 3px solid #ff5a4f;
		border-radius: 8px;
		color: #ff5a4f;
		font-family: var(--display);
		font-size: 1.9rem;
		font-weight: 900;
		letter-spacing: 0.18em;
		text-transform: uppercase;
		background: rgba(20, 4, 4, 0.75);
		filter: none;
		animation: stamp 0.45s cubic-bezier(0.2, 0.9, 0.3, 1.4) both;
	}
	@keyframes stamp {
		from {
			scale: 2.2;
			opacity: 0;
		}
		to {
			scale: 1;
			opacity: 1;
		}
	}
	.facts {
		display: grid;
		gap: 0.15rem;
		min-width: 0;
	}
	.line {
		font-size: 0.8rem;
		display: flex;
		align-items: baseline;
		gap: 0.45rem;
		min-width: 0;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.pos {
		font-weight: 750;
		font-variant-numeric: tabular-nums;
	}
	.pos.long {
		color: #7ee2a8;
	}
	.pos.short {
		color: #ff9d94;
	}
	.pos.flat {
		color: #8b96a5;
	}
	.unit.pnl {
		font-size: 0.68rem;
		font-weight: 800;
		letter-spacing: 0.02em;
		text-transform: none;
		white-space: nowrap;
	}
	.unit.pnl.up {
		color: var(--up);
	}
	.unit.pnl.down {
		color: #ff7b72;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: #ff7b72;
	}
	.forced b {
		color: #ffd866;
		font-variant-numeric: tabular-nums;
	}
	.def {
		margin-left: 0.3rem;
		padding: 0 0.3rem;
		border-radius: 3px;
		font-size: 0.64rem;
		font-weight: 800;
		text-transform: uppercase;
		background: rgba(255, 140, 60, 0.25);
		color: #ffb27a;
	}
	.must {
		font-weight: 800;
		color: #ffd866;
		text-transform: uppercase;
		font-size: 0.72rem;
		letter-spacing: 0.08em;
	}
	.risk {
		color: #ff8a80;
		font-weight: 750;
	}
	.warn {
		color: #f2c96b;
	}
	.entry {
		color: #8b96a5;
		display: block;
	}
	.out-line {
		color: #ff8a80;
		font-weight: 800;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		font-size: 0.75rem;
	}
	.win-line {
		color: var(--gold);
		font-weight: 900;
		text-transform: uppercase;
		letter-spacing: 0.12em;
	}
	.delta {
		position: absolute;
		z-index: 2;
		right: 0.5rem;
		/* Sits on the top edge, clear of the name line below it. */
		top: -1.3rem;
		padding: 0.1rem 0.5rem;
		border-radius: 999px;
		font-size: 1.05rem;
		font-weight: 900;
		box-shadow: 0 4px 14px rgba(0, 0, 0, 0.5);
		animation: slide 0.6s cubic-bezier(0.2, 0.8, 0.2, 1.15) both;
	}
	.delta.up {
		background: #0f3d24;
		color: #6cf0a0;
		border: 1px solid #2fbf6a;
	}
	.delta.down {
		background: #43120f;
		color: #ff9a92;
		border: 1px solid #e5534b;
	}
	.delta.flat {
		background: #1c232c;
		color: #a3adba;
		border: 1px solid #3a4553;
	}
	@keyframes slide {
		from {
			transform: translate(calc(var(--from-x) * 1.4), calc(var(--from-y) * 1.4)) scale(0.6);
			opacity: 0;
		}
		to {
			transform: none;
			opacity: 1;
		}
	}
	.reason {
		margin: 0;
		font-size: 0.72rem;
		line-height: 1.25;
		color: #9fb0c2;
		font-style: italic;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
		min-height: 1.8rem;
	}
	.bubble {
		position: relative;
		display: flex;
		align-items: flex-start;
		gap: 0.35rem;
		padding: 0.25rem 0.45rem;
		border-radius: 8px 8px 8px 2px;
		background: #f4f6f9;
		color: #14181d;
		font-size: 0.78rem;
		line-height: 1.25;
		min-width: 0;
		transition: opacity 0.6s;
		animation: pop 0.35s cubic-bezier(0.2, 0.9, 0.3, 1.3) both;
	}
	.bubble.bluff {
		background: #ffe9e7;
		box-shadow: 0 0 0 2px #e5484d;
	}
	.bubble.true {
		box-shadow: 0 0 0 1.5px #2fbf6a;
	}
	.bubble.stale {
		opacity: 0.6;
	}
	.said {
		flex: 1 1 auto;
		min-width: 0;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
	.tag {
		flex: none;
		padding: 0.05rem 0.35rem;
		border-radius: 4px;
		font-size: 0.66rem;
		font-weight: 900;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: #fff;
	}
	.tag.bluff {
		background: #e5484d;
	}
	.tag.true {
		background: #1f9d55;
	}
	@keyframes pop {
		from {
			transform: scale(0.85);
			opacity: 0;
		}
		to {
			transform: none;
			opacity: 1;
		}
	}
	.compact .stack {
		font-size: 1.1rem;
	}
	.muted {
		color: #7d8898;
	}
	@media (prefers-reduced-motion: reduce) {
		.pcard.dealt,
		.pcard.opening,
		.delta,
		.stamp,
		.bubble,
		.dots i {
			animation: none;
		}
		.pcard.opening {
			background: linear-gradient(160deg, #fffdf6, #efe7d2);
			border: 1.5px solid #fff;
			color: #1b1f24;
		}
	}
</style>
