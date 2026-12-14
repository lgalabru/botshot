<script lang="ts">
	// The insider's screen, only ever drawn from the spectator's own part of the document: first
	// the picker (two companies, the event menu with each jump, the time left), then the secret
	// and the danger (the room's pooled belief on the insider's own cell against the line, each
	// reader's belief, the hold countdown and the profit at risk), and after a bust or the reveal
	// what happened and what it paid or cost.
	import type { PtPublic } from './types.ts';
	import { credits, dangerScale, jumpText, price, prob, secs, signedWhole, SHORT, type InsiderView } from './view.ts';

	let {
		view,
		pub,
		seatName,
		enabled,
		elapsedMs,
		choose
	}: {
		view: InsiderView;
		pub: PtPublic;
		seatName: (id: string | null) => string;
		enabled: boolean;
		/** Show time since the document was written: the clocks run on between updates. */
		elapsedMs: number;
		choose: (company: number, event: string) => Promise<string | null>;
	} = $props();

	let company = $state<number | null>(null);
	let event = $state<string | null>(null);
	let busy = $state(false);
	let error = $state<string | null>(null);

	const chooseLeft = $derived(view.chooseMs != null ? Math.max(0, view.chooseMs - elapsedMs) : null);
	const bustIn = $derived(view.bustInMs != null ? Math.max(0, view.bustInMs - elapsedMs) : null);
	const scale = $derived(dangerScale(view.line));
	const share = (p: number) => Math.min(1, p / scale);

	async function lock() {
		if (company == null || event == null) return;
		busy = true;
		error = await choose(company, event);
		busy = false;
	}
</script>

<section class={['insider', view.stage, view.level]} aria-label="You are an insider">
	{#if view.stage === 'pick'}
		<header>
			<span class="badge">You are an insider · round {view.round}</span>
			<span class="left num" aria-live="off">{chooseLeft != null ? `${Math.ceil(chooseLeft / 1000)} s to choose` : ''}</span>
		</header>
		<p class="lead">Pick one company and the news only you know. It moves the price at the reveal. Nobody else sees this.</p>
		<div class="cos" role="radiogroup" aria-label="Your two companies">
			{#each view.shortlist as s (s.company)}
				<button type="button" role="radio" aria-checked={company === s.company} class={{ on: company === s.company }} disabled={!enabled} onclick={() => (company = s.company)}>
					<b>{s.ticker}</b><small>{s.name}</small><span class="num">{price(s.price)}</span>
				</button>
			{/each}
		</div>
		<div class="menu" role="radiogroup" aria-label="The news">
			{#each pub.menu as m (m.event)}
				<button type="button" role="radio" aria-checked={event === m.event} class={[{ on: event === m.event }, m.jump_pct < 0 ? 'fall' : 'rise']} disabled={!enabled} onclick={() => (event = m.event)}>
					<span>{m.label}</span><b class="num">{jumpText(m.jump_pct)}</b>
				</button>
			{/each}
		</div>
		<button class="primary go" disabled={!enabled || busy || company == null || event == null} onclick={lock}>
			{busy ? 'Locking it in…' : company != null && event != null ? `Lock in ${pub.companies[company]?.ticker} · ${SHORT[event as keyof typeof SHORT] ?? event}` : 'Pick a company and the news'}
		</button>
		{#if error}<p class="err" role="alert">{error}</p>{/if}
		<p class="fine">If the time runs out, one is picked for you.</p>
	{:else if view.stage === 'waiting'}
		<header><span class="badge">You are an insider · round {view.round}</span></header>
		<p class="lead">The time to choose has passed: your company and news are being picked for you.</p>
	{:else if view.secret && view.stage === 'secret'}
		<header>
			<span class="badge">Your secret</span>
			<span class="left">{view.secret.by === 'auto' ? 'picked for you' : 'locked in'}</span>
		</header>
		<div class="secret">
			<b class="tk">{view.secret.ticker}</b>
			<span class="ev">{view.secret.label}</span>
			<span class={['jp', 'num', view.secret.jumpPct < 0 ? 'down' : 'up']}>{jumpText(view.secret.jumpPct)} at the reveal</span>
		</div>
		<p class="how">{view.side === 'buy' ? 'Buy' : 'Sell'} {view.secret.ticker} before the reveal. Trade too loudly and the readers will see you on the tape.</p>
		<div class="danger">
			<div class="dh">
				<span class="label">The room on you</span>
				<span class="num v">{prob(view.pooled)} <small>/ line {prob(view.line)}</small></span>
			</div>
			<div class="bar">
				<i style:width="{share(view.pooled) * 100}%"></i>
				<span class="line" style:left="{share(view.line) * 100}%"></span>
				<span class="amber" style:left="{share(view.line * 0.7) * 100}%"></span>
			</div>
			<ul class="seats">
				{#each view.bySeat as s (s.seat_id)}
					<li class={{ hot: s.p >= view.line }}><span>{seatName(s.seat_id)}</span><b class="num">{prob(s.p)}</b></li>
				{/each}
			</ul>
			{#if view.level === 'red'}
				<p class="warn num" role="alert">Over the line: busted in {secs(bustIn ?? 0)} unless the room backs off.</p>
			{:else if view.level === 'amber'}
				<p class="warn num">The room is warming to you: past 70 % of the line.</p>
			{:else}
				<p class="calm">The room has not noticed you.</p>
			{/if}
			<div class="money num">
				<span>Round profit <b class={view.roundPnl >= 0 ? 'up' : 'down'}>{signedWhole(view.roundPnl)}</b></span>
				<span>At risk if busted <b>{credits(view.atRisk, 0)}</b></span>
			</div>
		</div>
	{:else if view.stage === 'busted' && view.secret}
		<header><span class="badge red">Busted</span><span class="left">round {view.round}</span></header>
		<p class="big">The room caught you on {view.secret.ticker} · {SHORT[view.secret.event]}.</p>
		<p class="lead num">
			{#if view.forfeit != null}
				Your round profit of {credits(view.forfeit, 0)} went to the pot.
			{:else}
				The story broke and the price jumped. Your round profit, {credits(view.atRisk, 0)} now, goes to the pot at the reveal.
			{/if}
		</p>
	{:else if view.stage === 'clean' && view.secret}
		<header><span class="badge good">You got away</span><span class="left">round {view.round}</span></header>
		<p class="big">{view.secret.ticker} · {view.secret.label} {jumpText(view.secret.jumpPct)}: nobody caught it.</p>
		<p class="lead num">You keep your round profit: <b class={view.roundPnl >= 0 ? 'up' : 'down'}>{signedWhole(view.roundPnl)}</b>.</p>
	{/if}
</section>

<style>
	.insider {
		display: grid;
		gap: 0.6rem;
		padding: 0.85rem 0.9rem;
		border-radius: var(--radius);
		background: linear-gradient(160deg, color-mix(in srgb, var(--pt-ink) 22%, #10131b), #10131b 70%);
		border: 2px solid var(--pt-ink);
		box-shadow: 0 0 24px color-mix(in srgb, var(--pt-ink) 30%, transparent);
	}
	.insider.amber {
		border-color: var(--pt-amber);
	}
	.insider.red,
	.insider.busted {
		border-color: var(--pt-red);
		background: linear-gradient(160deg, color-mix(in srgb, var(--pt-red) 28%, #150a0c), #150a0c 70%);
		box-shadow: 0 0 28px color-mix(in srgb, var(--pt-red) 45%, transparent);
	}
	.insider.clean {
		border-color: var(--up);
		background: linear-gradient(160deg, color-mix(in srgb, var(--up) 18%, #0c1410), #0c1410 70%);
		box-shadow: none;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 0.5rem;
	}
	.badge {
		padding: 0.15rem 0.55rem;
		border-radius: 0.3rem;
		background: var(--pt-ink);
		color: #fff;
		font-size: 0.74rem;
		font-weight: 900;
		letter-spacing: 0.12em;
		text-transform: uppercase;
	}
	.badge.red {
		background: var(--pt-red);
	}
	.badge.good {
		background: var(--up);
		color: #05170e;
	}
	.left {
		font-size: 0.82rem;
		font-weight: 800;
		color: var(--text-2);
	}
	.pick .left {
		color: var(--pt-amber);
	}
	.lead,
	.how,
	.fine,
	.calm,
	.big {
		margin: 0;
		font-size: 0.88rem;
		color: var(--text-2);
	}
	.big {
		font-size: 1.1rem;
		font-weight: 800;
		color: var(--text);
	}
	.fine {
		font-size: 0.76rem;
		color: var(--text-3);
	}
	.cos {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 0.5rem;
	}
	.cos button {
		display: grid;
		justify-items: start;
		gap: 0.05rem;
		padding: 0.55rem 0.7rem;
		min-height: 3.6rem;
		text-align: left;
	}
	.cos b {
		font-family: var(--display);
		font-size: 1.3rem;
		font-weight: 900;
	}
	.cos small {
		font-size: 0.72rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		max-width: 100%;
	}
	.menu {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.4rem;
	}
	.menu button {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.4rem;
		padding: 0.5rem 0.6rem;
		min-height: 2.75rem;
		min-width: 0;
		font-size: 0.84rem;
		text-align: left;
	}
	/* Menu labels are long ("Leaked earnings: miss"); they wrap rather than widen the phone. */
	.menu button span {
		min-width: 0;
		white-space: normal;
		overflow-wrap: anywhere;
		line-height: 1.2;
	}
	.menu button b {
		white-space: nowrap;
	}
	.cos button {
		min-width: 0;
	}
	.menu .rise b {
		color: var(--up);
	}
	.menu .fall b {
		color: var(--down);
	}
	button.on {
		outline: 2px solid var(--pt-ink);
		background: color-mix(in srgb, var(--pt-ink) 25%, var(--surface-2));
	}
	.go {
		min-height: 3rem;
		font-size: 1rem;
	}
	.err {
		margin: 0;
		color: var(--bad);
		font-size: 0.86rem;
	}
	.secret {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.2rem 0.6rem;
	}
	.secret .tk {
		font-family: var(--display);
		font-size: 1.9rem;
		font-weight: 900;
	}
	.secret .ev {
		font-size: 1.1rem;
		font-weight: 800;
	}
	.secret .jp {
		font-size: 1rem;
		font-weight: 900;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--down);
	}
	.danger {
		display: grid;
		gap: 0.45rem;
		padding: 0.6rem 0.65rem;
		border-radius: var(--radius-sm);
		background: rgba(0, 0, 0, 0.28);
	}
	.dh {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
	}
	.label {
		font-size: 0.68rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.v {
		font-family: var(--display);
		font-size: 1.4rem;
		font-weight: 900;
	}
	.v small {
		font-size: 0.8rem;
		color: var(--text-3);
	}
	.bar {
		position: relative;
		height: 1.15rem;
		border-radius: 99px;
		background: rgba(255, 255, 255, 0.08);
	}
	.bar i {
		position: absolute;
		inset: 0 auto 0 0;
		border-radius: 99px;
		background: var(--up);
		transition:
			width 0.5s ease,
			background-color 0.5s;
	}
	.amber .bar i {
		background: var(--pt-amber);
	}
	.red .bar i {
		background: var(--pt-red);
		box-shadow: 0 0 12px var(--pt-red);
	}
	.bar .line,
	.bar .amber {
		position: absolute;
		top: -0.25rem;
		bottom: -0.25rem;
		width: 3px;
		background: #fff;
	}
	.bar .amber {
		width: 2px;
		background: var(--pt-amber);
		opacity: 0.7;
	}
	.seats {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.15rem 0.8rem;
		font-size: 0.8rem;
	}
	.seats li {
		display: flex;
		justify-content: space-between;
		gap: 0.4rem;
		min-width: 0;
	}
	.seats span {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		color: var(--text-2);
	}
	.seats b {
		flex: none;
		white-space: nowrap;
	}
	.seats li.hot b {
		color: #ff9a94;
	}
	.warn {
		margin: 0;
		font-weight: 900;
		font-size: 0.95rem;
		color: var(--pt-amber);
	}
	.red .warn {
		color: #fff;
		padding: 0.35rem 0.5rem;
		border-radius: 0.3rem;
		background: var(--pt-red);
		animation: pulse 0.9s ease-in-out infinite alternate;
	}
	.money {
		display: flex;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 0.2rem 0.8rem;
		font-size: 0.82rem;
		color: var(--text-2);
	}
	@keyframes pulse {
		to {
			filter: brightness(1.25);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.bar i,
		.red .warn {
			transition: none;
			animation: none;
		}
	}
</style>
