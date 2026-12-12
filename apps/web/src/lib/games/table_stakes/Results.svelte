<script lang="ts">
	// Table Stakes' results: the winner and how it won, the final table (last stack and peak, when
	// each seat bust, what it made on its own forced quotes and elsewhere, how often it talked and
	// lied, its late or invalid answers), the match in numbers and what the crowd did.
	import { describeFailure } from '../../api/client.ts';
	import Empty from '../../components/Empty.svelte';
	import Icon from '../../components/Icon.svelte';
	import { shortHash, timeOfDay } from '../../format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import SeatBadge from '../../show/SeatBadge.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { ResultsProps } from '../types.ts';
	import { BY_WORDS, chips, finalResult, readDetail, readSummary, signedChips } from './view.ts';

	let { match, mySeatId = null, download = null }: ResultsProps = $props();

	const result = $derived(finalResult(match.module_results));
	const rows = $derived((result?.rows ?? []).map((r) => ({ ...r, d: readDetail(r.detail) })));
	const summary = $derived(result ? readSummary(result.summary) : null);
	const name = (id: string | null) => (id ? (match.seats.find((s) => s.id === id)?.name ?? id) : '—');
	const winner = $derived(rows[0] ?? null);
	const liar = $derived(rows.filter((r) => r.d.bluffs > 0).sort((a, b) => b.d.bluffs - a.d.bluffs)[0] ?? null);
	let downloadError = $state<string | null>(null);
</script>

{#if !result || !summary}
	<Empty title="No result yet">The final table appears here when one seat is left or the bell rings.</Empty>
{:else}
	<div class="stack">
		{#if winner}
			<section class="card crown" style:--c={seatColor(winner.seat_id)}>
				<SeatAvatar seatId={winner.seat_id} size={64} ring />
				<div class="words">
					<div class="kicker">Winner · {BY_WORDS[summary.by] ?? summary.by}</div>
					<div class="name">{name(winner.seat_id)}</div>
					<div class="small muted">{winner.headline}</div>
				</div>
				<dl class="facts">
					<div><dt>Hands</dt><dd class="num">{summary.hands}</dd></div>
					<div><dt>Blind levels</dt><dd class="num">{summary.levels}</dd></div>
					<div><dt>Lots traded</dt><dd class="num">{chips(summary.volume)}</dd></div>
					<div><dt>Deals checked</dt><dd class="num">{summary.deals_verified} of {summary.hands}</dd></div>
				</dl>
			</section>
		{/if}

		<section class="card">
			<div class="spread">
				<h3>Final table</h3>
				<span class="row">
					<span class="tiny muted">ended {timeOfDay(result.ended_at)} · record #{result.record_head.seq} <code>{shortHash(result.record_head.hash, 10)}</code></span>
					{#if download}
						<button class="small" onclick={() => download?.().catch((e) => (downloadError = describeFailure(e)))}><Icon name="download" size={14} /> Match record</button>
					{/if}
				</span>
			</div>
			{#if downloadError}<div class="notice bad">{downloadError}</div>{/if}
			<div class="table-wrap">
				<table>
					<thead>
						<tr>
							<th>#</th>
							<th>Seat</th>
							<th class="r">Stack</th>
							<th class="r">Peak</th>
							<th>Result</th>
							<th class="r" title="Chips made on fills against its own forced quotes">On its quotes</th>
							<th class="r" title="Chips made on every other fill">Other trades</th>
							<th class="r" title="Forced quotes posted, and how many were the default">Quotes · default</th>
							<th class="r">Fees</th>
							<th class="r" title="Lots filled">Volume</th>
							<th class="r" title="Chat lines, claims about its card, and how many claims were false">Talk · claims · bluffs</th>
							<th class="r" title="Calls, and how many came late or could not be read">Calls · late · invalid</th>
						</tr>
					</thead>
					<tbody>
						{#each rows as r (r.seat_id)}
							<tr class={{ me: r.seat_id === mySeatId, first: r.rank === 1 }}>
								<td class="num">{r.rank ?? '—'}</td>
								<td><SeatBadge seatId={r.seat_id} name={name(r.seat_id)} out={r.eliminated} you={r.seat_id === mySeatId} /></td>
								<td class="r num strong">{chips(r.d.stack)}</td>
								<td class="r num muted">{chips(r.d.peak)}</td>
								<td class="muted">{r.headline}</td>
								<td class={['r', 'num', r.d.pnl_forced >= 0 ? 'up' : 'down']}>{signedChips(r.d.pnl_forced)}</td>
								<td class={['r', 'num', r.d.pnl_other >= 0 ? 'up' : 'down']}>{signedChips(r.d.pnl_other)}</td>
								<td class="r num">{r.d.forced_quotes} · {r.d.defaults}</td>
								<td class="r num muted">{r.d.fees ? chips(-r.d.fees) : '0'}</td>
								<td class="r num">{chips(r.d.volume)}</td>
								<td class="r num">{r.d.chat_lines} · {r.d.claims} · <span class={{ bluffs: r.d.bluffs > 0 }}>{r.d.bluffs}</span></td>
								<td class="r num">{r.d.calls} · {r.d.late} · {r.d.invalid}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</section>

		<div class="two">
			<section class="card">
				<h3>The match in numbers</h3>
				<dl class="grid">
					<div><dt>How it ended</dt><dd>{summary.by === 'last_seat' ? 'One seat left' : 'At the bell'}</dd></div>
					<div><dt>Levels brought forward by the crowd</dt><dd class="num">{summary.crowd_levels}</dd></div>
					{#if summary.biggest_swing}
						<div><dt>Biggest swing</dt><dd><span class={['num', summary.biggest_swing.delta >= 0 ? 'up' : 'down']}>{signedChips(summary.biggest_swing.delta)}</span> · {name(summary.biggest_swing.seat_id)}, hand {summary.biggest_swing.hand}</dd></div>
					{/if}
					{#if liar}
						<div><dt>Most bluffs</dt><dd>{name(liar.seat_id)} · <span class="num">{liar.d.bluffs}</span> of {liar.d.claims} claims</dd></div>
					{/if}
				</dl>
			</section>
			<section class="card">
				<h3>The crowd</h3>
				<dl class="grid">
					<div><dt>Bettors</dt><dd class="num">{summary.crowd.bettors}</dd></div>
					<div><dt>Bust pools paid</dt><dd class="num">{summary.crowd.pools_paid} · {chips(summary.crowd.paid_out)} chips</dd></div>
					<div><dt>Clock pulled forward</dt><dd class="num">{chips(summary.crowd.clock_seconds)} s</dd></div>
					<div><dt>Paid for the clock</dt><dd class="num">{chips(summary.crowd.clock_paid)} chips</dd></div>
				</dl>
			</section>
		</div>
	</div>
{/if}

<style>
	.crown {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: 1rem 1.4rem;
		background: radial-gradient(80% 100% at 0% 0%, color-mix(in srgb, var(--gold) 14%, transparent), transparent 70%), var(--surface);
		border-color: color-mix(in srgb, var(--gold) 40%, var(--border));
	}
	.words {
		min-width: 0;
		flex: 1 1 16rem;
	}
	.kicker {
		font-size: 0.75rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--gold);
	}
	.name {
		font-family: var(--display);
		font-weight: 900;
		font-size: 1.9rem;
		line-height: 1.1;
		color: var(--c);
		overflow-wrap: anywhere;
	}
	.facts {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 1.4rem;
		margin: 0;
	}
	dt {
		font-size: 0.66rem;
		color: var(--text-3);
		text-transform: uppercase;
		letter-spacing: 0.08em;
	}
	dd {
		margin: 0;
		font-weight: 800;
		font-size: 1.15rem;
	}
	.r {
		text-align: right;
	}
	.strong {
		font-weight: 800;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--bad);
	}
	.bluffs {
		color: var(--bad);
		font-weight: 800;
	}
	tr.first td {
		background: color-mix(in srgb, var(--gold) 10%, transparent);
	}
	td {
		white-space: nowrap;
	}
	.two {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: 1rem;
	}
	/* Side by side, the site's spacing between stacked cards would push the second one down. */
	.two > .card {
		margin-top: 0;
	}
	dl.grid {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.7rem 1rem;
		margin: 0.5rem 0 0;
	}
	dl.grid dd {
		font-size: 1rem;
	}
	@media (max-width: 900px) {
		.two,
		dl.grid {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
