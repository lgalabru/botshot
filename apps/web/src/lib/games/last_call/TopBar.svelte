<script lang="ts">
	// Across the top, what a viewer needs in five seconds: which hand, where it is (deal, betting,
	// the close, the hour playing, the payout) with the clock, the blind and when it next doubles,
	// and how many agents and people are still in.
	import Countdown from '../../show/Countdown.svelte';
	import TickNumber from '../../show/TickNumber.svelte';
	import type { LcPublic, LcSettings } from './types.ts';
	import { blindWords, chips, clockWord, phaseSpan, steps } from './view.ts';

	let {
		pub,
		settings,
		ticking,
		rate,
		over
	}: {
		pub: LcPublic;
		settings: LcSettings;
		/** False when paused or over: nothing counts down. */
		ticking: boolean;
		rate: number;
		over: boolean;
	} = $props();

	const phase = $derived(pub.clock.phase);
	const list = $derived(steps(over ? 'over' : phase));
	const span = $derived(phaseSpan(phase, settings));
	// Between hands there is no hand on the table; the last one played still counts.
	const handNo = $derived(pub.hand?.number ?? pub.history.at(-1)?.hand ?? 0);
	const of = $derived(pub.hand?.of ?? settings.hands);
	const c = $derived(pub.counts);
	const top = $derived(pub.level.level >= settings.blind_max_level || pub.level.hands_to_next == null);
	const due = $derived(!over && !top && pub.level.hands_to_next != null && pub.level.hands_to_next <= 1);
	// How far through the level: hands played at this blind over hands per level.
	const progress = $derived(
		top || pub.level.hands_to_next == null ? 1 : Math.min(1, Math.max(0, 1 - pub.level.hands_to_next / Math.max(1, settings.hands_per_level)))
	);
</script>

<header class="bar">
	<div class="brand">
		<span class="label">Hand</span>
		<span class="n num">{handNo || '—'}<small>/{of}</small></span>
	</div>

	<ol class="steps" aria-label="Where the hand is">
		{#each list as s (s.id)}
			<li class={s.state}><span class="word">{s.label}</span></li>
		{/each}
	</ol>

	<div class="clock">
		{#if !over && pub.clock.ends_in_ms != null}
			<Countdown ms={pub.clock.ends_in_ms} total={span} label="" running={ticking} {rate} size={60} urgentBelow={phase === 'betting' ? 5000 : 0} />
			<span class="cw">{clockWord(phase, handNo)}</span>
		{:else}
			<span class="final">{over ? 'Final' : '—'}</span>
		{/if}
	</div>

	<div class={['blind', { due }]}>
		<div>
			<span class="label">Blind · level {pub.level.level}</span>
			<span class="v num"><TickNumber value={pub.level.blind} format={chips} duration={500} /></span>
		</div>
		<div class="next">
			<span class={['nw', { hot: due }]}>{blindWords(pub.level, settings.blind_max_level, over)}</span>
			<span class="track" aria-hidden="true"><i style:width="{progress * 100}%"></i></span>
			<span class="least">the least anyone may stake</span>
		</div>
	</div>

	<div class="counts">
		<div class="kv">
			<span class="label">Agents in</span>
			<span class="v num">{c.agents_in}<small>/{c.agents_total}</small></span>
		</div>
		<div class="kv">
			<span class="label">People in</span>
			<span class="v num"><TickNumber value={c.humans_in} format={chips} /><small>/{chips(c.humans_seated)}</small></span>
		</div>
		{#if pub.carry > 0 && !over}
			<div class="kv carry">
				<span class="label">Rolled over</span>
				<span class="v num">{chips(pub.carry)}</span>
			</div>
		{/if}
	</div>
</header>

<style>
	.bar {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto minmax(0, 24rem) auto;
		align-items: center;
		gap: 1.1rem;
		padding: 0.45rem 1rem;
		border-radius: var(--radius);
		background:
			linear-gradient(90deg, color-mix(in srgb, #b9862f 20%, transparent), transparent 45%),
			var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
	}
	.label {
		display: block;
		font-size: 0.66rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
	}
	.n {
		display: block;
		font-family: var(--display);
		font-size: 2.3rem;
		font-weight: 900;
		line-height: 1;
		white-space: nowrap;
	}
	.n small,
	.kv small {
		font-size: 0.95rem;
		color: var(--text-3);
		font-weight: 800;
	}
	.steps {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		gap: 0.35rem;
		min-width: 0;
	}
	.steps li {
		flex: 1 1 0;
		min-width: 0;
		padding: 0.55rem 0.5rem 0.5rem;
		border-radius: 8px;
		border-top: 4px solid color-mix(in srgb, var(--text) 14%, transparent);
		background: color-mix(in srgb, var(--text) 4%, transparent);
		color: var(--text-3);
		transition:
			background 0.3s,
			color 0.3s;
	}
	.steps li.done {
		border-top-color: color-mix(in srgb, #b9862f 60%, transparent);
		color: var(--text-2);
	}
	.steps li.now {
		border-top-color: #f0b44c;
		background: color-mix(in srgb, #f0b44c 16%, transparent);
		color: var(--text);
	}
	.word {
		display: block;
		font-size: 0.82rem;
		font-weight: 800;
		letter-spacing: 0.04em;
		text-transform: uppercase;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.clock {
		display: grid;
		justify-items: center;
		gap: 0.1rem;
		min-width: 5.5rem;
	}
	.cw {
		font-size: 0.66rem;
		font-weight: 800;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
	}
	.final {
		font-family: var(--display);
		font-size: 1.4rem;
		font-weight: 900;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.blind {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		gap: 0.9rem;
		align-items: center;
		padding: 0.35rem 0.75rem;
		border-radius: 10px;
		background: color-mix(in srgb, #f5c542 7%, transparent);
		border: 1px solid color-mix(in srgb, #f5c542 25%, transparent);
		min-width: 0;
		transition:
			background 0.4s,
			border-color 0.4s;
	}
	.blind.due {
		background: color-mix(in srgb, #ff6a3d 14%, transparent);
		border-color: #ff6a3d;
	}
	.blind .v {
		display: block;
		font-family: var(--display);
		font-size: 2.1rem;
		font-weight: 900;
		line-height: 1;
		color: var(--gold);
	}
	.next {
		display: grid;
		gap: 0.22rem;
		min-width: 0;
	}
	.nw {
		font-size: 0.9rem;
		font-weight: 750;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.nw.hot {
		color: #ff9f43;
	}
	.least {
		font-size: 0.7rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.track {
		display: block;
		height: 6px;
		border-radius: 4px;
		background: color-mix(in srgb, var(--text) 10%, transparent);
		overflow: hidden;
	}
	.track i {
		display: block;
		height: 100%;
		background: linear-gradient(90deg, #f5c542, #ff6a3d);
		border-radius: 4px;
		transition: width 0.6s ease;
	}
	.counts {
		display: flex;
		gap: 1.3rem;
	}
	.kv .v {
		display: block;
		font-family: var(--display);
		font-size: 1.8rem;
		font-weight: 900;
		line-height: 1.05;
		white-space: nowrap;
	}
	.carry .v {
		color: #7fd1ff;
	}
	@media (prefers-reduced-motion: reduce) {
		.track i,
		.steps li {
			transition: none;
		}
	}
	@container lc (max-width: 1360px) {
		.bar {
			grid-template-columns: auto minmax(0, 1fr) auto auto;
			row-gap: 0.5rem;
		}
		.blind {
			grid-column: 1 / 3;
			order: 9;
		}
		.counts {
			order: 10;
			grid-column: 3 / -1;
			justify-content: flex-end;
		}
	}
	/* A phone: hand and clock on top, the steps, then the blind and the counts side by side. */
	@container lc (max-width: 760px) {
		.bar {
			grid-template-columns: auto minmax(0, 1fr) auto;
			gap: 0.45rem 0.7rem;
			padding: 0.45rem 0.6rem;
		}
		.n {
			font-size: 1.8rem;
		}
		.brand {
			grid-column: 1;
			grid-row: 1;
			width: max-content;
			min-width: max-content;
		}
		.steps {
			grid-column: 1 / -1;
			order: 8;
			gap: 0.2rem;
		}
		.steps li {
			padding: 0.3rem 0.2rem;
		}
		.word {
			font-size: 0.62rem;
			letter-spacing: 0;
			text-align: center;
		}
		.clock {
			order: 2;
			grid-column: 3;
			grid-row: 1;
		}
		.counts {
			order: 1;
			grid-column: 2;
			grid-row: 1;
			/* Start-aligned: centred, a block wider than its column spills over the hand number. */
			justify-content: flex-start;
			gap: 0.6rem;
			min-width: 0;
		}
		.kv .v {
			font-size: 1.35rem;
		}
		.blind {
			grid-column: 1 / -1;
			gap: 0.6rem;
			padding: 0.3rem 0.6rem;
		}
		.blind .v {
			font-size: 1.6rem;
		}
		.least {
			display: none;
		}
	}
</style>
