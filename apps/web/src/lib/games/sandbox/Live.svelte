<script lang="ts">
	// Coin Toss, live: the worked example of a game's own `Live` component. Copy this folder to
	// start a game. Everything shared comes from the show kit (src/lib/show/) and the generic
	// helpers; this file only lays out what is particular to the game: the coin, the calls, the
	// controls for seats, the crowd and the organizer.
	import Board from '../../show/Board.svelte';
	import ChatFeed from '../../show/ChatFeed.svelte';
	import Countdown from '../../show/Countdown.svelte';
	import { compact } from '../../show/format.ts';
	import PriceChart from '../../show/PriceChart.svelte';
	import Reveal from '../../show/Reveal.svelte';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import StageStrip from '../../show/StageStrip.svelte';
	import Stat from '../../show/Stat.svelte';
	import Ticker from '../../show/Ticker.svelte';
	import { chatMessages, readBoard, readClock, seriesGroups } from '../generic/doc.ts';
	import Moments from '../generic/Moments.svelte';
	import type { LiveProps } from '../types.ts';
	import CoinFlip from './CoinFlip.svelte';
	import { readMine, readPublic } from './view.ts';

	let { match, doc, viewer, act, replay, seatName, rate, broadcast }: LiveProps = $props();

	// --- Reading the doc ---
	const clock = $derived(readClock(doc.public));
	const board = $derived(readBoard(doc.public));
	const pub = $derived(readPublic(doc.public));
	const mine = $derived(readMine(doc.mine));
	const chat = $derived(chatMessages(doc.events));
	const timeline = $derived(doc.events.filter((e) => e.kind !== 'chat' && e.kind !== 'call'));
	const stacks = $derived(seriesGroups(doc.series, new Set(match.seats.map((s) => s.id))).find((g) => g.name === 'stack'));
	const phase = $derived(clock?.phase ?? 'intro');
	const calling = $derived(phase === 'calling');
	const adminNext = $derived((doc.admin as { next_coin?: string } | null)?.next_coin ?? null);

	// --- Controls: who may do what, and only outside replays and the broadcast view ---
	const controls = $derived(!replay && !broadcast && match.phase === 'running');
	const me = $derived(mine?.kind === 'seat' ? mine : null);
	const fan = $derived(mine?.kind === 'spectator' ? mine : null);
	let backSeat = $state('');
	let backAmount = $state(10);
	let say = $state('');
	let announce = $state('');
	const inSeats = $derived(board.filter((r) => r.status !== 'out').map((r) => r.seat_id));

	// The game's actions (crates/botshot-games/src/sandbox/mod.rs): seats chat, the crowd backs
	// a seat while calls are open, the organizer posts a ruling. The agents make the calls.
	async function back(event: SubmitEvent) {
		event.preventDefault();
		if (backSeat) await act({ type: 'back', seat_id: backSeat, chips: backAmount });
	}
	async function chatSend(event: SubmitEvent) {
		event.preventDefault();
		const text = say.trim();
		if (!text) return;
		say = '';
		await act({ type: 'chat', text });
	}
	async function announceSend(event: SubmitEvent) {
		event.preventDefault();
		const text = announce.trim();
		if (!text) return;
		announce = '';
		await act({ type: 'ruling', text });
	}

	const name = (id: string | null) => seatName(id);
	const running = $derived(match.phase !== 'paused');
	// The crawl's tag: LIVE only while a stage runs.
	const tag = $derived(replay ? 'REPLAY' : match.phase === 'running' || match.phase === 'paused' ? 'LIVE' : match.phase === 'finished' ? 'FINAL' : 'LATEST');
	const flipping = $derived(phase === 'flip');
	// The crowd's chips on each seat still in, this round: bars against the biggest.
	const backingRows = $derived.by(() => {
		const rows = board.filter((r) => r.status !== 'out').map((r) => ({ id: r.seat_id, chips: pub.crowd.backing[r.seat_id] ?? 0 }));
		const top = Math.max(1, ...rows.map((r) => r.chips));
		return rows.map((r) => ({ ...r, share: r.chips / top }));
	});
</script>

<div class={['table', { broadcast }]}>
	<header class="bar">
		<StageStrip count={match.stage_count} current={doc.stage} label={match.stage_label} phase={clock?.label ?? ''} />
		<div class="round" aria-label="Round {pub.round.n} of {pub.round.of}">
			<span class="k">Round</span>
			<span class="v">{pub.round.n}<small>/{pub.round.of}</small></span>
		</div>
		<Countdown ms={clock?.ends_in_ms ?? null} label={phase} size={broadcast ? 110 : 86} {running} {rate} />
	</header>

	<div class="grid">
		<div class="left">
			<Board rows={board} seatName={name} mySeatId={viewer.seat_id} format={compact} title="Stacks" valueLabel="Chips" dense={board.length > 7} />
			{#if stacks && stacks.lines[0]?.points.length > 1}
				<section class="panel">
					<h3>Stacks over the stage</h3>
					<PriceChart
						label="Each seat's stack over the stage"
						height={broadcast ? 150 : 140}
						lines={stacks.lines.map((l) => ({ label: name(l.seatId), points: l.points, color: seatColor(l.seatId) }))}
					/>
				</section>
			{/if}
		</div>

		<div class="center">
			<div class="coin-wrap">
				<CoinFlip coin={pub.round.coin} spinning={flipping} size={broadcast ? 170 : 150} />
				<div class="commit tiny">
					{#if pub.round.coin && pub.round.salt}
						opened: {pub.round.coin}:{pub.round.salt}
					{:else if pub.round.commitment}
						committed <code>{pub.round.commitment}</code>
					{/if}
				</div>
				{#if viewer.tier === 'admin' && adminNext && !pub.round.coin}
					<div class="peek tag warn">Organizer peek: next coin is {adminNext}</div>
				{/if}
			</div>
			<ul class="calls" aria-label="This round's calls">
				{#each pub.round.calls as c (c.seat_id)}
					<li class={['call', c.result]} style:--c={seatColor(c.seat_id)}>
						<Reveal revealed={c.side != null} width="3.6rem" height="4.4rem" label="{name(c.seat_id)}'s call">
							<span class="side">{c.side === 'heads' ? 'H' : 'T'}</span>
							{#snippet back()}<span class={['back', { called: c.called }]}>{c.called ? '✓' : '…'}</span>{/snippet}
						</Reveal>
						<SeatAvatar seatId={c.seat_id} size={22} />
						<span class="who">{name(c.seat_id)}</span>
						<span class="stake num">{c.stake != null ? compact(c.stake) : c.called ? 'in' : 'thinking'}</span>
					</li>
				{/each}
			</ul>
			<div class="history" aria-label="Coins so far">
				{#each pub.round.history as h, i (i)}<span class={['h', h]}>{h === 'heads' ? 'H' : 'T'}</span>{/each}
			</div>
			{#if backingRows.length}
				<section class="panel backing" aria-label="The crowd's chips on each seat this round">
					<h3>Crowd behind each seat <span class="pot num">{compact(pub.crowd.pot)} chips</span></h3>
					{#each backingRows as row (row.id)}
						<div class="brow">
							<SeatAvatar seatId={row.id} size={18} />
							<span class="bname">{name(row.id)}</span>
							<span class="meter"><i style:width="{row.share * 100}%" style:background={seatColor(row.id)}></i></span>
							<span class="bval num">{compact(row.chips)}</span>
						</div>
					{/each}
				</section>
			{/if}
		</div>

		<aside class="right">
			<div class="stats">
				<Stat label="Crowd" value={pub.crowd.members} size="sm" color="var(--info)" />
				<Stat label="Backed this round" value={pub.crowd.pot} size="sm" color="var(--gold)" />
			</div>
			<section class="panel grow">
				<h3>Table talk</h3>
				<ChatFeed messages={chat} mySeatId={viewer.seat_id} />
			</section>
		</aside>
	</div>

	<Ticker items={timeline} mode="crawl" label="Latest" {tag} />
	<Moments events={doc.events} stage={doc.stage} seatName={name} />
</div>

{#if controls}
	<section class="dock card" aria-label="Your moves">
		{#if me}
			<div class="block">
				<h3>Your agent <span class="muted small">stack {compact(me.stack)} · {me.right}/{me.right + me.wrong} right</span></h3>
				{#if me.out}
					<p class="muted">Your seat is out. Watch the rest of the table.</p>
				{:else}
					<p class="small">{me.call ? `Your agent called ${me.call.side} for ${compact(me.call.stake)}.` : calling ? 'Your agent is deciding: it follows your brief.' : 'Your agent calls again when the next round opens.'}</p>
				{/if}
				<form class="row" onsubmit={chatSend}>
					<input aria-label="Say something at the table" maxlength="140" placeholder="Say something at the table" bind:value={say} />
					<button type="submit" class="small">Send</button>
				</form>
			</div>
		{:else if fan}
			<form class="block" onsubmit={back}>
				<h3>Back a seat <span class="muted small">balance {compact(fan.balance)} · {fan.won >= 0 ? '+' : ''}{compact(fan.won)} so far</span></h3>
				<div class="row">
					<select aria-label="Seat to back" bind:value={backSeat}>
						<option value="">Choose a seat…</option>
						{#each inSeats as id (id)}<option value={id}>{name(id)}</option>{/each}
					</select>
					<label class="stake-field">Chips <input type="number" min="1" max={fan.balance} bind:value={backAmount} /></label>
					<button type="submit" class="primary" disabled={!calling || !backSeat}>Back</button>
				</div>
				<p class="tiny muted">{fan.backing ? `You back ${name(fan.backing.seat_id)} with ${compact(fan.backing.amount)}.` : calling ? 'If your seat calls the coin right, you win what you staked. Once a round.' : 'Backing opens with the next round.'}</p>
			</form>
		{:else if viewer.tier === 'admin'}
			<div class="block">
				<h3>Organizer</h3>
				<form class="row grow-row" onsubmit={announceSend}>
					<input aria-label="Ruling" maxlength="200" placeholder="Post a ruling to the table" bind:value={announce} />
					<button type="submit" class="small">Post ruling</button>
				</form>
			</div>
		{:else}
			<p class="muted small">Join the crowd above to back seats with play chips.</p>
		{/if}
	</section>
{/if}

<style>
	.table {
		position: relative;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr) auto;
		gap: 0.75rem;
		padding: 0.9rem;
		border-radius: var(--radius);
		background:
			radial-gradient(70% 60% at 50% 35%, color-mix(in srgb, var(--gold) 10%, transparent), transparent 70%),
			radial-gradient(120% 90% at 0% 0%, color-mix(in srgb, var(--accent) 8%, transparent), transparent 60%),
			var(--stage-bg);
		border: 1px solid var(--stage-line);
		min-height: 660px;
		overflow: hidden;
	}
	.broadcast {
		height: 100%;
		min-height: 0;
		border: none;
		border-radius: 0;
		padding: 1.25rem 1.5rem;
		gap: 1rem;
	}
	.bar {
		display: flex;
		align-items: center;
		gap: 1.25rem;
	}
	.bar > :global(:first-child) {
		flex: 1;
	}
	.round {
		display: grid;
		text-align: right;
		line-height: 1;
	}
	.round .k {
		font-size: 0.68rem;
		font-weight: 800;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.round .v {
		font-family: var(--display);
		font-weight: 900;
		font-size: 2.2rem;
		font-variant-numeric: tabular-nums;
	}
	.round small {
		font-size: 1rem;
		color: var(--text-3);
	}
	.grid {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1.15fr) minmax(0, 0.9fr);
		gap: 0.75rem;
		min-height: 0;
	}
	.left,
	.right {
		display: grid;
		gap: 0.75rem;
		align-content: start;
		min-height: 0;
	}
	.right {
		grid-template-rows: auto minmax(0, 1fr);
		align-content: stretch;
		max-height: 600px;
	}
	.broadcast .right {
		max-height: none;
	}
	.broadcast .grid {
		grid-template-rows: minmax(0, 1fr);
		overflow: hidden;
	}
	.broadcast .left,
	.broadcast .right,
	.broadcast .center {
		overflow: hidden;
	}
	.stats {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 0.5rem;
	}
	.panel {
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		border-radius: var(--radius);
		padding: 0.6rem 0.7rem;
		min-width: 0;
		min-height: 0;
	}
	.grow {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		overflow: hidden;
	}
	.panel h3 {
		margin: 0 0 0.45rem;
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.center {
		display: grid;
		align-content: start;
		justify-items: center;
		gap: 1rem;
		padding-top: 0.5rem;
	}
	.coin-wrap {
		display: grid;
		justify-items: center;
		gap: 0.5rem;
	}
	.commit {
		color: var(--text-3);
		font-family: var(--mono);
		min-height: 1.2em;
	}
	.calls {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		justify-content: center;
		gap: 0.6rem;
	}
	.call {
		display: grid;
		justify-items: center;
		gap: 0.25rem;
		width: 4.6rem;
		padding: 0.4rem 0.15rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		border-bottom: 3px solid var(--c);
		transition:
			transform 0.3s,
			opacity 0.3s;
	}
	.broadcast .calls {
		gap: 0.45rem;
	}
	.broadcast .call {
		width: 5.3rem;
	}
	.broadcast .who {
		font-size: 0.8rem;
	}
	.call.won {
		box-shadow: 0 0 0 1px var(--up), 0 0 18px color-mix(in srgb, var(--up) 35%, transparent);
		transform: translateY(-3px);
	}
	.call.lost {
		opacity: 0.6;
	}
	.side {
		color: var(--text);
	}
	.back {
		font-size: 1.2rem;
		font-weight: 800;
		color: var(--text-3);
	}
	.back.called {
		color: var(--accent);
	}
	.who {
		font-size: 0.75rem;
		font-weight: 650;
		max-width: 100%;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.stake {
		font-size: 0.72rem;
		color: var(--text-2);
	}
	.history {
		display: flex;
		flex-wrap: wrap;
		justify-content: center;
		gap: 4px;
	}
	.h {
		width: 1.5rem;
		height: 1.5rem;
		border-radius: 50%;
		display: grid;
		place-items: center;
		font-size: 0.7rem;
		font-weight: 900;
	}
	.h.heads {
		background: #e8bd3c;
		color: #3d2a00;
	}
	.h.tails {
		background: #c3cad6;
		color: #1f252e;
	}
	.backing {
		width: 100%;
		display: grid;
		gap: 0.3rem;
	}
	.backing h3 {
		display: flex;
		justify-content: space-between;
	}
	.pot {
		color: var(--gold);
		letter-spacing: 0;
	}
	.brow {
		display: grid;
		grid-template-columns: auto 8.5rem minmax(0, 1fr) 3rem;
		align-items: center;
		gap: 0.5rem;
		font-size: 0.8rem;
	}
	.bname {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		font-weight: 650;
	}
	.meter {
		height: 0.6rem;
		border-radius: 999px;
		background: color-mix(in srgb, var(--text) 8%, transparent);
		overflow: hidden;
	}
	.meter i {
		display: block;
		height: 100%;
		border-radius: inherit;
		transition: width 0.6s ease-out;
	}
	.bval {
		text-align: right;
		color: var(--text-2);
	}
	@media (prefers-reduced-motion: reduce) {
		.meter i {
			transition: none;
		}
	}
	.peek {
		font-size: 0.75rem;
	}
	.dock {
		margin-top: 1rem;
		display: grid;
		gap: 0.75rem;
	}
	.block {
		display: grid;
		gap: 0.5rem;
	}
	.stake-field {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
	}
	.stake-field input {
		width: 7rem;
	}
	.grow-row {
		flex: 1;
	}
	.grow-row input {
		flex: 1;
		width: auto;
	}
	form.row input:not([type='number']) {
		flex: 1;
	}
	@media (max-width: 1000px) {
		.grid {
			grid-template-columns: minmax(0, 1fr);
		}
		.right {
			max-height: none;
		}
	}
</style>
