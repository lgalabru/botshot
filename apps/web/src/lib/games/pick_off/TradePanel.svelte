<script lang="ts">
	// The spectator's phone: one tap trades against the makers. BUY and SELL each show the price
	// they would get and grey out with a ring during the cooldown and at the position cap; chips
	// pick the size; flatten closes. The answer replaces the position line at once. A tip takes
	// the whole screen in green or red with its countdown, its button grows until the jump, then
	// the screen says what the tip made. Everyone else sees that a tip is out and how many know.
	import { onDestroy, untrack } from 'svelte';
	import { prefersReducedMotion } from 'svelte/motion';
	import { act as send, describeFailure } from '../../api/client.ts';
	import type { GameAction, Json } from '../../api/types.ts';
	import { spectatorFor } from '../../credentials.ts';
	import Countdown from '../../show/Countdown.svelte';
	import { countdownText } from '../../show/format.ts';
	import type { PoPublic, PoSettings, PoSpectatorMine } from './types.ts';
	import { countWord, fillWords, ordinal, positionWords, px, qtyChips, refusalWords, signedCredits, tipBand, tradeButtons } from './view.ts';

	let {
		me,
		pub,
		settings,
		matchId,
		act,
		enabled,
		rate
	}: {
		me: PoSpectatorMine;
		pub: PoPublic;
		settings: PoSettings;
		matchId: string;
		act: (action: GameAction) => Promise<Json>;
		/** False during a replay or outside a running stage. */
		enabled: boolean;
		rate: number;
	} = $props();

	const chips = $derived(qtyChips(settings.crowd_max_order));
	// svelte-ignore state_referenced_locally
	let qty = $state(settings.crowd_max_order);
	let busy = $state(false);
	let note = $state<{ text: string; tone: 'good' | 'part' | 'bad'; at: number } | null>(null);

	// The cooldown counts down between document updates; our own answer restarts it at once.
	let base = $state({ ms: 0, at: 0 });
	let tick = $state(0);
	$effect(() => {
		const ms = me.cooldown_ms;
		untrack(() => {
			const left = Math.max(0, base.ms - (performance.now() - base.at) * rate);
			if (Math.abs(left - ms) > 150 || ms === 0) base = { ms, at: performance.now() };
		});
	});
	const timer = setInterval(() => (tick += 1), 100);
	onDestroy(() => clearInterval(timer));
	const cooling = $derived.by(() => {
		void tick;
		return Math.max(0, base.ms - (performance.now() - base.at) * Math.max(rate, 0.0001));
	});
	const ring = $derived(settings.crowd_cooldown_ms > 0 ? Math.min(1, cooling / settings.crowd_cooldown_ms) : 0);
	const buttons = $derived(tradeButtons(me, pub, qty, cooling, enabled));
	const showNote = $derived.by(() => {
		void tick;
		return note != null && performance.now() - note.at < 4500 ? note : null;
	});

	// A tip: remember what it found us holding, so the screen can say what it made after the jump.
	let held = $state<{ id: number; direction: 'up' | 'down'; band: string; startExtracted: number } | null>(null);
	let after = $state<{ id: number; direction: 'up' | 'down'; at: number } | null>(null);
	$effect(() => {
		const tip = me.tip;
		untrack(() => {
			if (tip && held?.id !== tip.id) {
				held = { id: tip.id, direction: tip.direction, band: tipBand(tip), startExtracted: me.extracted };
				after = null;
				try {
					// A browser refuses to buzz a page nobody has touched, and says so as a
					// console error: ask only once the spectator has tapped something.
					if (navigator.userActivation?.hasBeenActive ?? true) navigator.vibrate?.([120, 60, 120]);
				} catch {
					// Vibration is a nicety; some browsers refuse it.
				}
			} else if (!tip && held && !after) {
				after = { id: held.id, direction: held.direction, at: performance.now() };
			}
		});
	});
	const jumped = $derived(after && pub.last_jump?.id === after.id ? pub.last_jump : null);
	const made = $derived(held ? me.extracted - held.startExtracted : 0);
	const showAfter = $derived.by(() => {
		void tick;
		return after != null && performance.now() - after.at < 15_000;
	});

	/** Sends as this spectator and keeps the game's refusal to say here; `act` is the fallback. */
	async function run(action: GameAction): Promise<Json | null> {
		const mine = spectatorFor(matchId);
		if (!mine || mine.spectator_id !== me.spectator_id) return act(action);
		try {
			return await send(matchId, action, mine.token);
		} catch (e) {
			const text = refusalWords(describeFailure(e), settings);
			note = { text, tone: 'bad', at: performance.now() };
			const retry = /retry_in_ms (\d+)/.exec(describeFailure(e));
			if (retry) base = { ms: Number(retry[1]), at: performance.now() };
			return null;
		}
	}

	async function trade(side: 'buy' | 'sell') {
		const b = buttons[side];
		if (!b.ok || busy) return;
		busy = true;
		const asked = b.qty;
		const r = (await run({ type: 'trade', side, qty: asked })) as Record<string, unknown> | null;
		busy = false;
		answered(r, asked);
	}

	async function flatten() {
		if (!buttons.flatten.ok || busy) return;
		busy = true;
		const asked = Math.min(buttons.flatten.qty, settings.crowd_max_order);
		const r = (await run({ type: 'flatten' })) as Record<string, unknown> | null;
		busy = false;
		answered(r, asked);
	}

	function answered(r: Record<string, unknown> | null, asked: number) {
		if (!r) return;
		const filled = typeof r.filled === 'number' ? r.filled : 0;
		const avg = typeof r.avg_price === 'number' ? r.avg_price : null;
		note = { text: fillWords(filled, asked, avg), tone: filled >= asked ? 'good' : filled > 0 ? 'part' : 'bad', at: performance.now() };
		if (typeof r.cooldown_ms === 'number') base = { ms: r.cooldown_ms, at: performance.now() };
	}

	const lastTrade = $derived(pub.tape.findLast((t) => t.taker === 'crowd' && t.name !== me.name) ?? null);
	const tipDir = $derived(me.tip?.direction ?? null);
</script>

<section class={['phone', tipDir ? `tipped ${tipDir}` : '', { still: prefersReducedMotion.current }]} aria-label="Trade PICK">
	{#if me.tip}
		<div class="tiphead" role="alert">
			<span class="tipword">Tip</span>
			<span class="tipline">PICK goes <b>{tipBand(me.tip)}</b></span>
			<span class="tipclock"><Countdown ms={me.tip.jump_in_ms} total={settings.tip_lead_s * 1000} label="jump" running={enabled} {rate} size={84} urgentBelow={4000} /></span>
			<span class="tiphint">Only a few know. {me.tip.direction === 'up' ? 'Buy' : 'Sell'} before the jump, then flatten.</span>
		</div>
	{:else if showAfter && held}
		<div class={['afterhead', made >= 0 ? 'won' : 'lost']} role="status">
			<span class="tipword small">Your tip</span>
			<span class="tipline">
				{#if jumped}PICK jumped <b class="num">{jumped.pct > 0 ? '+' : '−'}{Math.abs(jumped.pct).toFixed(1)} %</b>{:else}The jump came{/if}
			</span>
			<span class="madeword">it made <b class="num">{signedCredits(made)}</b></span>
			{#if me.position !== 0}<span class="tiphint">Flatten to bank it: you hold {me.position > 0 ? '+' : '−'}{Math.abs(me.position)}.</span>{/if}
		</div>
	{/if}

	<div class="top">
		<span class="mkt">PICK <b class="num">{px(pub.market.ref)}</b></span>
		<span class="left num">{pub.clock.phase === 'trading' && pub.clock.ends_in_ms != null ? `${countdownText(pub.clock.ends_in_ms)} left` : pub.clock.phase === 'warmup' ? 'opens soon' : 'closed'}</span>
	</div>
	<div class="me">
		<span class="you">you <b class={['num', me.extracted >= 0 ? 'pos' : 'neg']}>{signedCredits(me.extracted)}</b>{#if me.rank}<span class="num">&nbsp;· {ordinal(me.rank)} of {me.of}</span>{/if}</span>
	</div>
	<div class={['answer', showNote?.tone ?? 'pos-line']} aria-live="polite">
		{showNote ? showNote.text : positionWords(me)}
	</div>

	{#if pub.tip && !me.tip && pub.clock.phase === 'trading'}
		<div class="tipout" role="status">
			<b>A tip is out:</b> <span class="num">{countWord(pub.tip.tipped).toLowerCase()} know</span> · jump in <span class="num">{countdownText(pub.tip.jump_in_ms)}</span>
		</div>
	{/if}

	<div class={['buttons', { grow: tipDir }]}>
		{#each ['buy', 'sell'] as const as side (side)}
			{@const b = buttons[side]}
			<button
				type="button"
				class={['trade', side, { off: !b.ok, cool: b.why === 'cooldown', big: (tipDir === 'up' && side === 'buy') || (tipDir === 'down' && side === 'sell') }]}
				disabled={!b.ok || busy}
				style:--ring="{ring * 360}deg"
				onclick={() => trade(side)}
			>
				<span class="verb">{side === 'buy' ? 'Buy' : 'Sell'} {b.qty}</span>
				<span class="at num">{b.price != null ? `@ ${px(b.price)}` : 'no quote'}</span>
				{#if b.why}<span class="why">{b.why === 'cooldown' ? `wait ${(Math.ceil(cooling / 100) / 10).toFixed(1)} s` : b.why}</span>{/if}
			</button>
		{/each}
	</div>

	<div class="row">
		<span class="lbl">lots</span>
		<span class="chips" role="radiogroup" aria-label="Lots per order">
			{#each chips as n (n)}
				<button type="button" role="radio" aria-checked={qty === n} class={['chip', { on: qty === n }]} onclick={() => (qty = n)}>{n}</button>
			{/each}
		</span>
		<button type="button" class="flat" disabled={!buttons.flatten.ok || busy} onclick={flatten}>Flatten</button>
	</div>

	<p class="foot">
		{#if me.kicked}
			The organizer removed you from trading.
		{:else if lastTrade}
			<span class="num">{lastTrade.name} {lastTrade.side === 'buy' ? 'bought' : 'sold'} {lastTrade.size} @ {px(lastTrade.price)}</span>
		{:else}
			Hold up to {settings.crowd_max_position} lots either way · {settings.crowd_max_order} an order · one order every {settings.crowd_cooldown_ms / 1000} s
		{/if}
	</p>
</section>

<style>
	.phone {
		--buy: var(--up);
		--sell: var(--down);
		display: grid;
		gap: 0.55rem;
		padding: 0.8rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		max-width: 32rem;
	}
	.top,
	.me {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.5rem;
	}
	.mkt {
		font-size: 0.8rem;
		font-weight: 850;
		letter-spacing: 0.12em;
		color: var(--text-2);
	}
	.mkt b {
		font-size: 1.6rem;
		letter-spacing: 0;
		color: var(--text);
	}
	.left {
		font-weight: 800;
		color: var(--text-2);
	}
	.you {
		font-weight: 650;
		color: var(--text-2);
	}
	.you b {
		font-size: 1.15rem;
	}
	.pos {
		color: var(--up);
	}
	.neg {
		color: var(--down);
	}
	.answer {
		min-height: 1.9rem;
		display: flex;
		align-items: center;
		padding: 0 0.6rem;
		border-radius: 6px;
		font-size: 1.05rem;
		font-weight: 800;
		font-variant-numeric: tabular-nums;
		background: color-mix(in srgb, var(--text-3) 10%, transparent);
	}
	.answer.good {
		background: color-mix(in srgb, var(--up) 22%, transparent);
		color: var(--text);
	}
	.answer.part {
		background: color-mix(in srgb, var(--tip) 24%, transparent);
	}
	.answer.bad {
		background: color-mix(in srgb, var(--down) 20%, transparent);
		font-size: 0.9rem;
		font-weight: 700;
		line-height: 1.25;
		padding: 0.3rem 0.6rem;
	}
	.tipout {
		padding: 0.45rem 0.6rem;
		border-radius: 6px;
		border: 1.5px solid var(--tip);
		background: color-mix(in srgb, var(--tip) 14%, transparent);
		font-weight: 650;
	}
	.tipout b {
		color: var(--tip);
	}
	.buttons {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 0.6rem;
	}
	.trade {
		position: relative;
		display: grid;
		align-content: center;
		justify-items: center;
		gap: 0.1rem;
		min-height: 5.2rem;
		border: none;
		border-radius: 12px;
		color: #fff;
		font: inherit;
		cursor: pointer;
		isolation: isolate;
		transition:
			min-height 0.35s ease,
			filter 0.2s ease;
	}
	.trade.buy {
		background: color-mix(in srgb, var(--buy) 82%, #000);
	}
	.trade.sell {
		background: color-mix(in srgb, var(--sell) 82%, #000);
	}
	.trade:active:not(:disabled) {
		filter: brightness(1.2);
	}
	.trade.off {
		filter: grayscale(0.9) brightness(0.6);
		cursor: not-allowed;
	}
	/* The cooldown ring drains around the edge: a border drawn by masking out the middle, so it
	   never covers the label. */
	.trade.cool::before {
		content: '';
		position: absolute;
		inset: 0;
		padding: 3px;
		border-radius: 12px;
		background: conic-gradient(#fff var(--ring), rgba(255, 255, 255, 0.12) 0);
		-webkit-mask:
			linear-gradient(#000 0 0) content-box,
			linear-gradient(#000 0 0);
		mask:
			linear-gradient(#000 0 0) content-box,
			linear-gradient(#000 0 0);
		-webkit-mask-composite: xor;
		mask-composite: exclude;
		pointer-events: none;
	}
	.verb {
		font-family: var(--display);
		font-size: 1.55rem;
		font-weight: 900;
		text-transform: uppercase;
		letter-spacing: 0.03em;
	}
	.at {
		font-size: 1.15rem;
		font-weight: 800;
	}
	.why {
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		opacity: 0.9;
		font-variant-numeric: tabular-nums;
	}
	.row {
		display: flex;
		align-items: center;
		gap: 0.5rem;
	}
	.lbl {
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.chips {
		display: flex;
		gap: 0.3rem;
		flex: 1;
	}
	.chip {
		min-width: 2.4rem;
		height: 2.4rem;
		border-radius: 99px;
		border: 1.5px solid var(--stage-line);
		background: transparent;
		color: var(--text);
		font: inherit;
		font-weight: 800;
		cursor: pointer;
	}
	.chip.on {
		background: var(--text);
		color: var(--stage-bg);
		border-color: var(--text);
	}
	.flat {
		height: 2.4rem;
		padding: 0 0.9rem;
		border-radius: 99px;
		border: 1.5px solid var(--text-2);
		background: transparent;
		color: var(--text);
		font: inherit;
		font-weight: 800;
		cursor: pointer;
	}
	.flat:disabled {
		opacity: 0.4;
		cursor: not-allowed;
	}
	.foot {
		margin: 0;
		font-size: 0.78rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}

	/* The tip. */
	.tiphead,
	.afterhead {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.2rem 0.6rem;
		padding: 0.7rem 0.8rem;
		border-radius: 10px;
		color: #fff;
	}
	.tipped.up .tiphead {
		background: linear-gradient(160deg, #1f9d55, #0d5a30);
	}
	.tipped.down .tiphead {
		background: linear-gradient(160deg, #d6453d, #7a1a15);
	}
	.afterhead.won {
		background: linear-gradient(160deg, #1f9d55, #0d5a30);
	}
	.afterhead.lost {
		background: linear-gradient(160deg, #6b7280, #374151);
	}
	.tipword {
		font-family: var(--display);
		font-size: 2.6rem;
		font-weight: 900;
		line-height: 1;
		letter-spacing: 0.06em;
		text-transform: uppercase;
	}
	.tipword.small {
		font-size: 1.4rem;
	}
	.tipline {
		grid-column: 1;
		font-size: 1.25rem;
		font-weight: 700;
	}
	.tipline b {
		font-family: var(--display);
		font-size: 1.6rem;
		font-weight: 900;
	}
	.tipclock {
		grid-column: 2;
		grid-row: 1 / span 2;
	}
	.tiphint {
		grid-column: 1 / -1;
		font-size: 0.85rem;
		opacity: 0.9;
	}
	.madeword {
		grid-column: 1 / -1;
		font-size: 1.15rem;
		font-weight: 700;
	}
	.madeword b {
		font-family: var(--display);
		font-size: 2.2rem;
		font-weight: 900;
	}
	.tipped.up {
		background: color-mix(in srgb, #1f9d55 22%, var(--stage-panel));
		border-color: #1f9d55;
	}
	.tipped.down {
		background: color-mix(in srgb, #d6453d 22%, var(--stage-panel));
		border-color: #d6453d;
	}
	.buttons.grow .trade:not(.big) {
		min-height: 3.6rem;
	}
	.trade.big {
		min-height: 9rem;
		box-shadow: 0 0 0 3px #fff3;
		animation: beckon 1.2s ease-in-out infinite alternate;
	}
	.buttons.grow {
		grid-template-columns: 1fr;
	}
	.buttons.grow .trade.big {
		order: -1;
	}
	.buttons.grow .trade.big .verb {
		font-size: 2.6rem;
	}
	@keyframes beckon {
		from {
			transform: scale(1);
		}
		to {
			transform: scale(1.025);
		}
	}
	.still .trade.big {
		animation: none;
	}
	@media (prefers-reduced-motion: reduce) {
		.trade {
			transition: none;
		}
		.trade.big {
			animation: none;
		}
	}
	/* On a phone the tip takes the whole screen: the panel becomes the page until the jump. */
	@media (max-width: 700px) {
		.phone.tipped {
			position: fixed;
			inset: 0;
			z-index: 60;
			max-width: none;
			border-radius: 0;
			border: none;
			align-content: start;
			overflow-y: auto;
			padding: 1rem 0.9rem;
		}
		.phone.tipped.up {
			background: color-mix(in srgb, #1f9d55 30%, var(--stage-bg));
		}
		.phone.tipped.down {
			background: color-mix(in srgb, #d6453d 30%, var(--stage-bg));
		}
		.phone.tipped .trade.big {
			min-height: 42vh;
		}
		.phone.tipped .tipword {
			font-size: 3.4rem;
		}
	}
</style>
