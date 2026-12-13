<script lang="ts">
	// The race: one row per live seat by score, coloured by zone, with the rung and size it runs,
	// its multiplier once it has dropped, a bar from zero, its score and this ring's score. The cut
	// line runs through the board where it falls, and through the bars at its value. Seats already
	// cut are listed underneath.
	import { flip } from 'svelte/animate';
	import { prefersReducedMotion } from 'svelte/motion';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import TickNumber from '../../show/TickNumber.svelte';
	import type { SqPublic } from './types.ts';
	import { credits, goesWords, kib, multText, signedCredits, ZONE_WORD, type Race } from './view.ts';

	let {
		board,
		pub,
		seatName,
		mySeatId = null,
		dense = false,
		over = false
	}: {
		board: Race;
		pub: SqPublic;
		seatName: (id: string | null) => string;
		mySeatId?: string | null;
		dense?: boolean;
		over?: boolean;
	} = $props();

	const ms = $derived(prefersReducedMotion.current ? 0 : 450);

	// Neighbours trading places slide; a long jump (a seek, a reconnect) would fly rows across the
	// board and over the header, so it just lands.
	const move = (node: Element, rects: { from: DOMRect; to: DOMRect }, params: { duration: number }) =>
		Math.abs(rects.from.top - rects.to.top) > rects.to.height * 4.5 ? { duration: 0 } : flip(node, rects, params);

	// Scores update several times a second and neighbours swap back and forth; reordering on every
	// update would keep rows mid-flight and on top of each other. The order changes at most once
	// per HOLD, the figures in each row stay live.
	const HOLD = 1500;
	let order = $state<string[]>([]);
	let movedAt = 0;
	let pending: ReturnType<typeof setTimeout> | null = null;
	const want = $derived(board.live.map((r) => r.seat.seat_id));
	$effect(() => {
		const next = want;
		const same = next.length === order.length && next.every((id, i) => id === order[i]);
		if (same) return;
		const membersChanged = next.length !== order.length || next.some((id) => !order.includes(id));
		const wait = membersChanged || over ? 0 : HOLD - (Date.now() - movedAt);
		if (pending) clearTimeout(pending);
		pending = null;
		if (wait <= 0) {
			order = next;
			movedAt = Date.now();
		} else {
			pending = setTimeout(() => {
				order = want;
				movedAt = Date.now();
				pending = null;
			}, wait);
		}
	});
	$effect(() => () => {
		if (pending) clearTimeout(pending);
	});
	const rows = $derived.by(() => {
		const byId = new Map(board.live.map((r) => [r.seat.seat_id, r]));
		const shown = order.map((id) => byId.get(id)).filter((r) => r != null);
		return shown.length === board.live.length ? shown : board.live;
	});
	const showLine = $derived(board.cutAfter != null);
	const lineLabel = $derived(board.line != null ? `Cut line ${signedCredits(board.line)}` : 'Cut line');
</script>

<section class={['race', { dense, over }]} aria-label="The race">
	<div class="head" aria-hidden="true">
		<span>#</span>
		<span>Seat</span>
		<span>Model</span>
		<span class="r">Score</span>
		<span></span>
		<span class="r"><span class="this">This</span> ring</span>
	</div>

	<ol class="rows">
		{#each rows as row, i (row.seat.seat_id)}
			{@const s = row.seat}
			<li class={['row', row.zone, { me: s.seat_id === mySeatId, cutline: showLine && i === board.cutAfter }]} style:--c={seatColor(s.seat_id)} animate:move={{ duration: ms }}>
				{#if showLine && i === board.cutAfter}
					<span class="cutrule" aria-label="{lineLabel}: {goesWords(board.cuts)}"><span class="tag"><b>{lineLabel}</b> · {goesWords(board.cuts).toLowerCase()}</span></span>
				{/if}
				<span class="rank num">{row.rank}</span>
				<span class="who">
					<SeatAvatar seatId={s.seat_id} size={dense ? 20 : 28} ring={s.seat_id === mySeatId || row.zone === 'winner'} />
					<span class="names">
						<span class="name" title={s.name}>{s.name}</span>
						{#if !dense}<span class="entry" title={s.entry}>{row.zone === 'winner' ? 'winner' : ZONE_WORD[row.zone]}{s.dark ? ' · no model' : ''}{s.faults.failed + s.faults.late + s.faults.invalid > 0 ? ` · ${s.faults.failed + s.faults.late + s.faults.invalid} faults` : ''}</span>{/if}
					</span>
				</span>
				<span class={['model', { dropped: s.dropped }]}>
					<span class="rung num">R{s.rung || '–'}</span>
					<span class="bytes num">{s.rung ? kib(s.rung_bytes) : 'dark'}</span>
					{#if s.mult > 1}<span class="mult num" title="Dropped early: what it makes from the drop counts {multText(s.mult)}">{multText(s.mult)}</span>{/if}
				</span>
				<span class="score num"><TickNumber value={s.score} format={signedCredits} /></span>
				<span class="bar" aria-hidden="true">
					<span class="zero" style:left="{board.zeroAt * 100}%"></span>
					<span class="fill" style:left="{row.bar.from * 100}%" style:width="{Math.max(0.4, (row.bar.to - row.bar.from) * 100)}%"></span>
					{#if board.lineAt != null}<span class="tick" style:left="{board.lineAt * 100}%"></span>{/if}
				</span>
				{#if row.zone === 'out'}
					<span class="ring cut num">✕ R{s.cut_ring ?? '?'}</span>
				{:else}
					<span class={['ring', { up: s.ring_score > 0, down: s.ring_score < 0 }]}>
						<span class="num">{signedCredits(s.ring_score)}</span>
					</span>
				{/if}
			</li>
		{/each}
	</ol>

	{#if board.out.length}
		<div class="gone-list" aria-label="Out">
			{#each board.out as row (row.seat.seat_id)}
				<span class="gone" title="{row.seat.name}: cut in ring {row.seat.cut_ring ?? '?'} at {credits(row.seat.score)}">
					<span class="x" aria-hidden="true">✕</span>
					<SeatAvatar seatId={row.seat.seat_id} size={16} out />
					<span class="gn">{row.seat.name}</span>
					<span class="gr num">R{row.seat.cut_ring ?? '?'} · {signedCredits(row.seat.score)}</span>
				</span>
			{/each}
		</div>
	{/if}
</section>

<style>
	.race {
		/* Rows share the panel's height between these bounds: eight seats fill it, sixteen fit. */
		--row-min: 2.45rem;
		--row: 3.6rem;
		--cols: 1.8rem minmax(0, 1.25fr) 8.7rem 6.3rem minmax(5rem, 0.75fr) 5.6rem;
		position: relative;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr) auto;
		gap: 0.25rem;
		padding: 0.5rem 0.6rem 0.55rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-height: 0;
		min-width: 0;
		overflow: hidden;
	}
	.dense {
		--row-min: 1.6rem;
		--row: 2.3rem;
	}
	.head,
	.row {
		display: grid;
		grid-template-columns: var(--cols);
		align-items: center;
		column-gap: 0.6rem;
	}
	.head {
		padding: 0 0.6rem 0.1rem 0.7rem;
		font-size: 0.66rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.r {
		text-align: right;
	}
	.rows {
		list-style: none;
		margin: 0;
		padding: 0;
		/* A column of flexible rows rather than grid tracks: the gap above the cut line is a margin,
		   and flex takes margins out of the space before sharing it. */
		display: flex;
		flex-direction: column;
		gap: 0.22rem;
		position: relative;
		min-height: 0;
	}
	.row {
		position: relative;
		flex: 1 1 0;
		min-height: var(--row-min);
		max-height: var(--row);
		padding: 0 0.6rem 0 0.45rem;
		border-radius: var(--radius-sm);
		border-left: 4px solid var(--zone, var(--safe));
		background: linear-gradient(90deg, color-mix(in srgb, var(--zone, var(--safe)) 16%, transparent), color-mix(in srgb, var(--zone, var(--safe)) 4%, transparent) 60%);
		transition:
			background 0.5s,
			border-color 0.5s;
	}
	.row.out {
		opacity: 0.55;
	}
	.row.safe {
		--zone: var(--safe);
	}
	.row.line {
		--zone: var(--line);
	}
	.row.danger {
		--zone: var(--danger);
		background: linear-gradient(90deg, color-mix(in srgb, var(--danger) 30%, transparent), color-mix(in srgb, var(--danger) 10%, transparent) 70%);
	}
	.row.winner {
		--zone: var(--gold);
		background: linear-gradient(90deg, color-mix(in srgb, var(--gold) 30%, transparent), color-mix(in srgb, var(--gold) 6%, transparent) 70%);
	}
	/* The cut line is drawn between rows: a gap opens above the first row under it. */
	.row.cutline {
		margin-top: 1.25rem;
	}
	.dense .row.cutline {
		margin-top: 1.05rem;
	}
	.row.me {
		box-shadow: inset 0 0 0 1px color-mix(in srgb, #fff 40%, transparent);
	}
	.rank {
		font-weight: 900;
		font-size: 1.05rem;
		color: var(--text-2);
		text-align: center;
	}
	.who {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		min-width: 0;
	}
	.names {
		display: grid;
		min-width: 0;
		line-height: 1.15;
	}
	.name {
		font-weight: 800;
		font-size: 1.02rem;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		color: color-mix(in srgb, var(--c) 30%, var(--text));
	}
	.dense .name {
		font-size: 0.9rem;
	}
	.entry {
		font-size: 0.72rem;
		font-weight: 700;
		letter-spacing: 0.04em;
		text-transform: uppercase;
		color: var(--zone);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.model {
		display: grid;
		grid-template-columns: 1.9rem 4.1rem auto;
		align-items: center;
		gap: 0.25rem;
		white-space: nowrap;
	}
	.rung {
		font-size: 0.72rem;
		font-weight: 850;
		color: var(--text-3);
	}
	.bytes {
		font-weight: 800;
		font-size: 0.95rem;
	}
	.mult {
		padding: 0.05rem 0.35rem;
		border-radius: 999px;
		font-size: 0.75rem;
		font-weight: 900;
		color: #1a1200;
		background: var(--line);
	}
	.score {
		text-align: right;
		font-weight: 900;
		font-size: 1.12rem;
	}
	.dense .score {
		font-size: 0.98rem;
	}
	.bar {
		position: relative;
		height: 0.7rem;
		border-radius: 999px;
		background: color-mix(in srgb, var(--text-3) 14%, transparent);
	}
	.dense .bar {
		height: 0.5rem;
	}
	.fill {
		position: absolute;
		top: 0;
		bottom: 0;
		border-radius: 999px;
		background: var(--c);
		transition:
			left 0.5s ease-out,
			width 0.5s ease-out;
	}
	.zero {
		position: absolute;
		top: -0.2rem;
		bottom: -0.2rem;
		width: 1px;
		background: var(--text-3);
	}
	.tick {
		position: absolute;
		top: -0.45rem;
		bottom: -0.45rem;
		border-left: 2px dashed var(--danger);
		transition: left 0.5s ease-out;
	}
	.ring {
		display: flex;
		justify-content: flex-end;
		align-items: center;
		gap: 0.3rem;
		font-weight: 750;
		font-size: 0.95rem;
	}
	.ring.up {
		color: var(--up);
	}
	.ring.down {
		color: var(--down);
	}
	.ring.cut {
		color: var(--danger);
		opacity: 0.8;
	}
	/* The cut line sits in the gap above the first row under it. */
	.cutrule {
		position: absolute;
		left: -0.25rem;
		right: 0;
		top: -1.2rem;
		height: 1.05rem;
		display: grid;
		place-items: center;
		pointer-events: none;
	}
	.dense .cutrule {
		top: -1.02rem;
		height: 0.9rem;
	}
	.cutrule::before {
		content: '';
		position: absolute;
		left: 0;
		right: 0;
		top: 50%;
		border-top: 2px dashed var(--danger);
		filter: drop-shadow(0 0 4px color-mix(in srgb, var(--danger) 80%, transparent));
	}
	.cutrule .tag {
		position: relative;
		padding: 0 0.6rem;
		border-radius: 999px;
		background: var(--danger);
		color: #fff;
		font-size: 0.7rem;
		font-weight: 750;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		white-space: nowrap;
	}
	.cutrule .tag b {
		font-weight: 900;
	}
	.gone-list {
		display: flex;
		flex-wrap: wrap;
		align-content: start;
		gap: 0.3rem 0.5rem;
		padding-top: 0.45rem;
		margin-top: 0.2rem;
		border-top: 1px solid var(--stage-line);
		min-height: 0;
		overflow: hidden;
	}
	.gone {
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
		max-width: 16rem;
		padding: 0.1rem 0.45rem 0.1rem 0.3rem;
		border-radius: 999px;
		background: color-mix(in srgb, var(--out) 18%, transparent);
		color: var(--text-3);
		font-size: 0.8rem;
	}
	.x {
		color: var(--danger);
		font-weight: 900;
	}
	.gn {
		font-weight: 700;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		text-decoration: line-through;
		text-decoration-color: color-mix(in srgb, var(--danger) 60%, transparent);
	}
	.gr {
		white-space: nowrap;
		font-size: 0.74rem;
	}
	@media (prefers-reduced-motion: reduce) {
		.fill,
		.tick,
		.row {
			transition: none;
		}
	}
	@container sq (max-width: 1400px) {
		.race {
			--cols: 1.6rem minmax(0, 1.3fr) 8.2rem 5.3rem minmax(2.5rem, 0.5fr) 4.7rem;
		}
		.this {
			display: none;
		}
		.model {
			grid-template-columns: 1.5rem 3.7rem auto;
			gap: 0.2rem;
		}
		.bytes {
			font-size: 0.88rem;
		}
		.mult {
			padding: 0.05rem 0.25rem;
			font-size: 0.68rem;
		}
	}
	@container sq (max-width: 700px) {
		.race {
			/* No room for this ring's score on a phone: the name matters more. */
			--cols: 1.3rem minmax(0, 1fr) 3.3rem 4.4rem 0 0;
			--row-min: 2.5rem;
			--row: 2.5rem;
			padding: 0.4rem;
		}
		.head,
		.row {
			column-gap: 0.35rem;
		}
		.bar {
			visibility: hidden;
		}
		/* On a phone the model column is just the size; a seat that dropped shows it in amber. */
		.model {
			display: block;
		}
		.rung,
		.mult {
			display: none;
		}
		.model.dropped .bytes {
			color: var(--line);
		}
		.bytes {
			font-size: 0.8rem;
		}
		.ring,
		.head > :last-child {
			visibility: hidden;
		}
		.entry {
			display: none;
		}
		/* The name needs the room more than the face does; the border carries the zone. */
		.who :global(.avatar),
		.who > :global(:first-child) {
			display: none;
		}
		.name {
			font-size: 0.88rem;
		}
		.score {
			font-size: 0.92rem;
		}
	}
</style>
