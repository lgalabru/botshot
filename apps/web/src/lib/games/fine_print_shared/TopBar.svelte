<script lang="ts">
	// Across the top, the five-second read: which heat or window, the time left, the leader with
	// points, the match's phases as a strip with the current one lit, and the crowd's pot and
	// pick pool. At the end it names the winner and says nothing is running.
	import Countdown from '../../show/Countdown.svelte';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import type { FpPublic, FpSettings } from './types.ts';
	import { chips, points, type TopLine } from './view.ts';

	let {
		top,
		pub,
		settings,
		ticking,
		rate,
		since
	}: {
		top: TopLine;
		pub: FpPublic;
		settings: FpSettings;
		/** False when paused, over or in a still replay: nothing counts down. */
		ticking: boolean;
		rate: number;
		/** Show time since the document was written, for the pick countdown. */
		since: number;
	} = $props();

	const heats = $derived(pub.heat?.of ?? settings.heats);
	/** Opening, heat 1, window 1, heat 2 … heat H. */
	const steps = $derived.by(() => {
		const out: { key: string; label: string; kind: 'opening' | 'heat' | 'window' }[] = [{ key: 'o', label: 'Open', kind: 'opening' }];
		for (let h = 1; h <= heats; h++) {
			out.push({ key: `h${h}`, label: `H${h}`, kind: 'heat' });
			if (h < heats) out.push({ key: `w${h}`, label: `W${h}`, kind: 'window' });
		}
		return out;
	});
	const current = $derived.by(() => {
		const p = pub.clock.phase;
		if (p === 'opening') return 0;
		if (p === 'heat') return 1 + ((pub.heat?.n ?? 1) - 1) * 2;
		if (p === 'window') return 2 + ((pub.window?.n ?? 1) - 1) * 2;
		return steps.length;
	});
	const span = $derived(pub.clock.phase === 'heat' ? settings.heat_ms : pub.clock.phase === 'window' ? settings.window_ms : settings.opening_ms);
	const label = $derived(pub.clock.phase === 'heat' ? 'left' : pub.clock.phase === 'window' ? 'to rewrite' : 'to heat 1');
	const pickMs = $derived(pub.heat?.picks_open && pub.heat.picks_close_in_ms != null ? Math.max(0, pub.heat.picks_close_in_ms - since) : null);
</script>

<header class={['bar', top.over ? 'over' : pub.clock.phase]}>
	<div class="title">
		<span class="eyebrow">Fine Print</span>
		<span class="big">{top.title}</span>
		<span class="sub num">{top.sub}</span>
	</div>

	<ol class="steps" aria-label="The match's phases">
		{#each steps as s, i (s.key)}
			<li class={[s.kind, i < current ? 'done' : i === current ? 'now' : 'later']} aria-current={i === current ? 'step' : undefined}>{s.label}</li>
		{/each}
	</ol>

	{#if top.over}
		<div class="final">
			<span class="label">Winner</span>
			{#if top.leader}
				<span class="who"><SeatAvatar seatId={top.leader.seat_id} size={34} ring /> <span class="name">{top.leader.name}</span></span>
				<span class="pts num">{points(top.leader.points)} pts</span>
			{:else}
				<span class="who">Match over</span>
			{/if}
		</div>
	{:else}
		<div class="clock">
			{#if top.leftMs != null}
				<Countdown ms={top.leftMs} total={span} {label} running={ticking} {rate} size={68} urgentBelow={pub.clock.phase === 'window' ? 15_000 : 10_000} />
			{/if}
		</div>
		<div class="leader">
			<span class="label">Leader</span>
			{#if top.leader}
				<span class="who"><SeatAvatar seatId={top.leader.seat_id} size={28} /> <span class="name">{top.leader.name}</span></span>
				<span class="pts num">{points(top.leader.points)} pts{#if top.leader.delta != null && pub.clock.phase === 'heat'}<small> (+{points(top.leader.delta)} live)</small>{/if}</span>
			{:else}
				<span class="who muted">—</span>
			{/if}
		</div>
	{/if}

	{#if pub.crowd}
		<div class="money">
			<div>
				<span class="label">Pot</span>
				<span class="v num">{chips(pub.crowd.pot)}</span>
			</div>
			<div>
				<span class="label">Pool · heat {pub.crowd.pool.heat}</span>
				<span class="v num">{chips(pub.crowd.pool.total)}</span>
			</div>
			<div class="picks">
				<span class="label">Picks</span>
				{#if top.over}
					<span class="state">paid</span>
				{:else if pickMs != null}
					<span class="state open num">close {Math.ceil(pickMs / 1000)}s</span>
				{:else if pub.clock.phase === 'heat'}
					<span class="state">closed</span>
				{:else}
					<span class="state open">open</span>
				{/if}
			</div>
		</div>
	{/if}
</header>

<style>
	.bar {
		display: grid;
		grid-template-columns: minmax(0, auto) minmax(0, 1fr) auto minmax(0, 17rem) auto;
		align-items: center;
		gap: 1rem;
		padding: 0.45rem 0.9rem;
		min-height: 4.9rem;
		border-radius: var(--radius);
		background: linear-gradient(90deg, color-mix(in srgb, var(--fp) 16%, var(--stage-panel)), var(--stage-panel) 42%);
		border: 1px solid var(--stage-line);
	}
	.bar.window {
		background: linear-gradient(90deg, color-mix(in srgb, var(--fp-window) 20%, var(--stage-panel)), var(--stage-panel) 42%);
	}
	.bar.over {
		grid-template-columns: minmax(0, auto) minmax(0, 1fr) minmax(0, 24rem) auto;
		background: linear-gradient(90deg, color-mix(in srgb, var(--gold) 16%, var(--stage-panel)), var(--stage-panel) 45%);
	}
	.title {
		display: grid;
		min-width: 0;
		line-height: 1.05;
	}
	.eyebrow,
	.label {
		font-size: 0.68rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
	}
	.eyebrow {
		color: var(--fp);
	}
	.big {
		font-family: var(--display);
		font-size: 2.1rem;
		font-weight: 900;
		letter-spacing: 0.02em;
		text-transform: uppercase;
		white-space: nowrap;
	}
	.window .big {
		color: var(--fp-window);
	}
	.sub {
		font-size: 0.85rem;
		font-weight: 650;
		color: var(--text-2);
		white-space: nowrap;
	}
	.steps {
		list-style: none;
		margin: 0;
		padding: 0;
		display: flex;
		gap: 0.25rem;
		min-width: 0;
		justify-content: center;
	}
	.steps li {
		flex: 1 1 0;
		max-width: 4.6rem;
		min-width: 0;
		padding: 0.3rem 0.2rem;
		border-radius: 4px;
		text-align: center;
		font-size: 0.74rem;
		font-weight: 800;
		letter-spacing: 0.06em;
		color: var(--text-3);
		background: color-mix(in srgb, var(--surface-3) 60%, transparent);
		border-top: 3px solid var(--stage-line);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.steps li.window {
		max-width: 3.4rem;
	}
	.steps li.done {
		color: var(--text-2);
		border-top-color: color-mix(in srgb, var(--fp) 45%, transparent);
	}
	.steps li.now {
		color: var(--text);
		background: color-mix(in srgb, var(--fp) 24%, var(--surface-3));
		border-top-color: var(--fp);
	}
	.steps li.now.window {
		background: color-mix(in srgb, var(--fp-window) 26%, var(--surface-3));
		border-top-color: var(--fp-window);
	}
	.clock {
		display: grid;
		place-items: center;
		min-width: 68px;
	}
	.leader,
	.final {
		display: grid;
		gap: 0.15rem;
		min-width: 0;
		padding: 0.3rem 0.7rem;
		border-left: 1px solid var(--stage-line);
	}
	.who {
		display: flex;
		align-items: center;
		gap: 0.45rem;
		min-width: 0;
		font-family: var(--display);
		font-weight: 850;
		font-size: 1.15rem;
	}
	.final .who {
		font-size: 1.45rem;
	}
	.name {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.pts {
		font-weight: 800;
		color: var(--gold);
		white-space: nowrap;
	}
	.pts small {
		color: var(--text-2);
		font-weight: 650;
	}
	.money {
		display: flex;
		gap: 1rem;
		padding-left: 0.8rem;
		border-left: 1px solid var(--stage-line);
	}
	.money > div {
		display: grid;
		gap: 0.1rem;
	}
	.v {
		font-family: var(--display);
		font-size: 1.55rem;
		font-weight: 900;
		line-height: 1;
	}
	.state {
		font-weight: 800;
		font-size: 0.95rem;
		color: var(--text-3);
		white-space: nowrap;
	}
	.state.open {
		color: var(--up);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	.muted {
		color: var(--text-3);
	}
	/* A narrow stage: the phase strip and the money wrap under the title. */
	@container fp (max-width: 1100px) {
		.bar,
		.bar.over {
			grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
		}
		.steps {
			grid-column: 1 / -1;
			order: 5;
		}
		.money {
			grid-column: 1 / -1;
			order: 6;
			border-left: none;
			padding-left: 0;
			justify-content: space-between;
		}
	}
	@container fp (max-width: 560px) {
		.bar,
		.bar.over {
			grid-template-columns: minmax(0, 1fr) auto;
			gap: 0.5rem 0.7rem;
		}
		.big {
			font-size: 1.6rem;
		}
		.leader,
		.final {
			grid-column: 1 / -1;
			border-left: none;
			padding: 0;
		}
		.steps li {
			font-size: 0.66rem;
		}
	}
</style>
