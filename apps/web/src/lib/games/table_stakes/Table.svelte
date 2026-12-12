<script lang="ts">
	// The card table: a felt oval with the seats round its rim in seat order, clockwise from the
	// top left, and the middle given to what the hand is doing: the book against the true sum while
	// it trades, the cards opening at settlement, and a word between hands.
	import Ladder from './Ladder.svelte';
	import Seat from './Seat.svelte';
	import SettleView from './SettleView.svelte';
	import type { TsPublic } from './types.ts';
	import { flipStepMs, ladder, liveSettlement, settleSteps, type SeatPlace } from './view.ts';

	let {
		pub,
		places,
		now,
		settleMs,
		floor,
		mySeatId,
		seatName
	}: {
		pub: TsPublic;
		places: SeatPlace[];
		now: number;
		settleMs: number;
		floor: number;
		mySeatId: string | null;
		seatName: (id: string | null) => string;
	} = $props();

	const phase = $derived(pub.clock.phase);
	const settlement = $derived(liveSettlement(pub));
	const order = $derived(pub.seats.map((s) => s.seat_id));
	const steps = $derived(settlement ? settleSteps(settlement, order) : []);
	const stepMs = $derived(flipStepMs(settleMs, steps.length));
	const book = $derived(ladder(pub.book, pub.sum, 12));
	const settleFor = (id: string) => {
		const i = steps.findIndex((s) => s.seat_id === id);
		return i === -1 ? null : { step: steps[i], delayMs: i * stepMs };
	};
	const blinds = $derived(pub.seats.filter((s) => s.blind != null && s.status === 'in'));
	const empty = $derived.by(() => {
		if (phase === 'deal') return 'Cards are out. The blinds quote next.';
		if (phase === 'quotes') return blinds.length ? `Waiting for ${blinds.map((b) => b.name).join(' and ')} to post their forced quotes.` : 'No seat can post a forced quote this hand.';
		if (phase === 'trading') return 'Nothing resting right now.';
		return '';
	});
	const lastSettled = $derived(pub.settlement && pub.settlement.hand === pub.hand ? pub.settlement : null);
</script>

<div class={['table', `n${places.length}`]}>
	<div class="felt" aria-hidden="true">
		<div class="rail-line"></div>
	</div>

	{#each places as p (p.seat.seat_id)}
		<div class={['spot', p.slot]} style:grid-area={p.slot === 'bc' ? undefined : p.slot}>
			<Seat place={p} {phase} hand={pub.hand} {now} settle={settlement ? settleFor(p.seat.seat_id) : null} you={p.seat.seat_id === mySeatId} {floor} />
		</div>
	{/each}

	<div class="centre">
		{#if settlement}
			{#key settlement.hand}
				<SettleView hand={settlement.hand} sum={settlement.sum} {steps} {stepMs} last={pub.book.last ?? pub.tape.at(-1)?.price ?? null} {seatName} />
			{/key}
		{:else if phase === 'break' || phase === 'over'}
			<div class="word">
				{#if phase === 'over'}
					<div class="big">Table closed</div>
				{:else}
					<div class="kicker">Between hands</div>
					<div class="big">Hand {pub.hand + 1} next</div>
					{#if lastSettled}
						<div class="sub">Hand {lastSettled.hand} settled at <b class="num">{lastSettled.sum}</b></div>
					{/if}
					{#if pub.crowd.betting_open}<div class="sub open">Bust bets are open</div>{/if}
				{/if}
			</div>
		{:else}
			<Ladder ladder={book} sum={pub.sum} last={pub.book.last} volume={pub.book.volume} range={pub.range} {seatName} {empty} />
		{/if}
	</div>

</div>

<style>
	.table {
		position: relative;
		display: grid;
		grid-template-columns: minmax(0, 15.5rem) repeat(2, minmax(0, 1fr)) minmax(0, 15.5rem);
		grid-template-rows: repeat(3, minmax(0, 1fr));
		grid-template-areas:
			'l1 c c r1'
			'l2 c c r2'
			'l3 b1 b2 r3';
		gap: 0.5rem 0.9rem;
		height: 100%;
		min-height: 0;
		isolation: isolate;
	}
	.felt {
		position: absolute;
		z-index: -1;
		inset: 0.6rem 7.2rem 5.2rem;
		border-radius: 999px;
		background:
			radial-gradient(ellipse 60% 55% at 50% 40%, rgba(255, 255, 255, 0.07), transparent 70%),
			radial-gradient(ellipse at center, #1c6b45 0%, #135236 55%, #0b3a26 100%);
		box-shadow:
			0 0 0 10px #3a2516,
			0 0 0 13px #1f130b,
			0 0 0 14px rgba(255, 210, 150, 0.12),
			inset 0 0 60px rgba(0, 0, 0, 0.55),
			0 24px 60px rgba(0, 0, 0, 0.6);
	}
	.rail-line {
		position: absolute;
		inset: 1.1rem;
		border-radius: 999px;
		border: 1.5px solid rgba(255, 255, 255, 0.09);
	}
	.spot {
		display: grid;
		min-width: 0;
		z-index: 1;
	}
	.spot {
		align-self: center;
	}
	.spot.bc {
		grid-column: 2 / 4;
		grid-row: 3;
		justify-self: center;
		width: min(100%, 17rem);
	}
	.centre {
		grid-area: c;
		display: grid;
		place-items: center;
		min-height: 0;
		min-width: 0;
		padding: 0.6rem 1.2rem 0.4rem;
	}
	.word {
		text-align: center;
		color: #dfeee6;
	}
	.kicker {
		font-size: 0.78rem;
		font-weight: 850;
		letter-spacing: 0.18em;
		text-transform: uppercase;
		color: #9fd3b6;
	}
	.big {
		font-family: var(--display);
		font-size: 2.6rem;
		font-weight: 900;
		color: #fff;
	}
	.sub {
		margin-top: 0.3rem;
		color: #b9d6c6;
	}
	.sub.open {
		display: inline-block;
		padding: 0.15rem 0.7rem;
		border-radius: 999px;
		background: rgba(63, 208, 122, 0.18);
		border: 1px solid rgba(63, 208, 122, 0.5);
		color: #8ff0b6;
		font-weight: 800;
		font-size: 0.8rem;
		letter-spacing: 0.08em;
		text-transform: uppercase;
	}
	/* A phone: the book on top, then the seats in a plain grid; no felt to wrap around. */
	@container ts (max-width: 760px) {
		.table {
			grid-template-columns: repeat(2, minmax(0, 1fr));
			grid-template-rows: none;
			grid-template-areas: none;
			height: auto;
		}
		.felt {
			display: none;
		}
		.centre {
			grid-area: auto;
			grid-column: 1 / -1;
			order: -1;
			padding: 0.5rem 0.3rem;
			border-radius: var(--radius);
			background: radial-gradient(ellipse at center, #1c6b45 0%, #135236 60%, #0b3a26 100%);
		}
		/* The slot is set inline for the oval table; here every seat just takes the next cell. */
		.spot,
		.spot.bc {
			grid-area: auto !important;
			grid-column: auto;
			grid-row: auto;
			width: auto;
			justify-self: stretch;
		}
	}
	@container ts (max-width: 520px) {
		.table {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
