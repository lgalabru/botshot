<script lang="ts">
	// Across the top: the game and this stage of the bracket (semi-final A, B, the final, with who
	// came through), whether the desks are hiring or trading and how long is left, and who leads
	// and why.
	import Countdown from '../../show/Countdown.svelte';
	import type { BracketStage } from './view.ts';
	import type { DeskPublic } from './types.ts';
	import { credits, deskColor, leadFor } from './view.ts';

	let {
		pub,
		stages,
		now,
		ticking,
		rate,
		setupMs,
		tradeMs
	}: {
		pub: DeskPublic;
		stages: BracketStage[];
		now: number;
		/** False when paused or over: nothing counts down. */
		ticking: boolean;
		rate: number;
		setupMs: number;
		tradeMs: number;
	} = $props();

	const phase = $derived(pub.clock.phase);
	// At the bell the ranks are final; the document's leader can lag behind the closing sweep.
	const leaderDesk = $derived(
		phase === 'over' ? ([...pub.desks].sort((a, b) => a.rank - b.rank)[0] ?? null) : pub.leader ? (pub.desks.find((d) => d.desk === pub.leader!.desk) ?? null) : null
	);
	const leadTime = $derived(leadFor(pub.leader, now));
</script>

<header class="bar">
	<div class="brand">
		<span class="kicker">The Desk</span>
		<ol class="bracket" aria-label="The bracket">
			{#each stages as s (s.index)}
				{@const through = s.desks.filter((d) => d.through)}
				<li class={s.state}>
					<span class="sname">{s.short}</span>
					{#if s.state === 'done' && through.length}
						<span class="through" title="Through: {through.map((d) => d.name).join(', ')}">{through.map((d) => d.name).join(' · ')}</span>
					{:else if s.state === 'done' && s.desks[0]?.worth != null}
						<span class="through">{s.desks[0].name}</span>
					{:else if s.state === 'now'}
						<span class="through">on now</span>
					{:else}
						<span class="through dim">{s.index === stages.length - 1 && stages.length > 1 ? 'top two of each' : `${s.desks.filter((d) => !d.filler).length} seats`}</span>
					{/if}
				</li>
			{/each}
		</ol>
	</div>

	<div class="phase">
		<div class="steps" aria-label="Where the stage is">
			<span class={['step', { now: phase === 'setup', done: phase !== 'setup' }]}>Hiring</span>
			<span class={['step', { now: phase === 'trading', done: phase === 'over' }]}>Trading</span>
			<span class={['step', { now: phase === 'over' }]}>Bell</span>
		</div>
		<div class="ring">
			{#if phase !== 'over' && pub.clock.ends_in_ms != null}
				<Countdown ms={pub.clock.ends_in_ms} total={phase === 'setup' ? setupMs : tradeMs} label={phase === 'setup' ? 'to trading' : 'left'} running={ticking} {rate} size={58} urgentBelow={phase === 'trading' ? 15_000 : 0} />
			{:else}
				<span class="final">{phase === 'over' ? 'Over' : 'Held'}</span>
			{/if}
		</div>
	</div>

	<div class="lead" aria-live="polite">
		{#if leaderDesk && (pub.leader || phase === 'over')}
			<span class="badge" style:--c={deskColor(leaderDesk.desk)}>{leaderDesk.desk}</span>
			<div class="words">
				<div class="who"><b>{leaderDesk.name}</b> {phase === 'over' ? 'first at the bell' : 'leads'}{#if leadTime && phase !== 'over'}{' '}<span class="for num">for {leadTime}</span>{/if}</div>
				{#if phase === 'over'}<div class="why num">worth {credits(leaderDesk.worth)}</div>{:else if pub.leader}<div class="why">best agent: {pub.leader.why}</div>{/if}
			</div>
		{:else}
			<div class="words">
				<div class="who">{phase === 'setup' ? 'Desks are hiring' : 'All square'}</div>
				<div class="why">{phase === 'setup' ? 'Agents are paid from the first second of trading' : 'Nobody has pulled ahead yet'}</div>
			</div>
		{/if}
	</div>
</header>

<style>
	.bar {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) minmax(0, 27rem);
		align-items: center;
		gap: 1rem;
		padding: 0.35rem 0.8rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
	}
	.brand {
		display: flex;
		align-items: center;
		gap: 0.8rem;
		min-width: 0;
	}
	.kicker {
		font-size: 0.72rem;
		font-weight: 900;
		letter-spacing: 0.2em;
		text-transform: uppercase;
		color: var(--desk-accent);
		white-space: nowrap;
	}
	.bracket {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		gap: 0.3rem;
		min-width: 0;
	}
	.bracket li {
		display: grid;
		gap: 0.05rem;
		padding: 0.25rem 0.55rem;
		border-radius: 8px;
		border-top: 3px solid var(--stage-line);
		background: color-mix(in srgb, var(--surface-2) 70%, transparent);
		min-width: 0;
		max-width: 13rem;
	}
	.bracket li.now {
		border-top-color: var(--desk-accent);
		background: color-mix(in srgb, var(--desk-accent) 16%, var(--surface-2));
	}
	.bracket li.done {
		border-top-color: color-mix(in srgb, var(--desk-accent) 45%, var(--stage-line));
	}
	.sname {
		font-size: 0.74rem;
		font-weight: 850;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		white-space: nowrap;
	}
	.through {
		font-size: 0.66rem;
		color: var(--text-2);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.now .through {
		color: var(--desk-accent);
		font-weight: 800;
		text-transform: uppercase;
		letter-spacing: 0.08em;
	}
	.dim {
		color: var(--text-3);
	}
	.phase {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 0.8rem;
		min-width: 0;
	}
	.steps {
		display: flex;
		gap: 0.25rem;
	}
	.step {
		padding: 0.2rem 0.55rem;
		border-radius: 999px;
		font-size: 0.7rem;
		font-weight: 850;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
		border: 1px solid var(--stage-line);
	}
	.step.done {
		color: var(--text-2);
	}
	.step.now {
		color: var(--accent-ink, #000);
		background: var(--desk-accent);
		border-color: var(--desk-accent);
	}
	.ring {
		display: grid;
		place-items: center;
		min-width: 4rem;
	}
	.final {
		font-size: 0.8rem;
		font-weight: 900;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.lead {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		min-width: 0;
		justify-self: end;
	}
	.badge {
		display: grid;
		place-items: center;
		flex: none;
		width: 2.3rem;
		height: 2.3rem;
		border-radius: 10px;
		font-family: var(--display);
		font-size: 1.35rem;
		font-weight: 900;
		color: #0b0e13;
		background: var(--c);
		box-shadow: 0 0 0 2px color-mix(in srgb, var(--gold) 70%, transparent);
	}
	.words {
		min-width: 0;
		line-height: 1.2;
	}
	.who {
		font-size: 0.95rem;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.who b {
		font-weight: 850;
	}
	.for {
		color: var(--gold);
		font-weight: 800;
	}
	.why {
		font-size: 0.74rem;
		color: var(--text-2);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	@container desk (max-width: 1100px) {
		.bar {
			grid-template-columns: minmax(0, 1fr) auto;
		}
		.lead {
			grid-column: 1 / -1;
			justify-self: start;
			max-width: 100%;
			min-width: 0;
		}
	}
	@container desk (max-width: 640px) {
		.bracket li:not(.now) {
			display: none;
		}
		.steps {
			display: none;
		}
		.who {
			white-space: normal;
		}
	}
</style>
