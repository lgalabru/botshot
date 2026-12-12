<script lang="ts">
	// Burn Rate's results: the winner and how it won, the final table (what each agent kept, made
	// trading, and paid for thinking and the desk; its calls by tier, wasted and refused; its big
	// thinks and how many paid off; when it ran dry), the match in numbers, and who read the news
	// right, by news class and model tier.
	import { describeFailure } from '../../api/client.ts';
	import Empty from '../../components/Empty.svelte';
	import Icon from '../../components/Icon.svelte';
	import { shortHash, timeOfDay } from '../../format.ts';
	import { showClock } from '../../show/format.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import SeatBadge from '../../show/SeatBadge.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { ResultsProps } from '../types.ts';
	import { TIERS } from './types.ts';
	import { classInfo, credits, END_WORDS, finalResult, pct, readDetail, readSummary, readsTable, signedCredits, SYM_COLOR, TIER_COLOR, TIER_LETTER } from './view.ts';

	let { match, mySeatId = null, download = null }: ResultsProps = $props();

	const result = $derived(finalResult(match.module_results));
	const rows = $derived((result?.rows ?? []).map((r) => ({ ...r, d: readDetail(r.detail) })));
	const summary = $derived(result ? readSummary(result.summary) : null);
	const reads = $derived(summary ? readsTable(summary.reads) : []);
	const name = (id: string | null) => (id ? (match.seats.find((s) => s.id === id)?.name ?? id) : '—');
	const winner = $derived(rows[0] ?? null);
	let downloadError = $state<string | null>(null);
</script>

{#if !result || !summary}
	<Empty title="No result yet">The final table appears here when the bell rings or one agent is left.</Empty>
{:else}
	<div class="stack">
		{#if winner}
			<section class="card crown" style:--c={seatColor(winner.seat_id)}>
				<SeatAvatar seatId={winner.seat_id} size={64} ring />
				<div class="words">
					<div class="kicker">Winner · {END_WORDS[summary.end] ?? summary.end}</div>
					<div class="name">{name(winner.seat_id)}</div>
					<div class="small muted">{winner.headline}</div>
				</div>
				<dl class="facts">
					<div><dt>Match</dt><dd class="num">{showClock(summary.duration_ms)}</dd></div>
					<div><dt>Levels</dt><dd class="num">{summary.levels}</dd></div>
					<div><dt>Calls</dt><dd class="num">{credits(summary.calls)}</dd></div>
					<div><dt>Spent thinking</dt><dd class="num">{credits(summary.credits_thinking)}</dd></div>
					<div><dt>Desk fees</dt><dd class="num">{credits(summary.credits_desk)}</dd></div>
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
							<th>Agent</th>
							<th class="r">Wallet</th>
							<th class="r">Trading</th>
							<th class="r">Thinking</th>
							<th class="r">Desk</th>
							<th class="r">Exchange fees</th>
							<th class="r">Calls</th>
							<th class="r" title="Calls whose answer was late, unreadable or failed; calls it could not afford">Wasted · refused</th>
							<th class="r" title="Big thinks, and how many paid off">Big thinks</th>
							<th class="r">Out</th>
						</tr>
					</thead>
					<tbody>
						{#each rows as r (r.seat_id)}
							<tr class={{ me: r.seat_id === mySeatId, first: r.rank === 1 }}>
								<td class="num">{r.rank ?? '—'}</td>
								<td><SeatBadge seatId={r.seat_id} name={name(r.seat_id)} out={r.eliminated} you={r.seat_id === mySeatId} /></td>
								<td class="r num strong">{credits(r.d.wallet)}</td>
								<td class={['r', 'num', r.d.trading_pnl >= 0 ? 'up' : 'down']}>{signedCredits(r.d.trading_pnl)}</td>
								<td class="r num down">{credits(-r.d.spent_thinking)}</td>
								<td class="r num">{credits(-r.d.spent_desk)}</td>
								<td class="r num muted">{credits(-r.d.fees)}</td>
								<td class="r num"><span class="calls">{#each TIERS as t (t)}{#if r.d.calls[t]}<span style:color={TIER_COLOR[t]}>{r.d.calls[t]} {TIER_LETTER[t]}</span>{/if}{/each}{#if !TIERS.some((t) => r.d.calls[t])}<span class="muted">none</span>{/if}</span></td>
								<td class="r num">{r.d.wasted} · {r.d.refused}</td>
								<td class="r num">{r.d.big_thinks ? `${r.d.paid_off} of ${r.d.big_thinks} paid` : '—'}</td>
								<td class="r num">{r.d.out_at_ms != null ? `${showClock(r.d.out_at_ms)} · L${r.d.out_level}` : '—'}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</section>

		<div class="two">
			<section class="card">
				<h3>Who read the news right</h3>
				<p class="small muted">A news-triggered answer counts as right when it bet on the side the item truly moved the price. Right of total, by class and model tier.</p>
				<div class="table-wrap">
					<table class="reads">
						<thead><tr><th>Class</th>{#each TIERS as t (t)}<th class="r" style:color={TIER_COLOR[t]}>{t}</th>{/each}</tr></thead>
						<tbody>
							{#each reads as row (row.cls)}
								<tr>
									<td><span class={['cls', classInfo(row.cls).tone]}>{classInfo(row.cls).word}</span></td>
									{#each row.cells as c (c.tier)}
										<td class="r num">
											{#if c.total}
												<span class="share"><i style:width="{(c.share ?? 0) * 100}%" style:background={TIER_COLOR[c.tier]}></i></span>
												{c.right}/{c.total}
											{:else}<span class="muted">—</span>{/if}
										</td>
									{/each}
								</tr>
							{/each}
						</tbody>
					</table>
				</div>
			</section>
			<section class="card">
				<h3>The news, opened</h3>
				{#if summary.news.length}
					<ol class="news">
						{#each summary.news as n (n.id)}
							<li>
								<b style:color={SYM_COLOR[n.sym]}>{n.sym}</b>
								<span class={['cls', classInfo(n.class).tone]}>{classInfo(n.class).word}</span>
								<span class={['num', 'imp', n.impact_pct >= 0 ? 'up' : 'down']}>{pct(n.impact_pct)}</span>
								<span class="best small">{n.best_seat_id ? `best: ${name(n.best_seat_id)}` : 'nobody made money on it'}</span>
							</li>
						{/each}
					</ol>
				{:else}
					<p class="muted small">No news was published.</p>
				{/if}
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
	tr.first td {
		background: color-mix(in srgb, var(--gold) 10%, transparent);
	}
	.calls {
		display: inline-flex;
		gap: 0.35rem;
		font-weight: 700;
	}
	td {
		white-space: nowrap;
	}
	.two {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: 1rem;
	}
	.cls {
		font-size: 0.72rem;
		font-weight: 800;
		text-transform: uppercase;
		letter-spacing: 0.05em;
		color: var(--text-2);
	}
	.cls.warn {
		color: var(--warn);
	}
	.cls.bad {
		color: var(--bad);
	}
	.cls.info {
		color: var(--info);
	}
	.share {
		display: inline-block;
		width: 3rem;
		height: 0.45rem;
		margin-right: 0.4rem;
		border-radius: 999px;
		background: color-mix(in srgb, var(--text) 10%, transparent);
		overflow: hidden;
		vertical-align: middle;
	}
	.share i {
		display: block;
		height: 100%;
	}
	.news {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.25rem;
		max-height: 20rem;
		overflow: auto;
	}
	.news li {
		display: grid;
		grid-template-columns: 2.6rem 6.5rem 4rem minmax(0, 1fr);
		align-items: center;
		gap: 0.5rem;
	}
	.imp {
		font-weight: 800;
		text-align: right;
	}
	.best {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		color: var(--text-2);
	}
	@media (max-width: 900px) {
		.two {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
