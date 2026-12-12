<script lang="ts">
	// The settlement in the middle of the table: the cards open in seat order, each adding to a
	// running sum that counts up to the true sum, then the hand's biggest winner and loser and
	// any bust. The seats' own cards turn in step (Seat.svelte uses the same timing).
	import { onDestroy } from 'svelte';
	import { prefersReducedMotion } from 'svelte/motion';
	import { seatColor } from '../../show/seats.ts';
	import { chips, signedChips, type SettleStep } from './view.ts';

	let {
		hand,
		sum,
		steps,
		stepMs,
		last,
		seatName
	}: {
		hand: number;
		sum: number;
		steps: SettleStep[];
		/** How long each card takes to open. */
		stepMs: number;
		/** The market's last trade, to set against the truth. */
		last: number | null;
		seatName: (id: string | null) => string;
	} = $props();

	let shown = $state(0);
	let timer: ReturnType<typeof setInterval> | null = null;
	let startedFor = -1;
	$effect(() => {
		if (hand === startedFor) return;
		startedFor = hand;
		if (timer) clearInterval(timer);
		timer = null;
		if (prefersReducedMotion.current || stepMs <= 0) {
			shown = steps.length;
			return;
		}
		shown = 0;
		timer = setInterval(() => {
			shown += 1;
			if (shown >= steps.length && timer) {
				clearInterval(timer);
				timer = null;
			}
		}, stepMs);
	});
	onDestroy(() => timer && clearInterval(timer));

	const done = $derived(shown >= steps.length);
	const running = $derived(shown === 0 ? 0 : (steps[Math.min(shown, steps.length) - 1]?.running ?? 0));
	const net = (s: SettleStep) => s.delta - s.fee;
	const best = $derived(steps.length ? steps.reduce((a, b) => (net(b) > net(a) ? b : a)) : null);
	const worst = $derived(steps.length ? steps.reduce((a, b) => (net(b) < net(a) ? b : a)) : null);
	const busts = $derived(steps.filter((s) => s.bust));
</script>

<section class="settle" aria-label="Hand {hand} settles at {sum}">
	<div class="kicker">Hand {hand} · the cards open</div>
	<div class={['total', 'num', { done }]} aria-hidden="true">{done ? sum : running}</div>
	<ol class="cards" aria-hidden="true">
		{#each steps as s, i (s.seat_id)}
			<li class={{ on: i < shown }} style:--c={seatColor(s.seat_id)}>
				{#if i > 0}<span class="plus">+</span>{/if}
				<span class="chip num" title={seatName(s.seat_id)}>{s.number}</span>
			</li>
		{/each}
	</ol>
	<div class={['after', { done }]}>
		<div class="line">
			Settles at <b class="num">{sum}</b>
			{#if last != null}
				· last trade <b class="num">{last}</b>, <span class={last > sum ? 'down' : last < sum ? 'up' : ''}>{last === sum ? 'right on it' : `${Math.abs(last - sum)} ${last > sum ? 'too high' : 'too low'}`}</span>
			{/if}
		</div>
		{#if best && worst && net(best) !== net(worst)}
			<div class="line who">
				<span><span class="name" style:color={seatColor(best.seat_id)}>{seatName(best.seat_id)}</span> <b class="num up">{signedChips(net(best))}</b></span>
				<span><span class="name" style:color={seatColor(worst.seat_id)}>{seatName(worst.seat_id)}</span> <b class="num down">{signedChips(net(worst))}</b></span>
			</div>
		{/if}
		{#if busts.length}
			<div class="line bust">Bust: {busts.map((b) => seatName(b.seat_id)).join(', ')}</div>
		{:else if done}
			<div class="line quiet">Nobody busts · {chips(steps.reduce((a, s) => a + Math.max(0, net(s)), 0))} chips changed hands</div>
		{/if}
	</div>
</section>

<style>
	.settle {
		display: grid;
		justify-items: center;
		align-content: center;
		gap: 0.5rem;
		width: 100%;
		max-width: 44rem;
		height: 100%;
		padding: 0.6rem 1rem;
		border-radius: 14px;
		background: radial-gradient(70% 70% at 50% 40%, rgba(245, 197, 66, 0.16), transparent 70%), rgba(4, 22, 14, 0.55);
		border: 1px solid rgba(245, 197, 66, 0.3);
		color: #eef3f0;
		text-align: center;
	}
	.kicker {
		font-size: 0.78rem;
		font-weight: 850;
		letter-spacing: 0.18em;
		text-transform: uppercase;
		color: #d9c48a;
	}
	.total {
		font-family: var(--display);
		font-size: 5.4rem;
		font-weight: 900;
		line-height: 1;
		color: #fff;
		font-variant-numeric: tabular-nums;
		min-width: 3ch;
	}
	.total.done {
		color: var(--gold);
		text-shadow: 0 0 30px rgba(245, 197, 66, 0.55);
		animation: land 0.5s cubic-bezier(0.2, 0.9, 0.3, 1.4);
	}
	@keyframes land {
		from {
			transform: scale(1.25);
		}
		to {
			transform: none;
		}
	}
	.cards {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		justify-content: center;
		align-items: center;
		gap: 0.25rem;
	}
	.cards li {
		display: flex;
		align-items: center;
		gap: 0.25rem;
		opacity: 0.18;
		transform: translateY(6px);
		transition:
			opacity 0.25s,
			transform 0.25s;
	}
	.cards li.on {
		opacity: 1;
		transform: none;
	}
	.chip {
		display: grid;
		place-items: center;
		min-width: 2.1rem;
		height: 2.6rem;
		padding: 0 0.2rem;
		border-radius: 5px;
		background: linear-gradient(160deg, #fffdf6, #efe7d2);
		color: #1b1f24;
		font-weight: 900;
		font-size: 1.2rem;
		box-shadow: 0 0 0 2px var(--c);
	}
	.plus {
		color: #a9c2b5;
		font-weight: 800;
	}
	.after {
		display: grid;
		gap: 0.2rem;
		opacity: 0;
		transition: opacity 0.4s;
	}
	.after.done {
		opacity: 1;
	}
	.line {
		font-size: 0.95rem;
		color: #cfdcd5;
	}
	.line b {
		color: #fff;
	}
	.who {
		display: flex;
		gap: 1.6rem;
		justify-content: center;
		flex-wrap: wrap;
	}
	.name {
		font-weight: 800;
		filter: brightness(1.25);
	}
	.up {
		color: var(--up) !important;
	}
	.down {
		color: #ff8a80 !important;
	}
	.bust {
		font-weight: 900;
		color: #ff8a80;
		text-transform: uppercase;
		letter-spacing: 0.08em;
	}
	.quiet {
		color: #a9c2b5;
		font-size: 0.85rem;
	}
	@media (prefers-reduced-motion: reduce) {
		.total.done {
			animation: none;
		}
		.cards li {
			transition: none;
		}
	}
</style>
