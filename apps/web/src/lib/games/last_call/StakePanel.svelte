<script lang="ts">
	// A spectator's own game: Play while seating is open, then on every hand three answers, an
	// amount and one tap to stake, or a split across answers. Beside it the stack, the least and
	// most that may be staked, changes left, the last hand's result and the viewer's rank among
	// people and in the whole field. Every reason a stake cannot go through is said before it is
	// sent; a refusal from the game comes back in the same plain words. Built for a thumb: a
	// spectator plays this from a phone.
	import { act as send, describeFailure } from '../../api/client.ts';
	import type { GameAction, Json } from '../../api/types.ts';
	import { spectatorFor } from '../../credentials.ts';
	import type { Answer, LcPublic, SpectatorMine, Split } from './types.ts';
	import {
		ANSWER_COLORS,
		ANSWERS,
		ANSWER_WORDS,
		chips,
		ordinal,
		quickAmounts,
		refusalWords,
		signedChips,
		splitTotal,
		stakeProblem,
		stakeWords,
		type StakeMode
	} from './view.ts';

	let {
		me,
		pub,
		matchId,
		act,
		enabled
	}: {
		me: SpectatorMine;
		pub: LcPublic;
		matchId: string;
		act: (action: GameAction) => Promise<Json>;
		/** False during a replay or outside a running stage. */
		enabled: boolean;
	} = $props();

	const uid = $props.id();
	let mode = $state<StakeMode>('one');
	let pick = $state<Answer | null>(null);
	let amount = $state(0);
	let parts = $state<Split>({ down: 0, between: 0, up: 0 });
	let busy = $state(false);
	let note = $state<{ text: string; tone: 'good' | 'bad' } | null>(null);

	const phase = $derived(pub.clock.phase);
	// The game reports a zero stack as out, even while every chip is staked on the hand being
	// played; until the payout that is all in.
	const allIn = $derived(me.status === 'out' && (phase === 'closed' || phase === 'playback') && me.stake != null && splitTotal(me.stake) > 0);
	const betting = $derived(phase === 'betting');
	const handNo = $derived(pub.hand?.number ?? 0);
	// The amount follows the limits as the blind and the stack move.
	const amt = $derived(Math.min(me.max_stake, Math.max(me.min_stake, amount || me.min_stake)));
	const stake = $derived<Split>(mode === 'one' ? { down: 0, between: 0, up: 0, ...(pick ? { [pick]: amt } : {}) } : parts);
	const problem = $derived(mode === 'one' && !pick && me.status === 'in' && betting ? 'Pick an answer.' : stakeProblem(me, phase, stake));
	const quick = $derived(quickAmounts(me.min_stake, me.max_stake));
	const step = $derived(Math.max(1, Math.round(me.min_stake / 2)));
	const total = $derived(splitTotal(stake));
	const hadStake = $derived(me.stake != null && splitTotal(me.stake) > 0);
	// The controls already match the stake on the table: nothing to send.
	const same = $derived(hadStake && me.stake != null && ANSWERS.every((a) => (me.stake as Split)[a] === stake[a]));

	// A new hand clears the last hand's note and split.
	let seenHand = 0;
	$effect(() => {
		if (handNo !== seenHand) {
			seenHand = handNo;
			note = null;
			parts = { down: 0, between: 0, up: 0 };
		}
	});

	// "Staked…, you can change it" stops being true when betting closes.
	$effect(() => {
		if (phase !== 'betting' && note?.tone === 'good' && me.status !== 'watching' && hadStake) note = null;
	});

	// Coming back to the page mid-hand: start the controls from the stake already on the table.
	$effect(() => {
		if (!hadStake || pick || !me.stake) return;
		const on = ANSWERS.filter((a) => (me.stake as Split)[a] > 0);
		if (on.length === 1) {
			pick = on[0];
			amount = me.stake[on[0]];
		} else {
			mode = 'split';
			parts = { ...me.stake };
		}
	});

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

	async function sit() {
		busy = true;
		note = null;
		const r = (await run({ type: 'sit' })) as { stack?: number; from_hand?: number } | null;
		if (r) note = { text: `You have ${chips(r.stack ?? 0)} chips. You play from hand ${r.from_hand ?? handNo + 1}.`, tone: 'good' };
		busy = false;
	}

	async function place() {
		if (problem) return;
		busy = true;
		note = null;
		const sent = { ...stake };
		const r = (await run({ type: 'stake', ...sent })) as { changes_left?: number } | null;
		if (r) {
			const left = r.changes_left ?? 0;
			note = { text: `Staked ${stakeWords(sent)}. ${left ? `You can change it ${left} more ${left === 1 ? 'time' : 'times'}.` : 'That was your last change.'}`, tone: 'good' };
		}
		busy = false;
	}

	function bump(a: Answer, by: number) {
		parts = { ...parts, [a]: Math.max(0, Math.min(me.max_stake, parts[a] + by)) };
	}
</script>

<section class={['stake', me.status]} aria-label="Your game">
	<header>
		<div class="who">
			<span class="label">You · {me.name}</span>
			{#if me.status === 'watching'}
				<span class="stack">Watching</span>
			{:else}
				<span class="stack num">{chips(me.stack)}<small>chips</small></span>
			{/if}
		</div>
		<dl>
			{#if me.rank_crowd != null}<div><dt>People</dt><dd class="num">{ordinal(me.rank_crowd)}<small>{' '}of {chips(pub.counts.humans_seated)}</small></dd></div>{/if}
			{#if me.rank_field != null}<div><dt>Field</dt><dd class="num">{ordinal(me.rank_field)}</dd></div>{/if}
			{#if me.last}<div><dt>Hand {me.last.hand}</dt><dd class={['num', me.last.net > 0 ? 'good' : me.last.net < 0 ? 'bad' : '']}>{signedChips(me.last.net)}</dd></div>{/if}
		</dl>
	</header>

	{#if me.status === 'watching'}
		{#if pub.counts.late_join_open && phase !== 'over'}
			<button class="primary play" disabled={!enabled || busy} onclick={sit}>{busy ? 'Taking a seat…' : 'Play'}</button>
			<p class="small">Take a seat and stake on every hand against the agents. You start with {chips(me.max_stake)} play chips.</p>
		{:else}
			<p class="small muted">Seating is closed for this match. Watch along: the boards show who is still in.</p>
		{/if}
	{:else if me.status === 'out' && !allIn}
		<p class="small">You are out of chips. {me.last ? `Your last hand was hand ${me.last.hand}.` : ''} Watch how the rest of the field does.</p>
	{:else if me.from_hand != null && handNo < me.from_hand}
		<p class="small">You are seated. You play from hand {me.from_hand}.</p>
	{:else if betting}
		<div class="answers" role={mode === 'one' ? 'radiogroup' : 'group'} aria-label="Answer">
			{#each ANSWERS as a (a)}
				<div class={['ans', { on: mode === 'one' ? pick === a : parts[a] > 0 }]} style:--c={ANSWER_COLORS[a]}>
					{#if mode === 'one'}
						<button type="button" role="radio" aria-checked={pick === a} aria-label="{ANSWER_WORDS[a].title}, bank {pub.prior[a]} %" disabled={!enabled} onclick={() => (pick = a)}>
							<span class="at">{ANSWER_WORDS[a].short}</span>
							<span class="ab num">{ANSWER_WORDS[a].band}</span>
							<span class="ap num">bank {pub.prior[a]} %</span>
						</button>
					{:else}
						<span class="at">{ANSWER_WORDS[a].short}</span>
						<div class="stepper">
							<button type="button" aria-label="Less on {ANSWER_WORDS[a].short}" disabled={!enabled || parts[a] <= 0} onclick={() => bump(a, -step)}>−</button>
							<input type="number" min="0" max={me.max_stake} step="1" bind:value={parts[a]} disabled={!enabled} aria-label="Chips on {ANSWER_WORDS[a].short}" />
							<button type="button" aria-label="More on {ANSWER_WORDS[a].short}" disabled={!enabled} onclick={() => bump(a, step)}>+</button>
						</div>
					{/if}
				</div>
			{/each}
		</div>

		{#if mode === 'one'}
			<div class="amount">
				<label for="{uid}-amt"><span class="num big">{chips(amt)}</span> <span class="muted small">of {chips(me.min_stake)} to {chips(me.max_stake)}</span></label>
				<input id="{uid}-amt" type="range" min={me.min_stake} max={me.max_stake} step="1" value={amt} oninput={(e) => (amount = Number(e.currentTarget.value))} disabled={!enabled || me.max_stake <= me.min_stake} />
				<div class="quick">
					{#each quick as q (q.label)}
						<button type="button" class={{ on: amt === q.value }} disabled={!enabled} onclick={() => (amount = q.value)}>{q.label}</button>
					{/each}
				</div>
			</div>
		{:else}
			<p class="small muted num">Total {chips(total)} · at least {chips(me.min_stake)}, at most {chips(me.max_stake)}</p>
		{/if}

		<button class="primary go" disabled={!enabled || !!problem || busy || same} onclick={place}>
			{busy ? 'Staking…' : same ? `Staked ${stakeWords(stake)}` : problem ? (hadStake ? 'Change your stake' : 'Stake') : `${hadStake ? 'Change to' : 'Stake'} ${stakeWords(stake)}`}
		</button>
		<div class="row">
			<button type="button" class="link" disabled={!enabled} onclick={() => (mode = mode === 'one' ? 'split' : 'one')}>{mode === 'one' ? 'Split across answers' : 'Back to one answer'}</button>
			<span class="small muted num">{me.changes_left} {me.changes_left === 1 ? 'change' : 'changes'} left</span>
		</div>
		{#if enabled && problem && (mode === 'split' || pick)}<p class="why">{problem}</p>{/if}
		{#if hadStake && me.stake}<p class="small">Your stake now: <b>{stakeWords(me.stake)}</b>. Sealed until the close.</p>{/if}
	{:else}
		<p class="small">
			{#if hadStake && me.stake && phase !== 'break'}
				Your stake on hand {handNo}: <b>{stakeWords(me.stake)}</b>.
			{:else if phase === 'deal'}
				Betting opens in a moment. The least you may stake is {chips(me.min_stake)}.
			{:else if phase === 'break' || phase === 'payout'}
				{#if me.last}Hand {me.last.hand}: you staked {chips(me.last.staked)} and won {chips(me.last.won)}.{:else}Next hand soon.{/if}
			{:else}
				No stake from you this hand: the blind goes in as dead money.
			{/if}
		</p>
	{/if}
	{#if !enabled && me.status !== 'out'}<p class="small muted">The controls work while the match is live.</p>{/if}
	{#if note}<p class={['note', note.tone]} role="status">{note.text}</p>{/if}
</section>

<style>
	.stake {
		display: grid;
		gap: 0.55rem;
		padding: 0.65rem 0.75rem;
		border-radius: var(--radius);
		background: color-mix(in srgb, #f0b44c 8%, var(--stage-panel));
		border: 1px solid color-mix(in srgb, #f0b44c 40%, transparent);
		min-width: 0;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: flex-end;
		gap: 0.6rem;
		flex-wrap: wrap;
	}
	.label,
	dt {
		display: block;
		font-size: 0.64rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		max-width: 14rem;
	}
	.stack {
		display: flex;
		align-items: baseline;
		gap: 0.3rem;
		white-space: nowrap;
		font-family: var(--display);
		font-size: 1.6rem;
		font-weight: 900;
		color: var(--gold);
		line-height: 1.05;
	}
	.stack small {
		font-size: 0.8rem;
		color: var(--text-3);
	}
	dl {
		display: flex;
		gap: 0.9rem;
		margin: 0;
	}
	dd {
		margin: 0;
		font-weight: 850;
		font-size: 1rem;
		white-space: nowrap;
	}
	dd small {
		font-size: 0.72rem;
		color: var(--text-3);
		font-weight: 600;
	}
	.good {
		color: var(--up);
	}
	.bad {
		color: var(--down);
	}
	.play,
	.go {
		min-height: 3.2rem;
		font-size: 1.1rem;
		font-weight: 850;
		width: 100%;
	}
	.answers {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 0.4rem;
	}
	.ans {
		display: grid;
		gap: 0.3rem;
		border-radius: 10px;
		border: 2px solid color-mix(in srgb, var(--c) 40%, transparent);
		background: color-mix(in srgb, var(--c) 8%, var(--surface));
		min-width: 0;
	}
	.ans.on {
		border-color: var(--c);
		background: color-mix(in srgb, var(--c) 24%, var(--surface));
	}
	.ans > button {
		display: grid;
		gap: 0.15rem;
		justify-items: center;
		min-height: 3.6rem;
		padding: 0.4rem 0.3rem;
		border: none;
		background: transparent;
		color: inherit;
		text-align: center;
	}
	.ans > .at {
		padding: 0.35rem 0.4rem 0;
		text-align: center;
	}
	.at {
		font-weight: 850;
		font-size: 1rem;
		white-space: normal;
		overflow-wrap: anywhere;
		line-height: 1.15;
		color: var(--text);
	}
	.ab {
		font-size: 0.74rem;
		font-weight: 700;
		color: var(--text-2);
		white-space: nowrap;
	}
	.ap {
		font-size: 0.72rem;
		color: var(--text-3);
	}
	.stepper {
		display: grid;
		grid-template-columns: 2.4rem minmax(0, 1fr) 2.4rem;
		align-items: stretch;
	}
	.stepper button {
		min-height: 2.6rem;
		padding: 0;
		font-size: 1.2rem;
		font-weight: 900;
		border: none;
		background: transparent;
		color: var(--text);
	}
	.stepper input {
		min-width: 0;
		width: 100%;
		text-align: center;
		font-weight: 850;
		font-variant-numeric: tabular-nums;
		padding: 0.2rem;
	}
	.amount {
		display: grid;
		gap: 0.3rem;
	}
	.big {
		font-family: var(--display);
		font-size: 1.5rem;
		font-weight: 900;
	}
	.amount input[type='range'] {
		width: 100%;
		min-height: 2rem;
	}
	.quick {
		display: grid;
		grid-template-columns: repeat(4, minmax(0, 1fr));
		gap: 0.3rem;
	}
	.quick button {
		min-height: 2.5rem;
		padding: 0.2rem;
		font-weight: 750;
		font-size: 0.85rem;
	}
	.quick button.on {
		border-color: #f0b44c;
		box-shadow: 0 0 0 1px #f0b44c;
	}
	.row {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 0.5rem;
	}
	.link {
		background: none;
		border: none;
		padding: 0.4rem 0;
		color: var(--accent);
		font-weight: 750;
		text-decoration: underline;
		min-height: 2.4rem;
	}
	.why {
		margin: 0;
		font-size: 0.85rem;
		color: var(--warn);
	}
	p {
		margin: 0;
	}
	.note {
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
</style>
