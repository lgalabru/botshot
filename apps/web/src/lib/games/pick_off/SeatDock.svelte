<script lang="ts">
	// A maker's own view: its model's size and digest, its quote as the game posted it (offsets in
	// ticks, sizes, whether the no-crossing rule moved it), its last call (the 32 observation
	// values by name, the 4 action values, how long it took) and how it stands.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import type { PoSeatMine, PoSettings, SeatPublic } from './types.ts';
	import { credits, kib, px, signedCredits } from './view.ts';

	let {
		mine,
		seat,
		settings,
		timing = null
	}: {
		mine: PoSeatMine;
		seat: SeatPublic | null;
		settings: PoSettings;
		/** Only an organizer's document carries every call's timing. */
		timing?: { calls: number; max_micros: number; mean_micros: number } | null;
	} = $props();

	// The observation's layout, `maker/1` (docs/games/pick-off.md, section 5).
	const OBS = [
		'time_left',
		'ref_ret_1',
		'ref_ret_20',
		'inventory',
		'profit',
		'my_bid_off',
		'my_ask_off',
		'my_bid_size',
		'my_ask_size',
		'best_bid_off',
		'best_ask_off',
		'queue_first',
		'my_flow_1',
		'my_flow_20',
		'my_gross_20',
		'my_onesided_20',
		'my_conc_20',
		'my_takers_20',
		'my_repeat_20',
		'mkt_flow_1',
		'mkt_flow_20',
		'mkt_onesided_20',
		'mkt_conc_20',
		'my_share_20',
		'markout_10',
		'markout_40',
		'jump_age',
		'jump_last',
		'window_left',
		'window_share',
		'idle_steps',
		'seats'
	];
	const ACT = ['a_bid', 'a_ask', 'a_bid_size', 'a_ask_size'];
	const deadlineUs = $derived(settings.deadline_ms * 1000);
	const f = (n: number) => (Math.abs(n) >= 100 ? n.toFixed(0) : n.toFixed(3));
</script>

<section class="dock" aria-label="Your maker">
	<header>
		{#if seat}<SeatAvatar seatId={seat.seat_id} size={34} />{/if}
		<div>
			<h3>{seat?.name ?? 'Your maker'}</h3>
			<p class="tiny muted num">
				{seat ? `${seat.model_bytes > 0 ? kib(seat.model_bytes) : seat.entry} · SHA-256 ${seat.digest}…` : ''} · layout maker/1 · cap {kib(settings.model_cap_bytes)}
			</p>
		</div>
		{#if seat}
			<div class="stand num">
				<span>rank <b>{seat.rank}</b></span>
				<span>score <b class={seat.score >= 0 ? 'up' : 'down'}>{signedCredits(seat.score)}</b></span>
				<span>profit {signedCredits(seat.profit)} · bonus {credits(seat.bonus)}</span>
				<span>inventory {seat.inventory} of ±{settings.max_inventory} · {seat.picked_off.lots > 0 ? `picked off ${seat.picked_off.lots} lots, −${credits(seat.picked_off.loss)}` : 'never picked off'}</span>
			</div>
		{/if}
	</header>

	<div class="cols">
		<div class="block">
			<h4>Your quote</h4>
			<p class="quote num">
				<span class="b">bid {seat?.bid ? `${px(seat.bid.price)} ×${seat.bid.size}` : seat?.full === 'bid' ? 'FULL' : '—'}</span>
				<span class="a">ask {seat?.ask ? `${px(seat.ask.price)} ×${seat.ask.size}` : seat?.full === 'ask' ? 'FULL' : '—'}</span>
			</p>
			<p class="small num">
				{mine.quote.d_bid} tick{Math.abs(mine.quote.d_bid) === 1 ? '' : 's'} under ref, {mine.quote.d_ask} over · sizes {mine.quote.bid_size} / {mine.quote.ask_size}{mine.quote.clamped ? ' · moved so it does not cross another maker' : ''}
			</p>
			<h4>Last call</h4>
			{#if mine.last}
				<p class="small num">
					<span class={['tag', mine.last.status === 'ok' ? 'good' : 'warn']}>{mine.last.status}</span>
					{mine.last.micros} µs of a {settings.deadline_ms} ms deadline
					{#if timing}· {timing.calls.toLocaleString('en-US')} calls, mean {timing.mean_micros} µs, slowest <span class={{ slow: timing.max_micros > deadlineUs / 2 }}>{timing.max_micros} µs</span>{/if}
				</p>
				<dl class="act num">
					{#each mine.last.action as v, i (i)}<div><dt>{ACT[i] ?? i}</dt><dd>{f(v)}</dd></div>{/each}
				</dl>
			{:else}
				<p class="small muted">No call yet: the model runs from the first step.</p>
			{/if}
		</div>
		<div class="block">
			<h4>Last observation <span class="tiny muted">32 values in</span></h4>
			{#if mine.last}
				<dl class="obs num">
					{#each mine.last.observation as v, i (i)}<div><dt>{i} {OBS[i] ?? ''}</dt><dd class={{ zero: v === 0 }}>{f(v)}</dd></div>{/each}
				</dl>
			{:else}
				<p class="small muted">None yet.</p>
			{/if}
		</div>
	</div>
</section>

<style>
	.dock {
		display: grid;
		gap: 0.8rem;
	}
	header {
		display: flex;
		align-items: center;
		gap: 0.7rem;
		flex-wrap: wrap;
	}
	h3,
	h4 {
		margin: 0;
	}
	header p {
		margin: 0.1rem 0 0;
	}
	.stand {
		margin-left: auto;
		display: grid;
		justify-items: end;
		font-size: 0.82rem;
		color: var(--text-2);
	}
	.stand b {
		font-size: 1.05rem;
		color: var(--text);
	}
	.up {
		color: var(--up) !important;
	}
	.down {
		color: var(--down) !important;
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1.4fr);
		gap: 1rem;
	}
	.block {
		display: grid;
		align-content: start;
		gap: 0.5rem;
		padding: 0.8rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		min-width: 0;
	}
	.block p {
		margin: 0;
	}
	.quote {
		display: flex;
		gap: 1rem;
		font-size: 1.2rem;
		font-weight: 800;
	}
	.quote .b {
		color: var(--up);
	}
	.quote .a {
		color: var(--down);
	}
	dl {
		margin: 0;
		display: grid;
		gap: 0.1rem 0.8rem;
		font-size: 0.8rem;
	}
	.act {
		grid-template-columns: repeat(2, minmax(0, 1fr));
	}
	.obs {
		grid-template-columns: repeat(2, minmax(0, 1fr));
	}
	dl div {
		display: flex;
		justify-content: space-between;
		gap: 0.4rem;
		border-bottom: 1px solid var(--border);
		min-width: 0;
	}
	dt {
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	dd {
		margin: 0;
		font-weight: 700;
	}
	dd.zero {
		color: var(--text-3);
		font-weight: 500;
	}
	.slow {
		color: var(--warn);
	}
	@media (max-width: 800px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
		.stand {
			margin-left: 0;
			justify-items: start;
		}
	}
</style>
