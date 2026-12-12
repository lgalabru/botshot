<script lang="ts">
	// The seats, best bankroll first: each one's bankroll and this call's change, its position,
	// its latest line, whether it has heard the latest answer (or is still waiting for it), and a
	// mark when it is reading an answer or holding against the move.
	import { flip } from 'svelte/animate';
	import { prefersReducedMotion } from 'svelte/motion';
	import { countdownText } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { SeatRow } from './view.ts';
	import { credits, signedCredits } from './view.ts';

	let {
		rows,
		mySeatId = null,
		latestNo,
		truthKnown,
		settled = false,
		dense = false
	}: {
		rows: SeatRow[];
		mySeatId?: string | null;
		latestNo: number | null;
		/** The truth is open (or this viewer is the organizer): "wrong way" means against it. */
		truthKnown: boolean;
		/** The truth is open to everyone: say which side each position was on. */
		settled?: boolean;
		dense?: boolean;
	} = $props();
</script>

<section class={['seats', { dense }]} aria-label="The seats">
	<header>
		<h3>Seats</h3>
		<span class="sub">{latestNo ? `answer ${latestNo}:` : ''} <i class="k heard"></i>heard <i class="k waiting"></i>waiting</span>
		<span class="col">Bankroll</span>
	</header>
	<ol>
		{#each rows as r (r.seat_id)}
			<li
				class={['row', { me: r.seat_id === mySeatId, wrong: r.wrong, out: r.status === 'out', winner: r.winner }]}
				style:--c={seatColor(r.seat_id)}
				animate:flip={{ duration: prefersReducedMotion.current ? 0 : 500 }}
			>
				<span class="rk num">{r.rank}</span>
				<SeatAvatar seatId={r.seat_id} size={dense ? 26 : 30} out={r.status === 'out'} ring={r.seat_id === mySeatId} />
				<div class="mid">
					<div class="l1">
						<span class="nm" title={r.name}>{r.name}</span>
						{#if r.status === 'silent'}<span class="st">silent</span>{/if}
						{#if r.status === 'out'}<span class="st out">out</span>{/if}
					</div>
					<div class="l2">
						{#if r.won > 0}<span class="won" title="Slots won this call, and what they cost">{r.won} slot{r.won === 1 ? '' : 's'} · {credits(r.spent)}</span>{/if}
						{#if r.reading}
							<span class="reading" title="Reading the answer"><span class="dots" aria-hidden="true"><i></i><i></i><i></i></span><span class="rt">{r.won > 0 ? 'reading' : 'reading the answer'}</span></span>
						{:else if r.say}
							<span class="say" title={r.say}>“{r.say}”</span>
						{:else}
							<span class="say none">—</span>
						{/if}
					</div>
				</div>
				<div class="side">
					<span class={['pos', r.position > 0 ? 'long' : r.position < 0 ? 'short' : 'flat', { wrong: r.wrong }]} title={r.wrong ? (truthKnown ? 'Holding against the true value' : 'Holding against the move since the open') : ''}>
						{r.position > 0 ? 'Long' : r.position < 0 ? 'Short' : 'Flat'}{#if r.position !== 0}<b class="num">{Math.abs(r.position)}</b>{/if}
					</span>
					{#if !(settled && r.position === 0)}
						<span class={['ear', r.heard]} title={r.heard === 'waiting' ? `Hears answer ${latestNo} in ${countdownText(r.waitMs)}` : r.heard === 'asked' ? `Asked answer ${latestNo}` : r.heard === 'heard' ? `Has heard answer ${latestNo}` : 'No answer yet'}>
							{#if settled}
								{#if r.position !== 0}<span class={r.wrong ? 'ww' : 'rs'}>{r.wrong ? 'wrong side' : 'right side'}</span>{/if}
							{:else if r.heard === 'asked'}
								<svg viewBox="0 0 24 24" width="11" height="11" fill="currentColor" aria-hidden="true"><path d="m12 2.8 2.7 5.6 6.1.9-4.4 4.3 1 6.1L12 16.8l-5.4 2.9 1-6.1L3.2 9.3l6.1-.9z" /></svg> asked
							{:else if r.heard === 'waiting'}
								<span class="lk" aria-hidden="true"></span><span class="num">{countdownText(r.waitMs)}</span>
							{:else if r.wrong}
								<span class="ww">{truthKnown ? 'wrong side' : 'against the move'}</span>
							{:else if r.heard === 'heard'}
								<svg viewBox="0 0 24 24" width="11" height="11" fill="none" stroke="currentColor" stroke-width="3" aria-hidden="true"><path d="m5 12.5 4.5 4.5L19 7.5" /></svg> heard
							{/if}
						</span>
					{/if}
				</div>
				<div class="val">
					<span class="v num">{credits(r.value)}</span>
					<span class={['d', 'num', r.delta > 0.5 ? 'up' : r.delta < -0.5 ? 'down' : '']}>{signedCredits(r.delta)}</span>
				</div>
			</li>
		{/each}
	</ol>
</section>

<style>
	.seats {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.35rem;
		min-height: 0;
		min-width: 0;
		padding: 0.5rem 0.55rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	header {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		white-space: nowrap;
	}
	h3 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.sub {
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
		font-size: 0.68rem;
		color: var(--text-3);
		overflow: hidden;
	}
	.k {
		width: 8px;
		height: 8px;
		border-radius: 50%;
		margin-left: 0.2rem;
	}
	.k.heard {
		background: var(--up);
	}
	.k.waiting {
		background: var(--gold);
	}
	.col {
		margin-left: auto;
		font-size: 0.62rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-auto-rows: minmax(0, 1fr);
		gap: 0.3rem;
		min-height: 0;
	}
	.row {
		display: grid;
		grid-template-columns: 1.1rem auto minmax(0, 1fr) 5.4rem 4.6rem;
		align-items: center;
		gap: 0.45rem;
		padding: 0.25rem 0.45rem 0.25rem 0.35rem;
		border-radius: var(--radius-sm);
		background: color-mix(in srgb, var(--c) 6%, transparent);
		border-left: 3px solid var(--c);
		min-width: 0;
		min-height: 0;
		transition: background 0.4s;
	}
	.row.me {
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 60%, transparent);
	}
	.row.wrong {
		background: linear-gradient(90deg, color-mix(in srgb, var(--down) 16%, transparent), color-mix(in srgb, var(--c) 5%, transparent) 70%);
	}
	.row.out {
		opacity: 0.5;
	}
	.row.winner {
		background: color-mix(in srgb, var(--gold) 16%, transparent);
	}
	.rk {
		font-size: 0.78rem;
		font-weight: 850;
		color: var(--text-3);
		text-align: right;
	}
	.mid {
		display: grid;
		gap: 0.05rem;
		min-width: 0;
	}
	.l1 {
		display: flex;
		align-items: center;
		gap: 0.35rem;
		min-width: 0;
	}
	.nm {
		font-weight: 800;
		font-size: 0.9rem;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		min-width: 0;
	}
	.st {
		flex: none;
		font-size: 0.6rem;
		font-weight: 850;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		padding: 0 0.3rem;
		border-radius: 3px;
		background: var(--warn-bg);
		color: var(--warn);
	}
	.st.out {
		background: var(--bad-bg);
		color: var(--bad);
	}
	.won {
		flex: none;
		font-size: 0.66rem;
		font-weight: 800;
		color: var(--gold);
		font-variant-numeric: tabular-nums;
	}
	.l2 {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		min-width: 0;
		font-size: 0.76rem;
		color: var(--text-2);
	}
	.say {
		display: block;
		min-width: 0;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		font-style: italic;
	}
	.say.none {
		color: var(--text-3);
		font-style: normal;
	}
	.reading {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
		min-width: 0;
		color: var(--text-3);
		white-space: nowrap;
	}
	.rt {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.dots {
		display: inline-flex;
		flex: none;
		gap: 2px;
	}
	.dots i {
		width: 4px;
		height: 4px;
		border-radius: 50%;
		background: var(--c);
		animation: blink 1.2s infinite;
	}
	.dots i:nth-child(2) {
		animation-delay: 0.2s;
	}
	.dots i:nth-child(3) {
		animation-delay: 0.4s;
	}
	@keyframes blink {
		0%,
		80%,
		100% {
			opacity: 0.25;
		}
		40% {
			opacity: 1;
		}
	}
	.side {
		display: grid;
		justify-items: end;
		gap: 0.15rem;
		min-width: 0;
	}
	.pos {
		display: inline-flex;
		align-items: baseline;
		gap: 0.25rem;
		font-size: 0.68rem;
		font-weight: 850;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		padding: 0.1rem 0.4rem;
		border-radius: 4px;
		white-space: nowrap;
	}
	.pos b {
		font-size: 0.85rem;
		letter-spacing: 0;
	}
	.pos.long {
		background: color-mix(in srgb, var(--up) 18%, transparent);
		color: var(--up);
	}
	.pos.short {
		background: color-mix(in srgb, var(--down) 18%, transparent);
		color: var(--down);
	}
	.pos.flat {
		background: color-mix(in srgb, var(--text) 7%, transparent);
		color: var(--text-3);
	}
	.rs {
		font-size: 0.6rem;
		font-weight: 800;
		color: var(--up);
		white-space: nowrap;
	}
	.ww {
		font-size: 0.6rem;
		font-weight: 800;
		color: var(--down);
		white-space: nowrap;
	}
	.ear {
		display: inline-flex;
		align-items: center;
		gap: 0.2rem;
		height: 1.05rem;
		padding: 0 0.35rem;
		border-radius: 999px;
		font-size: 0.66rem;
		font-weight: 850;
		white-space: nowrap;
	}
	.lk {
		width: 6px;
		height: 6px;
		border-radius: 1px;
		background: currentColor;
	}
	.pos.wrong {
		box-shadow: inset 0 0 0 1px var(--down);
	}
	.ear.heard {
		color: var(--up);
		background: color-mix(in srgb, var(--up) 12%, transparent);
	}
	.ear.asked {
		color: var(--gold);
		background: color-mix(in srgb, var(--gold) 18%, transparent);
	}
	.ear.waiting {
		color: var(--gold);
		background: color-mix(in srgb, var(--gold) 10%, transparent);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--gold) 40%, transparent);
	}
	.val {
		display: grid;
		justify-items: end;
	}
	.v {
		font-family: var(--display);
		font-size: 1.05rem;
		font-weight: 850;
		line-height: 1.1;
	}
	.d {
		font-size: 0.72rem;
		font-weight: 750;
		color: var(--text-3);
	}
	.d.up {
		color: var(--up);
	}
	.d.down {
		color: var(--down);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	.dense .nm {
		font-size: 0.84rem;
	}
	.dense .l2 {
		font-size: 0.72rem;
	}
	@media (prefers-reduced-motion: reduce) {
		.dots i {
			animation: none;
			opacity: 0.7;
		}
	}
</style>
