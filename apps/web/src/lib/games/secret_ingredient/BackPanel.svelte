<script lang="ts">
	// A spectator's control: crowd chips, backing a kitchen to win with a stake, the pool's odds on
	// each kitchen and what the stake would return, and the backing already placed. Every reason
	// backing cannot go in is said in plain words before it is sent; a refusal from the game comes
	// back the same way.
	import { act as send, describeFailure } from '../../api/client.ts';
	import type { GameAction, Json } from '../../api/types.ts';
	import { spectatorFor } from '../../credentials.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { SiPublic, SpectatorMine } from './types.ts';
	import { backProblem, chips, oddsText, payIfWins, refusalWords, signedCredits, valText } from './view.ts';

	let {
		me,
		pub,
		matchId,
		act,
		enabled
	}: {
		me: SpectatorMine;
		pub: SiPublic;
		matchId: string;
		act: (action: GameAction) => Promise<Json>;
		enabled: boolean;
	} = $props();

	const uid = $props.id();
	let seat = $state<string | null>(null);
	let stake = $state(25);
	let busy = $state(false);
	let note = $state<{ text: string; tone: 'good' | 'bad' } | null>(null);

	const order = $derived(new Map(pub.board.map((r, i) => [r.seat_id, i])));
	const live = $derived([...pub.seats].filter((s) => s.status !== 'out').sort((a, b) => (order.get(a.seat_id) ?? 99) - (order.get(b.seat_id) ?? 99)));
	const chosen = $derived(seat && live.some((s) => s.seat_id === seat) ? seat : null);
	const why = $derived(backProblem(me, pub, chosen, stake));
	const name = (id: string) => pub.seats.find((s) => s.seat_id === id)?.name ?? id;
	const odds = (id: string) => {
		const on = pub.crowd.stakes[id] ?? 0;
		return on > 0 ? pub.crowd.pool / on : null;
	};
	const pays = $derived(chosen ? payIfWins(pub, chosen, stake) : null);
	const training = $derived(pub.clock.phase === 'reveal' || pub.clock.phase === 'training' || pub.clock.phase === 'buzzer');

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

	async function back() {
		if (why || !chosen) return;
		busy = true;
		note = null;
		const r = (await run({ type: 'back', seat_id: chosen, stake })) as { pool?: number; balance?: number } | null;
		if (r) note = { text: `${chips(stake)} on ${name(chosen)} to win. The pool is ${chips(r.pool ?? pub.crowd.pool)}.`, tone: 'good' };
		busy = false;
	}
</script>

<section class="back" aria-label="Your crowd chips">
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
			Which kitchen wins service?
			<span class={['state', pub.crowd.open ? 'open' : 'closed']}>{pub.crowd.open ? 'open until the buzzer' : 'closed'}</span>
		</h4>
		<p class="small muted">
			Back a kitchen with play chips. At the end, everyone who backed the winner shares the whole pool in proportion to stake. Only service profit decides; the val below is training's guess.
		</p>
		<div class="seats" role="radiogroup" aria-label="Kitchen to back">
			{#each live as s (s.seat_id)}
				{@const o = odds(s.seat_id)}
				<button type="button" role="radio" aria-checked={chosen === s.seat_id} class={['pick', { on: chosen === s.seat_id }]} style:--c={seatColor(s.seat_id)} disabled={!enabled} onclick={() => (seat = s.seat_id)}>
					<SeatAvatar seatId={s.seat_id} size={20} />
					<span class="pn">{s.name}</span>
					<span class="pv num">{training ? `val ${valText(s.current?.val)}` : signedCredits(s.profit)}</span>
					<span class="po num">{o != null ? `pays ${oddsText(o)}` : 'no chips yet'}</span>
				</button>
			{/each}
		</div>
		<div class="row">
			<label for="{uid}-stake">Stake</label>
			<input id="{uid}-stake" type="number" min="1" step="1" inputmode="numeric" bind:value={stake} disabled={!enabled} />
			{#each [10, 25, 50, 100] as q (q)}<button type="button" class="small" disabled={!enabled} onclick={() => (stake = q)}>{q}</button>{/each}
		</div>
		<button class="primary go" disabled={!enabled || !!why || busy} onclick={back}>{busy ? 'Backing…' : chosen ? `Back ${name(chosen)} with ${chips(stake || 0)}` : 'Back a kitchen'}</button>
		{#if chosen && pays != null && !why}<p class="small">If {name(chosen)} wins and nobody else backs anyone, this returns <b class="num">{chips(pays)}</b>.</p>{/if}
		{#if enabled && why}<p class="why">{why}</p>{/if}
		{#if note}<p class={['note', note.tone]} role="status">{note.text}</p>{/if}
	</div>

	{#if me.backing.length}
		<div class="mine">
			<span class="tiny muted">Your backing</span>
			<ul>
				{#each me.backing as b (b.backing_id)}
					<li style:--c={seatColor(b.seat_id)}><b>{name(b.seat_id)}</b> <span class="num">{chips(b.stake)}</span></li>
				{/each}
			</ul>
		</div>
	{/if}
	{#if !enabled}<p class="small muted">The control works while the match is live.</p>{/if}
</section>

<style>
	.back {
		display: grid;
		gap: 0.8rem;
		min-width: 0;
	}
	header {
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		align-items: center;
		gap: 0.6rem;
	}
	h3 {
		margin: 0;
		font-size: 1.1rem;
		overflow-wrap: anywhere;
	}
	dl {
		display: flex;
		gap: 1.2rem;
		margin: 0;
	}
	dt {
		font-size: 0.7rem;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--text-3);
	}
	dd {
		margin: 0;
		font-weight: 800;
	}
	dd.big {
		font-size: 1.3rem;
		color: var(--gold);
	}
	.block {
		display: grid;
		gap: 0.55rem;
	}
	h4 {
		margin: 0;
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.5rem;
	}
	.state {
		padding: 0.05rem 0.5rem;
		border-radius: 999px;
		font-size: 0.72rem;
		font-weight: 800;
		text-transform: uppercase;
	}
	.state.open {
		background: var(--good-bg);
		color: var(--good);
	}
	.state.closed {
		background: var(--surface-3);
		color: var(--text-2);
	}
	.block p {
		margin: 0;
	}
	.seats {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr));
		gap: 0.4rem;
	}
	.pick {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto;
		grid-template-rows: auto auto;
		column-gap: 0.5rem;
		align-items: center;
		text-align: left;
		padding: 0.45rem 0.6rem;
		border-radius: var(--radius-sm);
		border: 1px solid var(--border);
		border-left: 3px solid var(--c);
		background: var(--surface-2);
		min-width: 0;
	}
	.pick :global(.avatar),
	.pick > :first-child {
		grid-row: span 2;
	}
	.pick.on {
		background: color-mix(in srgb, var(--c) 18%, var(--surface-2));
		box-shadow: inset 0 0 0 1px var(--c);
	}
	.pn {
		font-weight: 750;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.pv {
		font-size: 0.8rem;
		color: var(--text-2);
		text-align: right;
	}
	.po {
		grid-column: 2 / -1;
		font-size: 0.78rem;
		color: var(--text-3);
	}
	.row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.4rem;
	}
	.row input {
		width: 6rem;
	}
	/* A long kitchen name wraps inside the button rather than running out of it. */
	.go {
		justify-self: start;
		max-width: 100%;
		white-space: normal;
		overflow-wrap: anywhere;
		text-align: left;
	}
	.why {
		color: var(--warn);
		font-size: 0.88rem;
	}
	.note {
		padding: 0.45rem 0.65rem;
		border-radius: var(--radius-sm);
		font-size: 0.9rem;
	}
	.note.good {
		background: var(--good-bg);
		color: var(--good);
	}
	.note.bad {
		background: var(--bad-bg);
		color: var(--bad);
	}
	.mine ul {
		list-style: none;
		margin: 0.2rem 0 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.3rem 1rem;
	}
	.mine li b {
		color: var(--c);
	}
	@media (max-width: 420px) {
		.seats {
			grid-template-columns: minmax(0, 1fr);
		}
		.go {
			justify-self: stretch;
		}
	}
</style>
