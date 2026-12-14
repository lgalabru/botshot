<script lang="ts">
	// The agents as a race: stacks as bars, ranked, who is in and who is out. While betting is open
	// each shows only whether it has staked; from the close its stake per answer, its reason and
	// its line; at the payout what it won or lost.
	import { flip } from 'svelte/animate';
	import { prefersReducedMotion } from 'svelte/motion';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import TickNumber from '../../show/TickNumber.svelte';
	import type { Answer, LcPublic, Phase } from './types.ts';
	import { ANSWER_COLORS, ANSWERS, ANSWER_WORDS, chips, signedChips, type AgentRow } from './view.ts';

	let {
		agents,
		phase,
		hand,
		mySeatId = null,
		counts
	}: {
		agents: AgentRow[];
		phase: Phase;
		hand: number;
		mySeatId?: string | null;
		counts: LcPublic['counts'];
	} = $props();

	const shown = $derived(phase === 'closed' || phase === 'playback' || phase === 'payout' || phase === 'break');
	const paid = $derived(phase === 'payout' || phase === 'break');
	const duration = $derived(prefersReducedMotion.current ? 0 : 500);
</script>

<section class="agents" aria-label="The agents">
	<header>
		<h3>Agents</h3>
		<span class="sub num">{counts.agents_in} of {counts.agents_total} in · bar = stack</span>
	</header>
	<ol class="list">
		{#each agents as a (a.seat_id)}
			{@const out = a.status === 'out'}
			<li class={['agent', { out, me: a.seat_id === mySeatId }]} style:--c={seatColor(a.seat_id)} animate:flip={{ duration }}>
				<div class="line">
					<span class="rank num">{a.rank}</span>
					<SeatAvatar seatId={a.seat_id} name={a.name} size={20} {out} />
					<span class="name">{a.name}</span>
					{#if paid && a.last_net != null && a.last_net !== 0 && !out}
						<span class={['net', 'num', a.last_net > 0 ? 'good' : 'bad']}>{signedChips(a.last_net)}</span>
					{/if}
					<span class="stack num">{#if out}out{:else}<TickNumber value={a.stack} format={chips} />{/if}</span>
				</div>
				{#if !out}
					<div class="race" aria-hidden="true"><i style:width="{Math.max(1.5, a.share * 100)}%"></i></div>
				{/if}
				<div class="call">
					{#if out}
						<span class="muted">Out in hand {a.busted_hand ?? '—'} · {a.stats.right} right</span>
					{:else if shown && a.dead}
						<span class="dead">No stake this hand: the blind went in as dead money</span>
					{:else if shown && a.stakes}
						<span class="why">
							{#each ANSWERS.filter((x) => (a.stakes?.[x] ?? 0) > 0) as x (x)}
								<span class="pill num" style:--k={ANSWER_COLORS[x]}>{chips(a.stakes[x])} {ANSWER_WORDS[x].short.toLowerCase()}</span>
							{/each}
							{#if a.say}<q>{a.say}</q>{/if}
							{#if a.reason}<span class="reason">{a.reason}</span>{/if}
						</span>
					{:else if phase === 'betting'}
						<span class={['state', { done: a.staked }]}>{a.staked ? 'Staked · sealed until the close' : 'Reading the launch…'}</span>
					{:else if hand > 0}
						<span class="muted">{a.stats.right} right · {a.stats.wrong} wrong{a.stats.dead ? ` · ${a.stats.dead} missed` : ''}</span>
					{:else}
						<span class="muted entry">{a.entry}</span>
					{/if}
				</div>
			</li>
		{/each}
	</ol>
</section>

<style>
	.agents {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.4rem;
		padding: 0.6rem 0.65rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-height: 0;
		min-width: 0;
		overflow: hidden;
	}
	header {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 0.5rem;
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
		font-size: 0.7rem;
		color: var(--text-3);
	}
	.list {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 0.35rem;
		min-height: 0;
	}
	.agent {
		display: grid;
		gap: 0.18rem;
		padding: 0.26rem 0.5rem 0.3rem;
		border-radius: 9px;
		background: color-mix(in srgb, var(--c) 7%, var(--stage-panel));
		border: 1px solid color-mix(in srgb, var(--c) 22%, transparent);
		min-width: 0;
		flex: 0 1 auto;
	}
	.agent.me {
		box-shadow: 0 0 0 2px var(--c);
	}
	.agent.out {
		opacity: 0.5;
		background: transparent;
		flex: 0 0 auto;
		padding-block: 0.25rem;
	}
	.line {
		display: flex;
		align-items: center;
		gap: 0.45rem;
		min-width: 0;
	}
	.rank {
		width: 1.1rem;
		font-weight: 850;
		font-size: 0.85rem;
		color: var(--text-3);
		text-align: right;
		flex: none;
	}
	.name {
		font-weight: 800;
		font-size: 0.92rem;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
		flex: 1 1 auto;
	}
	.net {
		font-size: 0.85rem;
		font-weight: 850;
		white-space: nowrap;
	}
	.good {
		color: var(--up);
	}
	.bad {
		color: var(--down);
	}
	.stack {
		font-family: var(--display);
		font-size: 1.15rem;
		line-height: 1.15;
		font-weight: 900;
		white-space: nowrap;
		min-width: 3.6rem;
		text-align: right;
	}
	.out .stack {
		font-size: 0.8rem;
		text-transform: uppercase;
		letter-spacing: 0.1em;
		color: var(--down);
	}
	.race {
		height: 6px;
		border-radius: 3px;
		background: color-mix(in srgb, var(--text) 8%, transparent);
		overflow: hidden;
		margin-left: 1.55rem;
	}
	.race i {
		display: block;
		height: 100%;
		background: var(--c);
		border-radius: 3px;
		transition: width 0.8s cubic-bezier(0.2, 0.8, 0.2, 1);
	}
	.call {
		display: grid;
		gap: 0.15rem;
		margin-left: 1.55rem;
		font-size: 0.76rem;
		min-width: 0;
	}
	.pill {
		margin-right: 0.3rem;
		line-height: 1.1;
		font-size: 0.68rem;
		font-weight: 850;
		padding: 0 0.4rem;
		border-radius: 999px;
		color: var(--k);
		background: color-mix(in srgb, var(--k) 16%, transparent);
		border: 1px solid color-mix(in srgb, var(--k) 45%, transparent);
		white-space: nowrap;
	}
	.why {
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
		line-height: 1.22;
		color: var(--text-2);
	}
	q {
		font-weight: 700;
		color: var(--text);
		margin-right: 0.3rem;
	}
	.reason {
		font-style: italic;
	}
	.state {
		color: var(--text-3);
	}
	.state.done {
		color: #f0b44c;
		font-weight: 750;
	}
	.dead {
		color: var(--warn);
	}
	.muted {
		color: var(--text-3);
	}
	.entry {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	@media (prefers-reduced-motion: reduce) {
		.race i {
			transition: none;
		}
	}
	@container lc (max-width: 1360px) {
		.list {
			display: grid;
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}
	@container lc (max-width: 760px) {
		.list {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
