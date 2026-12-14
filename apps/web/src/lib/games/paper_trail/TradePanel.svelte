<script lang="ts">
	// A spectator's own game, built for a thumb: cash, equity, rank and taps left; then a card per
	// company with price, move, position and profit, Buy and Sell in each size and Close. The
	// answer to a tap replaces the position line at once; a refusal says why in plain words, and
	// a rate limit shows the wait. An insider's screen sits on top until the reveal.
	import { onDestroy } from 'svelte';
	import type { GameAction, Json } from '../../api/types.ts';
	import Insider from './Insider.svelte';
	import type { PtPublic, SpectatorMine } from './types.ts';
	import {
		answerWords,
		credits,
		insiderView,
		jumpText,
		ordinal,
		pct,
		positionWords,
		price,
		readTradeAnswer,
		refusalParts,
		refusalWords,
		retryMs,
		SHORT,
		signedWhole,
		tokenCards,
		tradeSizes
	} from './view.ts';

	let {
		me,
		pub,
		act,
		enabled,
		tapsPer10s,
		seatName,
		elapsedMs
	}: {
		me: SpectatorMine;
		pub: PtPublic;
		act: (action: GameAction, options?: { onError?: (text: string) => void }) => Promise<Json>;
		/** False during a replay, on the broadcast, or outside a running match. */
		enabled: boolean;
		tapsPer10s: number;
		seatName: (id: string | null) => string;
		elapsedMs: number;
	} = $props();

	const phase = $derived(pub.clock.phase);
	const open = $derived(phase === 'warmup' || phase === 'trading');
	const cards = $derived(tokenCards(pub, me));
	const sizes = $derived(tradeSizes(pub));
	const insider = $derived(insiderView(me, pub));
	const ranked = $derived(me.rank > 0);

	/** What the last tap on each company said, until the document catches up or it goes stale. */
	let notes = $state<Record<number, { text: string; tone: 'good' | 'bad'; size: number | null; at: number }>>({});
	let busy = $state<number | null>(null);
	let waitUntil = $state(0);
	let wall = $state(performance.now());
	const timer = setInterval(() => (wall = performance.now()), 200);
	onDestroy(() => clearInterval(timer));
	const waitMs = $derived(Math.max(0, waitUntil - wall));

	function noteFor(c: number, size: number) {
		const n = notes[c];
		if (!n) return null;
		// A good answer stands until the document shows the new position; any note fades in 8 s.
		if (wall - n.at > 8000) return null;
		if (n.tone === 'good' && n.size != null && n.size === size && wall - n.at > 2500) return null;
		return n;
	}

	async function send(c: number, action: GameAction, side: 'buy' | 'sell' | 'close') {
		busy = c;
		let failed: string | null = null;
		const r = await act(action, { onError: (text) => (failed = text) });
		const ans = readTradeAnswer(r);
		const at = performance.now();
		if (ans) notes = { ...notes, [c]: { text: answerWords(side, ans), tone: 'good', size: ans.position, at } };
		else if (failed) {
			const msg: string = failed;
			const { name } = refusalParts(msg);
			if (name === 'rate_limited') waitUntil = at + (retryMs(msg) ?? 2000);
			notes = { ...notes, [c]: { text: refusalWords(msg), tone: 'bad', size: null, at } };
		}
		busy = null;
	}

	const trade = (c: number, side: 'buy' | 'sell', size: number) => send(c, { type: 'trade', company: pub.companies[c].ticker, side, size }, side);
	const close = (c: number) => send(c, { type: 'close', company: pub.companies[c].ticker }, 'close');

	async function choose(company: number, event: string): Promise<string | null> {
		let failed: string | null = null;
		await act({ type: 'choose', company: pub.companies[company].ticker, event }, { onError: (t) => (failed = t) });
		return failed ? refusalWords(failed) : null;
	}

	let optBusy = $state(false);
	async function optOut(out: boolean) {
		optBusy = true;
		await act({ type: 'opt_out', out });
		optBusy = false;
	}
</script>

<section class="trade" aria-label="Your trading">
	{#if insider && insider.stage !== 'none'}
		<Insider view={insider} {pub} {seatName} {enabled} {elapsedMs} {choose} />
	{/if}

	<header class="me">
		<div class="who">
			<span class="label">You · {me.name}</span>
			<span class="code num">{me.trader}</span>
		</div>
		<dl class="num">
			<div><dt>Cash</dt><dd>{credits(me.cash, 0)}</dd></div>
			<div><dt>Equity</dt><dd>{credits(me.equity, 0)}</dd></div>
			<div><dt>Profit</dt><dd class={me.profit > 0 ? 'up' : me.profit < 0 ? 'down' : ''}>{signedWhole(me.profit)}</dd></div>
			<div><dt>Rank</dt><dd>{ranked ? ordinal(me.rank) : '–'}<small> of {pub.crowd.real}</small></dd></div>
			<div><dt>Taps</dt><dd class={{ down: me.taps_left === 0 }}>{me.taps_left}<small>/{tapsPer10s} per 10 s</small></dd></div>
		</dl>
	</header>

	{#if waitMs > 0}
		<p class="wait num" role="status">Too many taps: wait {(waitMs / 1000).toFixed(1)} s</p>
	{:else if !open}
		<p class="closed">{phase === 'over' ? 'The match is over: trading has closed.' : `Markets are closed for the reveal. They reopen when round ${pub.round + 1} starts.`}</p>
	{/if}

	<ul class="cards">
		{#each cards as c (c.company)}
			{@const n = noteFor(c.company, c.size)}
			<li class={{ held: c.size !== 0, broke: c.story != null }}>
				<div class="row1">
					<b class="tk">{c.ticker}</b>
					<span class="px num">{price(c.price)}</span>
					<span class={['ch', 'num', c.changePct > 0 ? 'up' : c.changePct < 0 ? 'down' : '']}>{pct(c.changePct)}</span>
				</div>
				<div class={['pos', n?.tone]} aria-live="polite">
					{#if n}
						<span>{n.text}</span>
					{:else}
						<span class="num">{positionWords(c.size, c.avg)}</span>
						{#if c.size !== 0}<b class={['num', c.pnl > 0 ? 'up' : c.pnl < 0 ? 'down' : '']}>{signedWhole(c.pnl)}</b>{:else if c.story}<span class="story">broke · {SHORT[c.story.event]} {jumpText(c.story.jumpPct)}</span>{:else}<span class="cap num">cap {c.cap}</span>{/if}
					{/if}
				</div>
				<div class="btns" style:--k={sizes.length}>
					{#each sizes as s (s)}
						<button type="button" class="buy" disabled={!enabled || !open || busy != null || waitMs > 0} onclick={() => trade(c.company, 'buy', s)} aria-label="Buy {s} {c.ticker}">Buy {s}</button>
					{/each}
					{#each sizes as s (s)}
						<button type="button" class="sell" disabled={!enabled || !open || busy != null || waitMs > 0} onclick={() => trade(c.company, 'sell', s)} aria-label="Sell {s} {c.ticker}">Sell {s}</button>
					{/each}
					<button type="button" class="close" disabled={!enabled || !open || busy != null || waitMs > 0 || c.size === 0} onclick={() => close(c.company)} aria-label="Close {c.ticker}">Close</button>
				</div>
			</li>
		{/each}
	</ul>

	<footer class="elig">
		{#if me.opted_out}
			<span>You are out of the insider draw.</span>
			<button class="link" disabled={!enabled || optBusy} onclick={() => optOut(false)}>Put me back in</button>
		{:else}
			<span>{me.eligible_next ? 'You are in the next insider draw.' : 'Trade more to enter the next insider draw.'}</span>
			<button class="link" disabled={!enabled || optBusy} onclick={() => optOut(true)}>Leave the draw</button>
		{/if}
	</footer>
</section>

<style>
	.trade {
		display: grid;
		gap: 0.6rem;
		min-width: 0;
		container: pttrade / inline-size;
	}
	.me {
		display: grid;
		gap: 0.35rem;
		padding: 0.6rem 0.75rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
	}
	.who {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.5rem;
		min-width: 0;
	}
	.label {
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.code {
		font-weight: 800;
		color: var(--pt-amber);
	}
	dl {
		margin: 0;
		display: grid;
		grid-template-columns: repeat(5, minmax(0, 1fr));
		gap: 0.4rem;
	}
	dt {
		font-size: 0.62rem;
		font-weight: 800;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	dd {
		margin: 0;
		font-size: 1rem;
		font-weight: 850;
		white-space: nowrap;
	}
	dd small {
		font-size: 0.62rem;
		font-weight: 600;
		color: var(--text-3);
	}
	@container pttrade (max-width: 420px) {
		dl {
			grid-template-columns: repeat(3, minmax(0, 1fr));
		}
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--down);
	}
	.wait,
	.closed {
		margin: 0;
		padding: 0.45rem 0.7rem;
		border-radius: var(--radius-sm);
		font-size: 0.9rem;
		font-weight: 800;
	}
	/* Sticky: the tap that hit the limit is usually far down the page. */
	.wait {
		position: sticky;
		top: 0.4rem;
		z-index: 5;
		background: color-mix(in srgb, #3a2a05 92%, transparent);
		border: 1px solid var(--pt-amber);
		color: var(--pt-amber);
		box-shadow: 0 6px 18px rgba(0, 0, 0, 0.45);
	}
	.closed {
		background: var(--surface-2);
		color: var(--text-2);
		font-weight: 650;
	}
	.cards {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(17rem, 1fr));
		gap: 0.5rem;
	}
	.cards li {
		display: grid;
		gap: 0.35rem;
		padding: 0.55rem 0.65rem;
		border-radius: var(--radius-sm);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
	}
	.cards li.held {
		border-color: color-mix(in srgb, var(--pt-ink) 60%, var(--stage-line));
	}
	.cards li.broke {
		border-color: var(--pt-red);
	}
	.row1 {
		display: flex;
		align-items: baseline;
		gap: 0.6rem;
	}
	.tk {
		font-family: var(--display);
		font-size: 1.2rem;
		font-weight: 900;
	}
	.px {
		font-size: 1.1rem;
		font-weight: 850;
		margin-left: auto;
	}
	.ch {
		font-size: 0.84rem;
		font-weight: 800;
		min-width: 4.4rem;
		text-align: right;
	}
	.pos {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.5rem;
		min-height: 1.35rem;
		padding: 0.1rem 0.4rem;
		border-radius: 0.3rem;
		background: var(--surface-2);
		font-size: 0.84rem;
		color: var(--text-2);
	}
	.pos > span:first-child {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.pos.good {
		background: color-mix(in srgb, var(--up) 18%, var(--surface-2));
		color: var(--text);
		font-weight: 700;
	}
	.pos.bad {
		background: color-mix(in srgb, var(--pt-red) 20%, var(--surface-2));
		color: #ffd6d3;
		font-weight: 700;
	}
	.pos.bad > span:first-child {
		white-space: normal;
	}
	.cap {
		font-size: 0.72rem;
		color: var(--text-3);
	}
	.story {
		font-size: 0.72rem;
		font-weight: 800;
		color: #ffb4b0;
	}
	.btns {
		display: grid;
		grid-template-columns: repeat(var(--k), minmax(0, 1fr)) 1.05fr;
		grid-template-rows: auto auto;
		gap: 0.3rem;
	}
	.btns button {
		min-height: 2.6rem;
		padding: 0.2rem;
		font-size: 0.86rem;
		font-weight: 800;
		font-variant-numeric: tabular-nums;
	}
	.btns .buy {
		background: color-mix(in srgb, var(--up) 20%, var(--surface-2));
		border-color: color-mix(in srgb, var(--up) 45%, transparent);
	}
	.btns .sell {
		background: color-mix(in srgb, var(--down) 20%, var(--surface-2));
		border-color: color-mix(in srgb, var(--down) 45%, transparent);
	}
	.btns .close {
		grid-column: -2;
		grid-row: 1 / span 2;
	}
	.btns button:disabled {
		opacity: 0.45;
	}
	.elig {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		flex-wrap: wrap;
		gap: 0.3rem 0.8rem;
		font-size: 0.8rem;
		color: var(--text-3);
	}
</style>
