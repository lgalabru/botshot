<script lang="ts">
	// Across the top: which call of the match, the company and its seal, where the call is
	// (briefing, questions, closing, reveal) with the phase's countdown, and the token's price
	// against the open.
	import Countdown from '../../show/Countdown.svelte';
	import TickNumber from '../../show/TickNumber.svelte';
	import type { EcPublic, EcSettings } from './types.ts';
	import { change, credits, pct, phaseSpan, price, sealText, steps } from './view.ts';

	let {
		pub,
		settings,
		ticking,
		rate,
		ended,
		shownPrice
	}: {
		pub: EcPublic;
		settings: EcSettings;
		/** False when paused or over: nothing counts down. */
		ticking: boolean;
		rate: number;
		/** The call is over: every step done, no countdown. */
		ended: boolean;
		/** The price to show: the last trade while the truth card turns, the mid otherwise. */
		shownPrice: number;
	} = $props();

	const phase = $derived(pub.clock.phase);
	const list = $derived(steps(phase, ended));
	const move = $derived(change(pub.call.open, shownPrice));
	const detail = (id: string): string => {
		if (id === 'briefing') return 'profile and public facts';
		if (id === 'call') return pub.slot ? `slot ${pub.slot.no} of ${pub.slot.of}` : phase === 'call' ? 'questions' : `${pub.answers.length} answers`;
		if (id === 'closing') return 'trading, no new slots';
		return pub.truth && phase === 'reveal' ? 'truth opened' : 'the truth opens';
	};
</script>

<header class="bar">
	<div class="callno">
		<span class="label">Call</span>
		<span class="n num">{pub.call.no}<small>/{pub.call.of}</small></span>
		<span class="dots" aria-hidden="true">
			{#each Array.from({ length: pub.call.of }, (_, i) => i + 1) as c (c)}
				<i class={{ done: c < pub.call.no || (c === pub.call.no && ended), now: c === pub.call.no && !ended }}></i>
			{/each}
		</span>
	</div>

	<div class="co">
		<div class="line1">
			<span class="tk">{pub.call.ticker}</span>
			<span class="name" title={pub.call.company}>{pub.call.company}</span>
		</div>
		<div class="line2">
			<span class="sector">{pub.call.sector}</span>
			<span class="seal" title="The situation was sealed under this digest before the call began; it is opened at the reveal.">
				<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><rect x="5" y="10" width="14" height="10" rx="2" /><path d="M8 10V7a4 4 0 0 1 8 0v3" /></svg>
				sealed <span class="mono">{sealText(pub.call.commit)}</span>
			</span>
		</div>
	</div>

	<ol class="steps" aria-label="Where the call is">
		{#each list as s (s.id)}
			<li class={s.state}>
				<span class="word">{s.label}</span>
				<span class="detail">{s.state === 'next' && s.id !== 'reveal' ? ' ' : detail(s.id)}</span>
			</li>
		{/each}
	</ol>

	<div class="ring">
		{#if !ended && pub.clock.ends_in_ms != null}
			<Countdown ms={pub.clock.ends_in_ms} total={phaseSpan(phase, settings)} label="left" running={ticking} {rate} size={60} urgentBelow={phase === 'closing' ? 10_000 : 0} />
		{:else}
			<div class="ring-word">Call over</div>
		{/if}
	</div>

	<div class={['px', move > 0.0005 ? 'up' : move < -0.0005 ? 'down' : 'flat', { halted: pub.market.halted }]}>
		<span class="label">{pub.call.ticker} {pub.market.halted ? (phase === 'briefing' ? '· opens at' : '· halted') : '· mid'}</span>
		<span class="v num"><TickNumber value={shownPrice} format={price} duration={500} /></span>
		<span class="chg num">{pct(move)} <span class="muted">vs open {price(pub.call.open)}</span></span>
	</div>

	<div class="right">
		<div class="kv">
			<span class="label">Pot</span>
			<span class="v num">{credits(pub.pot)}</span>
		</div>
		<div class="kv">
			<span class="label">Volume</span>
			<span class="v num">{credits(pub.market.volume)}</span>
		</div>
	</div>
</header>

<style>
	.bar {
		display: grid;
		grid-template-columns: auto minmax(13rem, 22rem) minmax(0, 1fr) auto auto auto;
		align-items: center;
		gap: 1.1rem;
		padding: 0.45rem 1rem;
		border-radius: var(--radius);
		background:
			linear-gradient(90deg, color-mix(in srgb, var(--accent-game, #c95fb3) 20%, transparent), transparent 45%),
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
	.callno .n {
		display: block;
		font-family: var(--display);
		font-size: 2.1rem;
		font-weight: 900;
		line-height: 1;
	}
	.callno small {
		font-size: 1rem;
		color: var(--text-3);
	}
	.dots {
		display: flex;
		gap: 3px;
		margin-top: 4px;
	}
	.dots i {
		width: 10px;
		height: 4px;
		border-radius: 2px;
		background: color-mix(in srgb, var(--text) 16%, transparent);
	}
	.dots i.done {
		background: color-mix(in srgb, var(--accent-game, #c95fb3) 60%, transparent);
	}
	.dots i.now {
		background: var(--accent-game, #c95fb3);
		box-shadow: 0 0 6px var(--accent-game, #c95fb3);
	}
	.co {
		min-width: 0;
		display: grid;
		gap: 0.2rem;
	}
	.line1 {
		display: flex;
		align-items: baseline;
		gap: 0.5rem;
		min-width: 0;
	}
	.tk {
		flex: none;
		font-family: var(--mono);
		font-weight: 800;
		font-size: 0.85rem;
		padding: 0.05rem 0.4rem;
		border-radius: 4px;
		background: var(--accent-game, #c95fb3);
		color: #1a0716;
	}
	.name {
		font-family: var(--display);
		font-size: 1.35rem;
		font-weight: 850;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.line2 {
		display: flex;
		gap: 0.8rem;
		font-size: 0.76rem;
		color: var(--text-2);
		white-space: nowrap;
		min-width: 0;
	}
	.sector {
		text-transform: capitalize;
	}
	.seal {
		display: inline-flex;
		align-items: center;
		gap: 0.25rem;
		color: var(--text-3);
	}
	.mono {
		font-family: var(--mono);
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
		display: grid;
		gap: 0.25rem;
		padding: 0.4rem 0.55rem 0.35rem;
		border-radius: 8px;
		border-top: 4px solid color-mix(in srgb, var(--text) 14%, transparent);
		background: color-mix(in srgb, var(--text) 4%, transparent);
		color: var(--text-3);
		transition:
			background 0.3s,
			color 0.3s;
	}
	.steps li.done {
		border-top-color: color-mix(in srgb, var(--accent-game, #c95fb3) 55%, transparent);
		color: var(--text-2);
	}
	.steps li.now {
		border-top-color: var(--accent-game, #c95fb3);
		background: color-mix(in srgb, var(--accent-game, #c95fb3) 16%, transparent);
		color: var(--text);
	}
	.word {
		font-size: 0.82rem;
		font-weight: 800;
		letter-spacing: 0.05em;
		text-transform: uppercase;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.detail {
		font-size: 0.7rem;
		opacity: 0.9;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		min-height: 0.9rem;
	}
	.ring {
		width: 60px;
		height: 60px;
		display: grid;
		place-items: center;
	}
	.ring-word {
		font-size: 0.7rem;
		font-weight: 850;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		text-align: center;
		color: var(--text-2);
	}
	.px {
		display: grid;
		gap: 0.1rem;
		min-width: 9.5rem;
		padding: 0.3rem 0.75rem;
		border-radius: 10px;
		background: color-mix(in srgb, var(--text) 5%, transparent);
		border: 1px solid var(--stage-line);
		transition: border-color 0.4s;
	}
	.px .v {
		font-family: var(--display);
		font-size: 1.85rem;
		font-weight: 900;
		line-height: 1;
	}
	.px.up {
		border-color: color-mix(in srgb, var(--up) 45%, transparent);
	}
	.px.down {
		border-color: color-mix(in srgb, var(--down) 45%, transparent);
	}
	.px.up .chg {
		color: var(--up);
	}
	.px.down .chg {
		color: var(--down);
	}
	.chg {
		font-size: 0.78rem;
		font-weight: 750;
		white-space: nowrap;
	}
	.chg .muted {
		color: var(--text-3);
		font-weight: 600;
	}
	.right {
		display: flex;
		gap: 1rem;
	}
	.kv .v {
		display: block;
		font-family: var(--display);
		font-size: 1.35rem;
		font-weight: 850;
		line-height: 1.1;
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	/* Laptop width: only the current step keeps its line of detail, so every name fits. */
	@container ec (max-width: 1400px) {
		.steps li {
			padding: 0.4rem 0.4rem 0.35rem;
		}
		.steps li {
			flex: 0 0 auto;
		}
		.steps li.now {
			flex: 1 1 auto;
		}
		.steps li:not(.now) .detail {
			display: none;
		}
		.word {
			font-size: 0.72rem;
			letter-spacing: 0;
		}
	}
	@container ec (max-width: 1100px) {
		.bar {
			grid-template-columns: auto minmax(0, 1fr) auto auto;
			row-gap: 0.5rem;
		}
		.steps {
			grid-column: 1 / -1;
			order: 5;
		}
		.right {
			display: none;
		}
	}
	@container ec (max-width: 620px) {
		.bar {
			grid-template-columns: auto minmax(0, 1fr) auto;
			padding: 0.45rem 0.6rem;
			gap: 0.6rem;
		}
		.px {
			grid-column: 1 / -1;
			order: 4;
		}
		.steps li {
			padding: 0.3rem 0.35rem;
		}
		.detail {
			display: none;
		}
	}
</style>
