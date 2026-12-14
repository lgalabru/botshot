<script lang="ts">
	// A spectator's control: crowd chips, a pick on the winner of any open match of the round with
	// the stake, the odds and what it would pay, and in round 1 the whole bracket to fill in. Every
	// reason a pick cannot go in is said in plain words before it is sent; a refusal from the game
	// comes back the same way.
	import { act as send, describeFailure } from '../../api/client.ts';
	import type { GameAction, Json } from '../../api/types.ts';
	import { spectatorFor } from '../../credentials.ts';
	import { countdownText } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { HuntPublic, HuntSettings, SpectatorMine } from './types.ts';
	import {
		bracketChoices,
		bracketComplete,
		bracketMax,
		chips,
		healthTone,
		oddsText,
		payoutIf,
		pickProblem,
		poolOf,
		refusalWords,
		roundName,
		setBracketPick
	} from './view.ts';

	let {
		me,
		pub,
		settings,
		matchId,
		act,
		enabled,
		seatName
	}: {
		me: SpectatorMine;
		pub: HuntPublic;
		settings: HuntSettings;
		matchId: string;
		act: (action: GameAction) => Promise<Json>;
		/** False during a replay or outside a running stage. */
		enabled: boolean;
		seatName: (id: string | null) => string;
	} = $props();

	const uid = $props.id();
	let matchNo = $state<number | null>(null);
	let seat = $state<string | null>(null);
	let stake = $state(25);
	let busy = $state(false);
	let note = $state<{ text: string; tone: 'good' | 'bad' } | null>(null);

	const open = $derived(pub.matches.filter((m) => m.seats.a && m.seats.b));
	const chosenMatch = $derived(open.find((m) => m.match === matchNo) ?? null);
	const chosenSeat = $derived(chosenMatch && seat && (chosenMatch.seats.a?.seat_id === seat || chosenMatch.seats.b?.seat_id === seat) ? seat : null);
	const why = $derived(pickProblem(me, pub, chosenMatch?.match ?? null, chosenSeat, stake));
	const pool = $derived(poolOf(pub, chosenMatch));
	const pays = $derived(pool && chosenSeat && Number.isInteger(stake) && stake > 0 ? payoutIf(pool, chosenSeat, stake) : null);
	const roundPicks = $derived(me.picks.filter((p) => p.round === pub.round));
	const older = $derived(me.picks.filter((p) => p.round !== pub.round));

	// The bracket, round by round in match order, as `pick_bracket` takes it.
	// svelte-ignore state_referenced_locally
	let picks = $state<(string | null)[]>(me.bracket?.picks ?? []);
	const choices = $derived(bracketChoices(pub.bracket, picks));
	const complete = $derived(bracketComplete(picks, pub.bracket));
	const max = $derived(bracketMax(pub.bracket));
	const canBracket = $derived(enabled && pub.crowd.bracket.open);
	const fee = $derived(settings.bracket_fee);
	const bracketWhy = $derived.by(() => {
		if (!pub.crowd.bracket.open) return 'Brackets closed once the first round’s picks closed.';
		if (!complete) return 'Pick a winner for every match, all the way to the final.';
		if (!me.bracket && fee > me.balance) return `The bracket costs ${chips(fee)} chips; you have ${chips(me.balance)}.`;
		return null;
	});
	let offset = $derived(choices.map((_, r) => choices.slice(0, r).reduce((n, x) => n + x.length, 0)));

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

	async function pick() {
		if (why || !chosenMatch || !chosenSeat) return;
		busy = true;
		note = null;
		const r = (await run({ type: 'pick_match', match: chosenMatch.match, seat_id: chosenSeat, stake })) as { pool?: number } | null;
		if (r) note = { text: `${chips(stake)} on ${seatName(chosenSeat)} to win match ${chosenMatch.match}. The pool is ${chips(r.pool ?? 0)}.`, tone: 'good' };
		busy = false;
	}

	async function enter() {
		if (bracketWhy || !complete) return;
		busy = true;
		note = null;
		const r = (await run({ type: 'pick_bracket', picks: picks as string[] })) as { paid?: number; pool?: number } | null;
		if (r) note = { text: `Bracket in${r.paid ? ` for ${chips(r.paid)} chips` : ', changed free'}. The bracket pool is ${chips(r.pool ?? 0)}.`, tone: 'good' };
		busy = false;
	}
</script>

<section class="picks" aria-label="Your crowd chips">
	<header>
		<h3>In the crowd as {me.name}</h3>
		<dl>
			<div><dt>Crowd chips</dt><dd class="num big">{chips(me.balance)}</dd></div>
			<div><dt>Won</dt><dd class="num">{chips(me.won)}</dd></div>
			{#if me.bracket}<div><dt>Bracket</dt><dd class="num">{me.bracket.points} pts · #{me.bracket.rank}</dd></div>{/if}
		</dl>
	</header>

	<div class="block">
		<h4>Who wins? <span class="muted small">{pub.round_label}</span></h4>
		<p class="small muted">The pool on each match is shared among everyone who picked its winner, in proportion to stake. If nobody picked the winner, or the match is a walkover, every stake comes back.</p>
		<div class="matches" role="radiogroup" aria-label="Team to pick">
			{#each open as m (m.match)}
				{@const p = poolOf(pub, m)}
				{@const pp = pub.crowd.picks.find((x) => x.match === m.match)}
				<div class={['m', { shut: !pp?.open }]}>
					<div class="mh">
						<span class="num">Match {m.match}</span>
						<span class="num">{p ? `${chips(p.pool)} in the pool` : ''}</span>
						<span class={['st', pp?.open ? 'open' : 'closed']}>{pp?.open ? (pp.closes_in_ms != null ? `closes in ${countdownText(pp.closes_in_ms)}` : 'open') : m.status === 'over' ? 'over' : 'closed'}</span>
					</div>
					{#each ['a', 'b'] as const as c (c)}
						{@const s = m.seats[c]!}
						{@const t = m.markets?.[c]?.trader}
						{@const side = p?.[c]}
						<button
							type="button"
							role="radio"
							aria-checked={chosenSeat === s.seat_id && chosenMatch?.match === m.match}
							class={['team', { on: chosenSeat === s.seat_id && chosenMatch?.match === m.match, won: m.winner === s.seat_id }]}
							style:--c={seatColor(s.seat_id)}
							disabled={!enabled || !pp?.open}
							onclick={() => {
								matchNo = m.match;
								seat = s.seat_id;
							}}
						>
							<SeatAvatar seatId={s.seat_id} size={20} />
							<span class="tn" title={s.name}>{s.name}</span>
							<span class="ts num">seed {s.seed}</span>
							{#if t && m.status !== 'waiting'}<span class={['hp', 'num', healthTone(t.health, !!t.knocked_out)]}>{Math.round(t.health * 100)} %</span>{/if}
							<span class="to num">{side && side.stake > 0 ? `${chips(side.stake)} · ${oddsText(side.odds)}` : 'no stakes'}</span>
						</button>
					{/each}
				</div>
			{/each}
		</div>
		<div class="row">
			<label for="{uid}-stake">Stake</label>
			<input id="{uid}-stake" type="number" min="1" step="1" bind:value={stake} disabled={!enabled} />
			{#each [10, 25, 50, 100] as q (q)}<button type="button" class="small" disabled={!enabled} onclick={() => (stake = q)}>{q}</button>{/each}
			<button class="primary" disabled={!enabled || !!why || busy} onclick={pick}>{busy ? 'Sending…' : chosenSeat ? `Pick ${seatName(chosenSeat)} for ${chips(stake || 0)}` : 'Pick'}</button>
		</div>
		{#if chosenSeat && pays != null && !why}<p class="small">If {seatName(chosenSeat)} wins, this returns <b class="num">{chips(pays)}</b> with the pool as it stands; later picks change it.</p>{/if}
		{#if enabled && why}<p class="why">{why}</p>{/if}
		{#if roundPicks.length || older.length}
			<ul class="mine">
				{#each [...roundPicks, ...older] as p (p.pick_id)}
					<li style:--c={seatColor(p.seat_id)}><b>{seatName(p.seat_id)}</b> <span class="num">{chips(p.stake)}</span> <span class="muted">· {roundName(p.round, pub.rounds)}, match {p.match}</span></li>
				{/each}
			</ul>
		{/if}
	</div>

	{#if pub.round === 1 && (pub.crowd.bracket.open || me.bracket)}
		<div class="block">
			<h4>
				Your bracket
				<span class={['st', pub.crowd.bracket.open ? 'open' : 'closed']}>{pub.crowd.bracket.open ? 'open' : 'closed'}</span>
			</h4>
			<p class="small muted">
				{chips(fee)} chips to enter, once; changing it is free until it closes. A right pick scores 1 in the first round, 2 in the next, doubling to the final ({max} in all). The top score takes the bracket pool of {chips(pub.crowd.bracket.pool)}.
			</p>
			<div class="bracket" style:--rounds={choices.length}>
				{#each choices as round, r (r)}
					<div class="col">
						<span class="rl">{roundName(r + 1, choices.length)}</span>
						{#each round as pair, k (k)}
							{@const i = offset[r] + k}
							<div class="slot">
								{#each pair as id, j (j)}
									{#if id}
										<button
											type="button"
											class={['bt', { on: picks[i] === id }]}
											style:--c={seatColor(id)}
											aria-pressed={picks[i] === id}
											disabled={!canBracket || !pair[0] || !pair[1]}
											onclick={() => (picks = setBracketPick(pub.bracket, picks, i, id))}
										>
											<span class="dot"></span><span class="bn" title={seatName(id)}>{seatName(id)}</span>
										</button>
									{:else}
										<span class="bt empty">{r === 0 ? 'bye' : '—'}</span>
									{/if}
								{/each}
							</div>
						{/each}
					</div>
				{/each}
			</div>
			<div class="row">
				<button class="primary" disabled={!canBracket || !!bracketWhy || busy} onclick={enter}>{me.bracket ? 'Change my bracket' : `Enter for ${chips(fee)} chips`}</button>
				{#if canBracket && bracketWhy}<span class="why">{bracketWhy}</span>{/if}
			</div>
		</div>
	{/if}

	{#if !enabled}<p class="small muted">The controls work while the match is live.</p>{/if}
	{#if note}<p class={['note', note.tone]} role="status">{note.text}</p>{/if}
</section>

<style>
	.picks {
		display: grid;
		gap: 0.8rem;
		min-width: 0;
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
		color: var(--gold, var(--warn));
	}
	.block {
		display: grid;
		gap: 0.6rem;
		padding: 0.8rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		min-width: 0;
	}
	.block > p {
		margin: 0;
	}
	h4 {
		margin: 0;
		display: flex;
		align-items: center;
		gap: 0.6rem;
		flex-wrap: wrap;
	}
	.st {
		font-size: 0.7rem;
		font-weight: 800;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		padding: 0.05rem 0.45rem;
		border-radius: 999px;
		white-space: nowrap;
	}
	.st.open {
		color: var(--good);
		background: color-mix(in srgb, var(--good) 14%, transparent);
	}
	.st.closed {
		color: var(--text-3);
		background: var(--surface-3);
	}
	.matches {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 19rem), 1fr));
		gap: 0.5rem;
	}
	.m {
		display: grid;
		gap: 0.3rem;
		padding: 0.5rem;
		border-radius: var(--radius);
		background: var(--surface);
		border: 1px solid var(--border);
		min-width: 0;
	}
	.m.shut {
		opacity: 0.75;
	}
	.mh {
		display: flex;
		gap: 0.6rem;
		align-items: center;
		font-size: 0.75rem;
		font-weight: 700;
		color: var(--text-3);
	}
	.mh .st {
		margin-left: auto;
	}
	.team {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto auto;
		grid-template-areas: 'av nm hp to' 'av ts hp to';
		align-items: center;
		column-gap: 0.5rem;
		padding: 0.35rem 0.5rem;
		text-align: left;
		border-radius: var(--radius);
		border: 1px solid var(--border);
		border-left: 4px solid var(--c);
		background: var(--surface-2);
		min-width: 0;
		min-height: 2.75rem;
	}
	.team > :global(:first-child) {
		grid-area: av;
	}
	.team.on {
		background: color-mix(in srgb, var(--c) 18%, var(--surface-2));
		border-color: var(--c);
	}
	.tn {
		grid-area: nm;
		font-weight: 800;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.ts {
		grid-area: ts;
		font-size: 0.72rem;
		color: var(--text-3);
	}
	.hp {
		grid-area: hp;
		font-size: 0.8rem;
		font-weight: 800;
	}
	.hp.ok {
		color: var(--good);
	}
	.hp.warn {
		color: var(--warn);
	}
	.hp.bad,
	.hp.out {
		color: var(--bad);
	}
	.to {
		grid-area: to;
		font-size: 0.78rem;
		color: var(--text-2);
		text-align: right;
		white-space: nowrap;
	}
	.row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem;
	}
	.row input {
		width: 6rem;
	}
	.why {
		margin: 0;
		color: var(--warn);
		font-size: 0.88rem;
	}
	.mine {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.3rem 0.9rem;
		font-size: 0.88rem;
	}
	.mine li {
		border-left: 3px solid var(--c);
		padding-left: 0.4rem;
	}
	.bracket {
		display: grid;
		grid-template-columns: repeat(var(--rounds), minmax(9rem, 1fr));
		gap: 0.6rem;
		overflow-x: auto;
		padding-bottom: 0.2rem;
	}
	.col {
		display: grid;
		align-content: space-around;
		gap: 0.5rem;
		min-width: 0;
	}
	.rl {
		font-size: 0.68rem;
		font-weight: 800;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--text-3);
	}
	.slot {
		display: grid;
		gap: 2px;
		padding: 2px;
		border-radius: 6px;
		background: var(--border);
	}
	.bt {
		display: flex;
		align-items: center;
		gap: 0.35rem;
		min-height: 2.2rem;
		padding: 0.2rem 0.45rem;
		border: none;
		border-radius: 4px;
		background: var(--surface);
		text-align: left;
		font-size: 0.85rem;
		min-width: 0;
	}
	.bt.on {
		background: color-mix(in srgb, var(--c) 22%, var(--surface));
		font-weight: 800;
	}
	.bt.empty {
		color: var(--text-3);
		font-style: italic;
	}
	.dot {
		flex: none;
		width: 0.55rem;
		height: 0.55rem;
		border-radius: 50%;
		background: var(--c);
	}
	.bn {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.note {
		margin: 0;
	}
	.note.good {
		color: var(--good);
	}
	.note.bad {
		color: var(--bad);
	}
	/* A phone: the bracket stacks its rounds, every slot a full row, so no name is cut short. */
	@container huntdock (max-width: 560px) {
		.bracket {
			grid-template-columns: minmax(0, 1fr);
			overflow-x: visible;
		}
		.team {
			grid-template-columns: auto minmax(0, 1fr) auto;
			grid-template-areas: 'av nm hp' 'av ts to';
		}
	}
</style>
