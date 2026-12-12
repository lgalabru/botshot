<script lang="ts">
	// A spectator's controls: crowd chips, paying to post a line into the room, and backing a
	// seat to win the round. The price, the byte limit, the posts left this beat and the
	// cooldown are shown before anything is sent, and every reason an action cannot go through is
	// said in plain words; a refusal from the game comes back the same way.
	import { onDestroy } from 'svelte';
	import { act as send, describeFailure } from '../../api/client.ts';
	import type { GameAction, Json } from '../../api/types.ts';
	import { utf8Length } from '../../bytes.ts';
	import { spectatorFor } from '../../credentials.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { PitPublic, PitSettings, SpectatorMine } from './types.ts';
	import { backProblem, chips, postProblem, refusalWords } from './view.ts';

	let {
		me,
		pub,
		settings,
		matchId,
		act,
		enabled,
		rate,
		seatName
	}: {
		me: SpectatorMine;
		pub: PitPublic;
		settings: PitSettings;
		matchId: string;
		act: (action: GameAction) => Promise<Json>;
		/** False during a replay or outside a running stage. */
		enabled: boolean;
		rate: number;
		seatName: (id: string | null) => string;
	} = $props();

	const uid = $props.id();
	let text = $state('');
	let seat = $state<string | null>(null);
	let stake = $state(20);
	let busy = $state<'post' | 'back' | null>(null);
	let note = $state<{ text: string; tone: 'good' | 'bad' } | null>(null);

	// The cooldown counts down between document updates.
	let base = $state({ ms: 0, at: 0 });
	let tick = $state(0);
	$effect(() => {
		base = { ms: me.post_ready_in_ms, at: performance.now() };
	});
	const timer = setInterval(() => (tick += 1), 250);
	onDestroy(() => clearInterval(timer));
	const ready = $derived.by(() => {
		void tick;
		return Math.max(0, base.ms - (performance.now() - base.at) * rate);
	});

	const bytes = $derived(utf8Length(text.trim()));
	const postWhy = $derived(postProblem(me, pub, settings.crowd_max_bytes, bytes, ready));
	const inSeats = $derived(pub.seats.filter((s) => s.status !== 'out'));
	const chosen = $derived(seat && inSeats.some((s) => s.seat_id === seat) ? seat : null);
	const backWhy = $derived(backProblem(me, pub, chosen, stake, settings.back_until_beat));
	const myBacks = $derived(me.backs.filter((b) => b.round === pub.round));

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

	async function post(e: SubmitEvent) {
		e.preventDefault();
		if (postWhy) return;
		busy = 'post';
		note = null;
		const r = (await run({ type: 'post', text: text.trim() })) as { paid?: number; balance?: number; next_price?: number } | null;
		if (r) {
			note = { text: `Posted for ${chips(r.paid ?? me.next_price)}. The seats read it from the next beat. The next post costs ${chips(r.next_price ?? pub.crowd.price)}.`, tone: 'good' };
			text = '';
		}
		busy = null;
	}

	async function back() {
		if (backWhy || !chosen) return;
		busy = 'back';
		note = null;
		const r = (await run({ type: 'back', seat_id: chosen, stake })) as { pot?: number } | null;
		if (r) note = { text: `Backed ${seatName(chosen)} with ${chips(stake)}. The pot is ${chips(r.pot ?? pub.crowd.pot)}; it is shared among those who backed the round's winner.`, tone: 'good' };
		busy = null;
	}
</script>

<section class="crowd" aria-label="Your crowd chips">
	<header>
		<h3>In the crowd as {me.name}</h3>
		<dl>
			<div><dt>Crowd chips</dt><dd class="num big">{chips(me.balance)}</dd></div>
			<div><dt>Paid to post</dt><dd class="num">{chips(me.paid)}</dd></div>
			<div><dt>Won</dt><dd class="num">{chips(me.won)}</dd></div>
		</dl>
	</header>

	<div class="cols">
		<form class="block" onsubmit={post}>
			<h4>Post a line into the room <span class={['state', pub.crowd.posting_open ? 'open' : 'closed']}>{pub.crowd.posting_open ? 'open' : 'closed'}</span></h4>
			<p class="small muted">
				Every seat reads it from the next beat, marked as a crowd line. The price rises {chips(settings.post_step)} with each post this round; the money goes to the pot.
			</p>
			<label class="sr" for="{uid}-text">Your line</label>
			<textarea id="{uid}-text" rows="2" bind:value={text} placeholder="Shark is lying about onyx." disabled={!enabled} aria-describedby="{uid}-count"></textarea>
			<div class="row">
				<span id="{uid}-count" class={['count', 'num', { over: bytes > settings.crowd_max_bytes }]}>{bytes} / {settings.crowd_max_bytes} bytes</span>
				<span class="small muted num">{pub.crowd.posts_left_this_beat} of {settings.crowd_per_beat} left this beat{ready > 0 ? ` · ready in ${Math.ceil(ready / 1000)} s` : ''}</span>
				<button class="primary" disabled={!enabled || !!postWhy || busy != null}>{busy === 'post' ? 'Posting…' : `Post for ${chips(me.next_price)}`}</button>
			</div>
			{#if enabled && postWhy && postWhy !== 'Write a line first.'}<p class="why">{postWhy}</p>{/if}
		</form>

		<div class="block">
			<h4>Back a seat to win the round <span class={['state', pub.crowd.backing_open ? 'open' : 'closed']}>{pub.crowd.backing_open ? `open to beat ${settings.back_until_beat}` : 'closed'}</span></h4>
			<div class="seats" role="radiogroup" aria-label="Seat to back">
				{#each inSeats as s (s.seat_id)}
					<button type="button" role="radio" aria-checked={chosen === s.seat_id} class={['pick', { on: chosen === s.seat_id }]} style:--c={seatColor(s.seat_id)} disabled={!enabled} onclick={() => (seat = s.seat_id)}>
						<SeatAvatar seatId={s.seat_id} size={18} />
						<span class="pn">{s.name}</span>
						<span class="ps num">{s.filled}/{s.of}</span>
					</button>
				{/each}
			</div>
			<div class="row">
				<label for="{uid}-stake">Stake</label>
				<input id="{uid}-stake" type="number" min="1" step="1" bind:value={stake} disabled={!enabled} />
				{#each [10, 20, 50, 100] as q (q)}<button type="button" class="small" disabled={!enabled} onclick={() => (stake = q)}>{q}</button>{/each}
				<button class="primary" disabled={!enabled || !!backWhy || busy != null} onclick={back}>{busy === 'back' ? 'Backing…' : chosen ? `Back ${seatName(chosen)}` : 'Back'}</button>
			</div>
			{#if enabled && backWhy}<p class="why">{backWhy}</p>{/if}
			{#if myBacks.length}
				<ul class="backs">
					<li class="lead">You backed</li>
					{#each myBacks as b (b.back_id)}<li style:--c={seatColor(b.seat_id)}><b>{seatName(b.seat_id)}</b> <span class="num">{chips(b.stake)} chips</span></li>{/each}
				</ul>
			{/if}
		</div>
	</div>
	{#if !enabled}<p class="small muted">The controls work while the round is live.</p>{/if}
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
		grid-template-columns: repeat(auto-fit, minmax(19rem, 1fr));
		gap: 1rem;
	}
	.block {
		display: grid;
		align-content: start;
		gap: 0.5rem;
		padding: 0.8rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		min-width: 0;
	}
	h4 {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		margin: 0;
	}
	.state {
		margin-left: auto;
		padding: 0.05rem 0.45rem;
		border-radius: 999px;
		font-size: 0.7rem;
		font-weight: 700;
		white-space: nowrap;
	}
	.state.open {
		background: var(--good-bg);
		color: var(--good);
	}
	.state.closed {
		background: var(--surface-3);
		color: var(--text-3);
	}
	p {
		margin: 0;
	}
	textarea {
		width: 100%;
		resize: vertical;
	}
	.row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem;
	}
	.row .primary {
		margin-left: auto;
	}
	.count {
		font-size: 0.8rem;
		color: var(--text-3);
	}
	.count.over {
		color: var(--bad);
		font-weight: 700;
	}
	input[type='number'] {
		width: 5.5rem;
	}
	.seats {
		display: flex;
		flex-wrap: wrap;
		gap: 0.35rem;
	}
	.pick {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
		padding: 0.25rem 0.5rem;
		border-radius: 999px;
		border: 1px solid color-mix(in srgb, var(--c) 40%, var(--border));
		background: var(--surface);
		font-size: 0.82rem;
		max-width: 100%;
	}
	.pick.on {
		background: color-mix(in srgb, var(--c) 22%, var(--surface));
		border-color: var(--c);
	}
	.pn {
		max-width: 10rem;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.ps {
		color: var(--text-3);
		font-size: 0.74rem;
	}
	.why {
		font-size: 0.82rem;
		color: var(--warn);
	}
	.backs {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem 0.9rem;
		font-size: 0.82rem;
	}
	.backs .lead {
		border: none;
		padding: 0;
		color: var(--text-3);
	}
	.backs li {
		border-left: 3px solid var(--c);
		padding-left: 0.4rem;
	}
	.note {
		padding: 0.5rem 0.7rem;
		border-radius: var(--radius-sm);
		font-size: 0.88rem;
	}
	.note.good {
		background: var(--good-bg);
		color: var(--good);
	}
	.note.bad {
		background: var(--bad-bg);
		color: var(--bad);
	}
	.sr {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip: rect(0 0 0 0);
	}
</style>
