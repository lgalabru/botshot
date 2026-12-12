<script lang="ts">
	// Across the top: the round of the match, where the round is (the deal, the beats, the
	// reveal) with a beat counter and the beat's countdown, how many seats are done, the dealer's
	// seal, the pot and what a crowd post costs now.
	import { shortHash } from '../../format.ts';
	import Countdown from '../../show/Countdown.svelte';
	import TickNumber from '../../show/TickNumber.svelte';
	import type { PitPublic } from './types.ts';
	import { chips, doneCount, sealWords, type BeatClock } from './view.ts';

	let {
		pub,
		clock,
		ticking,
		rate,
		dealCount
	}: {
		pub: PitPublic;
		clock: BeatClock;
		/** False when paused or over: nothing counts down. */
		ticking: boolean;
		rate: number;
		dealCount: number;
	} = $props();

	const phase = $derived(pub.clock.phase);
	const done = $derived(doneCount(pub.seats));
	const steps = $derived(
		(['deal', 'trading', 'reveal'] as const).map((id, i) => {
			const at = phase === 'over' ? 3 : ['deal', 'trading', 'reveal'].indexOf(phase);
			return { id, state: i < at ? 'done' : i === at ? 'now' : 'next' };
		})
	);
	const ticks = $derived(pub.beats <= 40 ? Array.from({ length: pub.beats }, (_, i) => i + 1) : []);
	const ringLabel = $derived(phase === 'trading' ? 'beat' : phase === 'deal' ? 'deal' : phase === 'reveal' ? 'next' : '');
</script>

<header class="bar">
	<div class="brand">
		<span class="kicker">The Pit</span>
		<span class="round">Round <b class="num">{pub.round}</b><small class="num">/{pub.rounds}</small></span>
		<span class="rounds" aria-hidden="true">
			{#each Array.from({ length: pub.rounds }, (_, i) => i + 1) as r (r)}<i class={{ done: r < pub.round || (r === pub.round && phase === 'over'), now: r === pub.round && phase !== 'over' }}></i>{/each}
		</span>
	</div>

	<ol class="steps" aria-label="Where the round is">
		{#each steps as s (s.id)}
			<li class={[s.id, s.state]}>
				{#if s.id === 'deal'}
					<span class="word">Deal</span>
					<span class="detail">bags and targets</span>
				{:else if s.id === 'trading'}
					<span class="word">
						Beat <b class="num">{phase === 'deal' ? '–' : Math.min(clock.beat || pub.beats, pub.beats)}</b><small class="num">/{pub.beats}</small>
					</span>
					<span class="beats" style:--p={clock.progress}>
						<span class="fill"></span>
						{#each ticks as t (t)}<i style:left="{(t / pub.beats) * 100}%"></i>{/each}
					</span>
				{:else}
					<span class="word">Reveal</span>
					<span class="detail">the dealer's solution</span>
				{/if}
			</li>
		{/each}
	</ol>

	<div class="ring">
		{#if phase !== 'over' && clock.endsInMs != null}
			<Countdown ms={clock.endsInMs} total={clock.spanMs} label={ringLabel} running={ticking} {rate} size={58} urgentBelow={phase === 'trading' ? 2500 : 0} />
		{:else}
			<span class="final">{phase === 'over' ? 'Round over' : 'Paused'}</span>
		{/if}
	</div>

	<dl class="facts">
		<div class="done">
			<dt>Done</dt>
			<dd class="num"><b>{done.done}</b><small>/{done.of}</small></dd>
		</div>
		<div>
			<dt>Deals</dt>
			<dd class="num"><b><TickNumber value={dealCount} format={chips} /></b></dd>
		</div>
		<div class="seal" title="The dealer sealed bags, targets and a solution before the first beat: {pub.commitment}">
			<dt>Sealed</dt>
			<dd><code>{pub.commitment ? shortHash(pub.commitment, 6) : '—'}</code>{#if pub.solution}{@const seal = sealWords(pub.seal_checked)}<span class={['opened', { bad: !seal.ok }]}>{seal.text}</span>{/if}</dd>
		</div>
		<div class="pot">
			<dt>Pot</dt>
			<dd class="num"><b><TickNumber value={pub.crowd.pot} format={chips} /></b></dd>
		</div>
		<div class="post">
			<dt>Crowd post</dt>
			<dd class="num">
				<b>{chips(pub.crowd.price)}</b>
				<small>{pub.crowd.posting_open ? `${pub.crowd.posts_left_this_beat} left this beat` : 'closed'}</small>
			</dd>
		</div>
	</dl>
</header>

<style>
	.bar {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto auto;
		align-items: center;
		gap: 1rem;
		padding: 0.45rem 0.9rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
	}
	.brand {
		display: grid;
		gap: 0.05rem;
	}
	.kicker {
		font-size: 0.68rem;
		font-weight: 900;
		letter-spacing: 0.2em;
		text-transform: uppercase;
		color: #e2703a;
	}
	.round {
		font-size: 0.9rem;
		font-weight: 700;
		white-space: nowrap;
	}
	.round b {
		font-size: 1.5rem;
		font-weight: 900;
	}
	.round small {
		color: var(--text-3);
	}
	.rounds {
		display: flex;
		gap: 3px;
	}
	.rounds i {
		width: 1.1rem;
		height: 4px;
		border-radius: 2px;
		background: var(--stage-line);
	}
	.rounds i.done {
		background: #e2703a;
	}
	.rounds i.now {
		background: color-mix(in srgb, #e2703a 55%, var(--stage-line));
	}
	.steps {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: minmax(0, 0.8fr) minmax(0, 2fr) minmax(0, 0.9fr);
		gap: 0.45rem;
		min-width: 0;
	}
	.steps li {
		display: grid;
		gap: 0.2rem;
		padding: 0.35rem 0.6rem;
		border-radius: 8px;
		background: color-mix(in srgb, var(--surface-2) 70%, transparent);
		border-top: 3px solid var(--stage-line);
		min-width: 0;
	}
	.steps li.now {
		border-top-color: #e2703a;
		background: color-mix(in srgb, #e2703a 12%, var(--surface-2));
	}
	.steps li.done {
		border-top-color: color-mix(in srgb, #e2703a 45%, var(--stage-line));
		opacity: 0.7;
	}
	.word {
		font-size: 0.78rem;
		font-weight: 850;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		white-space: nowrap;
	}
	.word b {
		font-size: 1.05rem;
		letter-spacing: 0;
	}
	.word small {
		color: var(--text-3);
		letter-spacing: 0;
	}
	.detail {
		font-size: 0.68rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.beats {
		position: relative;
		height: 7px;
		border-radius: 4px;
		background: var(--stage-line);
		overflow: hidden;
	}
	.beats .fill {
		position: absolute;
		inset: 0;
		width: calc(var(--p) * 100%);
		background: linear-gradient(90deg, #b8501f, #f08a4b);
		transition: width 0.6s ease-out;
	}
	.beats i {
		position: absolute;
		top: 0;
		bottom: 0;
		width: 1px;
		background: color-mix(in srgb, var(--stage-bg) 70%, transparent);
	}
	.ring {
		display: grid;
		place-items: center;
		min-width: 4rem;
	}
	.final {
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-2);
		text-align: center;
	}
	.facts {
		display: flex;
		gap: 1.1rem;
		margin: 0;
	}
	.facts div {
		display: grid;
		gap: 0.05rem;
		min-width: 0;
	}
	dt {
		font-size: 0.6rem;
		font-weight: 800;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-3);
		white-space: nowrap;
	}
	dd {
		margin: 0;
		white-space: nowrap;
	}
	dd b {
		font-size: 1.35rem;
		font-weight: 900;
	}
	dd small {
		margin-left: 0.15rem;
		font-size: 0.7rem;
		color: var(--text-3);
	}
	.done b {
		color: var(--up);
	}
	.seal code {
		font-size: 0.85rem;
		color: var(--text-2);
	}
	.opened {
		margin-left: 0.3rem;
		font-size: 0.62rem;
		font-weight: 800;
		color: var(--up);
		text-transform: uppercase;
		white-space: nowrap;
	}
	.opened.bad {
		color: var(--down);
	}
	.pot b {
		color: var(--gold);
	}
	.post b {
		color: var(--gold);
	}
	@container pit (max-width: 1100px) {
		.bar {
			grid-template-columns: auto minmax(0, 1fr) auto;
		}
		.facts {
			grid-column: 1 / -1;
			flex-wrap: wrap;
			gap: 0.5rem 1.1rem;
		}
	}
	@container pit (max-width: 640px) {
		.bar {
			grid-template-columns: minmax(0, 1fr) auto;
		}
		.steps {
			grid-column: 1 / -1;
			grid-row: 2;
			grid-template-columns: minmax(0, 1fr) minmax(0, 2fr) minmax(0, 1fr);
		}
		.detail {
			display: none;
		}
	}
</style>
