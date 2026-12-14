<script lang="ts">
	// The result: the winning maker and its model's size, then every maker in finishing order with
	// its score split into profit and flow bonus, its share of the flow and what the jumps cost it;
	// the jumps one by one with what the tipped took; the crowd ranked by what they extracted.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { assignSeats, seatColor } from '../../show/seats.ts';
	import type { ResultsProps } from '../types.ts';
	import { credits, finalResult, kib, px, readDetail, readSummary, signedCredits, signedPct } from './view.ts';

	let { match, mySeatId = null, download = null }: ResultsProps = $props();

	const result = $derived(finalResult(match.module_results));
	const summary = $derived(result ? readSummary(result.summary) : null);
	const name = (id: string) => match.seats.find((s) => s.id === id)?.name ?? id;
	const rows = $derived(
		(result?.rows ?? [])
			.map((r) => ({ row: r, d: readDetail(r.detail) }))
			.sort((a, b) => (a.row.rank ?? 99) - (b.row.rank ?? 99))
	);
	$effect(() => assignSeats(match.seats.map((s) => s.id)));
	const winner = $derived(rows.find((r) => r.row.rank === 1) ?? null);
	// The score bars grow from a centre line, left for a loss, all on one scale.
	const scale = $derived(Math.max(1, ...rows.map((r) => Math.abs(r.row.score))));
	const people = $derived(summary?.crowd.people.slice(0, 12) ?? []);
</script>

{#if !result}
	<p class="muted">No result yet: the match has not finished.</p>
{:else}
	<div class="results">
		{#if winner}
			<section class="hero" style:--c={seatColor(winner.row.seat_id)}>
				<SeatAvatar seatId={winner.row.seat_id} size={64} ring />
				<div class="hw">
					<span class="eyebrow">Winner</span>
					<h2>{name(winner.row.seat_id)}</h2>
					<p>
						<b class="num">{signedCredits(winner.row.score)}</b>: {signedCredits(winner.d.profit)} profit and {credits(winner.d.bonus)} flow bonus, with
						<b class="num">{Math.round(winner.d.share * 100)} %</b> of the flow and {winner.d.picked_off.lots} lots picked off.
					</p>
				</div>
				<div class="tiny">
					<span class="size num">{winner.d.model_bytes ? kib(winner.d.model_bytes) : '—'}</span>
					<span class="muted">the model that won</span>
				</div>
			</section>
		{/if}

		<section class="table" aria-label="Standings">
			<div class="th">
				<span>#</span><span>Maker</span><span class="r">Profit</span><span class="r">Bonus</span><span>Score</span><span class="r">Flow</span><span class="r">Picked off</span><span class="r">Up</span>
			</div>
			<ol>
				{#each rows as { row, d } (row.seat_id)}
					{@const faults = d.faults.late + d.faults.invalid + d.faults.failed}
					<li class={{ me: row.seat_id === mySeatId, out: row.eliminated, win: row.rank === 1 }} style:--c={seatColor(row.seat_id)}>
						<span class="rk num">{row.rank ?? '–'}</span>
						<span class="who">
							<SeatAvatar seatId={row.seat_id} size={26} out={row.eliminated} />
							<span class="nm">
								<b>{name(row.seat_id)}</b>
								<small class="num">{d.model_bytes ? kib(d.model_bytes) : ''} · <code title={d.digest}>{d.digest.slice(0, 12)}</code>{faults ? ` · ${faults} fault${faults === 1 ? '' : 's'}` : ''}{d.dark ? ' · dark' : ''}</small>
							</span>
						</span>
						<span class={['r', 'num', d.profit >= 0 ? 'up' : 'down']}>{signedCredits(d.profit)}</span>
						<span class="r num gold">+{credits(d.bonus)}</span>
						<span class="sc">
							<span class="bars" aria-hidden="true">
								<i class={row.score >= 0 ? 'pos' : 'neg'} style:width="{(Math.abs(row.score) / scale) * 50}%"></i>
							</span>
							<b class={['num', row.score >= 0 ? 'up' : 'down']}>{signedCredits(row.score)}</b>
						</span>
						<span class="r num">{Math.round(d.share * 100)} %<small>{d.volume} lots</small></span>
						<span class="r num">{d.picked_off.lots}<small>{d.picked_off.loss > 0 ? `−${credits(d.picked_off.loss)}` : 'no loss'}</small></span>
						<span class="r num">{Math.round(d.uptime * 100)} %</span>
					</li>
				{/each}
			</ol>
			<p class="tiny muted">Up: the share of steps with both quotes within 5 ticks of the reference. Flow: the maker's share of all lots traded.</p>
		</section>

		{#if summary}
			<div class="cols">
				<section class="panel">
					<h3>The jumps <span class="muted">{summary.jumps.length} · tipped traders took {credits(summary.tips.tipped_take)}</span></h3>
					<ol class="jumps">
						{#each summary.jumps as j (j.id)}
							<li>
								<span class="num">#{j.id}</span>
								<b class={['num', j.pct >= 0 ? 'up' : 'down']}>{signedPct(j.pct)}</b>
								<span class="num muted">{px(j.from)} → {px(j.to)}</span>
								<span class="num">{j.tipped} tipped took {credits(j.tipped_take)}</span>
							</li>
						{/each}
					</ol>
				</section>
				<section class="panel">
					<h3>The crowd <span class="muted">{summary.crowd.traded} of {summary.crowd.joined} traded · {summary.crowd.volume.toLocaleString('en-US')} lots</span></h3>
					<ol class="people">
						{#each people as p (p.name)}
							<li class={{ first: p.rank === 1 }}>
								<span class="num rk">{p.rank}</span>
								<span class="pn">{p.name}{#if p.tipped}<span class="star"> {'★'.repeat(Math.min(3, p.tipped))}</span>{/if}</span>
								<span class="num muted">{p.trades} trades</span>
								<b class={['num', p.extracted >= 0 ? 'up' : 'down']}>{signedCredits(p.extracted)}</b>
							</li>
						{:else}
							<li class="muted">Nobody from the crowd traded.</li>
						{/each}
					</ol>
				</section>
			</div>
			<section class="facts">
				<div><span class="k">Tips</span><span class="v num">{summary.tips.count}</span><small>{summary.tips.tipped_people} to people, {summary.tips.tipped_backfill} to backfill</small></div>
				<div><span class="k">The crowd took</span><span class="v num">{signedCredits(summary.crowd.extracted_total)}</span><small>{summary.crowd.orders.toLocaleString('en-US')} orders</small></div>
				<div><span class="k">Backfill</span><span class="v num">{signedCredits(summary.backfill.extracted)}</span><small>{summary.backfill.volume.toLocaleString('en-US')} lots · up to {summary.backfill.peak_on} at once</small></div>
				<div><span class="k">Decoy herds</span><span class="v num">{summary.herds}</span><small>one-sided rushes with no jump</small></div>
				<div><span class="k">Ledger</span><span class={['v', summary.zero_sum_ok ? 'ok' : 'bad']}>{summary.zero_sum_ok ? 'zero-sum every step' : 'out of balance'}</span><small>makers' profit + everyone's take = 0</small></div>
			</section>
			{#if summary.tiebreak}<p class="small muted">{summary.tiebreak}</p>{/if}
		{/if}
		{#if download}<button class="small" onclick={download}>Download the match record</button>{/if}
	</div>
{/if}

<style>
	.results {
		display: grid;
		gap: 1rem;
		container: pores / inline-size;
	}
	.hero {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto;
		align-items: center;
		gap: 1rem;
		padding: 1rem 1.2rem;
		border-radius: var(--radius);
		background: linear-gradient(90deg, color-mix(in srgb, var(--gold) 18%, var(--surface)), var(--surface) 60%);
		border: 1px solid color-mix(in srgb, var(--gold) 50%, var(--border));
	}
	.eyebrow {
		font-size: 0.75rem;
		font-weight: 850;
		letter-spacing: 0.18em;
		text-transform: uppercase;
		color: var(--gold);
	}
	.hero h2 {
		margin: 0.1rem 0;
		font-family: var(--display);
		font-size: 1.9rem;
		overflow-wrap: anywhere;
	}
	.hero p {
		margin: 0;
		color: var(--text-2);
	}
	.hero .tiny {
		display: grid;
		justify-items: end;
	}
	.size {
		font-family: var(--display);
		font-size: 2rem;
		font-weight: 900;
		color: var(--gold);
	}
	.table {
		display: grid;
		gap: 0.3rem;
	}
	.th,
	.table li {
		display: grid;
		grid-template-columns: 1.6rem minmax(0, 1fr) 5.6rem 5rem minmax(9rem, 13rem) 5rem 5.6rem 3.4rem;
		align-items: center;
		gap: 0.7rem;
	}
	.th {
		padding: 0 0.6rem;
		font-size: 0.68rem;
		font-weight: 850;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.table ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 4px;
	}
	.table li {
		padding: 0.45rem 0.6rem;
		border-radius: var(--radius-sm);
		background: color-mix(in srgb, var(--c) 6%, var(--surface));
		border-left: 4px solid var(--c);
	}
	.table li.win {
		background: color-mix(in srgb, var(--gold) 14%, var(--surface));
	}
	.table li.me {
		outline: 2px solid var(--text-3);
	}
	.table li.out {
		opacity: 0.6;
	}
	.rk {
		font-weight: 850;
		color: var(--text-2);
	}
	.who {
		display: flex;
		align-items: center;
		gap: 0.55rem;
		min-width: 0;
	}
	.nm {
		display: grid;
		min-width: 0;
	}
	.nm b {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.nm small {
		font-size: 0.74rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.r {
		text-align: right;
		display: grid;
	}
	.r small {
		font-size: 0.7rem;
		color: var(--text-3);
	}
	.sc {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.5rem;
	}
	.bars {
		position: relative;
		height: 10px;
		border-radius: 5px;
		background: var(--surface-3);
		overflow: hidden;
	}
	.bars::after {
		content: '';
		position: absolute;
		left: 50%;
		top: 0;
		bottom: 0;
		border-left: 1px solid var(--text-3);
	}
	.bars i {
		position: absolute;
		top: 0;
		height: 100%;
	}
	.bars .pos {
		left: 50%;
		background: var(--up);
	}
	.bars .neg {
		right: 50%;
		background: var(--down);
	}
	.sc b {
		font-size: 1.05rem;
		min-width: 5.5rem;
		text-align: right;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--down);
	}
	.gold {
		color: var(--gold);
	}
	.muted {
		color: var(--text-3);
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: 1rem;
		align-items: start;
	}
	.panel {
		display: grid;
		gap: 0.5rem;
		padding: 0.8rem 0.9rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		min-width: 0;
	}
	h3 {
		margin: 0;
		font-size: 0.8rem;
		letter-spacing: 0.12em;
		text-transform: uppercase;
	}
	h3 .muted {
		margin-left: 0.3rem;
		font-weight: 600;
		letter-spacing: 0;
		text-transform: none;
	}
	.jumps,
	.people {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 2px;
		font-size: 0.88rem;
	}
	.jumps li {
		display: grid;
		grid-template-columns: 2rem 4.4rem 8.5rem minmax(0, 1fr);
		gap: 0.5rem;
		padding: 0.15rem 0.3rem;
		border-bottom: 1px solid var(--border);
	}
	.people li {
		display: grid;
		grid-template-columns: 1.6rem minmax(0, 1fr) 5.5rem 5.5rem;
		gap: 0.5rem;
		padding: 0.15rem 0.3rem;
		border-bottom: 1px solid var(--border);
	}
	.people li.first {
		background: color-mix(in srgb, var(--gold) 14%, transparent);
	}
	.people b {
		text-align: right;
	}
	.pn {
		font-weight: 700;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.star {
		color: var(--warn);
	}
	.facts {
		display: grid;
		grid-template-columns: repeat(5, minmax(0, 1fr));
		gap: 0.6rem;
	}
	.facts div {
		display: grid;
		padding: 0.6rem 0.8rem;
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		border: 1px solid var(--border);
	}
	.k {
		font-size: 0.7rem;
		font-weight: 800;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.v {
		font-size: 1.15rem;
		font-weight: 850;
	}
	.v.ok {
		color: var(--good);
	}
	.v.bad {
		color: var(--bad);
	}
	.facts small {
		color: var(--text-3);
	}
	@container pores (max-width: 900px) {
		.th,
		.table li {
			grid-template-columns: 1.4rem minmax(0, 1fr) 6rem 4.6rem;
		}
		.th span:nth-child(3),
		.th span:nth-child(4),
		.th span:nth-child(6),
		.th span:nth-child(8),
		.table li > :nth-child(3),
		.table li > :nth-child(4),
		.table li > :nth-child(6),
		.table li > :nth-child(8),
		.bars {
			display: none;
		}
		.sc {
			grid-template-columns: 1fr;
		}
		.cols,
		.facts {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	/* A phone: the model's size goes under the winner's words instead of squeezing the name
	   into a column a few letters wide. */
	@container pores (max-width: 560px) {
		.hero {
			grid-template-columns: auto minmax(0, 1fr);
		}
		.hero h2 {
			font-size: 1.5rem;
			overflow-wrap: break-word;
		}
		.hero .tiny {
			grid-column: 1 / -1;
			display: flex;
			align-items: baseline;
			gap: 0.6rem;
		}
		.size {
			font-size: 1.4rem;
		}
	}
</style>
