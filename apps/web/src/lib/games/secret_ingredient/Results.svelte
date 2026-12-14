<script lang="ts">
	// The result: the winner and the model it won with, then every kitchen in finishing order with
	// its locked model, the val training gave it beside the profit service gave it, what the twist
	// did to it and what its pit stop did; a plot of val against profit to show whether training
	// predicted service; the ingredient opened; and every file the match published.
	import { mediaUrl } from '../../api/client.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { assignSeats, seatColor } from '../../show/seats.ts';
	import type { ResultsProps } from '../types.ts';
	import type { Card } from './types.ts';
	import { chips, credits, finalResult, kib, predictionWords, readDetail, readSummary, short, signedCredits, structureWords, TWIST_WORDS, valText } from './view.ts';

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
	const valRank = $derived.by(() => {
		const withVal = rows.filter((r) => r.d.locked?.val != null).sort((a, b) => (b.d.locked?.val ?? 0) - (a.d.locked?.val ?? 0));
		return new Map(withVal.map((r, i) => [r.row.seat_id, i + 1]));
	});

	// The card names the feeds; it is a published file, so the opening can use the names.
	let card = $state<Card | null>(null);
	$effect(() => {
		const has = match.media.some((m) => m.name === 'si-card.json');
		if (!has) return;
		const ctl = new AbortController();
		fetch(mediaUrl(match.id, 'si-card.json'), { signal: ctl.signal })
			.then((r) => (r.ok ? r.json() : null))
			.then((c) => {
				if (c && Array.isArray(c.feeds)) card = { feeds: c.feeds, structures: c.structures ?? 0, twist: !!c.twist, commit: c.commit ?? '', files: [] };
			})
			.catch(() => {});
		return () => ctl.abort();
	});

	const files = $derived.by(() => {
		const m = match.media.filter((x) => !x.content_type.startsWith('video/'));
		const uploads = m.filter((x) => x.name.startsWith('upload-'));
		return { main: m.filter((x) => !x.name.startsWith('upload-')), uploads };
	});

	// The plot: locked val across, profit up.
	const plot = $derived.by(() => {
		const pts = rows.filter((r) => r.d.locked?.val != null).map((r) => ({ id: r.row.seat_id, x: r.d.locked!.val as number, y: r.row.score }));
		const xs = pts.map((p) => p.x);
		const ys = [0, ...pts.map((p) => p.y)];
		const x0 = Math.min(...xs, 0);
		const x1 = Math.max(...xs, 1);
		const y0 = Math.min(...ys);
		const y1 = Math.max(...ys, y0 + 1);
		const W = 320;
		const H = 200;
		const P = 26;
		return {
			W,
			H,
			pts: pts.map((p) => ({ ...p, cx: P + ((p.x - x0) / (x1 - x0 || 1)) * (W - 2 * P), cy: H - P - ((p.y - y0) / (y1 - y0 || 1)) * (H - 2 * P) })),
			zeroY: H - P - ((0 - y0) / (y1 - y0 || 1)) * (H - 2 * P),
			P
		};
	});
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
						<b class="num">{signedCredits(winner.row.score)}</b> in service
						{#if winner.d.locked}on a <b class="num">{kib(winner.d.locked.bytes)}</b> model, upload #{winner.d.locked.upload_id}, val {valText(winner.d.locked.val)} at the buzzer{:else}without a model{/if}{#if winner.d.pit}, with a pit stop that turned {signedCredits(winner.d.pit.profit_before)} into {signedCredits(winner.d.pit.profit_before + winner.d.pit.profit_after)}{/if}.
					</p>
				</div>
				{#if winner.d.locked}<code class="digest num" title={winner.d.locked.digest}>{short(winner.d.locked.digest, 16)}</code>{/if}
			</section>
		{/if}

		<section class="table" aria-label="Standings">
			<div class="tablewrap">
				<table>
					<thead>
						<tr>
							<th>#</th><th>Kitchen</th><th>Locked model</th><th class="r">Val</th><th class="r">Profit</th>
							{#if summary?.twist}<th class="r">Twist: before / after</th>{/if}
							<th>Pit stop</th><th class="r">Uploads</th><th class="r">Fees · idle</th>
						</tr>
					</thead>
					<tbody>
						{#each rows as { row, d } (row.seat_id)}
							<tr class={{ me: row.seat_id === mySeatId, out: row.eliminated, win: row.rank === 1 }} style:--c={seatColor(row.seat_id)}>
								<td class="rk num">{row.rank ?? '–'}</td>
								<td class="who">
									<SeatAvatar seatId={row.seat_id} size={22} out={row.eliminated} />
									<span class="nm"><b title={name(row.seat_id)}>{name(row.seat_id)}</b><small>{row.headline}</small></span>
								</td>
								<td class="num nw">
									{#if d.locked}#{d.locked.upload_id} · {kib(d.locked.bytes)} <code title={d.locked.digest}>{short(d.locked.digest)}</code>{:else}<span class="dark">dark</span>{/if}
								</td>
								<td class="r num nw">{valText(d.locked?.val)}{#if valRank.get(row.seat_id)}<small> #{valRank.get(row.seat_id)}</small>{/if}</td>
								<td class={['r', 'num', 'nw', 'p', { neg: row.score < 0 }]}>{signedCredits(row.score)}</td>
								{#if summary?.twist}
									<td class="r num nw">{d.profit_at_twist != null ? `${signedCredits(d.profit_at_twist)} / ${signedCredits(row.score - d.profit_at_twist)}` : '—'}</td>
								{/if}
								<td class="num nw">{#if d.pit}steps {d.pit.start_step}–{d.pit.end_step}{d.pit.upload_id != null ? ` · #${d.pit.upload_id}` : ''} · after {signedCredits(d.pit.profit_after)}{:else}—{/if}</td>
								<td class="r num nw">{d.uploads}{d.failed ? ` · ${d.failed} failed` : ''}</td>
								<td class="r num nw">{credits(d.fees)} · {credits(d.idle_paid)}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</section>

		{#if summary}
			<div class="cols">
				<section class="panel">
					<h3>Did training predict service?</h3>
					<svg viewBox="0 0 {plot.W} {plot.H}" class="plot" role="img" aria-label="Locked val against service profit">
						<line class="zero" x1={plot.P} x2={plot.W - plot.P} y1={plot.zeroY} y2={plot.zeroY} />
						<text class="ax" x={plot.W - plot.P} y={plot.H - 6} text-anchor="end">val at the buzzer →</text>
						<text class="ax" x="4" y="12">profit ↑</text>
						{#each plot.pts as p (p.id)}
							<circle cx={p.cx} cy={p.cy} r="6" style:fill={seatColor(p.id)}><title>{name(p.id)}: val {valText(p.x)}, profit {signedCredits(p.y)}</title></circle>
						{/each}
					</svg>
					<p>{predictionWords(summary.val_vs_profit)}</p>
				</section>
				<section class="panel">
					<h3>The secret ingredient</h3>
					{#if summary.ingredient}
						<ul>
							{#each summary.ingredient.structures as k, i (i)}<li>{structureWords(k, card)}.</li>{/each}
						</ul>
						{#if summary.ingredient.decoys.length}<p class="small muted">Decoys: {summary.ingredient.decoys.map((x) => `${x.feed} echoed ${x.source}`).join(', ')}.</p>{/if}
					{/if}
					<p>{#if summary.twist}<b>Twist at step {summary.twist.step}:</b> {TWIST_WORDS[summary.twist.kind as keyof typeof TWIST_WORDS] ?? summary.twist.kind}.{:else}No twist.{/if}</p>
					<dl class="facts">
						<div><dt>Uploads</dt><dd class="num">{summary.uploads.total} · {summary.uploads.failed} failed</dd></div>
						<div><dt>Pit stops</dt><dd class="num">{summary.pits.called} called · {summary.pits.paid_off} paid off</dd></div>
						<div><dt>The crowd</dt><dd class="num">{summary.crowd.backers} backers · {chips(summary.crowd.staked)} staked · {summary.crowd.refunded > 0 ? `${chips(summary.crowd.refunded)} given back` : `${chips(summary.crowd.paid_out)} paid`}</dd></div>
						<div><dt>Ledger</dt><dd class={summary.ledger_ok ? 'ok' : 'bad'}>{summary.ledger_ok ? 'balanced every step' : 'out of balance'}</dd></div>
					</dl>
				</section>
			</div>
		{/if}

		{#if files.main.length || files.uploads.length}
			<section class="panel">
				<h3>The files <span class="muted small">everything after an upload re-scores from these</span></h3>
				<ul class="files">
					{#each files.main as f (f.name)}<li><a href={mediaUrl(match.id, f.name)} download>{f.name}</a> <span class="num muted">{kib(f.bytes)}</span></li>{/each}
				</ul>
				{#if files.uploads.length}
					<details>
						<summary>{files.uploads.length} uploaded models</summary>
						<ul class="files">
							{#each files.uploads as f (f.name)}<li><a href={mediaUrl(match.id, f.name)} download><code>{short(f.name.replace(/^upload-/, ''), 12)}</code></a> <span class="num muted">{kib(f.bytes)}</span></li>{/each}
						</ul>
					</details>
				{/if}
			</section>
		{/if}
		{#if download}<button class="small" onclick={download}>Download the match record</button>{/if}
	</div>
{/if}

<style>
	.results {
		display: grid;
		/* One column that may shrink: the wide table scrolls in its own box instead of stretching
		   the page, the winner's card with it, past a phone's edge. */
		grid-template-columns: minmax(0, 1fr);
		gap: 1rem;
		container: sires / inline-size;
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
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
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
	.digest {
		font-size: 0.85rem;
		color: var(--gold);
	}
	.tablewrap {
		overflow-x: auto;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.9rem;
	}
	th {
		text-align: left;
		font-size: 0.7rem;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--text-3);
		padding: 0.3rem 0.5rem;
		white-space: nowrap;
	}
	td {
		padding: 0.45rem 0.5rem;
		border-top: 1px solid var(--border);
	}
	tr {
		border-left: 3px solid var(--c);
	}
	tr.win td {
		background: color-mix(in srgb, var(--gold) 10%, transparent);
	}
	tr.me td {
		background: color-mix(in srgb, var(--c) 10%, transparent);
	}
	tr.out {
		opacity: 0.55;
	}
	.r {
		text-align: right;
	}
	.nw {
		white-space: nowrap;
	}
	.rk {
		font-weight: 900;
	}
	.who {
		display: flex;
		gap: 0.5rem;
		align-items: center;
		min-width: 12rem;
	}
	.nm {
		display: grid;
		min-width: 0;
	}
	.nm b {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		max-width: 18rem;
	}
	.nm small,
	td small {
		color: var(--text-3);
	}
	.p {
		font-weight: 900;
		color: var(--up);
	}
	.p.neg {
		color: var(--down);
	}
	.dark {
		color: var(--bad);
		font-weight: 700;
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1.3fr);
		gap: 1rem;
	}
	.panel {
		display: grid;
		align-content: start;
		gap: 0.5rem;
		padding: 0.9rem 1rem;
		border-radius: var(--radius);
		background: var(--surface);
		border: 1px solid var(--border);
		min-width: 0;
	}
	.panel h3 {
		margin: 0;
		font-size: 0.8rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
	}
	.panel p,
	.panel ul {
		margin: 0;
	}
	.plot {
		width: 100%;
		max-width: 26rem;
		height: auto;
	}
	.plot .zero {
		stroke: var(--text-3);
		stroke-dasharray: 3 3;
	}
	.plot circle {
		stroke: var(--surface);
		stroke-width: 1.5;
	}
	.ax {
		font-size: 10px;
		fill: var(--text-3);
	}
	.facts {
		margin: 0.3rem 0 0;
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.4rem 1rem;
	}
	dt {
		font-size: 0.7rem;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--text-3);
	}
	dd {
		margin: 0;
		font-weight: 700;
	}
	dd.ok {
		color: var(--good);
	}
	dd.bad {
		color: var(--bad);
	}
	.files {
		list-style: none;
		padding: 0;
		display: flex;
		flex-wrap: wrap;
		gap: 0.3rem 1.2rem;
	}
	@container sires (max-width: 760px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
		.hero {
			grid-template-columns: auto minmax(0, 1fr);
		}
		.digest {
			display: none;
		}
	}
	/* A phone: the digest goes under the winner's words. */
	@container sires (max-width: 560px) {
		.hero {
			grid-template-columns: auto minmax(0, 1fr);
		}
		.hero h2 {
			font-size: 1.5rem;
			overflow-wrap: break-word;
		}
		.digest {
			grid-column: 1 / -1;
		}
	}
</style>
