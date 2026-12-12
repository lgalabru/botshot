<script lang="ts" module>
	export interface BoardRow {
		seat_id: string;
		rank: number | null;
		value: number;
		label: string;
		delta?: number | null;
		status: 'in' | 'out' | 'winner';
	}
</script>

<script lang="ts">
	// The animated leaderboard, drawn from `public.board` (docs/platform.md, section 6). Rows slide
	// to their new places (FLIP), a changed value flashes up or down, a seat that goes out shakes
	// once and greys, and the winner gets the gold treatment.
	import { flip } from 'svelte/animate';
	import { prefersReducedMotion } from 'svelte/motion';
	import { compact, signed } from './format.ts';
	import SeatAvatar from './SeatAvatar.svelte';
	import { seatColor } from './seats.ts';
	import TickNumber from './TickNumber.svelte';

	let {
		rows,
		seatName,
		mySeatId = null,
		format = null,
		title = 'Leaderboard',
		valueLabel = '',
		max = 0,
		dense = false
	}: {
		rows: BoardRow[];
		seatName: (seatId: string) => string;
		mySeatId?: string | null;
		/** Format `value` as it ticks. Null shows the game's own `label`. */
		format?: ((n: number) => string) | null;
		title?: string;
		/** The column's name: "Chips", "PnL". */
		valueLabel?: string;
		/** Show at most this many rows (0: all). */
		max?: number;
		dense?: boolean;
	} = $props();

	type Flash = { dir: 'up' | 'down'; n: number };
	let flashes = $state<Record<string, Flash>>({});
	let busting = $state<Record<string, number>>({});
	const previous = new Map<string, { value: number; status: string }>();
	let counter = 0;

	$effect(() => {
		const next: Record<string, Flash> = { ...flashes };
		const bust: Record<string, number> = { ...busting };
		let changed = false;
		for (const row of rows) {
			const before = previous.get(row.seat_id);
			if (before && before.value !== row.value) {
				next[row.seat_id] = { dir: row.value > before.value ? 'up' : 'down', n: ++counter };
				changed = true;
			}
			if (before && before.status !== 'out' && row.status === 'out') {
				bust[row.seat_id] = ++counter;
				changed = true;
			}
			previous.set(row.seat_id, { value: row.value, status: row.status });
		}
		if (changed) {
			flashes = next;
			busting = bust;
		}
	});

	const shown = $derived(max > 0 ? rows.slice(0, max) : rows);
	const top = $derived(Math.max(1, ...rows.filter((r) => r.status !== 'out').map((r) => Math.abs(r.value))));
	const duration = $derived(prefersReducedMotion.current ? 0 : 450);
</script>

<section class={['board', { dense }]} aria-label={title}>
	<header>
		<h3>{title}</h3>
		{#if valueLabel}<span class="col">{valueLabel}</span>{/if}
	</header>
	<ol>
		{#each shown as row, i (row.seat_id)}
			{@const flash = flashes[row.seat_id]}
			{@const name = seatName(row.seat_id)}
			<li
				animate:flip={{ duration }}
				class={['row', row.status, { me: row.seat_id === mySeatId, bust: busting[row.seat_id] != null }]}
				style:--c={seatColor(row.seat_id)}
				style:--fill="{Math.max(0, Math.min(1, Math.abs(row.value) / top)) * 100}%"
				aria-label="{row.rank ? `Rank ${row.rank}` : row.status === 'out' ? 'Out' : 'Unranked'}: {name}, {row.label}{row.status === 'winner' ? ', winner' : ''}"
			>
				<span class="rank" aria-hidden="true">
					{#if row.status === 'winner'}
						<svg viewBox="0 0 24 24" width="18" height="18"><path d="M3 8l4.5 4L12 5l4.5 7L21 8l-2 11H5z" fill="currentColor" /></svg>
					{:else if row.status === 'out'}
						<span class="x">OUT</span>
					{:else}
						{row.rank ?? i + 1}
					{/if}
				</span>
				<SeatAvatar seatId={row.seat_id} size={dense ? 22 : 30} out={row.status === 'out'} ring={row.seat_id === mySeatId} />
				<span class="name">{name}{#if row.seat_id === mySeatId}<span class="you">you</span>{/if}</span>
				<span class="value">
					{#key flash?.n}
						<span class={['num', flash?.dir]}>
							{#if format}<TickNumber value={row.value} {format} />{:else}{row.label}{/if}
						</span>
					{/key}
					{#if row.delta != null && row.delta !== 0 && row.status !== 'out'}
						<span class={['delta', row.delta > 0 ? 'up' : 'down']}>{signed(row.delta, format ?? compact)}</span>
					{/if}
				</span>
			</li>
		{/each}
	</ol>
	{#if max > 0 && rows.length > max}<p class="more">+{rows.length - max} more</p>{/if}
</section>

<style>
	.board {
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		border-radius: var(--radius);
		padding: 0.6rem 0.6rem 0.7rem;
		box-shadow: var(--glow);
		min-width: 0;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		padding: 0 0.35rem 0.45rem;
	}
	h3 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.col {
		font-size: 0.68rem;
		font-weight: 700;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 4px;
	}
	.row {
		position: relative;
		display: grid;
		grid-template-columns: 2rem auto minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.6rem;
		padding: 0.42rem 0.6rem 0.42rem 0.35rem;
		border-radius: 6px;
		background: color-mix(in srgb, var(--surface-2) 80%, transparent);
		overflow: hidden;
		isolation: isolate;
	}
	/* A bar behind each row: the value against the leader's, in the seat's colour. */
	.row::before {
		content: '';
		position: absolute;
		inset: 0 auto 0 0;
		width: var(--fill);
		background: linear-gradient(90deg, color-mix(in srgb, var(--c) 22%, transparent), color-mix(in srgb, var(--c) 6%, transparent));
		transition: width 0.6s cubic-bezier(0.2, 0.8, 0.2, 1);
		z-index: -1;
	}
	.row::after {
		content: '';
		position: absolute;
		left: 0;
		top: 0;
		bottom: 0;
		width: 3px;
		background: var(--c);
	}
	.dense .row {
		padding-block: 0.25rem;
		gap: 0.45rem;
	}
	.rank {
		text-align: center;
		font-family: var(--display);
		font-weight: 800;
		font-size: 1.05rem;
		font-variant-numeric: tabular-nums;
		color: var(--text-2);
	}
	.row:first-child:not(.out) .rank {
		color: var(--gold);
	}
	.x {
		font-size: 0.62rem;
		letter-spacing: 0.08em;
		color: var(--text-3);
	}
	.name {
		font-weight: 650;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.dense .name {
		font-size: 0.88rem;
	}
	.you {
		font-size: 0.6rem;
		font-weight: 800;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		margin-left: 0.45rem;
		padding: 0.05rem 0.3rem;
		border-radius: 3px;
		background: var(--text);
		color: var(--bg);
		vertical-align: 0.12em;
	}
	.value {
		display: flex;
		align-items: baseline;
		gap: 0.5rem;
		justify-content: flex-end;
	}
	.num {
		font-family: var(--display);
		font-weight: 800;
		font-size: 1.15rem;
		font-variant-numeric: tabular-nums;
		border-radius: 4px;
		padding: 0 0.25rem;
	}
	.dense .num {
		font-size: 0.98rem;
	}
	.num.up {
		animation: flash-up 0.9s ease-out;
	}
	.num.down {
		animation: flash-down 0.9s ease-out;
	}
	.delta {
		font-size: 0.75rem;
		font-weight: 700;
		font-variant-numeric: tabular-nums;
		min-width: 3.2rem;
		text-align: right;
	}
	.delta.up {
		color: var(--up);
	}
	.delta.down {
		color: var(--down);
	}
	.me {
		outline: 1px solid color-mix(in srgb, var(--text) 35%, transparent);
	}
	.out {
		opacity: 0.55;
	}
	.out .name {
		text-decoration: line-through;
		color: var(--text-3);
	}
	.out::before {
		background: none;
	}
	.out::after {
		background: var(--text-3);
	}
	.bust {
		animation: shake 0.55s cubic-bezier(0.36, 0.07, 0.19, 0.97);
	}
	.winner {
		background: linear-gradient(90deg, color-mix(in srgb, var(--gold) 26%, transparent), color-mix(in srgb, var(--gold) 6%, transparent));
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--gold) 60%, transparent);
	}
	.winner .rank {
		color: var(--gold);
	}
	.more {
		margin: 0.4rem 0 0;
		font-size: 0.75rem;
		color: var(--text-3);
		text-align: center;
	}
	@keyframes flash-up {
		0% {
			background: color-mix(in srgb, var(--up) 45%, transparent);
			color: var(--text);
		}
		100% {
			background: transparent;
		}
	}
	@keyframes flash-down {
		0% {
			background: color-mix(in srgb, var(--down) 45%, transparent);
		}
		100% {
			background: transparent;
		}
	}
	@keyframes shake {
		10%,
		90% {
			transform: translateX(-2px);
		}
		20%,
		80% {
			transform: translateX(4px);
		}
		30%,
		50%,
		70% {
			transform: translateX(-7px);
		}
		40%,
		60% {
			transform: translateX(7px);
		}
	}
</style>
