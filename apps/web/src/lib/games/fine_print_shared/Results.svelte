<script lang="ts">
	// The result: the winner with its points, then every seat in finishing order with its place,
	// score and copies' band in each heat, the prompt version it played and whether it was a copy,
	// how many versions it posted, its slippage and its answers; then each heat's market and pool,
	// the Copycat against the leader it copied, the crowd's pot and picks, and model usage.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { assignSeats, seatColor } from '../../show/seats.ts';
	import type { ResultsProps } from '../types.ts';
	import { chips, ordinal, pct, points, price, readResult, readSettings } from './view.ts';

	let { match, mySeatId = null, download = null }: ResultsProps = $props();

	const result = $derived(readResult(match.module_results));
	const heats = $derived(readSettings(match.settings).heats);
	const name = (id: string) => match.seats.find((s) => s.id === id)?.name ?? id;
	const rows = $derived([...(result?.rows ?? [])].sort((a, b) => (a.rank ?? 99) - (b.rank ?? 99)));
	$effect(() => assignSeats(match.seats.map((s) => s.id)));
	const winner = $derived(rows.find((r) => r.rank === 1) ?? null);
	const scale = $derived(Math.max(0.005, ...rows.flatMap((r) => r.detail.heats.flatMap((h) => [Math.abs(h.band[0]), Math.abs(h.band[1])]))));
	const pos = (r: number) => Math.max(0, Math.min(100, 50 + (r / (2 * scale)) * 100));
	const usage = $derived(result ? Object.entries(result.summary.usage) : []);
	const cost = $derived(usage.reduce((n, [, u]) => n + (u.cost_usd ?? 0), 0));
	const tokens = $derived(usage.reduce((n, [, u]) => n + u.tokens, 0));
</script>

{#if !result}
	<p class="muted">No result yet: the match has not finished.</p>
{:else}
	<div class="results" style:--fp="#4fb3a0">
		{#if result.voided}<p class="notice bad">This match was voided: it was cancelled before it finished.</p>{/if}
		{#if winner}
			<section class="hero" style:--c={seatColor(winner.seat_id)}>
				<SeatAvatar seatId={winner.seat_id} size={64} ring />
				<div class="hw">
					<span class="eyebrow">Winner</span>
					<h2 dir="auto">{name(winner.seat_id)}</h2>
					<p>{winner.headline}</p>
				</div>
				<div class="big">
					<span class="v num">{points(winner.detail.points)}</span>
					<span class="muted">points</span>
				</div>
			</section>
		{/if}

		<section class="table" aria-label="Standings">
			<div class="grid" style:--h={heats}>
			<div class="th">
				<span>#</span><span>Seat</span>
				{#each Array.from({ length: heats }, (_, i) => i + 1) as h (h)}<span class="c">Heat {h}</span>{/each}
				<span class="r">Pts</span>
			</div>
			<ol>
				{#each rows as row (row.seat_id)}
					{@const d = row.detail}
					<li class={{ me: row.seat_id === mySeatId, out: row.eliminated, win: row.rank === 1 }} style:--c={seatColor(row.seat_id)}>
						<span class="rk num">{row.rank ?? '–'}</span>
						<span class="who">
							<SeatAvatar seatId={row.seat_id} size={24} out={row.eliminated} />
							<span class="nm">
								<b dir="auto">{name(row.seat_id)}</b>
								<small class="num">
									{d.versions} {d.versions === 1 ? 'version' : 'versions'}{#if d.slippage_bps != null}{' · '}slippage {d.slippage_bps.toFixed(1)} bps{/if}
									· answers {d.answers.ok} ok{#if d.answers.invalid}{' · '}{d.answers.invalid} invalid{/if}{#if d.answers.late}{' · '}{d.answers.late} late{/if}{#if d.answers.failed}{' · '}{d.answers.failed} failed{/if}
								</small>
							</span>
						</span>
						{#each Array.from({ length: heats }, (_, i) => i + 1) as h (h)}
							{@const x = d.heats.find((y) => y.heat === h)}
							<span class={['cell', { none: !x, first: x?.rank === 1 }]} title={x ? `Heat ${h}: ${ordinal(x.rank)}, ${pct(x.score)}, copies ${pct(x.band[0])} to ${pct(x.band[1])}, prompt v${x.prompt_version}${x.copy_of ? `, a copy of ${name(x.copy_of)}` : ''}` : ''}>
								{#if x}
									<span class="top"><b class="num">{ordinal(x.rank)}</b> <span class={['num', 'sc', x.score >= 0 ? 'up' : 'down']}>{pct(x.score)}</span></span>
									<span class="band" aria-hidden="true"><i class="zero"></i><i class="rng" style:left="{pos(x.band[0])}%" style:width="{Math.max(1, pos(x.band[1]) - pos(x.band[0]))}%"></i><i class="mean" style:left="{pos(x.score)}%"></i></span>
									<small class="num">v{x.prompt_version}{#if x.copy_of}{' · '}<span class="copy">COPY</span> {name(x.copy_of)}{/if}</small>
								{:else}
									<small>—</small>
								{/if}
							</span>
						{/each}
						<span class="pts num">{points(d.points)}</span>
					</li>
				{/each}
			</ol>
			</div>
		</section>

		<section class="facts">
			{#each result.summary.heats as h (h.heat)}
				<div>
					<span class="k">Heat {h.heat}{h.tries > 1 ? ` · ${h.tries} tries` : ''}</span>
					<span class="v"><span dir="auto">{h.winner.map(name).join(', ') || '—'}</span></span>
					<small class="num">INK {price(h.fair_start)} → {price(h.fair_end)} · {h.regimes.join(', ')} · pool {chips(h.pool)}, paid {chips(h.paid)}</small>
				</div>
			{/each}
			{#each result.summary.copycat as c (c.heat)}
				<div>
					<span class="k">Copycat · heat {c.heat}</span>
					<span class="v num">{c.copier_score != null ? pct(c.copier_score) : '—'} against {c.leader_score != null ? pct(c.leader_score) : '—'}</span>
					<small>{name(c.copier)} copied {name(c.leader)}{#if c.leader_slippage_bps != null}; the leader paid {c.leader_slippage_bps.toFixed(1)} bps, the field {c.field_slippage_bps?.toFixed(1) ?? '—'}{/if}</small>
				</div>
			{/each}
			{#if result.summary.crowd}
				{@const c = result.summary.crowd}
				<div>
					<span class="k">The crowd's lines</span>
					<span class="v num">{c.overwrites} overwrites</span>
					<small class="num">{chips(c.fees)} in fees · pot {chips(c.pot)}, {chips(c.pot_paid)} paid to authors · {c.blanked} blanked{c.blocked ? ` · ${c.blocked} blocked` : ''}</small>
				</div>
				<div>
					<span class="k">Picks</span>
					<span class="v num">{chips(c.picks_staked)} staked</span>
					<small class="num">{chips(c.picks_paid)} paid · {c.spectators} spectators</small>
				</div>
			{/if}
			<div>
				<span class="k">Model calls</span>
				<span class="v num">{result.summary.calls.decide.toLocaleString('en-US')} decide · {result.summary.calls.rewrite} rewrite</span>
				<small class="num">{tokens.toLocaleString('en-US')} tokens{cost > 0 ? ` · $${cost.toFixed(4)}` : ''}</small>
			</div>
		</section>
		{#if download}<button class="small" onclick={download}>Download the match record</button>{/if}
	</div>
{/if}

<style>
	.results {
		display: grid;
		gap: 1rem;
		container: fpres / inline-size;
	}
	.hero {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto;
		align-items: center;
		gap: 1rem;
		padding: 1rem 1.2rem;
		border-radius: var(--radius);
		background: linear-gradient(90deg, color-mix(in srgb, var(--c) 18%, var(--surface)), var(--surface) 60%);
		border: 1px solid var(--border);
		border-left: 4px solid var(--c);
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
	.big {
		display: grid;
		justify-items: center;
	}
	.big .v {
		font-family: var(--display);
		font-size: 2.6rem;
		font-weight: 900;
		color: var(--gold);
		line-height: 1;
	}
	/* One grid for the header and every row, so a long name cannot push one row's heats out of
	   line with the others'. */
	.grid {
		display: grid;
		grid-template-columns: 2rem minmax(10rem, 1.4fr) repeat(var(--h), minmax(7.5rem, 1fr)) 3.5rem;
		column-gap: 0.6rem;
	}
	.th,
	.table ol,
	.table li {
		grid-column: 1 / -1;
		display: grid;
		grid-template-columns: subgrid;
		align-items: center;
	}
	.th {
		padding: 0 0.7rem 0.3rem;
		font-size: 0.68rem;
		font-weight: 800;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.table {
		overflow-x: auto;
	}
	.table ol {
		list-style: none;
		margin: 0;
		padding: 0;
		row-gap: 0.35rem;
	}
	.table li {
		padding: 0.5rem 0.7rem;
		border-radius: var(--radius-sm);
		background: var(--surface);
		border: 1px solid var(--border);
		border-left: 3px solid var(--c);
	}
	.table li.me {
		box-shadow: 0 0 0 1px var(--accent);
	}
	.table li.win {
		background: color-mix(in srgb, var(--gold) 7%, var(--surface));
	}
	.table li.out {
		opacity: 0.7;
	}
	.rk {
		font-weight: 850;
		font-size: 1.1rem;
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
	.nm b {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.nm small {
		color: var(--text-2);
	}
	.cell {
		display: grid;
		gap: 0.15rem;
		min-width: 0;
	}
	.cell.first b {
		color: var(--gold);
	}
	.cell small {
		color: var(--text-2);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.sc.up {
		color: var(--up);
	}
	.sc.down {
		color: var(--down);
	}
	.copy {
		font-weight: 850;
		color: var(--warn);
		font-size: 0.85em;
	}
	.band {
		position: relative;
		height: 8px;
		border-radius: 4px;
		background: color-mix(in srgb, var(--text) 8%, transparent);
	}
	.band i {
		position: absolute;
		top: 0;
		bottom: 0;
	}
	.band .zero {
		left: 50%;
		width: 1px;
		background: color-mix(in srgb, var(--text) 35%, transparent);
	}
	.band .rng {
		border-radius: 4px;
		background: color-mix(in srgb, var(--c) 70%, transparent);
	}
	.band .mean {
		width: 2px;
		top: -2px;
		bottom: -2px;
		background: var(--text);
		transform: translateX(-1px);
	}
	.pts {
		text-align: right;
		font-family: var(--display);
		font-size: 1.3rem;
		font-weight: 900;
	}
	.r {
		text-align: right;
	}
	.facts {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 16rem), 1fr));
		gap: 0.6rem;
	}
	.facts > div {
		display: grid;
		gap: 0.15rem;
		padding: 0.6rem 0.8rem;
		border-radius: var(--radius-sm);
		background: var(--surface);
		border: 1px solid var(--border);
		min-width: 0;
	}
	.k {
		font-size: 0.68rem;
		font-weight: 850;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.v {
		font-weight: 800;
		font-size: 1.05rem;
		overflow-wrap: anywhere;
	}
	.facts small {
		color: var(--text-2);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	@container fpres (max-width: 600px) {
		.hero {
			grid-template-columns: auto minmax(0, 1fr);
		}
		.big {
			grid-column: 1 / -1;
			justify-items: start;
		}
	}
</style>
