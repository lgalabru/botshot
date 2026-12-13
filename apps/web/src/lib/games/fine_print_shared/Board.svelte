<script lang="ts">
	// The board: rank, seat, points with this heat's live points, the heat score, and the seat's
	// copies as a band from worst to best on one scale for every seat, a tick at the mean, a grey
	// tick for a copy whose last answer was late. A copied prompt is tagged COPY. A viewer can pin
	// a seat's prompt next to the leader's by choosing its row.
	import { flip } from 'svelte/animate';
	import { prefersReducedMotion } from 'svelte/motion';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import { bandPos, bandScale, pct, points, type BoardLine } from './view.ts';

	let {
		lines,
		phase,
		pinned = null,
		onpin = null,
		mySeatId = null,
		seatName,
		leaderId = null
	}: {
		lines: BoardLine[];
		phase: string;
		pinned?: string | null;
		/** Null: rows are not choosable (the broadcast, a replay still works). */
		onpin?: ((seatId: string) => void) | null;
		mySeatId?: string | null;
		seatName: (id: string | null) => string;
		/** The seat whose prompt is on the left. */
		leaderId?: string | null;
	} = $props();

	const m = $derived(bandScale(lines));
	const dense = $derived(lines.length > 9);
	const heat = $derived(phase === 'heat');
</script>

<section class={['board', { dense }]} aria-label="The board">
	<header>
		<h2>Board</h2>
		<span class="cols"><span>pts</span><span>{heat ? 'heat' : 'last'}</span></span>
	</header>
	<ol>
		{#each lines as l (l.seat_id)}
			{@const mean = l.score}
			<li animate:flip={{ duration: prefersReducedMotion.current ? 0 : 450 }} class={{ out: l.out, me: l.seat_id === mySeatId, pinned: pinned === l.seat_id, shown: leaderId === l.seat_id }} style:--c={seatColor(l.seat_id)}>
				<svelte:element
					this={onpin ? 'button' : 'div'}
					class="row"
					type={onpin ? 'button' : undefined}
					aria-pressed={onpin ? pinned === l.seat_id : undefined}
					title={onpin ? (pinned === l.seat_id ? 'Unpin this prompt' : 'Show this prompt beside the leader’s') : undefined}
					onclick={onpin ? () => onpin(l.seat_id) : undefined}
				>
					<span class="rank num">{l.rank}</span>
					<SeatAvatar seatId={l.seat_id} size={dense ? 20 : 26} out={l.out} />
					<span class="who">
						<span class="name">{l.name}</span>
						<span class="tags">
							{#if l.kind === 'crowd'}<span class="tag crowd">crowd</span>{/if}
							{#if l.copy}<span class="tag copy" title={`A copy of ${seatName(l.copyOf)}’s prompt`}>COPY{#if !dense}<span class="of"> · {seatName(l.copyOf)}</span>{/if}</span>{/if}
							{#if l.posted}<span class="tag new">posted</span>{:else if l.nextVersion != null}<span class="tag new">v{l.nextVersion} next</span>{/if}
							{#if l.out}<span class="tag outw">out</span>{/if}
							{#if !dense && l.kind !== 'crowd'}<span class="ver num">v{l.version}</span>{/if}
						</span>
					</span>
					<span class="pts num">{points(l.points)}{#if l.delta != null && heat}<small>+{points(l.delta)}</small>{/if}</span>
					<span class={['score', 'num', { up: (mean ?? 0) > 0.00005, down: (mean ?? 0) < -0.00005 }]}>{mean != null ? pct(mean) : '—'}</span>
					{#if heat && (l.band || l.copies.length)}
						<span class="band" aria-label={l.band ? `Copies from ${pct(l.band[0])} to ${pct(l.band[1])}` : 'Copies'}>
							<span class="zero"></span>
							{#if l.band}
								<span class="range" style:left="{bandPos(l.band[0], m) * 100}%" style:width="{Math.max(0.6, (bandPos(l.band[1], m) - bandPos(l.band[0], m)) * 100)}%"></span>
							{/if}
							{#each l.copies as c (c.k)}
								<span class={['copy', { late: c.late, bust: c.status === 'busted' }]} style:left="{bandPos(c.ret, m) * 100}%" title={`Copy ${c.k}: ${pct(c.ret)}${c.late ? ', last answer late' : ''}`}></span>
							{/each}
							{#if mean != null}<span class="mean" style:left="{bandPos(mean, m) * 100}%"></span>{/if}
						</span>
					{/if}
				</svelte:element>
			</li>
		{/each}
	</ol>
	{#if heat}<p class="key"><span class="k-range"></span> copies, worst to best · <span class="k-mean"></span> mean · <span class="k-late"></span> late</p>{/if}
</section>

<style>
	.board {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr) auto;
		gap: 0.35rem;
		min-height: 0;
		padding: 0.6rem 0.6rem 0.5rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		padding: 0 0.25rem;
	}
	h2 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.cols {
		display: grid;
		grid-template-columns: 3.4rem 4.6rem;
		text-align: right;
		font-size: 0.66rem;
		font-weight: 800;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		align-content: start;
		gap: 0.3rem;
		min-height: 0;
		overflow: hidden;
	}
	.dense ol {
		gap: 0.12rem;
	}
	.row {
		all: unset;
		box-sizing: border-box;
		width: 100%;
		display: grid;
		grid-template-columns: 1.3rem auto minmax(0, 1fr) 3.4rem 4.6rem;
		grid-template-areas:
			'rank av who pts score'
			'band band band band band';
		align-items: center;
		column-gap: 0.45rem;
		row-gap: 0.25rem;
		padding: 0.4rem 0.45rem 0.45rem;
		border-radius: 6px;
		background: color-mix(in srgb, var(--c) 7%, var(--surface-2));
		border-left: 3px solid var(--c);
		transition: background 0.3s;
	}
	.dense .row {
		grid-template-columns: 1.3rem auto minmax(0, 1fr) 6.5rem 2.8rem 4.2rem;
		grid-template-areas: 'rank av who band pts score';
		padding: 0.12rem 0.4rem;
		column-gap: 0.35rem;
	}
	button.row {
		cursor: pointer;
	}
	button.row:hover {
		background: color-mix(in srgb, var(--c) 14%, var(--surface-2));
	}
	button.row:focus-visible {
		outline: 2px solid var(--focus);
		outline-offset: 1px;
	}
	.pinned .row {
		box-shadow: inset 0 0 0 1px var(--fp);
		background: color-mix(in srgb, var(--fp) 14%, var(--surface-2));
	}
	.me .row {
		box-shadow: inset 0 0 0 1px var(--text-2);
	}
	.rank {
		grid-area: rank;
		font-weight: 850;
		color: var(--text-2);
		text-align: right;
	}
	.who {
		grid-area: who;
		display: grid;
		min-width: 0;
		line-height: 1.15;
	}
	.dense .who {
		display: flex;
		align-items: baseline;
		gap: 0.35rem;
	}
	.name {
		font-weight: 750;
		font-size: 0.98rem;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.dense .name {
		font-size: 0.85rem;
	}
	.tags {
		display: flex;
		gap: 0.3rem;
		align-items: center;
		min-width: 0;
		overflow: hidden;
		white-space: nowrap;
	}
	.tag {
		flex: none;
		font-size: 0.6rem;
		font-weight: 850;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		padding: 0.05rem 0.3rem;
		border-radius: 3px;
		max-width: 100%;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.tag.copy {
		flex: 0 1 auto;
		background: color-mix(in srgb, var(--warn) 22%, transparent);
		color: var(--warn);
		border: 1px solid color-mix(in srgb, var(--warn) 55%, transparent);
	}
	.tag.copy .of {
		text-transform: none;
		letter-spacing: 0;
		font-weight: 700;
	}
	.tag.crowd {
		background: color-mix(in srgb, var(--fp-crowd) 22%, transparent);
		color: var(--fp-crowd);
	}
	.tag.new {
		background: color-mix(in srgb, var(--fp-window) 22%, transparent);
		color: var(--fp-window);
	}
	.tag.outw {
		background: var(--bad-bg);
		color: var(--bad);
	}
	.ver {
		font-size: 0.7rem;
		color: var(--text-3);
		font-weight: 700;
	}
	.pts {
		grid-area: pts;
		text-align: right;
		font-family: var(--display);
		font-weight: 900;
		font-size: 1.25rem;
		line-height: 1;
	}
	.dense .pts {
		font-size: 0.95rem;
	}
	.pts small {
		display: block;
		font-size: 0.62rem;
		font-weight: 750;
		color: var(--up);
	}
	.dense .pts small {
		display: none;
	}
	.score {
		grid-area: score;
		text-align: right;
		font-weight: 800;
		font-size: 0.95rem;
		color: var(--text-2);
	}
	.dense .score {
		font-size: 0.8rem;
	}
	.score.up {
		color: var(--up);
	}
	.score.down {
		color: var(--down);
	}
	.band {
		grid-area: band;
		position: relative;
		height: 10px;
		border-radius: 5px;
		background: color-mix(in srgb, var(--surface-3) 80%, transparent);
	}
	.dense .band {
		height: 8px;
	}
	.zero {
		position: absolute;
		left: 50%;
		top: -2px;
		bottom: -2px;
		width: 1px;
		background: var(--axis);
	}
	.range {
		position: absolute;
		top: 1px;
		bottom: 1px;
		border-radius: 4px;
		background: color-mix(in srgb, var(--c) 55%, transparent);
		transition:
			left 0.5s ease,
			width 0.5s ease;
	}
	.copy {
		position: absolute;
		top: 2px;
		width: 6px;
		height: 6px;
		margin-left: -3px;
		border-radius: 50%;
		background: var(--c);
		box-shadow: 0 0 0 1px rgba(0, 0, 0, 0.5);
		transition: left 0.5s ease;
	}
	.dense .copy {
		top: 1px;
	}
	.copy.late {
		top: -3px;
		width: 3px;
		height: 16px;
		margin-left: -1.5px;
		border-radius: 1px;
		background: var(--text-3);
	}
	.copy.bust {
		background: var(--bad);
	}
	.mean {
		position: absolute;
		top: -4px;
		bottom: -4px;
		width: 3px;
		margin-left: -1.5px;
		border-radius: 1px;
		background: var(--text);
		transition: left 0.5s ease;
	}
	.out .row {
		opacity: 0.5;
	}
	.key {
		margin: 0;
		padding: 0 0.25rem;
		font-size: 0.68rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.key span {
		display: inline-block;
		vertical-align: middle;
	}
	.k-range {
		width: 14px;
		height: 7px;
		border-radius: 3px;
		background: var(--text-3);
	}
	.k-mean {
		width: 3px;
		height: 11px;
		background: var(--text);
	}
	.k-late {
		width: 3px;
		height: 11px;
		background: var(--text-3);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	@media (prefers-reduced-motion: reduce) {
		.range,
		.copy,
		.mean,
		.row {
			transition: none;
		}
	}
</style>
