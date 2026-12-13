<script lang="ts">
	// The result: the winner and the size of the model that won, then every seat in finishing order
	// with its ring-by-ring scores, the model size it ran each ring and its drops, and the match in
	// numbers: cuts per ring, drops and whether they paid, the market's structures and the crowd.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { assignSeats, seatColor } from '../../show/seats.ts';
	import type { ResultsProps } from '../types.ts';
	import { CAPS, RINGS } from './types.ts';
	import { chips, credits, finalResult, kib, multText, readDetail, readSummary, signedCredits } from './view.ts';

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
	const best = $derived(Math.max(1, ...rows.flatMap((r) => r.d.rings.map((x) => Math.abs(x.ring_score)))));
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
						Last seat standing on a <b class="num">{kib(summary?.winner?.rung_bytes ?? winner.d.rings.at(-1)?.bytes ?? 2048)}</b> model, with
						<b class="num">{signedCredits(winner.row.score)}</b> credits over seven rings.
					</p>
				</div>
				<div class="tiny">
					<span class="size num">{kib(summary?.winner?.rung_bytes ?? 2048)}</span>
					<span class="muted">the model that won</span>
				</div>
			</section>
		{/if}

		<section class="table" aria-label="Standings">
			<div class="th">
				<span>#</span><span>Seat</span>
				{#each CAPS as cap, i (i)}<span class="c num">R{i + 1}<small>{kib(cap)}</small></span>{/each}
				<span class="r">Score</span>
			</div>
			<ol>
				{#each rows as { row, d } (row.seat_id)}
					<li class={{ me: row.seat_id === mySeatId, cut: row.eliminated, win: row.rank === 1 }} style:--c={seatColor(row.seat_id)}>
						<span class="rk num">{row.rank ?? '–'}</span>
						<span class="who">
							<SeatAvatar seatId={row.seat_id} size={24} out={row.eliminated} />
							<span class="nm">
								<b>{name(row.seat_id)}</b>
								<small>{row.headline}{d.drops.length ? ` · ${d.drops.length} ${d.drops.length === 1 ? 'drop' : 'drops'}, ${d.drops.filter((x) => x.post > 0).length} paid` : ''}</small>
							</span>
						</span>
						{#each Array.from({ length: RINGS }, (_, i) => i + 1) as ring (ring)}
							{@const r = d.rings.find((x) => x.ring === ring)}
							<span class={['cell', { none: !r }]} title={r ? `Ring ${ring}: ${signedCredits(r.ring_score)} on ${kib(r.bytes)}${r.mult > 1 ? `, dropped (${multText(r.mult)})` : ''}; idle fees ${credits(r.idle_paid)}, trading fees ${credits(r.fees)}` : d.cut_ring != null && ring > d.cut_ring ? 'cut' : ''}>
								{#if r}
									<i class={r.ring_score >= 0 ? 'up' : 'down'} style:height="{Math.max(6, (Math.abs(r.ring_score) / best) * 100)}%"></i>
									<b class="num">{signedCredits(r.ring_score)}</b>
									<small class="num">{kib(r.bytes)}{r.mult > 1 ? ` ${multText(r.mult)}` : ''}</small>
								{:else if d.cut_ring != null && ring === d.cut_ring + 1}
									<small class="x">✕ cut</small>
								{/if}
							</span>
						{/each}
						<span class="sc num">{signedCredits(row.score)}</span>
					</li>
				{/each}
			</ol>
		</section>

		{#if summary}
			<section class="facts">
				<div><span class="k">Cuts by ring</span><span class="v num">{summary.cuts_per_ring.join(' · ') || '—'}</span></div>
				<div><span class="k">Drops</span><span class="v num">{summary.drops.count} · {summary.drops.paid_off} paid off</span><small>{summary.drops.by_seat} by a team, {summary.drops.by_rule} by a rule{summary.drops.by_organizer ? `, ${summary.drops.by_organizer} by the organizer` : ''}</small></div>
				<div><span class="k">Market</span><span class="v num">{summary.market.echoes} echoes · {summary.market.whispers} whispers</span><small>{summary.market.decoys} decoys</small></div>
				<div><span class="k">The crowd</span><span class="v num">{chips(summary.crowd.staked)} staked</span><small>{summary.crowd.bettors} bettors · {chips(summary.crowd.paid_out)} paid out</small></div>
				<div><span class="k">Ledger</span><span class={['v', summary.ledger_ok ? 'ok' : 'bad']}>{summary.ledger_ok ? 'balanced every step' : 'out of balance'}</span></div>
			</section>
		{/if}
		{#if download}<button class="small" onclick={download}>Download the match record</button>{/if}
	</div>
{/if}

<style>
	.results {
		display: grid;
		gap: 1rem;
		container: sqres / inline-size;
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
		font-size: 2rem;
		font-weight: 900;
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
		font-size: 2.4rem;
		font-weight: 900;
		color: var(--gold);
		line-height: 1;
	}
	.table {
		display: grid;
		gap: 0.3rem;
		overflow-x: auto;
	}
	.th,
	li {
		display: grid;
		grid-template-columns: 2rem minmax(13rem, 1.6fr) repeat(7, minmax(4.2rem, 1fr)) 6rem;
		align-items: center;
		gap: 0.35rem;
		min-width: 52rem;
	}
	.th {
		font-size: 0.68rem;
		font-weight: 850;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
		padding: 0 0.5rem;
	}
	.th .c {
		display: grid;
		text-align: center;
	}
	.th small {
		letter-spacing: 0;
		text-transform: none;
		color: var(--text-2);
	}
	.r {
		text-align: right;
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.3rem;
	}
	li {
		padding: 0.4rem 0.5rem;
		border-radius: var(--radius);
		background: var(--surface);
		border: 1px solid var(--border);
		border-left: 4px solid var(--c);
	}
	li.win {
		background: color-mix(in srgb, var(--gold) 10%, var(--surface));
	}
	li.me {
		box-shadow: 0 0 0 1px var(--accent);
	}
	.rk {
		font-weight: 900;
		text-align: center;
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
	}
	.nm b,
	.nm small {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.nm small {
		color: var(--text-3);
	}
	li.cut .nm b {
		color: var(--text-2);
	}
	.cell {
		position: relative;
		display: grid;
		place-items: center;
		height: 2.6rem;
		border-radius: var(--radius-sm);
		background: var(--surface-2);
		overflow: hidden;
		line-height: 1.1;
	}
	.cell.none {
		background: transparent;
	}
	.cell i {
		position: absolute;
		left: 0;
		right: 0;
		bottom: 0;
		opacity: 0.22;
	}
	.cell i.up {
		background: var(--up);
	}
	.cell i.down {
		background: var(--down);
	}
	.cell b,
	.cell small {
		position: relative;
	}
	.cell b {
		font-size: 0.86rem;
	}
	.cell small {
		font-size: 0.68rem;
		color: var(--text-3);
	}
	.x {
		color: var(--bad) !important;
		font-weight: 800;
	}
	.sc {
		text-align: right;
		font-weight: 900;
		font-size: 1.05rem;
	}
	.facts {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(11rem, 1fr));
		gap: 0.6rem;
	}
	.facts > div {
		display: grid;
		padding: 0.6rem 0.8rem;
		border-radius: var(--radius);
		background: var(--surface);
		border: 1px solid var(--border);
	}
	.k {
		font-size: 0.68rem;
		font-weight: 800;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.v {
		font-weight: 800;
		font-size: 1.1rem;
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
	@container sqres (max-width: 640px) {
		.hero {
			grid-template-columns: auto minmax(0, 1fr);
		}
		.hero .tiny {
			grid-column: 1 / -1;
			justify-items: start;
		}
	}
</style>
