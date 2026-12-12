<script lang="ts">
	// A seat's own view of its agent: its card and stack, the orders it has resting (a forced
	// quote is locked until round 2), how much room its position limit leaves, how its last call
	// went, what it has used, and the orders the game turned down.
	import type { DocEvent } from '../../api/types.ts';
	import { showClock } from '../../show/format.ts';
	import type { SeatMine, SeatView, TsPublic } from './types.ts';
	import { chips, positionText, signedChips } from './view.ts';

	let { mine, seat, pub, events }: { mine: SeatMine; seat: SeatView | null; pub: TsPublic; events: DocEvent[] } = $props();

	const lim = $derived(mine.limit);
	const used = $derived(lim.worst_loss + lim.room > 0 ? Math.min(1, Math.max(0, lim.worst_loss) / (Math.max(0, lim.worst_loss) + lim.room)) : 0);
	const rejected = $derived(events.filter((e) => e.kind === 'rejected' && (e.seat_id == null || e.seat_id === mine.seat_id)).slice(-5).reverse());
	const STATUS: Record<string, string> = {
		ok: 'answered in time',
		late: 'too late: nothing applied',
		invalid: 'unreadable or against the rules: nothing applied',
		failed: 'the model gave no answer'
	};
	const lockedNow = $derived(pub.clock.phase === 'quotes' || (pub.clock.phase === 'trading' && (pub.round ?? 1) < 2));
</script>

<section class="mine" aria-label="Your agent">
	<header>
		<h3>Your agent</h3>
		{#if seat}
			<span class="facts">
				{#if seat.number != null}<span class="mycard num" title="Your card this hand">{seat.number}</span>{/if}
				<span><b class="num">{chips(seat.stack)}</b> chips</span>
				<span>{positionText(seat.position, seat.avg_price)}</span>
				{#if seat.open_pnl != null && seat.position !== 0}<span class={seat.open_pnl >= 0 ? 'up' : 'down'}>{signedChips(seat.open_pnl)} at the true sum</span>{/if}
				{#if seat.blind}<span class="tag">blind {seat.blind}</span>{/if}
			</span>
		{/if}
	</header>

	<div class="cols">
		<div class="block">
			<h4>Resting orders <span class="muted">{mine.orders.length}</span></h4>
			{#if mine.orders.length}
				<table>
					<thead><tr><th>Side</th><th class="r">Price</th><th class="r">Size</th><th></th></tr></thead>
					<tbody>
						{#each mine.orders as o (o.id)}
							<tr>
								<td class={o.side === 'buy' ? 'up' : 'down'}>{o.side === 'buy' ? 'Buy' : 'Sell'}</td>
								<td class="r num">{o.price}</td>
								<td class="r num">{o.size}</td>
								<td class="tiny muted">{o.forced ? (lockedNow ? 'forced · locked until round 2' : 'forced') : `#${o.id}`}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			{:else}
				<p class="small muted">Nothing resting.</p>
			{/if}
		</div>

		<div class="block">
			<h4>Position limit</h4>
			<p class="small">From your card the sum lies between <b class="num">{lim.sum_range[0]}</b> and <b class="num">{lim.sum_range[1]}</b>.</p>
			<div class="meter" aria-hidden="true"><i style:width="{used * 100}%"></i></div>
			<p class="small">Worst case <b class="num">{chips(lim.worst_loss)}</b> · room for <b class="num">{chips(lim.room)}</b> more chips at risk</p>
		</div>

		<div class="block">
			<h4>Last call</h4>
			{#if mine.last_call}
				<p class="small">
					<span class={['st', mine.last_call.status]}>{mine.last_call.status}</span>
					{mine.last_call.purpose === 'quote' ? 'Forced quote' : 'Trading round'} · {(mine.last_call.latency_ms / 1000).toFixed(1)} s · {STATUS[mine.last_call.status]}
				</p>
				{#if mine.last_call.error}<p class="small err">{mine.last_call.error}</p>{/if}
			{:else}
				<p class="small muted">No call yet.</p>
			{/if}
			<p class="tiny muted">{mine.usage.calls} calls · {chips(mine.usage.tokens)} tokens{mine.usage.cost_usd != null ? ` · $${mine.usage.cost_usd.toFixed(3)}` : ''}</p>
		</div>
	</div>

	{#if rejected.length}
		<div class="block">
			<h4>Turned down</h4>
			<ul class="rej">
				{#each rejected as e (e.id)}<li><span class="num muted">{showClock(e.at_ms)}</span> {e.text}</li>{/each}
			</ul>
		</div>
	{/if}
</section>

<style>
	.mine {
		display: grid;
		gap: 0.8rem;
	}
	header {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem 1.2rem;
	}
	h3 {
		margin: 0;
	}
	.facts {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.4rem 1rem;
	}
	.mycard {
		display: inline-grid;
		place-items: center;
		width: 1.9rem;
		height: 2.5rem;
		border-radius: 4px;
		background: linear-gradient(160deg, #fffdf6, #efe7d2);
		color: #1b1f24;
		font-weight: 900;
		font-size: 1.15rem;
	}
	.cols {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 1rem;
	}
	.block {
		display: grid;
		align-content: start;
		gap: 0.45rem;
		padding: 0.8rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		min-width: 0;
	}
	h4,
	p {
		margin: 0;
	}
	table {
		width: 100%;
	}
	.r {
		text-align: right;
	}
	.up {
		color: var(--good);
	}
	.down {
		color: var(--bad);
	}
	.meter {
		height: 0.6rem;
		border-radius: 4px;
		background: var(--surface-3);
		overflow: hidden;
	}
	.meter i {
		display: block;
		height: 100%;
		background: linear-gradient(90deg, var(--good), var(--warn) 70%, var(--bad));
	}
	.st {
		display: inline-block;
		padding: 0 0.4rem;
		border-radius: 4px;
		font-size: 0.72rem;
		font-weight: 800;
		text-transform: uppercase;
		background: var(--good-bg);
		color: var(--good);
	}
	.st.late,
	.st.invalid {
		background: var(--warn-bg);
		color: var(--warn);
	}
	.st.failed {
		background: var(--bad-bg);
		color: var(--bad);
	}
	.err {
		color: var(--bad);
		overflow-wrap: anywhere;
	}
	.rej {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.2rem;
		font-size: 0.88rem;
	}
	@media (max-width: 900px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
