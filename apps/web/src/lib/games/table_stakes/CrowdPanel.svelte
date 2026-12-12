<script lang="ts">
	// A spectator's controls: crowd chips, a bet on who busts next, the open bets, and paying to
	// bring the next blind level closer. Every reason an action cannot go through is said in plain
	// words before it is sent; a refusal from the game comes back the same way.
	import { onDestroy } from 'svelte';
	import { act as send, describeFailure } from '../../api/client.ts';
	import type { GameAction, Json } from '../../api/types.ts';
	import { spectatorFor } from '../../credentials.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { SpectatorMine, TsPublic, TsSettings } from './types.ts';
	import { advanceProblem, betProblem, chips, refusalWords } from './view.ts';

	let {
		me,
		pub,
		settings,
		matchId,
		act,
		enabled,
		rate
	}: {
		me: SpectatorMine;
		pub: TsPublic;
		settings: TsSettings;
		matchId: string;
		act: (action: GameAction) => Promise<Json>;
		/** False during a replay or outside a running stage. */
		enabled: boolean;
		rate: number;
	} = $props();

	const uid = $props.id();
	let seat = $state<string | null>(null);
	let stake = $state(25);
	let seconds = $state(10);
	let busy = $state<'bet' | 'pull' | null>(null);
	let note = $state<{ text: string; tone: 'good' | 'bad' } | null>(null);

	// The cooldown counts down between document updates.
	let base = $state({ ms: 0, at: 0 });
	let tick = $state(0);
	$effect(() => {
		base = { ms: me.advance_ready_in_ms, at: performance.now() };
	});
	const timer = setInterval(() => (tick += 1), 250);
	onDestroy(() => clearInterval(timer));
	const ready = $derived.by(() => {
		void tick;
		return Math.max(0, base.ms - (performance.now() - base.at) * rate);
	});

	const inSeats = $derived(pub.seats.filter((s) => s.status === 'in'));
	const chosen = $derived(seat && inSeats.some((s) => s.seat_id === seat) ? seat : null);
	const betWhy = $derived(betProblem(me, pub, chosen, stake));
	const pullWhy = $derived(advanceProblem(me, pub, settings, seconds, ready));
	const cost = $derived(seconds * pub.crowd.advance_price);
	const maxS = $derived(pub.crowd.advance_max_s);
	const name = (id: string) => pub.seats.find((s) => s.seat_id === id)?.name ?? id;

	/** Sends as this spectator and keeps the game's refusal to say here; `act` is the fallback. */
	async function run(action: GameAction): Promise<Json | null> {
		const held = spectatorFor(matchId);
		if (!held || held.spectator_id !== me.spectator_id) return act(action);
		try {
			return await send(matchId, action, held.token);
		} catch (e) {
			note = { text: refusalWords(describeFailure(e)), tone: 'bad' };
			return null;
		}
	}

	async function bet() {
		if (betWhy || !chosen) return;
		busy = 'bet';
		note = null;
		const r = (await run({ type: 'bet_bust', seat_id: chosen, stake })) as { pool?: number } | null;
		if (r) note = { text: `Bet placed: ${chips(stake)} on ${name(chosen)} busting next. The pool is ${chips(r.pool ?? pub.crowd.pool)}.`, tone: 'good' };
		busy = null;
	}

	async function pull() {
		if (pullWhy) return;
		busy = 'pull';
		note = null;
		const r = (await run({ type: 'advance_clock', seconds })) as { paid?: number; next_level_in_ms?: number } | null;
		if (r) {
			const left = Math.ceil((r.next_level_in_ms ?? 0) / 1000);
			note = { text: `Paid ${chips(r.paid ?? cost)}. ${left > 0 ? `The next blind is ${left} s away.` : 'The next blind starts with the next hand.'}`, tone: 'good' };
		}
		busy = null;
	}
</script>

<section class="crowd" aria-label="Your crowd chips">
	<header>
		<h3>In the crowd as {me.name}</h3>
		<dl>
			<div><dt>Crowd chips</dt><dd class="num big">{chips(me.balance)}</dd></div>
			<div><dt>Won</dt><dd class="num">{chips(me.won)}</dd></div>
			<div><dt>Paid for the clock</dt><dd class="num">{chips(me.paid_for_clock)}</dd></div>
		</dl>
	</header>

	<div class="cols">
		<div class="block">
			<h4>Who busts next? <span class={['state', pub.crowd.betting_open ? 'open' : 'closed']}>{pub.crowd.betting_open ? 'betting open' : 'betting closed'}</span></h4>
			<div class="seats" role="radiogroup" aria-label="Seat to bet on">
				{#each inSeats as s (s.seat_id)}
					<button
						type="button"
						role="radio"
						aria-checked={chosen === s.seat_id}
						class={['pick', { on: chosen === s.seat_id }]}
						style:--c={seatColor(s.seat_id)}
						disabled={!enabled}
						onclick={() => (seat = s.seat_id)}
					>
						<SeatAvatar seatId={s.seat_id} size={20} />
						<span class="pn">{s.name}</span>
						<span class="ps num">{chips(s.stack)}</span>
					</button>
				{/each}
			</div>
			<div class="row">
				<label for="{uid}-stake">Stake</label>
				<input id="{uid}-stake" type="number" min="1" step="1" bind:value={stake} disabled={!enabled} />
				{#each [10, 25, 50, 100] as q (q)}<button type="button" class="small" disabled={!enabled} onclick={() => (stake = q)}>{q}</button>{/each}
				<button class="primary" disabled={!enabled || !!betWhy || busy != null} onclick={bet}>{busy === 'bet' ? 'Betting…' : chosen ? `Bet ${chips(stake || 0)} on ${name(chosen)}` : 'Bet'}</button>
			</div>
			{#if enabled && betWhy}<p class="why">{betWhy}</p>{/if}
			{#if me.bets.length}
				<div class="bets">
					<span class="tiny muted">Your open bets</span>
					<ul>
						{#each me.bets as b (b.bet_id)}
							<li style:--c={seatColor(b.seat_id)}><b>{name(b.seat_id)}</b> <span class="num">{chips(b.stake)}</span> <span class="muted">placed in hand {b.hand}</span></li>
						{/each}
					</ul>
				</div>
			{/if}
		</div>

		<div class="block">
			<h4>Pull the blind forward</h4>
			<p class="small muted">
				Pay {pub.crowd.advance_price} crowd {pub.crowd.advance_price === 1 ? 'chip' : 'chips'} a second to bring the next blind level closer. The money goes into the bust pool.
				{#if pub.crowd.advance_left_s != null && pub.crowd.advance_left_s > 0}
					The crowd can still pull this level <span class="num">{pub.crowd.advance_left_s} s</span>; a longer pull is cut to that and charged for what it used.
				{/if}
			</p>
			<div class="row">
				<label for="{uid}-sec">Seconds</label>
				<input id="{uid}-sec" type="range" min="5" max={maxS} step="1" bind:value={seconds} disabled={!enabled} />
				<span class="num secs">{seconds} s</span>
				<button class="primary" disabled={!enabled || !!pullWhy || busy != null} onclick={pull}>{busy === 'pull' ? 'Paying…' : `Pull ${seconds} s · ${chips(cost)}`}</button>
			</div>
			{#if enabled && pullWhy}<p class="why">{pullWhy}</p>{/if}
		</div>
	</div>
	{#if !enabled}<p class="small muted">The controls work while the table is live.</p>{/if}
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
		align-items: flex-end;
		gap: 0.6rem 1.4rem;
	}
	h3 {
		margin: 0;
	}
	dl {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem 1.4rem;
		margin: 0;
	}
	dt {
		font-size: 0.66rem;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--text-3);
	}
	dd {
		margin: 0;
		font-weight: 800;
		font-size: 1.1rem;
	}
	dd.big {
		font-size: 1.5rem;
		color: var(--gold);
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1.3fr) minmax(0, 1fr);
		gap: 1rem;
	}
	.block {
		display: grid;
		align-content: start;
		gap: 0.55rem;
		padding: 0.8rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		min-width: 0;
	}
	h4 {
		margin: 0;
		display: flex;
		align-items: center;
		gap: 0.6rem;
		flex-wrap: wrap;
	}
	.state {
		font-size: 0.7rem;
		font-weight: 800;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		padding: 0.05rem 0.45rem;
		border-radius: 999px;
	}
	.state.open {
		background: var(--good-bg);
		color: var(--good);
	}
	.state.closed {
		background: var(--surface-3);
		color: var(--text-3);
	}
	.seats {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(11rem, 1fr));
		gap: 0.35rem;
	}
	.pick {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.4rem;
		padding: 0.3rem 0.5rem;
		text-align: left;
		border: 1px solid var(--border);
		background: var(--surface);
		min-width: 0;
	}
	.pick.on {
		border-color: var(--c);
		box-shadow: 0 0 0 1px var(--c);
		background: color-mix(in srgb, var(--c) 14%, var(--surface));
	}
	.pn {
		font-weight: 650;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.ps {
		font-size: 0.8rem;
		color: var(--text-3);
	}
	.row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.4rem;
	}
	.row input[type='number'] {
		width: 5.5rem;
	}
	.row input[type='range'] {
		flex: 1 1 8rem;
		min-width: 6rem;
	}
	.secs {
		min-width: 3rem;
		font-weight: 800;
	}
	.row .primary {
		margin-left: auto;
	}
	.why {
		margin: 0;
		font-size: 0.85rem;
		color: var(--warn);
	}
	.bets ul {
		list-style: none;
		margin: 0.2rem 0 0;
		padding: 0;
		display: grid;
		gap: 0.15rem;
	}
	.bets li {
		font-size: 0.88rem;
		border-left: 3px solid var(--c);
		padding-left: 0.45rem;
	}
	.note {
		margin: 0;
		padding: 0.45rem 0.7rem;
		border-radius: var(--radius);
	}
	.note.good {
		background: var(--good-bg);
		color: var(--good);
	}
	.note.bad {
		background: var(--bad-bg);
		color: var(--bad);
	}
	@media (max-width: 900px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
