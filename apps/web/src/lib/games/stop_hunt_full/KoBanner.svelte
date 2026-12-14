<script lang="ts">
	// KNOCKOUT across the featured match, while the corner below replays the Hunter's last steps.
	// Driven by the show clock (`ko.progress`), so a replay scrubbed into it shows the same frame.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import { credits, price, type KnockoutMoment } from './view.ts';

	let { ko, seatName, stepClock }: { ko: KnockoutMoment; seatName: (id: string | null) => string; stepClock: string } = $props();

	// The word lands once the replay reaches the stop, and fades in the last part of the hold.
	const landed = $derived(ko.progress >= 0.72);
	const fading = $derived(ko.progress >= 0.93);
</script>

<div class={['ko', { landed, fading }]} role="status" style:--c={seatColor(ko.by_seat)}>
	<div class="word">KNOCKOUT</div>
	<div class="who">
		<SeatAvatar seatId={ko.seat_id} size={30} out={landed} />
		<b>{seatName(ko.seat_id)}</b>
	</div>
	<div class="line">
		{landed ? 'liquidated at' : 'pushed toward its stop'}
		{#if landed}<b class="num">{price(ko.mark)}</b>{/if}
		{#if ko.by_seat}by <b class="by">{seatName(ko.by_seat)}’s Hunter</b>{/if}
	</div>
	<div class="sub num">
		{#if landed}Equity {credits(ko.equity)} under maintenance {credits(ko.maintenance)} · step {ko.step} · {stepClock}{:else}The last twenty steps, replayed{/if}
	</div>
</div>

<style>
	.ko {
		display: grid;
		justify-items: center;
		gap: 0.3rem;
		width: min(38rem, 94%);
		min-width: 0;
		padding: 0.7rem min(1.4rem, 4vw) 0.9rem;
		border-radius: 12px;
		background: color-mix(in srgb, var(--surface) 92%, transparent);
		border: 1px solid color-mix(in srgb, var(--bad) 60%, transparent);
		box-shadow:
			0 18px 60px rgba(0, 0, 0, 0.55),
			inset 0 0 50px color-mix(in srgb, var(--bad) 16%, transparent);
		pointer-events: none;
		transition: opacity 400ms ease;
	}
	.ko.fading {
		opacity: 0;
	}
	.word {
		/* On a phone the word at full size is wider than the card it lands on. */
		font-size: min(2.6rem, 7.5vw);
		font-weight: 950;
		letter-spacing: 0.2em;
		line-height: 1;
		color: color-mix(in srgb, var(--bad) 55%, var(--text-3));
		transition:
			color 200ms ease,
			transform 250ms cubic-bezier(0.2, 1.6, 0.4, 1);
	}
	.landed .word {
		color: var(--bad);
		transform: scale(1.12);
		text-shadow: 0 0 24px color-mix(in srgb, var(--bad) 55%, transparent);
	}
	.who {
		display: flex;
		align-items: center;
		gap: 0.55rem;
		max-width: 100%;
		font-size: 1.5rem;
		line-height: 1.15;
		text-align: center;
	}
	.line {
		max-width: 100%;
		font-size: 1.05rem;
		color: var(--text-2);
		text-align: center;
		text-wrap: balance;
	}
	.line b {
		color: var(--text);
	}
	.line .by {
		color: var(--c);
	}
	.sub {
		font-size: 0.85rem;
		color: var(--text-3);
		font-variant-numeric: tabular-nums;
	}
	@media (prefers-reduced-motion: reduce) {
		.ko,
		.word {
			transition: none;
		}
		.landed .word {
			transform: none;
		}
	}
</style>
