<script lang="ts">
	// One market: symbol, mark and its minute's move, a short sparkline, how it looks, and a dot
	// for each desk with agents there. An announced change makes the tile flash and count down;
	// a halt shows its countdown to the reopening, a gap its size, a listing arrives with a glow.
	import Sparkline from '../../show/Sparkline.svelte';
	import type { MarketView } from './types.ts';
	import type { TileState } from './view.ts';
	import { deskColor, deskDots, kindWord, LOOK_ICON, LOOK_SHORT, LOOK_WORDS, markText, pct, ROLE_SHORT, secs } from './view.ts';

	let {
		m,
		state,
		spark,
		over,
		selected = false,
		mine = null,
		onpick = null
	}: {
		m: MarketView;
		state: TileState;
		spark: number[];
		over: boolean;
		/** The console's pick. */
		selected?: boolean;
		/** The console's own desk: its dots are drawn larger. */
		mine?: string | null;
		/** Makes the tile a button (the console). */
		onpick?: (() => void) | null;
	} = $props();

	const dots = $derived(deskDots(m));
	const up = $derived(m.change_60s > 0);
	const tone = $derived(m.look === 'trending_up' ? 'up' : m.look === 'trending_down' ? 'down' : m.look);
	const flashing = $derived(!over && state.coming != null);
	const lineColor = $derived(m.change_60s > 0.05 ? 'var(--up)' : m.change_60s < -0.05 ? 'var(--down)' : 'var(--text-2)');
</script>

<svelte:element
	this={onpick ? 'button' : 'div'}
	type={onpick ? 'button' : undefined}
	class={['tile', m.status, tone, { flashing, fresh: state.fresh && !over, selected, gapped: state.gap != null && !over, pick: !!onpick }]}
	onclick={onpick ?? undefined}
	aria-pressed={onpick ? selected : undefined}
	aria-label="{m.sym} {m.name}: {LOOK_WORDS[m.look]}{state.coming ? `, ${kindWord(state.coming.kind)} in ${secs(state.coming.inMs)}` : ''}"
	title="{m.name} · {m.sector} · {m.book} book{m.pair ? ` · pair ${m.pair}` : ''}"
	role={onpick ? undefined : 'group'}
>
	<div class="top">
		<span class="sym">{m.sym}</span>
		{#if m.book === 'thin'}<span class="thin" title="A thin book: wide spread">thin</span>{/if}
		<span class="dots" aria-label={dots.length ? `Desks here: ${dots.map((d) => d.desk).join(', ')}` : 'No desk here'}>
			{#each dots as d (d.desk)}
				<span class={['dot', { mine: mine === d.desk }]} style:--c={deskColor(d.desk)} title="Desk {d.desk}: {d.roles.map((r) => ROLE_SHORT[r]).join(' ')}">{d.desk}{#if d.roles.length > 1}<sub>{d.roles.length}</sub>{/if}</span>
			{/each}
		</span>
	</div>
	<div class="mid">
		<span class="mark num">{markText(m.mark)}</span>
		<span class={['chg', 'num', up ? 'up' : m.change_60s < 0 ? 'down' : '']}>{m.status === 'unlisted' ? '' : pct(m.change_60s)}</span>
	</div>
	<div class="spark">
		{#if spark.length > 1 && m.status !== 'unlisted'}<Sparkline values={spark} width={112} height={26} color={lineColor} />{/if}
	</div>
	{#if m.status !== 'unlisted'}
		<!-- A chip sits where the look is; the look steps aside rather than hide under it. -->
		<div class={['foot', { chipped: !over && m.status === 'trading' && (state.coming || state.gap != null || state.landed) }]}>
			<span class={['look', tone]}><i aria-hidden="true">{LOOK_ICON[m.look]}</i>{LOOK_SHORT[m.look]}</span>
		</div>
	{/if}

	{#if !over}
		{#if m.status === 'halted'}
			<div class="over halt" role="status"><b>Halted</b>{#if state.haltLeftMs != null}<span class="num">reopens {secs(state.haltLeftMs)}</span>{/if}</div>
		{:else if m.status === 'unlisted'}
			<div class="over unlisted">{#if state.coming?.kind === 'listing'}<b>Lists in</b><span class="num big">{secs(state.coming.inMs)}</span>{:else}<b>Not listed</b><span>a listing comes later</span>{/if}</div>
		{:else if state.coming}
			<div class={['chip', 'coming', state.coming.kind]} role="status">{kindWord(state.coming.kind)} <span class="num">{secs(state.coming.inMs)}</span></div>
		{:else if state.gap != null}
			<div class={['chip', 'gap', state.gap < 0 ? 'down' : 'up']} role="status">Gap {pct(state.gap, 1)}</div>
		{:else if state.landed}
			<div class={['chip', 'landed', state.landed.kind]} role="status">{state.landed.text}</div>
		{/if}
	{/if}
</svelte:element>

<style>
	.tile {
		position: relative;
		display: grid;
		grid-template-rows: auto auto minmax(0, 1fr) auto;
		gap: 0.05rem;
		padding: 0.3rem 0.4rem 0.28rem;
		border-radius: 8px;
		background: var(--surface-2);
		border: 1px solid var(--stage-line);
		border-bottom: 3px solid var(--lc, var(--stage-line));
		min-width: 0;
		min-height: 0;
		/* clip, not hidden: a hidden box can still be scrolled sideways by focus and shift its text. */
		overflow: clip;
		text-align: left;
		container: tile / inline-size;
		color: inherit;
		font: inherit;
		box-sizing: border-box;
	}
	.tile.pick {
		cursor: pointer;
	}
	.tile.pick:hover {
		border-color: var(--text-3);
	}
	.tile.selected {
		outline: 2px solid var(--desk-accent);
		outline-offset: 1px;
		background: color-mix(in srgb, var(--desk-accent) 14%, var(--surface-2));
	}
	.tile.up {
		--lc: var(--up);
	}
	.tile.down {
		--lc: var(--down);
	}
	.tile.volatile {
		--lc: #c58cff;
	}
	.tile.ranging {
		--lc: color-mix(in srgb, var(--text-3) 60%, transparent);
	}
	.tile.halted {
		--lc: var(--down);
	}
	.tile.unlisted {
		background: repeating-linear-gradient(135deg, var(--surface-2) 0 8px, color-mix(in srgb, var(--surface-2) 70%, var(--stage-bg)) 8px 16px);
	}
	.tile.flashing {
		animation: flash 0.9s ease-in-out infinite alternate;
	}
	.tile.fresh {
		box-shadow: 0 0 0 2px var(--up), 0 0 18px color-mix(in srgb, var(--up) 45%, transparent);
	}
	.tile.gapped {
		animation: jolt 0.5s ease-out 1;
	}
	.top {
		display: flex;
		align-items: baseline;
		gap: 0.25rem;
		min-width: 0;
	}
	.sym {
		font-family: var(--display);
		font-weight: 900;
		font-size: 0.98rem;
		letter-spacing: 0.02em;
	}
	.thin {
		font-size: 0.55rem;
		font-weight: 800;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--text-3);
	}
	.mid {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 0.2rem;
	}
	.chg {
		font-size: 0.68rem;
		font-weight: 800;
		white-space: nowrap;
	}
	.mark {
		font-size: 0.86rem;
		font-weight: 750;
		color: var(--text-2);
		line-height: 1.1;
	}
	.spark {
		min-height: 0;
		overflow: hidden;
	}
	.spark :global(svg) {
		width: 100%;
		height: 100%;
		max-height: 26px;
	}
	.foot {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.2rem;
		min-width: 0;
	}
	.look {
		display: inline-flex;
		align-items: center;
		gap: 0.15rem;
		font-size: 0.6rem;
		font-weight: 800;
		letter-spacing: 0.04em;
		text-transform: uppercase;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
	}
	.look i {
		font-style: normal;
	}
	.look.up {
		color: var(--up);
	}
	.look.down {
		color: var(--down);
	}
	.look.volatile {
		color: #c58cff;
	}
	.dots {
		display: flex;
		gap: 0;
		flex: none;
		margin-left: auto;
		align-self: center;
	}
	.dot {
		display: grid;
		place-items: center;
		min-width: 0.95rem;
		height: 0.95rem;
		padding: 0 2px;
		border-radius: 999px;
		background: var(--c);
		color: #0b0e13;
		font-size: 0.55rem;
		font-weight: 900;
		line-height: 1;
		box-shadow: 0 0 0 1.5px var(--surface-2);
	}
	.dot.mine {
		box-shadow: 0 0 0 2px var(--text);
	}
	/* Overlapped like a stack, so four desks fit beside a thin book's tag. */
	.dot + .dot {
		margin-left: -0.22rem;
	}
	.foot.chipped .look {
		visibility: hidden;
	}
	.dot sub {
		font-size: 0.45rem;
		vertical-align: baseline;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--down);
	}
	.over {
		position: absolute;
		inset: 1.45rem 0.3rem 0.3rem;
		display: grid;
		place-content: center;
		justify-items: center;
		gap: 0.05rem;
		border-radius: 6px;
		text-align: center;
		font-size: 0.64rem;
		line-height: 1.15;
	}
	.over b {
		font-size: 0.72rem;
		font-weight: 900;
		letter-spacing: 0.12em;
		text-transform: uppercase;
	}
	.over.halt {
		background: color-mix(in srgb, var(--down) 82%, #000);
		color: #fff;
	}
	.over.unlisted {
		background: color-mix(in srgb, var(--stage-bg) 75%, transparent);
		color: var(--text-2);
	}
	.over .big {
		font-size: 1rem;
		font-weight: 900;
		color: var(--up);
	}
	.chip {
		position: absolute;
		bottom: 0.3rem;
		right: 0.3rem;
		max-width: calc(100% - 0.6rem);
		box-sizing: border-box;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		padding: 0.05rem 0.35rem;
		border-radius: 4px;
		font-size: 0.6rem;
		font-weight: 900;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		white-space: nowrap;
		color: #0b0e13;
		background: var(--warn);
	}
	.chip.halt {
		background: var(--down);
		color: #fff;
	}
	.chip.gap.down {
		background: var(--down);
		color: #fff;
	}
	.chip.gap.up {
		background: var(--up);
	}
	.chip.landed {
		background: var(--text-2);
	}
	.chip.landed.listed {
		background: var(--up);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	@keyframes flash {
		from {
			border-color: var(--stage-line);
			box-shadow: none;
		}
		to {
			border-color: var(--warn);
			box-shadow: 0 0 14px color-mix(in srgb, var(--warn) 40%, transparent);
		}
	}
	@keyframes jolt {
		0% {
			transform: translateY(-3px);
		}
		100% {
			transform: none;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.tile.flashing {
			animation: none;
			border-color: var(--warn);
		}
		.tile.gapped {
			animation: none;
		}
	}
	/* The console's narrow tiles: the thin tag goes (the title still says it), chips shrink. */
	@container tile (max-width: 110px) {
		.thin {
			display: none;
		}
		.chip {
			font-size: 0.55rem;
			padding: 0.05rem 0.25rem;
		}
		.chg {
			font-size: 0.62rem;
		}
		/* Price and change do not fit side by side: the change drops under the price, not off the tile. */
		.mid {
			flex-wrap: wrap;
			row-gap: 0;
		}
		.over span:not(.num) {
			display: none;
		}
	}
</style>
