<script lang="ts">
	// Every other match of the round, one line each: both Traders' health bars, then who won and
	// how. A knockout flashes its line for a few seconds, so a switch of the featured match to it
	// makes sense.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import type { Corner, MatchView } from './types.ts';
	import { BY_SHORT, flashing, healthTone } from './view.ts';

	let { matches, now, over }: { matches: MatchView[]; now: number; over: boolean } = $props();

	const health = (m: MatchView, c: Corner) => {
		const t = m.markets?.[c]?.trader;
		return t ? (t.knocked_out ? 0 : t.health) : 1;
	};
</script>

<section class={['strip', { roomy: matches.length <= 4, tight: matches.length > 5 }]} aria-label="The other matches">
	<h3>Other matches</h3>
	<ol style:--n={Math.max(1, matches.length)}>
		{#each matches as m (m.match)}
			{@const fl = flashing(m, now) && !over}
			<li class={['mc', { flash: fl, done: m.status === 'over', bye: !m.markets }]}>
				<!-- The KO tag takes the number's place, so it never covers the next card. -->
				{#if fl}<span class="kotag">KO</span>{:else}<span class="no num">{m.match}</span>{/if}
				{#each ['a', 'b'] as const as c (c)}
					{@const s = m.seats[c]}
					{@const hp = health(m, c)}
					{@const won = m.winner != null && s?.seat_id === m.winner}
					{@const lost = m.winner != null && !won}
					<div class={['side', c, { won, lost }]}>
						{#if s}<SeatAvatar seatId={s.seat_id} size={16} out={lost} />{:else}<span></span>{/if}
						<span class="nm" title={s?.name ?? 'bye'}>{s?.name ?? 'bye'}</span>
						{#if m.status === 'over'}
							<span class="out num">{won ? `✓ ${m.by ? BY_SHORT[m.by] : ''}` : '✕'}</span>
						{:else}
							<span class="out num">{m.markets ? Math.round(hp * 100) : ''}</span>
						{/if}
						{#if m.markets}<span class={['hb', healthTone(hp, lost && !!m.markets[c].trader.knocked_out)]}><i style:width="{hp * 100}%"></i></span>{/if}
					</div>
				{/each}
			</li>
		{/each}
	</ol>
</section>

<style>
	.strip {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.35rem;
		padding: 0.55rem 0.65rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
		min-height: 0;
	}
	h3 {
		margin: 0;
		font-size: 0.75rem;
		font-weight: 900;
		letter-spacing: 0.14em;
		text-transform: uppercase;
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-rows: repeat(var(--n), minmax(0, 3.1rem));
		align-content: start;
		gap: 0.3rem;
		min-height: 0;
	}
	.mc {
		position: relative;
		display: grid;
		grid-template-columns: 1.5rem minmax(0, 1fr) minmax(0, 1fr);
		column-gap: 0.5rem;
		align-items: center;
		padding: 0.3rem 0.5rem;
		border-radius: 6px;
		background: var(--surface-2);
		border: 1px solid var(--stage-line);
		min-width: 0;
		min-height: 0;
	}
	.mc.bye {
		opacity: 0.7;
	}
	/* A few matches: one team a line, so long names show whole. */
	.roomy ol {
		grid-template-rows: repeat(var(--n), minmax(0, 4.4rem));
	}
	.roomy .mc {
		grid-template-columns: 1.5rem minmax(0, 1fr);
		row-gap: 0.3rem;
	}
	.roomy .side.b {
		grid-column: 2;
	}
	.roomy .no {
		grid-row: 1 / span 2;
	}
	.no {
		font-size: 0.8rem;
		font-weight: 900;
		color: var(--text-3);
		text-align: center;
	}
	.side {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) 2.6rem;
		grid-template-rows: auto 0.3rem;
		column-gap: 0.3rem;
		row-gap: 0.18rem;
		align-items: center;
		min-width: 0;
	}
	.nm {
		font-size: 0.78rem;
		font-weight: 700;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.out {
		font-size: 0.75rem;
		font-weight: 800;
		text-align: right;
		font-variant-numeric: tabular-nums;
	}
	.won .out {
		color: var(--good);
	}
	.lost .nm {
		color: var(--text-3);
		text-decoration: line-through;
	}
	.lost .out {
		color: var(--bad);
	}
	.hb {
		grid-column: 1 / -1;
		height: 0.3rem;
		border-radius: 99px;
		background: var(--surface-3);
		overflow: hidden;
	}
	.hb i {
		display: block;
		height: 100%;
		background: var(--good);
		transition: width 0.45s ease;
	}
	.hb.warn i {
		background: var(--warn);
	}
	.hb.bad i,
	.hb.out i {
		background: var(--bad);
	}
	.flash {
		animation: flash 0.5s ease-in-out 6 alternate;
		border-color: var(--bad);
	}
	/* Seven matches beside a sixteen-team bracket: one short line each, at a fixed height, so no
	   card is squeezed into the next. */
	.tight ol {
		grid-template-rows: repeat(var(--n), 1.6rem);
		gap: 0.22rem;
		overflow: hidden;
	}
	.tight .mc {
		padding: 0.1rem 0.45rem;
	}
	.tight .side {
		row-gap: 0.1rem;
		grid-template-rows: auto 0.15rem;
	}
	.tight .nm {
		font-size: 0.72rem;
	}
	.tight .out {
		font-size: 0.7rem;
	}
	.tight .hb {
		height: 0.15rem;
	}
	.kotag {
		justify-self: center;
		padding: 0 0.2rem;
		border-radius: 4px;
		background: var(--bad);
		color: #fff;
		font-size: 0.62rem;
		font-weight: 900;
		letter-spacing: 0.1em;
	}
	@keyframes flash {
		to {
			background: color-mix(in srgb, var(--bad) 30%, var(--surface-2));
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.flash {
			animation: none;
			background: color-mix(in srgb, var(--bad) 22%, var(--surface-2));
		}
		.hb i {
			transition: none;
		}
	}
</style>
