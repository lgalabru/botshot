<script lang="ts">
	// The embargo under an answer: who can see it now (the asker, the crowd), who is still waiting,
	// how long until the field hears it, and how far the price has moved meanwhile.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { countdownText } from '../../show/format.ts';
	import type { EmbargoView } from './view.ts';
	import { pct, price } from './view.ts';

	let {
		view,
		seatIds,
		seatName,
		crowdCount,
		ticker
	}: {
		view: EmbargoView;
		seatIds: string[];
		seatName: (id: string) => string;
		crowdCount: number;
		ticker: string;
	} = $props();

	const a = $derived(view.answer);
	const house = $derived(a.asker.kind === 'house' || view.totalMs === 0);
	const share = $derived(view.totalMs > 0 ? Math.max(0, Math.min(1, view.leftMs / view.totalMs)) : 0);
	const moved = $derived(Math.abs(view.move) >= 0.0005);
	const dir = $derived(view.move > 0.0005 ? 'up' : view.move < -0.0005 ? 'down' : 'flat');
	const waitingSet = $derived(new Set(view.waiting));
</script>

<section class={['emb', { active: view.active, done: !view.active }]} aria-label="Who has heard answer {a.no}">
	<div class="head">
		<span class="tag">{view.active ? 'Embargo' : house ? 'Heard by all' : 'Embargo lifted'}</span>
		<span class="which">Answer {a.no}</span>
		<span class="clock num">
			{#if view.active}
				field hears in <b>{countdownText(view.leftMs)}</b>
			{:else if house}
				the house asked: everyone heard it at once
			{:else}
				the field has heard it
			{/if}
		</span>
	</div>

	<div class="lanes">
		<div class="lane now">
			<span class="lab">Heard now</span>
			<div class="who">
				{#if a.asker.kind === 'seat' && a.asker.id}
					<span class="chip lit">
						<SeatAvatar seatId={a.asker.id} size={20} ring />
						<span class="nm">{seatName(a.asker.id)}</span>
						<em>asked</em>
					</span>
				{/if}
				<span class="chip crowd">
					<svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><circle cx="8" cy="9" r="3" /><circle cx="16" cy="9" r="3" /><path d="M2.5 19c.8-3 3-4.5 5.5-4.5s4.7 1.5 5.5 4.5M10.5 19c.8-3 3-4.5 5.5-4.5s4.7 1.5 5.5 4.5" /></svg>
					<span class="nm">the crowd{crowdCount ? ` · ${crowdCount}` : ''}</span>
				</span>
				{#if house}<span class="chip">every seat</span>{/if}
			</div>
		</div>
		<div class="lane wait">
			<span class="lab">{view.active ? `Waiting · ${view.waiting.length}` : 'Seats'}</span>
			<div class="avs">
				{#each seatIds as id (id)}
					{@const waits = waitingSet.has(id)}
					<span class={['av', { waits, asker: id === view.askerSeat }]} title="{seatName(id)}: {waits ? 'still waiting' : 'has heard it'}">
						<SeatAvatar seatId={id} size={22} name={seatName(id)} />
					</span>
				{/each}
			</div>
		</div>
	</div>

	{#if !house}
		<div class="foot">
			<div class="track" aria-hidden="true"><i style:transform="scaleX({share})"></i></div>
			<span class={['move', 'num', dir]}>
				{#if moved}
					{ticker} {pct(view.move)} {view.active ? 'since the answer' : 'inside the window'}
				{:else}
					{ticker} unmoved at {price(view.priceAtField)}
				{/if}
			</span>
		</div>
	{/if}
</section>

<style>
	.emb {
		display: grid;
		gap: 0.45rem;
		padding: 0.55rem 0.7rem 0.6rem;
		border-radius: var(--radius);
		background: color-mix(in srgb, var(--text) 4%, transparent);
		border: 1px solid var(--stage-line);
		transition:
			background 0.5s,
			border-color 0.5s;
	}
	.emb.active {
		background: color-mix(in srgb, var(--gold) 9%, transparent);
		border-color: color-mix(in srgb, var(--gold) 45%, transparent);
	}
	.head {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.3rem 0.6rem;
		min-width: 0;
	}
	.tag {
		font-size: 0.7rem;
		font-weight: 900;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.active .tag {
		color: var(--gold);
	}
	.which {
		font-size: 0.8rem;
		font-weight: 700;
		color: var(--text-2);
		white-space: nowrap;
	}
	.clock {
		margin-left: auto;
		font-size: 0.85rem;
		color: var(--text-2);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.clock b {
		font-family: var(--display);
		font-size: 1.35rem;
		font-weight: 900;
		color: var(--gold);
	}
	.lanes {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: 0.7rem;
	}
	.lane {
		display: grid;
		gap: 0.25rem;
		min-width: 0;
	}
	.lab {
		font-size: 0.62rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.who {
		display: flex;
		flex-wrap: wrap;
		gap: 0.3rem;
		min-width: 0;
	}
	.chip {
		display: inline-flex;
		align-items: center;
		gap: 0.3rem;
		max-width: 100%;
		padding: 0.12rem 0.45rem 0.12rem 0.2rem;
		border-radius: 999px;
		background: color-mix(in srgb, var(--text) 8%, transparent);
		font-size: 0.78rem;
		font-weight: 700;
		min-width: 0;
	}
	.chip.lit {
		background: color-mix(in srgb, var(--gold) 22%, transparent);
		box-shadow: 0 0 0 1px color-mix(in srgb, var(--gold) 55%, transparent);
	}
	.chip.crowd {
		padding-left: 0.45rem;
		color: var(--text);
	}
	.chip em {
		font-style: normal;
		font-size: 0.66rem;
		font-weight: 800;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--gold);
	}
	.nm {
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		min-width: 0;
	}
	.avs {
		display: flex;
		flex-wrap: wrap;
		gap: 0.25rem;
	}
	.av {
		display: inline-flex;
		line-height: 0;
		border-radius: 6px;
		transition:
			opacity 0.5s,
			filter 0.5s;
	}
	.av.waits {
		opacity: 0.35;
		filter: grayscale(0.9);
	}
	.av.asker {
		box-shadow: 0 0 0 2px var(--gold);
	}
	.foot {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.7rem;
	}
	.track {
		height: 6px;
		border-radius: 3px;
		background: color-mix(in srgb, var(--text) 10%, transparent);
		overflow: hidden;
	}
	.track i {
		display: block;
		height: 100%;
		background: var(--gold);
		transform-origin: left;
		transition: transform 0.25s linear;
	}
	.move {
		font-size: 0.82rem;
		font-weight: 800;
		white-space: nowrap;
		color: var(--text-2);
	}
	.move.up {
		color: var(--up);
	}
	.move.down {
		color: var(--down);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	@media (prefers-reduced-motion: reduce) {
		.emb,
		.av,
		.track i {
			transition: none;
		}
	}
	@container ec (max-width: 620px) {
		.lanes {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
