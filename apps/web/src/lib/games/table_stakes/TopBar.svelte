<script lang="ts">
	// Across the top: the hand and where it is (deal, forced quotes, the trading rounds, settle)
	// with the phase's countdown; the blind and its clock to the next level, with the floor it
	// sets and a flash when the crowd pulls it closer; the bell and how many seats are still in.
	import Countdown from '../../show/Countdown.svelte';
	import { countdownText } from '../../show/format.ts';
	import TickNumber from '../../show/TickNumber.svelte';
	import type { TsPublic, TsSettings } from './types.ts';
	import { chips, phaseSpan, steps, type BlindClock } from './view.ts';

	let {
		pub,
		settings,
		blind,
		ticking,
		rate
	}: {
		pub: TsPublic;
		settings: TsSettings;
		blind: BlindClock;
		/** False when paused or over: nothing counts down. */
		ticking: boolean;
		rate: number;
	} = $props();

	const phase = $derived(pub.clock.phase);
	const over = $derived(phase === 'over');
	const list = $derived(steps(phase));
	const span = $derived(phaseSpan(phase, settings));
	const inSeats = $derived(pub.seats.filter((s) => s.status !== 'out').length);
	const round = $derived(pub.round ?? (phase === 'trading' ? 1 : 0));
	const bell = $derived(pub.clock.stage_ends_in_ms);
	const blinds = $derived(
		pub.seats
			.filter((s) => s.blind != null && s.status === 'in')
			.sort((a, b) => (a.blind ?? '').localeCompare(b.blind ?? ''))
			.map((s) => s.name)
	);
	const dealt = $derived(pub.seats.filter((s) => s.number != null).length);
	const detail = (id: string): string => {
		if (over || phase === 'break') return id === 'settle' && pub.settlement ? `hand ${pub.settlement.hand} at ${pub.settlement.sum}` : '';
		if (id === 'deal') return dealt ? `${dealt} cards, 1 to 13` : '';
		if (id === 'quotes') return blinds.length ? blinds.join(' · ') : 'no blind can post';
		// Never the sum itself here: the centre counts it up card by card.
		if (id === 'settle') return 'cards open, chips move';
		return '';
	};
	const phaseWord = $derived(
		over ? 'Final' : phase === 'break' ? 'Next hand' : phase === 'quotes' ? 'Quotes' : phase === 'trading' ? `Round ${round}` : phase === 'settle' ? 'Settle' : 'Deal'
	);
</script>

<header class="bar">
	<div class="hand">
		<span class="label">Hand</span>
		<span class="n num">{pub.hand || '—'}</span>
	</div>

	<ol class="steps" aria-label="Where the hand is">
		{#each list as s (s.id)}
			<li class={s.state}>
				<span class="word">{s.label}{#if s.id === 'trading' && s.state === 'now'}<small class="num"> {round}/{pub.rounds}</small>{/if}</span>
				{#if s.id !== 'trading'}<span class="detail" title={detail(s.id)}>{detail(s.id) || ' '}</span>{/if}
				{#if s.id === 'trading'}
					<span class="rounds" aria-label="Round {round} of {pub.rounds}">
						{#each Array.from({ length: pub.rounds }, (_, i) => i + 1) as r (r)}
							<i class={{ done: s.state === 'done' || (s.state === 'now' && r < round), now: s.state === 'now' && r === round }}></i>
						{/each}
					</span>
				{/if}
			</li>
		{/each}
	</ol>

	<div class="ring">
		{#if !over && pub.clock.ends_in_ms != null}
			<Countdown ms={pub.clock.ends_in_ms} total={span} label={phase === 'trading' ? 'round' : phase === 'quotes' ? 'quotes' : phase === 'break' ? 'next' : phase} running={ticking} {rate} size={62} urgentBelow={phase === 'trading' ? 3000 : 0} />
		{:else}
			<div class="ring-word">{phaseWord}</div>
		{/if}
	</div>

	<div class={['blind', { due: blind.due, pulled: blind.pull != null }]}>
		<div class="bl">
			<span class="label">Blind · level {blind.level}{blind.top ? ' (top)' : ''}</span>
			<span class="v num"><TickNumber value={blind.blind} format={chips} duration={500} /></span>
		</div>
		<div class="clock">
			<div class="row">
				{#if over}
					<span class="next">Final level</span>
				{:else if blind.top}
					<span class="next">Top level: the blind stays here</span>
				{:else if blind.due}
					<span class="next hot">Blind {chips(blind.nextBlind)} from the next hand</span>
				{:else}
					<span class="next">Next <b class="num">{chips(blind.nextBlind)}</b> in <b class="num">{blind.nextInMs != null ? countdownText(blind.nextInMs) : '—'}</b></span>
				{/if}
				<span class="floor">out below <b class="num">{chips(blind.floor)}</b></span>
			</div>
			<div class="track" aria-hidden="true"><i style:width="{blind.progress * 100}%"></i></div>
			<div class="pullrow">
				{#if blind.pull && !over}
					{#key blind.pull.at_ms}
						<span class="pull">{blind.pull.name} pulled it {blind.pull.seconds} s closer · +{chips(blind.pull.paid)} to the pool</span>
					{/key}
				{/if}
			</div>
		</div>
	</div>

	<div class="right">
		<div class="kv">
			<span class="label">Bell</span>
			<span class="v num">{over ? 'Rung' : bell != null ? countdownText(bell) : '—'}</span>
		</div>
		<div class="kv">
			<span class="label">Seats in</span>
			<span class="v num">{inSeats}<small>/{pub.seats.length}</small></span>
		</div>
	</div>
</header>

<style>
	.bar {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto minmax(0, 27rem) auto;
		align-items: center;
		gap: 1.2rem;
		padding: 0.45rem 1rem;
		border-radius: var(--radius);
		background:
			linear-gradient(90deg, color-mix(in srgb, #1f9d55 18%, transparent), transparent 40%),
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
	.hand .n {
		display: block;
		font-family: var(--display);
		font-size: 2.3rem;
		font-weight: 900;
		line-height: 1;
	}
	.steps {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		gap: 0.4rem;
		min-width: 0;
	}
	.steps li {
		flex: 1 1 0;
		min-width: 0;
		display: grid;
		gap: 0.3rem;
		padding: 0.45rem 0.6rem 0.4rem;
		border-radius: 8px;
		border-top: 4px solid color-mix(in srgb, var(--text) 14%, transparent);
		background: color-mix(in srgb, var(--text) 4%, transparent);
		color: var(--text-3);
		transition:
			background 0.3s,
			color 0.3s;
	}
	.steps li.done {
		border-top-color: color-mix(in srgb, #1f9d55 60%, transparent);
		color: var(--text-2);
	}
	.steps li.now {
		border-top-color: #3fd07a;
		background: color-mix(in srgb, #3fd07a 16%, transparent);
		color: var(--text);
	}
	.word {
		font-size: 0.85rem;
		font-weight: 800;
		letter-spacing: 0.04em;
		text-transform: uppercase;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.word small {
		font-size: 0.8rem;
		color: #3fd07a;
	}
	.detail {
		font-size: 0.72rem;
		color: inherit;
		opacity: 0.85;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		min-height: 0.9rem;
	}
	.rounds {
		display: flex;
		align-items: center;
		min-height: 0.9rem;
		gap: 3px;
	}
	.rounds i {
		flex: 1;
		height: 5px;
		border-radius: 3px;
		background: color-mix(in srgb, var(--text) 14%, transparent);
	}
	.rounds i.done {
		background: #1f9d55;
	}
	.rounds i.now {
		background: #3fd07a;
		box-shadow: 0 0 8px #3fd07a;
	}
	.ring {
		width: 62px;
		height: 62px;
		display: grid;
		place-items: center;
	}
	.ring-word {
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		text-align: center;
		color: var(--text-2);
	}
	.blind {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		gap: 0.9rem;
		align-items: center;
		padding: 0.35rem 0.7rem;
		border-radius: 10px;
		background: color-mix(in srgb, #f5c542 7%, transparent);
		border: 1px solid color-mix(in srgb, #f5c542 25%, transparent);
		min-width: 0;
		transition:
			background 0.4s,
			border-color 0.4s;
	}
	.blind.due {
		background: color-mix(in srgb, #ff6a3d 18%, transparent);
		border-color: #ff6a3d;
	}
	.blind.pulled {
		border-color: #ff9f43;
	}
	.bl .v {
		display: block;
		font-family: var(--display);
		font-size: 2.1rem;
		font-weight: 900;
		line-height: 1;
		color: var(--gold);
	}
	.clock {
		position: relative;
		display: grid;
		gap: 0.22rem;
		min-width: 0;
	}
	.row {
		display: flex;
		justify-content: space-between;
		gap: 0.6rem;
		font-size: 0.82rem;
		color: var(--text-2);
		white-space: nowrap;
		min-width: 0;
	}
	.row b {
		color: var(--text);
		font-size: 0.95rem;
	}
	.next {
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.hot {
		color: #ff9f43;
		font-weight: 800;
	}
	.floor b {
		color: #ff8a80;
	}
	.track {
		height: 7px;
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
	.pullrow {
		height: 0.95rem;
		min-width: 0;
		overflow: hidden;
	}
	.pull {
		display: block;
		font-size: 0.72rem;
		font-weight: 800;
		color: #ffb067;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		animation: flash 6s ease both;
	}
	@keyframes flash {
		0% {
			opacity: 0;
			transform: translateY(-4px);
		}
		6%,
		80% {
			opacity: 1;
			transform: none;
		}
		100% {
			opacity: 0;
		}
	}
	.right {
		display: flex;
		gap: 1.2rem;
	}
	.kv .v {
		display: block;
		font-family: var(--display);
		font-size: 1.7rem;
		font-weight: 850;
		line-height: 1.05;
		white-space: nowrap;
	}
	.kv small {
		font-size: 0.95rem;
		color: var(--text-3);
	}
	@media (prefers-reduced-motion: reduce) {
		.pull {
			animation: none;
		}
		.track i {
			transition: none;
		}
	}
	/* Beside the side rail, steps are narrow: the round bar alone says which round it is. */
	@container ts (max-width: 1340px) {
		.word small,
		.detail {
			display: none;
		}
	}
	/* Narrower than a laptop: the blind clock takes its own row. */
	@container ts (max-width: 1100px) {
		.bar {
			grid-template-columns: auto minmax(0, 1fr) auto auto;
			row-gap: 0.5rem;
		}
		.blind {
			grid-column: 1 / -1;
			order: 9;
		}
	}
	/* A phone: hand, clocks and ring on top, then the steps, then the blind. */
	@container ts (max-width: 760px) {
		.bar {
			grid-template-columns: auto minmax(0, 1fr) auto;
			gap: 0.5rem 0.8rem;
			padding: 0.5rem 0.7rem;
		}
		.right {
			order: 1;
			justify-content: center;
		}
		.ring {
			order: 2;
		}
		.steps {
			grid-column: 1 / -1;
			order: 8;
		}
		.steps li {
			padding: 0.35rem 0.4rem;
		}
		.word {
			font-size: 0.72rem;
		}
		.detail {
			display: none;
		}
		.next {
			white-space: normal;
		}
	}
</style>
