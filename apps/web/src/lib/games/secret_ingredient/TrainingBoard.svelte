<script lang="ts">
	// The kitchens during training, best val first: rank and movement since the last tasting, the
	// kitchen, its val, its current model's size, shape and weight count, uploads passed and
	// failed, and how long since its last upload. A kitchen with no passing model says so. At the
	// buzzer every row turns into a locked tag with the digest of the model that will trade.
	import { flip } from 'svelte/animate';
	import { prefersReducedMotion } from 'svelte/motion';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { SiSettings } from './types.ts';
	import { agoText, kib, short, valText, weights, type TrainingRow } from './view.ts';

	let {
		rows,
		settings,
		locked,
		mySeatId = null,
		dense = false
	}: {
		rows: TrainingRow[];
		settings: SiSettings;
		/** The buzzer: rows are locked tags. */
		locked: boolean;
		mySeatId?: string | null;
		dense?: boolean;
	} = $props();

	const ARROW = { up: '▲', down: '▼', same: '', new: '★' } as const;
	const capShare = (b: number) => Math.min(1, b / Math.max(1, settings.max_model_bytes));
	const dur = $derived(prefersReducedMotion.current ? 0 : 450);
</script>

<section class={['board', { dense, locked }]} aria-label="The kitchens by val">
	<div class="hd" aria-hidden="true">
		<span>#</span><span></span><span>Kitchen</span><span class="r">Val</span>
		{#if locked}
			<span class="span2">Locked for service</span>
		{:else}
			<span>Current model</span><span class="r">Uploads</span><span class="r">Last</span>
		{/if}
	</div>
	<ol>
		{#each rows as r (r.seat.seat_id)}
			{@const s = r.seat}
			{@const none = r.val == null}
			<li
				animate:flip={{ duration: dur }}
				class={['row', { mine: s.seat_id === mySeatId, bench: r.benchmark, none, out: r.out, lockrow: locked, dark: locked && !s.locked }]}
				style:--c={seatColor(s.seat_id)}
			>
				<span class="rank num">{r.out ? '–' : r.rank}</span>
				<span class={['mv', r.move]} title={r.move === 'up' ? 'up since the last tasting' : r.move === 'down' ? 'down since the last tasting' : r.move === 'new' ? 'scored for the first time' : ''}>{ARROW[r.move]}</span>
				<span class="who">
					<SeatAvatar seatId={s.seat_id} size={dense ? 20 : 24} out={r.out} />
					<span class="nm">
						<b title={s.name}>{s.name}</b>
						{#if r.benchmark}<small class="tag-bench">the line to beat</small>{:else if s.note && !dense}<small title={s.note}>{s.note}</small>{/if}
					</span>
				</span>
				<span class={['v', 'num', { neg: (r.val ?? 0) < 0 }]}>{r.out ? 'out' : r.label}</span>
				{#if locked}
					{#if s.locked}
						<span class="tagcell span2">
							<span class="lock">
								<span class="ic" aria-hidden="true">🔒</span>
								<b class="num">#{s.locked.upload_id}</b>
								<span class="num">{kib(s.locked.bytes)}</span>
								<code class="num">{short(s.locked.digest, 12)}</code>
							</span>
						</span>
					{:else}
						<span class="tagcell span2"><span class="lock darktag">Dark for service · no passing model</span></span>
					{/if}
				{:else}
					<span class="model">
						{#if s.current}
							<b class="num">#{s.current.upload_id}</b>
							<span class="size num" title="{s.current.bytes.toLocaleString('en-US')} bytes of {settings.max_model_bytes.toLocaleString('en-US')}">
								<i style:width="{capShare(s.current.bytes) * 100}%"></i>
								<span>{kib(s.current.bytes)}</span>
							</span>
							{#if s.current.shape}
								<span class="shape num">{s.current.shape.depth}L · {weights(s.current.shape.params)} w{s.current.shape.stateful ? ' · state' : ''}</span>
							{/if}
						{:else}
							<span class="nomodel">no passing model</span>
						{/if}
						{#if r.pending}<span class="pending" title="Being checked or scored">checking {r.pending > 1 ? `×${r.pending}` : ''}</span>{/if}
					</span>
					<span class="ups num r">
						<span class="ok">{Math.max(0, s.uploads - s.failed)}</span>
						{#if s.failed}<span class="bad">✕{s.failed}</span>{/if}
					</span>
					<span class="ago num r">{r.sinceMs != null ? agoText(r.sinceMs) : '—'}</span>
				{/if}
			</li>
		{/each}
	</ol>
	{#if !locked}
		<p class="best visually-hidden">Best val so far: {valText(Math.max(...rows.map((r) => r.seat.best_val ?? -Infinity)))}</p>
	{/if}
</section>

<style>
	.board {
		--cols: 1.8rem 1.1rem minmax(0, 1.5fr) 5.8rem minmax(0, 1.55fr) 5rem 3.6rem;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		padding: 0.45rem 0.6rem 0.5rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
		min-height: 0;
	}
	.hd,
	.row {
		display: grid;
		grid-template-columns: var(--cols);
		align-items: center;
		column-gap: 0.7rem;
	}
	.hd {
		padding: 0 0.6rem 0.3rem;
		font-size: 0.64rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.span2 {
		grid-column: span 3;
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
		grid-auto-rows: minmax(0, 2.6rem);
		gap: 0.25rem;
		min-height: 0;
	}
	.dense ol {
		grid-auto-rows: minmax(0, 2.1rem);
		gap: 0.18rem;
	}
	.row {
		padding: 0 0.6rem;
		border-radius: var(--radius-sm);
		background: color-mix(in srgb, var(--c) 7%, var(--surface-2));
		border-left: 3px solid var(--c);
		min-width: 0;
		overflow: hidden;
		transition: background 0.4s;
	}
	.row.mine {
		box-shadow: inset 0 0 0 1px var(--c);
	}
	.row.bench {
		border-left-color: var(--gold);
		background: color-mix(in srgb, var(--gold) 8%, var(--surface-2));
	}
	.row.none:not(.lockrow) {
		background: repeating-linear-gradient(135deg, color-mix(in srgb, var(--bad) 7%, var(--surface-2)) 0 8px, var(--surface-2) 8px 16px);
	}
	.row.out {
		opacity: 0.45;
	}
	.rank {
		font-family: var(--display);
		font-size: 1.15rem;
		font-weight: 900;
		color: var(--text-2);
	}
	.mv {
		font-size: 0.72rem;
		text-align: center;
	}
	.mv.up {
		color: var(--up);
	}
	.mv.down {
		color: var(--down);
	}
	.mv.new {
		color: var(--gold);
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
	.dense .nm b {
		font-size: 0.92rem;
	}
	.nm small {
		font-size: 0.72rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.tag-bench {
		color: var(--gold) !important;
		font-weight: 750;
	}
	.v {
		font-family: var(--display);
		font-size: 1.35rem;
		font-weight: 900;
		text-align: right;
		color: var(--up);
		white-space: nowrap;
	}
	.dense .v {
		font-size: 1.15rem;
	}
	.v.neg {
		color: var(--down);
	}
	.none .v {
		color: var(--text-3);
	}
	.model {
		display: flex;
		align-items: center;
		gap: 0.55rem;
		min-width: 0;
		white-space: nowrap;
		overflow: hidden;
	}
	.model > b {
		font-size: 0.85rem;
		color: var(--text-2);
	}
	.size {
		position: relative;
		display: inline-block;
		width: 4.6rem;
		flex: none;
		padding: 0.08rem 0.35rem;
		border-radius: 0.3rem;
		background: var(--surface-3);
		font-size: 0.82rem;
		font-weight: 800;
		overflow: hidden;
	}
	.size i {
		position: absolute;
		inset: 0 auto 0 0;
		background: color-mix(in srgb, var(--c) 45%, transparent);
	}
	.size span {
		position: relative;
	}
	.shape {
		font-size: 0.8rem;
		color: var(--text-2);
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.nomodel {
		font-size: 0.85rem;
		font-weight: 800;
		color: var(--bad);
		text-transform: uppercase;
		letter-spacing: 0.06em;
	}
	.pending {
		font-size: 0.7rem;
		font-weight: 800;
		color: var(--si-kitchen);
		text-transform: uppercase;
		letter-spacing: 0.06em;
	}
	.ups {
		display: flex;
		gap: 0.45rem;
		font-weight: 800;
		font-size: 0.92rem;
	}
	.ups .bad {
		color: var(--bad);
	}
	.ago {
		font-size: 0.88rem;
		color: var(--text-2);
	}
	.tagcell {
		min-width: 0;
		overflow: hidden;
	}
	.lock {
		display: inline-flex;
		align-items: center;
		gap: 0.6rem;
		padding: 0.18rem 0.7rem;
		border-radius: 999px;
		background: color-mix(in srgb, var(--gold) 16%, transparent);
		border: 1px solid color-mix(in srgb, var(--gold) 55%, transparent);
		font-size: 0.88rem;
		font-weight: 750;
		white-space: nowrap;
		max-width: 100%;
		overflow: hidden;
		animation: stamp 0.5s cubic-bezier(0.2, 1.4, 0.4, 1) both;
	}
	.lock code {
		background: none;
		padding: 0;
		color: var(--gold);
	}
	.lock.darktag {
		background: color-mix(in srgb, var(--bad) 14%, transparent);
		border-color: color-mix(in srgb, var(--bad) 50%, transparent);
		color: var(--bad);
		text-transform: uppercase;
		letter-spacing: 0.05em;
		font-size: 0.78rem;
	}
	.ic {
		font-size: 0.8rem;
	}
	@keyframes stamp {
		from {
			opacity: 0;
			transform: scale(1.25);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.lock {
			animation: none;
		}
	}
	.row.dark {
		opacity: 0.7;
	}
	@container si (max-width: 900px) {
		.board {
			--cols: 1.5rem 0.9rem minmax(0, 1fr) 4.6rem minmax(0, 1fr) 3.6rem;
		}
		.hd > :last-child,
		.ago {
			display: none;
		}
		.shape {
			display: none;
		}
	}
	@container si (max-width: 560px) {
		.board {
			--cols: 1.3rem minmax(0, 1fr) 4.2rem minmax(0, 6.2rem);
		}
		.mv,
		.hd > :nth-child(2),
		.ups,
		.hd > :nth-child(6) {
			display: none;
		}
		.model > b,
		.pending {
			display: none;
		}
		.span2 {
			grid-column: span 1;
		}
		.lock code,
		.lock .ic {
			display: none;
		}
	}
</style>
