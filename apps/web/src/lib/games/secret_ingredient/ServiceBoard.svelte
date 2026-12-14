<script lang="ts">
	// The kitchens in service, by profit: rank and movement, the kitchen and what it runs, its
	// profit, and beside it the val its locked model had at the buzzer with that val's rank, so a
	// viewer sees whether training predicted service. A kitchen in its pit stop is dark with the
	// stop's countdown; a kitchen with no model is dark for good.
	import { flip } from 'svelte/animate';
	import { prefersReducedMotion } from 'svelte/motion';
	import { countdownText } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import TickNumber from '../../show/TickNumber.svelte';
	import { ordinal, signedCredits, valText, type ServiceRow } from './view.ts';

	let {
		rows,
		stepMs,
		over,
		mySeatId = null,
		dense = false,
		maxPosition
	}: {
		rows: ServiceRow[];
		stepMs: number;
		over: boolean;
		mySeatId?: string | null;
		dense?: boolean;
		maxPosition: number;
	} = $props();

	const ARROW = { up: '▲', down: '▼', same: '', new: '' } as const;
	const dur = $derived(prefersReducedMotion.current ? 0 : 450);
</script>

<section class={['board', { dense, over }]} aria-label="The kitchens by profit">
	<div class="hd" aria-hidden="true">
		<span>#</span><span></span><span>Kitchen</span><span class="r">Profit</span><span class="r" title="The locked model's val at the buzzer, and its rank by val">Locked val</span><span class="r">Position</span>
	</div>
	<ol>
		{#each rows as r (r.seat.seat_id)}
			{@const s = r.seat}
			{@const pit = s.status === 'pit'}
			{@const win = s.status === 'winner'}
			<li animate:flip={{ duration: dur }} class={['row', { mine: s.seat_id === mySeatId, pit, dark: r.dark, out: r.out, win }]} style:--c={seatColor(s.seat_id)}>
				<span class="rank num">{r.out ? '–' : r.rank}</span>
				<span class={['mv', r.move]}>{ARROW[r.move]}</span>
				<span class="who">
					<SeatAvatar seatId={s.seat_id} size={dense ? 20 : 24} out={r.out || r.dark} ring={win} />
					<span class="nm">
						<b title={s.name}>{s.name}</b>
						<small>
							{#if pit}
								<span class="pittag num">PIT {countdownText((r.pitStepsLeft ?? 0) * stepMs)}</span>
								{#if s.pit?.stop_uploads.length}<span>· #{s.pit.stop_uploads.at(-1)} uploaded</span>{:else}<span>· retraining</span>{/if}
							{:else if r.dark}
								<span class="darktag">dark · no model</span>
							{:else if r.out}
								out
							{:else if s.running}
								<span class="num">model #{s.running.upload_id}{r.retrained ? ' · retrained' : ''}</span>
								{#if s.faults.failed + s.faults.late + s.faults.invalid > 0}<span class="fault num">· {s.faults.late + s.faults.invalid + s.faults.failed} faults</span>{/if}
							{/if}
						</small>
					</span>
				</span>
				<span class={['p', 'num', { neg: r.profit < 0 }]}><TickNumber value={r.profit} format={signedCredits} /></span>
				<span class="lv num r">
					{#if r.lockedVal != null}
						{valText(r.lockedVal)}<small title="Its rank by val at the buzzer">{ordinal(r.valRank ?? 0)}</small>
					{:else}
						<span class="muted">—</span>
					{/if}
				</span>
				<span class="pos num r" title="Position against the cap">
					<span class="bar" aria-hidden="true"><i class={{ short: s.position < 0 }} style:width="{Math.min(50, (Math.abs(s.position) / Math.max(1, maxPosition)) * 50)}%"></i></span>
					<span class="pn">{s.position > 0 ? '+' : s.position < 0 ? '−' : ''}{Math.abs(s.position)}</span>
				</span>
			</li>
		{/each}
	</ol>
</section>

<style>
	.board {
		/* Columns follow the board's own width (see the queries at the end). */
		container: sboard / inline-size;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		padding: 0.45rem 0.6rem 0.5rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
		min-height: 0;
		overflow: hidden;
	}
	.hd,
	.row {
		--cols: 1.6rem 0.9rem minmax(0, 1fr) 5.6rem 5.6rem 5.4rem;
		display: grid;
		grid-template-columns: var(--cols);
		align-items: center;
		column-gap: 0.55rem;
	}
	.hd {
		padding: 0 0.55rem 0.3rem;
		font-size: 0.64rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.r {
		text-align: right;
		justify-self: end;
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-auto-rows: minmax(0, 3rem);
		gap: 0.25rem;
		min-height: 0;
	}
	.dense ol {
		grid-auto-rows: minmax(0, 2.4rem);
		gap: 0.18rem;
	}
	.row {
		padding: 0 0.55rem;
		border-radius: var(--radius-sm);
		background: color-mix(in srgb, var(--c) 7%, var(--surface-2));
		border-left: 3px solid var(--c);
		min-width: 0;
		overflow: hidden;
		transition:
			background 0.4s,
			opacity 0.4s;
	}
	.row.mine {
		box-shadow: inset 0 0 0 1px var(--c);
	}
	.row.pit {
		background: repeating-linear-gradient(135deg, #0006 0 7px, #0000 7px 14px), color-mix(in srgb, var(--c) 5%, #05070a);
	}
	.row.pit .nm b,
	.row.pit .p {
		color: var(--text-3);
	}
	.row.dark {
		opacity: 0.55;
		background: var(--surface);
	}
	.row.out {
		opacity: 0.4;
	}
	.row.win {
		background: color-mix(in srgb, var(--gold) 16%, var(--surface-2));
		border-left-color: var(--gold);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--gold) 50%, transparent);
	}
	.rank {
		font-family: var(--display);
		font-size: 1.15rem;
		font-weight: 900;
		color: var(--text-2);
	}
	.win .rank {
		color: var(--gold);
	}
	.mv {
		font-size: 0.7rem;
		text-align: center;
	}
	.mv.up {
		color: var(--up);
	}
	.mv.down {
		color: var(--down);
	}
	.who {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		min-width: 0;
	}
	.nm {
		display: grid;
		min-width: 0;
		line-height: 1.15;
	}
	.nm b {
		font-size: 1rem;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.nm small {
		display: flex;
		gap: 0.3rem;
		font-size: 0.74rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
	}
	.pittag {
		padding: 0 0.35rem;
		border-radius: 0.25rem;
		background: var(--gold);
		color: var(--gold-ink);
		font-weight: 900;
		letter-spacing: 0.04em;
	}
	.darktag {
		color: var(--bad);
		font-weight: 800;
		text-transform: uppercase;
		letter-spacing: 0.05em;
	}
	.fault {
		color: var(--warn);
	}
	.p {
		font-family: var(--display);
		font-size: 1.3rem;
		font-weight: 900;
		text-align: right;
		color: var(--up);
		white-space: nowrap;
	}
	.p.neg {
		color: var(--down);
	}
	.dense .p {
		font-size: 1.12rem;
	}
	.lv {
		display: grid;
		font-weight: 800;
		font-size: 0.95rem;
		line-height: 1.1;
		color: var(--text-2);
	}
	.lv small {
		font-size: 0.68rem;
		color: var(--text-3);
		font-weight: 700;
	}
	.pos {
		display: grid;
		gap: 0.1rem;
		justify-items: end;
		font-size: 0.8rem;
		color: var(--text-2);
		width: 100%;
	}
	.bar {
		position: relative;
		width: 100%;
		height: 0.32rem;
		border-radius: 999px;
		background: var(--surface-3);
		overflow: hidden;
	}
	.bar i {
		position: absolute;
		left: 50%;
		top: 0;
		bottom: 0;
		background: var(--up);
		transition: width 0.3s;
	}
	.bar i.short {
		left: auto;
		right: 50%;
		background: var(--down);
	}
	@container sboard (max-width: 560px) {
		.hd,
		.row {
			--cols: 1.3rem minmax(0, 1fr) 4.8rem 5.2rem;
		}
		.mv,
		.hd > :nth-child(2),
		.pos,
		.hd > :nth-child(6) {
			display: none;
		}
		.p {
			font-size: 1.05rem;
		}
	}
	/* A phone: the kitchen, its profit and its locked val on one line. */
	@container sboard (max-width: 420px) {
		.hd,
		.row {
			--cols: 1.2rem minmax(0, 1fr) 4rem 4.3rem;
			column-gap: 0.45rem;
		}
		.lv small,
		.nm small .fault {
			display: none;
		}
		.lv {
			font-size: 0.85rem;
		}
		.p {
			font-size: 0.98rem;
		}
	}
</style>
