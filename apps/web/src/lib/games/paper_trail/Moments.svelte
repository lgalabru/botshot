<script lang="ts">
	// The moments: a ribbon for a round's start, a line crossed or cleared, the pot paid, a fault
	// or a ruling; and BUSTED, a card over the market with the room's bar filling past the line
	// and the price jumping. Both are picked from the show clock (view.ts `ribbonAt`, `bustAt`),
	// so a screen that joins late or a replay scrubbed here shows the same moment. Neither covers
	// the room, so the struck-through company stays readable beneath.
	import Confetti from '../../show/Confetti.svelte';
	import { untrack } from 'svelte';
	import { jumpText, price, prob, type BustMoment, type Ribbon } from './view.ts';

	let {
		ribbon,
		bust,
		winner,
		celebrate
	}: {
		ribbon: Ribbon | null;
		bust: BustMoment | null;
		winner: boolean;
		/** False on a paused or scrubbed replay: a jump to the end is not the winner arriving. */
		celebrate: boolean;
	} = $props();

	// Confetti once, when the winner arrives while the page watches.
	let fire = $state(0);
	let had: boolean | null = null;
	$effect(() => {
		const w = winner;
		untrack(() => {
			if (had === false && w && celebrate) fire += 1;
			had = w;
		});
	});
	const fillShare = (b: BustMoment) => Math.min(1, b.pooled / (b.threshold * 1.5));
</script>

{#if ribbon}
	{#key ribbon.id}
		<div class={['ribbon', ribbon.tone]} role="status">
			<b>{ribbon.title}</b>
			<span>{ribbon.text}</span>
		</div>
	{/key}
{/if}

{#if bust}
	{#key bust.id}
		<div class="bust" role="alert">
			<div class="word">Busted</div>
			<div class="cell">
				<span class="tk">{bust.ticker}</span>
				<span class="ev">{bust.eventLabel}</span>
				<span class={['jp', 'num', bust.jumpPct < 0 ? 'down' : 'up']}>{jumpText(bust.jumpPct)}</span>
			</div>
			<div class="bar" aria-label="The room at {prob(bust.pooled)} against a line of {prob(bust.threshold)}">
				<i style:--to={fillShare(bust)}></i>
				<span class="line" style:left="{(1 / 1.5) * 100}%"><em class="num">line {prob(bust.threshold)}</em></span>
				<span class="val num">{prob(bust.pooled)}</span>
			</div>
			<div class="px num">
				{#if bust.from != null}<span class="from">{price(bust.from)}</span><span class="arrow">→</span>{/if}
				<b class={bust.jumpPct < 0 ? 'down' : 'up'}>{bust.expected ? '≈' : ''}{price(bust.to)}</b>
			</div>
			<p>The story breaks now. The insider's profit this round goes to the pot; their code shows at the reveal.</p>
		</div>
	{/key}
{/if}

<Confetti {fire} />

<style>
	/* Over the round strip in the top bar, the one thing on screen that can wait. */
	.ribbon {
		position: absolute;
		left: var(--ribbon-left, 15.6rem);
		top: var(--ribbon-top, 0.75rem);
		z-index: 30;
		display: flex;
		align-items: center;
		gap: 0.9rem;
		width: var(--ribbon-width, 46rem);
		max-width: calc(100% - 2rem);
		min-height: 4.4rem;
		padding: 0.45rem 1.2rem;
		border-radius: 0.6rem;
		background: color-mix(in srgb, var(--surface-3) 96%, transparent);
		border: 2px solid var(--edge, var(--pt-ink));
		box-shadow: 0 16px 40px rgba(0, 0, 0, 0.55);
		animation: drop 0.45s cubic-bezier(0.2, 0.9, 0.3, 1.2) both;
		pointer-events: none;
	}
	.ribbon b {
		font-family: var(--display);
		font-size: 1.5rem;
		font-weight: 900;
		letter-spacing: 0.05em;
		text-transform: uppercase;
		white-space: nowrap;
		color: var(--edge, var(--pt-ink));
	}
	.ribbon span {
		font-size: 1rem;
		font-weight: 650;
		color: var(--text);
		min-width: 0;
	}
	.ribbon.round,
	.ribbon.start {
		--edge: var(--pt-ink);
	}
	.ribbon.line {
		--edge: var(--pt-red);
		background: color-mix(in srgb, #3a0d10 96%, transparent);
	}
	.ribbon.cleared {
		--edge: var(--pt-amber);
	}
	.ribbon.pot {
		--edge: var(--gold);
	}
	.ribbon.fault,
	.ribbon.ruling {
		--edge: var(--warn);
	}
	.bust {
		position: absolute;
		z-index: 31;
		left: var(--bust-left, 50%);
		top: 50%;
		transform: translate(-50%, -50%);
		width: min(34rem, 90%);
		display: grid;
		gap: 0.7rem;
		padding: 1.2rem 1.5rem 1.1rem;
		border-radius: 0.8rem;
		background: color-mix(in srgb, #2a070a 97%, transparent);
		border: 3px solid var(--pt-red);
		box-shadow:
			0 0 60px color-mix(in srgb, var(--pt-red) 55%, transparent),
			0 30px 80px rgba(0, 0, 0, 0.6);
		animation: slam 0.5s cubic-bezier(0.2, 0.9, 0.3, 1.35) both;
		pointer-events: none;
	}
	.word {
		font-family: var(--display);
		font-size: 4rem;
		font-weight: 900;
		line-height: 0.9;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: #fff;
		text-shadow: 0 0 24px var(--pt-red);
	}
	.cell {
		display: flex;
		align-items: baseline;
		gap: 0.7rem;
		flex-wrap: wrap;
	}
	.tk {
		font-family: var(--display);
		font-size: 2rem;
		font-weight: 900;
	}
	.ev {
		font-size: 1.35rem;
		font-weight: 800;
	}
	.jp {
		font-size: 1.5rem;
		font-weight: 900;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--down);
	}
	.bar {
		position: relative;
		height: 1.6rem;
		margin-bottom: 0.9rem;
		border-radius: 99px;
		background: rgba(255, 255, 255, 0.08);
		overflow: visible;
	}
	.bar i {
		position: absolute;
		inset: 0 auto 0 0;
		border-radius: 99px;
		background: linear-gradient(90deg, var(--pt-amber), var(--pt-red) 60%);
		width: calc(var(--to) * 100%);
		animation: fill 1.4s cubic-bezier(0.3, 0.7, 0.3, 1) both;
	}
	.bar .line {
		position: absolute;
		top: -0.35rem;
		bottom: -0.35rem;
		width: 3px;
		background: #fff;
	}
	.bar .line em {
		position: absolute;
		bottom: -1.25rem;
		left: 50%;
		transform: translateX(-50%);
		font-style: normal;
		font-size: 0.7rem;
		font-weight: 800;
		white-space: nowrap;
		color: #fff;
	}
	.bar .val {
		position: absolute;
		right: 0.6rem;
		top: 50%;
		transform: translateY(-50%);
		font-weight: 900;
		color: #fff;
	}
	.px {
		display: flex;
		align-items: baseline;
		gap: 0.6rem;
		font-size: 1.2rem;
	}
	.px .from {
		color: var(--text-3);
	}
	.px b {
		font-family: var(--display);
		font-size: 2rem;
		animation: pop 0.7s 0.9s cubic-bezier(0.2, 0.9, 0.3, 1.6) both;
	}
	.arrow {
		color: var(--text-3);
	}
	p {
		margin: 0;
		font-size: 0.86rem;
		color: #ffd6d3;
	}
	@keyframes drop {
		from {
			transform: translateY(-1rem);
			opacity: 0;
		}
	}
	@keyframes slam {
		from {
			transform: translate(-50%, -50%) scale(1.25);
			opacity: 0;
		}
	}
	@keyframes fill {
		from {
			width: 0;
		}
	}
	@keyframes pop {
		from {
			transform: scale(0.6);
			opacity: 0;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.ribbon,
		.bust,
		.bar i,
		.px b {
			animation: none;
		}
	}
</style>
