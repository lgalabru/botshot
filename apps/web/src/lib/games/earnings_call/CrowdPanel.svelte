<script lang="ts">
	// A spectator's controls: the play balance, position and crowd rank; buy and sell the token;
	// and a sealed bid for a slot with the question to ask. Every reason an action cannot go
	// through is said in plain words before it is sent; a refusal from the game comes back the
	// same way.
	import { act as send, describeFailure } from '../../api/client.ts';
	import type { GameAction, Json } from '../../api/types.ts';
	import { spectatorFor } from '../../credentials.ts';
	import { showClock } from '../../show/format.ts';
	import type { EcPublic, EcSettings, SpectatorMine } from './types.ts';
	import { biddableSlots, bidProblem, bytes, credits, ordinal, positionText, price, refusalWords, signedCredits, tradeProblem } from './view.ts';

	let {
		me,
		pub,
		settings,
		matchId,
		act,
		enabled,
		spectatorId
	}: {
		me: SpectatorMine;
		pub: EcPublic;
		settings: EcSettings;
		matchId: string;
		act: (action: GameAction) => Promise<Json>;
		/** False during a replay or outside a running stage. */
		enabled: boolean;
		spectatorId: string | null;
	} = $props();

	const uid = $props.id();
	let qty = $state(1);
	let amount = $state(0);
	let question = $state('');
	let chosenSlot = $state<number | null>(null);
	let busy = $state<'buy' | 'sell' | 'bid' | null>(null);
	let note = $state<{ text: string; tone: 'good' | 'bad' } | null>(null);

	const name = $derived(spectatorFor(matchId)?.name ?? 'you');
	const slots = $derived(biddableSlots(pub));
	const slot = $derived(chosenSlot != null && slots.includes(chosenSlot) ? chosenSlot : (slots[0] ?? null));
	const buyWhy = $derived(tradeProblem(me, pub, 'buy', qty, settings));
	const sellWhy = $derived(tradeProblem(me, pub, 'sell', qty, settings));
	const bidWhy = $derived(bidProblem(pub, settings, slot, amount, question));
	const qBytes = $derived(bytes(question));
	const myBid = $derived(slot != null ? (me.bids.find((b) => b.slot === slot && b.status === 'sealed') ?? null) : null);
	const ask = $derived(pub.market.ask ?? pub.market.mid);
	const bid = $derived(pub.market.bid ?? pub.market.mid);
	$effect(() => {
		if (amount === 0) amount = settings.min_bid;
	});

	/** Sends as this spectator and keeps the game's refusal to say here; `act` is the fallback. */
	async function run(action: GameAction): Promise<Json | null> {
		const held = spectatorFor(matchId);
		if (!held || (spectatorId && held.spectator_id !== spectatorId)) return act(action);
		try {
			return await send(matchId, action, held.token);
		} catch (e) {
			note = { text: refusalWords(describeFailure(e)), tone: 'bad' };
			return null;
		}
	}

	async function trade(side: 'buy' | 'sell') {
		if (side === 'buy' ? buyWhy : sellWhy) return;
		busy = side;
		note = null;
		const r = (await run({ type: 'trade', side, qty })) as { filled?: number; avg_price?: number; position?: number } | null;
		if (r) {
			const filled = r.filled ?? 0;
			note = filled > 0
				? { text: `${side === 'buy' ? 'Bought' : 'Sold'} ${filled} at ${price(r.avg_price ?? pub.market.mid)}. You are ${positionText(r.position ?? me.position)}.`, tone: 'good' }
				: { text: 'Nothing filled: no price inside the limit right now.', tone: 'bad' };
		}
		busy = null;
	}

	async function placeBid(withdraw = false) {
		if (!withdraw && bidWhy) return;
		if (slot == null) return;
		busy = 'bid';
		note = null;
		const r = (await run({ type: 'bid', slot, amount: withdraw ? 0 : amount, question: withdraw ? (myBid?.question ?? question) : question })) as { accepted?: boolean } | null;
		if (r) note = withdraw ? { text: `Bid for slot ${slot} withdrawn.`, tone: 'good' } : { text: `Sealed: ${credits(amount)} for slot ${slot}. Nobody sees the amount until it closes.`, tone: 'good' };
		busy = null;
	}
</script>

<section class="crowd" aria-label="Your play balance">
	<header>
		<h3>In the crowd as {name}</h3>
		<dl>
			<div><dt>Balance</dt><dd class="num big">{credits(me.balance)}</dd></div>
			<div><dt>Position</dt><dd class="num">{positionText(me.position)} <small>of ±{me.limit}</small></dd></div>
			<div><dt>Made</dt><dd class={['num', me.extracted > 0.5 ? 'up' : me.extracted < -0.5 ? 'down' : '']}>{signedCredits(me.extracted)}</dd></div>
			<div><dt>Crowd rank</dt><dd class="num">{me.rank ? ordinal(me.rank) : '—'} <small>of {pub.crowd.count}</small></dd></div>
		</dl>
	</header>

	<div class="cols">
		<div class="block">
			<h4>Trade {pub.call.ticker} <span class="px num">bid {price(bid)} · ask {price(ask)}</span></h4>
			<div class="qty" role="radiogroup" aria-label="Tokens per order">
				{#each Array.from({ length: settings.crowd_max_order }, (_, i) => i + 1) as n (n)}
					<button type="button" role="radio" aria-checked={qty === n} class={{ on: qty === n }} disabled={!enabled} onclick={() => (qty = n)}>{n}</button>
				{/each}
			</div>
			<div class="trade">
				<button type="button" class="buy" disabled={!enabled || !!buyWhy || busy != null} title={buyWhy ?? ''} onclick={() => trade('buy')}>
					Buy {qty} <small class="num">≈ {price(ask)}</small>
				</button>
				<button type="button" class="sell" disabled={!enabled || !!sellWhy || busy != null} title={sellWhy ?? ''} onclick={() => trade('sell')}>
					Sell {qty} <small class="num">≈ {price(bid)}</small>
				</button>
			</div>
			<p class="why">{enabled ? (buyWhy && sellWhy ? buyWhy : buyWhy ?? sellWhy ?? 'The token settles at its true value when the truth is opened.') : 'Controls work while a call is live.'}</p>
			{#if me.fills.length}
				<ol class="fills" aria-label="Your last fills">
					{#each [...me.fills].reverse().slice(0, 4) as f (f.at_ms + f.side + f.qty)}
						<li class={f.side}><span class="num">{showClock(f.at_ms)}</span> {f.side === 'buy' ? 'bought' : 'sold'} {f.qty} at <span class="num">{price(f.price)}</span></li>
					{/each}
				</ol>
			{/if}
		</div>

		<div class="block">
			<h4>Bid for a question <span class="state">{settings.crowd_bids ? (pub.slot ? `slot ${pub.slot.no} open` : 'no slot open') : 'off in this match'}</span></h4>
			<p class="help">Sealed, highest wins, the winner pays its bid. Your answer reaches the whole crowd at once and the seats after the embargo.</p>
			<div class="row">
				<label for="{uid}-slot">Slot</label>
				<select id="{uid}-slot" disabled={!enabled || !slots.length} value={slot ?? ''} onchange={(e) => (chosenSlot = Number((e.currentTarget as HTMLSelectElement).value))}>
					{#each slots as n (n)}<option value={n}>Slot {n}{pub.slot?.no === n ? ' (open now)' : ''}</option>{:else}<option value="">No slot open</option>{/each}
				</select>
				<label for="{uid}-amt">Bid</label>
				<input id="{uid}-amt" type="number" min={settings.min_bid} step="10" bind:value={amount} disabled={!enabled} />
			</div>
			<label class="ql" for="{uid}-q">Your question <span class={['bytes', 'num', { over: qBytes > settings.question_bytes }]}>{qBytes}/{settings.question_bytes}</span></label>
			<textarea id="{uid}-q" rows="2" bind:value={question} disabled={!enabled} placeholder="Is the launch still on schedule?"></textarea>
			<div class="act">
				<button type="button" class="primary" disabled={!enabled || !!bidWhy || busy != null} onclick={() => placeBid()}>Seal bid</button>
				{#if myBid}<button type="button" disabled={!enabled || busy != null} onclick={() => placeBid(true)}>Withdraw {credits(myBid.amount)}</button>{/if}
				<span class="why">{enabled ? (bidWhy ?? '') : ''}</span>
			</div>
			{#if me.bids.length}
				<ol class="bids" aria-label="Your bids">
					{#each [...me.bids].reverse().slice(0, 4) as b (b.slot + b.status + b.amount)}
						<li class={b.status}><b>Slot {b.slot}</b> <span class="num">{credits(b.amount)}</span> <span class="st">{b.status}</span> <span class="bq">{b.question}</span></li>
					{/each}
				</ol>
			{/if}
		</div>
	</div>

	{#if note}<p class={['note', note.tone]} role="status">{note.text}</p>{/if}
</section>

<style>
	.crowd {
		display: grid;
		gap: 0.8rem;
	}
	header {
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		align-items: center;
		gap: 0.6rem 1.5rem;
	}
	h3 {
		margin: 0;
		font-size: 1rem;
	}
	dl {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem 1.6rem;
		margin: 0;
	}
	dt {
		font-size: 0.66rem;
		font-weight: 800;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	dd {
		margin: 0;
		font-weight: 800;
		font-size: 1.05rem;
	}
	dd.big {
		font-family: var(--display);
		font-size: 1.5rem;
	}
	dd small {
		font-size: 0.75rem;
		font-weight: 600;
		color: var(--text-3);
	}
	.up {
		color: var(--good);
	}
	.down {
		color: var(--bad);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1.3fr);
		gap: 1rem;
	}
	.block {
		display: grid;
		align-content: start;
		gap: 0.5rem;
		padding: 0.75rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		min-width: 0;
	}
	h4 {
		margin: 0;
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.3rem 0.6rem;
		font-size: 0.92rem;
	}
	.px,
	.state {
		font-size: 0.78rem;
		font-weight: 600;
		color: var(--text-2);
	}
	.qty {
		display: flex;
		gap: 0.3rem;
	}
	.qty button {
		min-width: 2.4rem;
	}
	.qty button.on {
		background: var(--accent);
		color: var(--accent-ink);
		border-color: var(--accent);
	}
	.trade {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 0.5rem;
	}
	.trade button {
		padding: 0.65rem;
		font-size: 1.05rem;
		font-weight: 800;
		border-radius: var(--radius);
	}
	.trade small {
		display: block;
		font-size: 0.75rem;
		font-weight: 600;
		opacity: 0.85;
	}
	.buy:not(:disabled) {
		background: color-mix(in srgb, var(--good) 22%, var(--surface-2));
		border-color: var(--good);
		color: var(--text);
	}
	.sell:not(:disabled) {
		background: color-mix(in srgb, var(--bad) 22%, var(--surface-2));
		border-color: var(--bad);
		color: var(--text);
	}
	.why,
	.help {
		margin: 0;
		font-size: 0.8rem;
		color: var(--text-2);
	}
	.row {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto minmax(0, 8rem);
		align-items: center;
		gap: 0.5rem;
	}
	label {
		font-size: 0.8rem;
		font-weight: 700;
		color: var(--text-2);
	}
	.ql {
		display: flex;
		justify-content: space-between;
	}
	.bytes.over {
		color: var(--bad);
	}
	textarea {
		width: 100%;
		box-sizing: border-box;
		resize: vertical;
	}
	.act {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem;
	}
	.fills,
	.bids {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.2rem;
		font-size: 0.8rem;
		color: var(--text-2);
	}
	.fills li.buy::before,
	.fills li.sell::before {
		content: '';
		display: inline-block;
		width: 6px;
		height: 6px;
		border-radius: 50%;
		margin-right: 0.4rem;
		background: var(--good);
	}
	.fills li.sell::before {
		background: var(--bad);
	}
	.bids li {
		display: flex;
		gap: 0.5rem;
		min-width: 0;
	}
	.bids .st {
		font-size: 0.66rem;
		font-weight: 800;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--text-3);
	}
	.bids li.won .st {
		color: var(--good);
	}
	.bids li.sealed .st {
		color: var(--warn);
	}
	.bq {
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		min-width: 0;
	}
	.note {
		margin: 0;
		padding: 0.5rem 0.7rem;
		border-radius: var(--radius-sm);
		font-size: 0.88rem;
	}
	.note.good {
		background: var(--good-bg);
	}
	.note.bad {
		background: var(--bad-bg);
	}
	@container (max-width: 700px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	@media (max-width: 760px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
		.row {
			grid-template-columns: auto minmax(0, 1fr);
		}
	}
</style>
