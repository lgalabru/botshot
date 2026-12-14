<script lang="ts">
	// The cut and the swap take the middle of the screen while they last. The cut: the ring's final
	// scores with the line drawn and the seats below it struck out. The swap: the cap halves and
	// every survivor's model shrinks from the size it ran to the size it runs next.
	import { prefersReducedMotion } from 'svelte/motion';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { SqPublic } from './types.ts';
	import { cutRows, goesWords, kib, signedCredits } from './view.ts';

	let {
		kind,
		pub,
		seatName,
		bytesOf
	}: {
		kind: 'cut' | 'swap';
		pub: SqPublic;
		seatName: (id: string | null) => string;
		bytesOf: (seatId: string, rung: number) => number | null;
	} = $props();

	const still = $derived(prefersReducedMotion.current);
	const cut = $derived(pub.last_cut);
	const rows = $derived(cut ? cutRows(cut, (id) => seatName(id)) : []);
	const swap = $derived(pub.swap);
	const shrink = $derived(
		(swap?.seats ?? []).map((s) => {
			const held = s.from_rung != null && s.from_rung === s.to_rung;
			const from = held ? s.bytes : ((s.from_rung != null ? bytesOf(s.seat_id, s.from_rung) : null) ?? swap!.from_bytes);
			return { ...s, held, from, to: s.bytes };
		})
	);
	const top = $derived(Math.max(1, swap?.from_bytes ?? 1));
	// The two circles' radii, as the gauge draws them: area is size.
	const rFrom = $derived(swap ? 46 : 0);
	const rTo = $derived(swap ? 46 * Math.sqrt(swap.to_bytes / Math.max(1, swap.from_bytes)) : 0);
</script>

<div class={['curtain', kind, { still }]} role="status" aria-live="polite">
	{#if kind === 'cut' && cut}
		<header>
			<span class="eyebrow">Ring {cut.ring} ends</span>
			<h2>{cut.seat_ids.length ? `${goesWords(cut.seat_ids.length).replace(/ go(es)?$/, '')} cut` : 'Nobody cut'}</h2>
			{#if cut.line != null}<span class="sub">Line at <b class="num">{signedCredits(cut.line)}</b></span>{/if}
		</header>
		<ol class={['cutrows', { tight: rows.length > 10 }]}>
			{#each rows as r, i (r.seat_id)}
				{@const firstCut = r.cut && (i === 0 || !rows[i - 1].cut)}
				<li class={{ gone: r.cut, first: firstCut }} style:--c={seatColor(r.seat_id)} style:--i={i}>
					{#if firstCut}<span class="rule"><span>cut line{cut.line != null ? ` ${signedCredits(cut.line)}` : ''}</span></span>{/if}
					<span class="pos num">{i + 1}</span>
					<SeatAvatar seatId={r.seat_id} size={rows.length > 10 ? 18 : 24} out={r.cut} />
					<span class="nm">{r.name}</span>
					<span class="sc num">{signedCredits(r.score)}</span>
					<span class="verdict">{r.cut ? '✕ cut' : 'through'}</span>
				</li>
			{/each}
		</ol>
	{:else if kind === 'swap' && swap}
		<header class="swaphead">
			<svg class="circles" viewBox="0 0 100 100" aria-hidden="true">
				<circle class="old" cx="50" cy="50" r={rFrom} />
				<circle class="new" cx="50" cy="50" r={rTo} style:--from="{rFrom}px" style:--to="{rTo}px" />
			</svg>
			<div>
				<span class="eyebrow">The swap · ring {swap.ring} next</span>
				<h2>Cap halves</h2>
				<span class="big num">{kib(swap.from_bytes)} <span class="arrow">→</span> <b>{kib(swap.to_bytes)}</b></span>
			</div>
		</header>
		<ol class={['swaprows', { tight: shrink.length > 10 }]}>
			{#each shrink as s, i (s.seat_id)}
				<li style:--c={seatColor(s.seat_id)} style:--i={i}>
					<SeatAvatar seatId={s.seat_id} size={shrink.length > 10 ? 18 : 22} />
					<span class="nm">{seatName(s.seat_id)}</span>
					<span class="track" aria-hidden="true">
						<i style:--from="{(s.from / top) * 100}%" style:--to="{(s.to / top) * 100}%" class={{ held: s.held }}></i>
					</span>
					<span class="sz num">
						{#if s.held}<b>{kib(s.to)}</b> <small>dropped already</small>{:else if s.to_rung == null}<b class="dark">dark</b>{:else}{kib(s.from)} → <b>{kib(s.to)}</b>{/if}
					</span>
				</li>
			{/each}
		</ol>
	{/if}
</div>

<style>
	.curtain {
		position: absolute;
		inset: 0;
		z-index: 5;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.6rem;
		padding: 0.9rem 1.2rem;
		border-radius: var(--radius);
		background: linear-gradient(180deg, color-mix(in srgb, var(--edge) 10%, var(--stage-bg)), var(--stage-bg) 30%);
		border: 2px solid var(--edge);
		box-shadow: 0 0 40px color-mix(in srgb, var(--edge) 30%, transparent);
		overflow: hidden;
		animation: rise 0.35s cubic-bezier(0.2, 0.9, 0.3, 1) both;
	}
	.cut {
		--edge: var(--danger);
	}
	.swap {
		--edge: var(--line);
	}
	header {
		display: flex;
		align-items: baseline;
		gap: 0.9rem;
		flex-wrap: wrap;
	}
	.eyebrow {
		font-size: 0.75rem;
		font-weight: 850;
		letter-spacing: 0.18em;
		text-transform: uppercase;
		color: var(--edge);
	}
	h2 {
		margin: 0;
		font-family: var(--display);
		font-size: 2.6rem;
		font-weight: 900;
		line-height: 1;
		text-transform: uppercase;
		letter-spacing: 0.04em;
	}
	.sub {
		font-size: 1.15rem;
		color: var(--text-2);
	}
	.sub b {
		color: var(--danger);
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		align-content: start;
		gap: 0.3rem;
		min-height: 0;
	}
	.cutrows li {
		position: relative;
		display: grid;
		grid-template-columns: 1.6rem auto minmax(0, 1fr) 6rem 5.5rem;
		align-items: center;
		gap: 0.6rem;
		padding: 0.3rem 0.6rem;
		border-radius: var(--radius-sm);
		background: color-mix(in srgb, var(--safe) 10%, transparent);
		animation: slide 0.4s calc(var(--i) * 60ms) both;
	}
	.cutrows.tight li {
		padding: 0.12rem 0.5rem;
	}
	.cutrows li.first {
		margin-top: 1.3rem;
	}
	.cutrows li.gone {
		background: color-mix(in srgb, var(--danger) 24%, transparent);
	}
	.rule {
		position: absolute;
		left: 0;
		right: 0;
		top: -1.15rem;
		display: grid;
		place-items: center;
		border-top: 2px dashed var(--danger);
		transform: translateY(0.55rem);
	}
	.rule span {
		transform: translateY(-0.6rem);
		padding: 0 0.6rem;
		border-radius: 999px;
		background: var(--danger);
		color: #fff;
		font-size: 0.7rem;
		font-weight: 850;
		letter-spacing: 0.1em;
		text-transform: uppercase;
	}
	.pos {
		font-weight: 900;
		color: var(--text-3);
	}
	.nm {
		font-weight: 800;
		font-size: 1.05rem;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.gone .nm {
		text-decoration: line-through;
		text-decoration-color: var(--danger);
		color: #ffb3ad;
	}
	.sc {
		text-align: right;
		font-weight: 900;
		font-size: 1.05rem;
	}
	.verdict {
		text-align: right;
		font-size: 0.78rem;
		font-weight: 850;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--safe);
	}
	.gone .verdict {
		color: var(--danger);
	}
	.swaphead {
		align-items: center;
		flex-wrap: nowrap;
	}
	.circles {
		width: 6.5rem;
		height: 6.5rem;
		flex: none;
		overflow: visible;
	}
	.circles .old {
		fill: none;
		stroke: color-mix(in srgb, var(--danger) 60%, transparent);
		stroke-width: 1.5;
		stroke-dasharray: 4 3;
	}
	.circles .new {
		fill: color-mix(in srgb, var(--line) 30%, transparent);
		stroke: var(--line);
		stroke-width: 2.5;
		animation: squeeze 1.4s 0.3s cubic-bezier(0.5, 0, 0.2, 1) both;
	}
	.big {
		display: block;
		margin-top: 0.2rem;
		font-family: var(--display);
		font-size: 1.9rem;
		font-weight: 900;
		color: var(--text-2);
	}
	.big b {
		color: var(--line);
	}
	.arrow {
		color: var(--text-3);
	}
	.swaprows li {
		display: grid;
		grid-template-columns: auto minmax(0, 14rem) minmax(0, 1fr) 11rem;
		align-items: center;
		gap: 0.6rem;
		padding: 0.25rem 0.5rem;
		border-radius: var(--radius-sm);
		background: color-mix(in srgb, var(--c) 8%, transparent);
	}
	.swaprows.tight li {
		padding: 0.1rem 0.5rem;
	}
	.track {
		position: relative;
		height: 0.8rem;
		border-radius: 999px;
		background: color-mix(in srgb, var(--text-3) 14%, transparent);
		overflow: hidden;
	}
	.track i {
		position: absolute;
		inset: 0 auto 0 0;
		border-radius: 999px;
		background: var(--c);
		width: var(--to);
		animation: shrink 1.4s calc(0.4s + var(--i) * 70ms) cubic-bezier(0.5, 0, 0.2, 1) both;
	}
	.track i.held {
		animation: none;
		opacity: 0.7;
	}
	.sz {
		text-align: right;
		font-size: 0.95rem;
		color: var(--text-2);
		white-space: nowrap;
	}
	.sz b {
		color: var(--text);
		font-size: 1.05rem;
	}
	.sz small {
		font-size: 0.72rem;
		color: var(--line);
	}
	.dark {
		color: var(--danger);
	}
	@keyframes rise {
		from {
			opacity: 0;
			transform: translateY(12px) scale(0.98);
		}
	}
	@keyframes slide {
		from {
			opacity: 0;
			transform: translateX(-16px);
		}
	}
	@keyframes shrink {
		from {
			width: var(--from);
		}
		to {
			width: var(--to);
		}
	}
	@keyframes squeeze {
		from {
			r: var(--from);
		}
		to {
			r: var(--to);
		}
	}
	.still,
	.still li,
	.still .track i,
	.still .circles .new {
		animation: none;
	}
	@container sq (max-width: 700px) {
		.curtain {
			position: relative;
			inset: auto;
			padding: 0.6rem;
		}
		h2 {
			font-size: 1.7rem;
		}
		.swaprows li {
			grid-template-columns: auto minmax(0, 1fr) 7.5rem;
		}
		.track {
			display: none;
		}
		.cutrows li {
			grid-template-columns: 1.2rem auto minmax(0, 1fr) 4.5rem 3.5rem;
			gap: 0.35rem;
		}
	}
</style>
