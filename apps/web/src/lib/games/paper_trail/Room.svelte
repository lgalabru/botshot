<script lang="ts">
	// The room: the readers' pooled map, companies down the side and outcomes across, each cell
	// shaded from the prior (dark) to the line (full) so suspicion is seen gathering. A cell over
	// the line glows red with its hold filling towards the bust; a company whose story broke is
	// struck through with its event. Only a broken story or the reveal's flip marks a cell true.
	import type { Phase, PtPublic } from './types.ts';
	import { jumpText, OUTCOMES, pct, price, prob, secs, SHORT, type RoomRow } from './view.ts';

	let {
		rows,
		pub,
		phase,
		compact = false,
		title = 'The room'
	}: {
		rows: RoomRow[];
		pub: PtPublic;
		phase: Phase;
		/** A phone: smaller cells, no company names. */
		compact?: boolean;
		title?: string;
	} = $props();

	const jumps = $derived(OUTCOMES.map((o) => (o === 'none' ? null : (pub.menu.find((m) => m.event === o)?.jump_pct ?? null))));
	const quiet = $derived(phase === 'warmup');
	// The phone's columns are about 35 px: the stage's words do not fit, these do.
	const TINY: Record<string, string> = { none: 'None', ipo_filing: 'IPO', product_launch: 'Lnch', earnings_beat: 'Beat', earnings_miss: 'Miss', merger: 'Mrgr', recall: 'Rcll' };
</script>

<section class={['room', { compact }]} aria-label="The room: the readers' pooled belief">
	<header>
		<h3>{title}</h3>
		<span class="key">
			<span class="ramp" aria-hidden="true"></span>
			<span class="num">{compact ? `cells in % · line ${prob(pub.threshold)}` : `prior ${prob(pub.prior[1])} → line ${prob(pub.threshold)}`}</span>
		</span>
	</header>
	<div class="grid" role="table">
		<div class="row head" role="row">
			<span class="co" role="columnheader">{quiet ? 'Warm-up: no insiders yet' : ''}</span>
			{#each OUTCOMES as o, i (o)}
				<span class={['oh', { none: i === 0 }]} role="columnheader">
					<b title={SHORT[o]}>{compact ? TINY[o] : SHORT[o]}</b>
					{#if jumps[i] != null}<small class={['num', (jumps[i] ?? 0) < 0 ? 'down' : 'up']}>{compact ? jumpText(jumps[i] ?? 0).replace(' %', '') : jumpText(jumps[i] ?? 0)}</small>{:else}<small>&nbsp;</small>{/if}
				</span>
			{/each}
		</div>
		{#each rows as r (r.company)}
			<div class={['row', { broke: r.story != null, flipped: r.truth != null }]} role="row">
				<span class="co" role="rowheader">
					<b>{r.ticker}</b>
					{#if r.story}<small class="broke">Broke · {SHORT[r.story.event]}</small>{:else if !compact}<small class="name">{r.name}</small>{/if}
					<small class={['num', 'px', r.changePct > 0 ? 'up' : r.changePct < 0 ? 'down' : '']}>{price(r.price)} <span>{pct(r.changePct)}</span></small>
				</span>
				{#each r.cells as cell (cell.outcome)}
					<span class={['cell', cell.state, { none: cell.outcome === 0 }]} role="cell" style:--h={cell.heat} style:--hold={cell.holdShare}>
						{#if cell.state === 'broken'}
							<span class="tag">Busted</span>
						{:else if cell.state === 'true'}
							<span class="tag">{cell.outcome === 0 ? 'No news' : 'True'}</span>
						{:else if cell.state === 'false-alarm'}
							<span class="tag">Wrong</span>
						{/if}
						<span class="p num">{compact ? prob(cell.p).replace(' %', '') : prob(cell.p)}</span>
						{#if cell.state === 'hot'}
							<span class="hold" aria-hidden="true"><i></i></span>
							<span class="timer num">{secs(cell.overMs ?? 0)}</span>
						{/if}
					</span>
				{/each}
				{#if r.story}<span class="strike" aria-hidden="true"></span>{/if}
			</div>
		{/each}
	</div>
</section>

<style>
	.room {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.5rem;
		padding: 0.7rem 0.8rem 0.8rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-height: 0;
		min-width: 0;
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.8rem;
		min-width: 0;
	}
	h3 {
		margin: 0;
		font-size: 0.8rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
	}
	.key {
		display: flex;
		align-items: center;
		gap: 0.45rem;
		font-size: 0.74rem;
		color: var(--text-3);
		white-space: nowrap;
	}
	.ramp {
		width: 4.5rem;
		height: 0.55rem;
		border-radius: 99px;
		background: linear-gradient(90deg, var(--pt-cold), var(--pt-heat) 85%, var(--pt-red));
	}
	.grid {
		display: grid;
		grid-template-rows: auto repeat(6, minmax(0, 1fr));
		gap: 0.3rem;
		min-height: 0;
	}
	.row {
		position: relative;
		display: grid;
		grid-template-columns: minmax(0, 7.6rem) minmax(0, 0.9fr) repeat(6, minmax(0, 1fr));
		gap: 0.3rem;
		min-height: 0;
	}
	.compact .row {
		grid-template-columns: minmax(0, 4.4rem) repeat(7, minmax(0, 1fr));
		gap: 0.18rem;
	}
	.compact .strike {
		left: 4.6rem;
	}
	.co {
		display: grid;
		align-content: center;
		gap: 0.05rem;
		min-width: 0;
		padding-right: 0.2rem;
	}
	.co b {
		font-family: var(--display);
		font-size: 1.15rem;
		font-weight: 900;
		letter-spacing: 0.03em;
		line-height: 1;
	}
	.compact .co b {
		font-size: 0.86rem;
	}
	.co small {
		font-size: 0.7rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.co .px {
		color: var(--text-2);
		font-weight: 700;
	}
	.compact .co .px span {
		display: none;
	}
	.px span {
		font-weight: 600;
	}
	.up,
	.px.up span {
		color: var(--up);
	}
	.down,
	.px.down span {
		color: var(--down);
	}
	.head .co {
		font-size: 0.68rem;
		color: var(--text-3);
		align-self: end;
	}
	.oh {
		display: grid;
		justify-items: center;
		align-content: end;
		gap: 0.05rem;
		min-width: 0;
		text-align: center;
	}
	.oh b {
		font-size: 0.76rem;
		font-weight: 850;
		letter-spacing: 0.04em;
		text-transform: uppercase;
		white-space: nowrap;
	}
	.compact .oh b {
		font-size: 0.5rem;
		letter-spacing: 0;
		white-space: normal;
		line-height: 1.05;
	}
	.oh small {
		font-size: 0.72rem;
		font-weight: 800;
	}
	.compact .oh small {
		font-size: 0.5rem;
		white-space: nowrap;
	}
	.oh.none b {
		color: var(--text-3);
	}
	.cell {
		position: relative;
		display: grid;
		place-content: center;
		justify-items: center;
		border-radius: 0.4rem;
		min-height: 0;
		min-width: 0;
		background: color-mix(in srgb, var(--pt-heat) calc(var(--h) * 78%), var(--pt-cold));
		border: 1px solid color-mix(in srgb, var(--pt-heat) calc(var(--h) * 60%), transparent);
		transition:
			background-color 0.7s ease,
			border-color 0.7s ease;
		overflow: hidden;
	}
	.cell.none {
		background: color-mix(in srgb, #8b95a8 calc(var(--h) * 22%), var(--pt-cold));
		border-color: transparent;
	}
	.p {
		font-size: 0.95rem;
		font-weight: 800;
		color: color-mix(in srgb, #fff calc(40% + var(--h) * 60%), var(--text-3));
	}
	.compact .p {
		font-size: 0.66rem;
	}
	.none .p {
		color: var(--text-3);
		font-weight: 700;
	}
	.cell.warm {
		border-color: var(--pt-amber);
	}
	.cell.hot {
		background: color-mix(in srgb, var(--pt-red) 70%, #2a0a0c);
		border: 2px solid #ffb4b0;
		box-shadow:
			0 0 18px color-mix(in srgb, var(--pt-red) 80%, transparent),
			inset 0 0 12px rgba(255, 255, 255, 0.15);
		animation: glow 1.1s ease-in-out infinite alternate;
		z-index: 1;
	}
	.cell.hot .p {
		color: #fff;
		font-size: 1.1rem;
		padding-top: 0.35rem;
	}
	.compact .cell.hot .p {
		font-size: 0.72rem;
		padding-top: 0;
	}
	.hold {
		position: absolute;
		inset: auto 0 0 0;
		height: 0.32rem;
		background: rgba(0, 0, 0, 0.35);
	}
	.hold i {
		display: block;
		height: 100%;
		width: calc(var(--hold) * 100%);
		background: #fff;
		transition: width 0.25s linear;
	}
	/* In the corner, so a short cell keeps both the value and the hold readable. */
	.timer {
		position: absolute;
		top: 0.1rem;
		right: 0.25rem;
		font-size: 0.66rem;
		font-weight: 800;
		line-height: 1;
		color: #ffe2e0;
	}
	.compact .timer {
		display: none;
	}
	.tag {
		line-height: 1;
		text-align: center;
		font-size: 0.56rem;
		font-weight: 900;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		white-space: nowrap;
	}
	.compact .tag {
		display: none;
	}
	.cell.broken {
		background: var(--pt-red);
		border: 2px solid #fff;
	}
	.cell.broken .p,
	.cell.broken .tag {
		color: #fff;
	}
	.cell.true {
		background: color-mix(in srgb, var(--gold) 85%, #000);
		border: 2px solid #fff3c4;
		box-shadow: 0 0 16px color-mix(in srgb, var(--gold) 70%, transparent);
		animation: flip 0.6s cubic-bezier(0.2, 0.9, 0.3, 1.3) both;
	}
	.cell.true .p,
	.cell.true .tag {
		color: var(--gold-ink);
	}
	.cell.true.none {
		background: color-mix(in srgb, #8b95a8 45%, var(--pt-cold));
		border-color: #c7cfdc;
		box-shadow: none;
	}
	.cell.true.none .p,
	.cell.true.none .tag {
		color: #fff;
	}
	.cell.false-alarm {
		background: repeating-linear-gradient(135deg, #3a2a2a 0 6px, #2a2020 6px 12px);
		border: 1px dashed var(--pt-red);
	}
	.cell.false-alarm .tag {
		color: #ffb4b0;
	}
	.row.flipped:not(.broke) .cell:not(.true):not(.false-alarm) {
		opacity: 0.45;
	}
	.strike {
		position: absolute;
		left: 7.9rem;
		right: 0;
		top: 50%;
		height: 3px;
		background: var(--pt-red);
		box-shadow: 0 0 8px var(--pt-red);
		pointer-events: none;
		z-index: 2;
		transform-origin: left;
		animation: strike 0.5s ease-out both;
	}
	.co .broke {
		color: #ffb4b0;
		font-weight: 800;
		text-transform: uppercase;
		letter-spacing: 0.04em;
	}
	@keyframes glow {
		from {
			box-shadow: 0 0 8px color-mix(in srgb, var(--pt-red) 60%, transparent);
		}
		to {
			box-shadow: 0 0 22px color-mix(in srgb, var(--pt-red) 95%, transparent);
		}
	}
	@keyframes flip {
		from {
			transform: rotateX(90deg);
		}
		to {
			transform: none;
		}
	}
	@keyframes strike {
		from {
			transform: scaleX(0);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.cell,
		.cell.hot,
		.cell.true,
		.strike,
		.hold i {
			animation: none;
			transition: none;
		}
	}
</style>
