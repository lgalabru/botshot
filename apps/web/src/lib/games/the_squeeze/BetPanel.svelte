<script lang="ts">
	// A spectator's control: crowd chips, a bet on who is cut at the end of this ring, the pool's
	// odds on each seat, and the open bets. Every reason a bet cannot go in is said in plain words
	// before it is sent; a refusal from the game comes back the same way.
	import { act as send, describeFailure } from '../../api/client.ts';
	import type { GameAction, Json } from '../../api/types.ts';
	import { spectatorFor } from '../../credentials.ts';
	import { countdownText } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { SpectatorMine, SqPublic } from './types.ts';
	import { betProblem, chips, refusalWords, signedCredits, ZONE_WORD, type RingClock } from './view.ts';

	let {
		me,
		pub,
		clock,
		matchId,
		act,
		enabled,
		rate
	}: {
		me: SpectatorMine;
		pub: SqPublic;
		clock: RingClock;
		matchId: string;
		act: (action: GameAction) => Promise<Json>;
		/** False during a replay or outside a running stage. */
		enabled: boolean;
		rate: number;
	} = $props();

	const uid = $props.id();
	let seat = $state<string | null>(null);
	let stake = $state(25);
	let busy = $state(false);
	let note = $state<{ text: string; tone: 'good' | 'bad' } | null>(null);

	const live = $derived([...pub.seats].filter((s) => s.zone !== 'out').sort((a, b) => a.score - b.score));
	const chosen = $derived(seat && live.some((s) => s.seat_id === seat) ? seat : null);
	const why = $derived(betProblem(me, pub, chosen, stake));
	const name = (id: string) => pub.seats.find((s) => s.seat_id === id)?.name ?? id;
	const odds = (id: string) => {
		const on = pub.crowd.stakes[id] ?? 0;
		return on > 0 ? pub.crowd.pool / on : null;
	};
	/** What this stake would pay if the seat is cut and nobody else bets: the pool with it, split
	 *  by stake on that seat. */
	const payIfCut = $derived.by(() => {
		if (!chosen || !Number.isInteger(stake) || stake < 1) return null;
		const on = (pub.crowd.stakes[chosen] ?? 0) + stake;
		return Math.floor(((pub.crowd.pool + stake) * stake) / on);
	});
	const ringBets = $derived(me.bets.filter((b) => b.ring === pub.ring));
	const older = $derived(me.bets.filter((b) => b.ring !== pub.ring));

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
		if (why || !chosen) return;
		busy = true;
		note = null;
		const r = (await run({ type: 'bet_cut', seat_id: chosen, stake })) as { pool?: number; balance?: number } | null;
		if (r) note = { text: `${chips(stake)} on ${name(chosen)} being cut in ring ${pub.ring}. The pool is ${chips(r.pool ?? pub.crowd.pool)}.`, tone: 'good' };
		busy = false;
	}
</script>

<section class="bets" aria-label="Your crowd chips">
	<header>
		<h3>In the crowd as {me.name}</h3>
		<dl>
			<div><dt>Crowd chips</dt><dd class="num big">{chips(me.balance)}</dd></div>
			<div><dt>Won</dt><dd class="num">{chips(me.won)}</dd></div>
			<div><dt>Pool</dt><dd class="num">{chips(pub.crowd.pool)}</dd></div>
		</dl>
	</header>

	<div class="block">
		<h4>
			Who is cut at the end of ring {pub.ring || 1}?
			<span class={['state', pub.crowd.open ? 'open' : 'closed']}>{pub.crowd.open ? 'betting open' : 'betting closed'}</span>
			{#if pub.crowd.open && pub.crowd.closes_in_ms != null}
				<span class="closes">closes in <b class="num">{countdownText(pub.crowd.closes_in_ms)}</b></span>
			{/if}
		</h4>
		<p class="small muted">
			{clock.cuts > 0 ? `${clock.cuts === 1 ? 'One seat is' : `${clock.cuts} seats are`} cut when this ring ends.` : 'Nobody is cut this ring.'} If yours is, the pool is shared among everyone who called it, in proportion to stake. If nobody calls it, the pool carries to the next ring.
		</p>
		<div class="seats" role="radiogroup" aria-label="Seat to bet on">
			{#each live as s (s.seat_id)}
				{@const o = odds(s.seat_id)}
				<button
					type="button"
					role="radio"
					aria-checked={chosen === s.seat_id}
					class={['pick', s.zone, { on: chosen === s.seat_id }]}
					style:--c={seatColor(s.seat_id)}
					disabled={!enabled}
					onclick={() => (seat = s.seat_id)}
				>
					<SeatAvatar seatId={s.seat_id} size={20} />
					<span class="pn">{s.name}</span>
					<span class="pz">{ZONE_WORD[s.zone]}</span>
					<span class="ps num">{signedCredits(s.score)}</span>
					<span class="po num">{o != null ? `pays ×${o < 10 ? o.toFixed(1) : Math.round(o)}` : 'no stakes'}</span>
				</button>
			{/each}
		</div>
		<div class="row">
			<label for="{uid}-stake">Stake</label>
			<input id="{uid}-stake" type="number" min="1" step="1" bind:value={stake} disabled={!enabled} />
			{#each [10, 25, 50, 100] as q (q)}<button type="button" class="small" disabled={!enabled} onclick={() => (stake = q)}>{q}</button>{/each}
			<button class="primary" disabled={!enabled || !!why || busy} onclick={bet}>{busy ? 'Betting…' : chosen ? `Bet ${chips(stake || 0)} on ${name(chosen)}` : 'Bet'}</button>
		</div>
		{#if chosen && payIfCut != null && !why}<p class="small">If {name(chosen)} is cut and nobody else bets, this returns <b class="num">{chips(payIfCut)}</b>.</p>{/if}
		{#if enabled && why}<p class="why">{why}</p>{/if}
	</div>

	{#if ringBets.length || older.length}
		<div class="mine">
			<span class="tiny muted">Your bets</span>
			<ul>
				{#each [...ringBets, ...older] as b (b.bet_id)}
					<li style:--c={seatColor(b.seat_id)}><b>{name(b.seat_id)}</b> <span class="num">{chips(b.stake)}</span> <span class="muted">· ring {b.ring}{b.ring === pub.ring && pub.clock.phase === 'ring' ? ', open' : ''}</span></li>
				{/each}
			</ul>
		</div>
	{/if}
	{#if !enabled}<p class="small muted">The control works while the match is live.</p>{/if}
	{#if note}<p class={['note', note.tone]} role="status">{note.text}</p>{/if}
</section>

<style>
	.bets {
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
	.block {
		display: grid;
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
	.block > p {
		margin: 0;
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
	.closes {
		font-size: 0.85rem;
		font-weight: 600;
		color: var(--text-2);
	}
	.closes b {
		color: var(--text);
		font-size: 1rem;
	}
	.seats {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr));
		gap: 0.35rem;
	}
	.pick {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto;
		grid-template-areas: 'av nm sc' 'av zn po';
		align-items: center;
		column-gap: 0.45rem;
		padding: 0.3rem 0.55rem;
		text-align: left;
		border: 1px solid var(--border);
		border-left: 4px solid var(--zc, var(--good));
		background: var(--surface);
		min-width: 0;
	}
	.pick > :global(:first-child) {
		grid-area: av;
	}
	.pick.line {
		--zc: var(--warn);
	}
	.pick.danger {
		--zc: var(--bad);
	}
	.pick.on {
		border-color: var(--c);
		border-left-color: var(--zc, var(--good));
		box-shadow: 0 0 0 1px var(--c);
		background: color-mix(in srgb, var(--c) 14%, var(--surface));
	}
	.pn {
		grid-area: nm;
		font-weight: 700;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.pz {
		grid-area: zn;
		font-size: 0.72rem;
		color: var(--text-3);
		text-transform: uppercase;
		letter-spacing: 0.06em;
	}
	.ps {
		grid-area: sc;
		font-weight: 800;
		font-size: 0.85rem;
	}
	.po {
		grid-area: po;
		font-size: 0.75rem;
		color: var(--text-3);
		text-align: right;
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
	.row .primary {
		margin-left: auto;
	}
	.why {
		margin: 0;
		font-size: 0.88rem;
		color: var(--warn);
	}
	.mine ul {
		list-style: none;
		margin: 0.2rem 0 0;
		padding: 0;
		display: grid;
		gap: 0.15rem;
	}
	.mine li {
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
	@media (max-width: 600px) {
		.row .primary {
			margin-left: 0;
			width: 100%;
		}
		.seats {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
