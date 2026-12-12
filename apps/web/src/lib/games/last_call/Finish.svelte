<script lang="ts">
	// The end: the winning agent and the crowd's best side by side, the final race, the crowd's
	// top ten, and the match in numbers. Nothing here moves or counts: the match is over.
	import type { ModuleStageResult } from '../../api/types.ts';
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import HistoryStrip from './HistoryStrip.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { LcPublic } from './types.ts';
	import type { HistoryTile } from './view.ts';
	import type { Split } from './types.ts';
	import { ANSWER_COLORS, ANSWERS, ANSWER_WORDS, BY_WORDS, chips, multipleText, ordinal, readSummary, type AgentRow } from './view.ts';

	let {
		pub,
		agents,
		ended,
		result,
		seatName,
		mySeatId = null,
		tiles,
		count
	}: {
		pub: LcPublic;
		agents: AgentRow[];
		ended: { text: string; data: { winner?: string | null; best_human?: string | null; by?: string; hands?: number } } | null;
		result: ModuleStageResult | null;
		seatName: (id: string | null) => string;
		mySeatId?: string | null;
		/** Every hand, as the strip under the live chart shows them. */
		tiles: HistoryTile[];
		count: Split;
	} = $props();

	const summary = $derived(result ? readSummary(result.summary) : null);
	const winnerId = $derived(ended?.data.winner ?? agents[0]?.seat_id ?? null);
	const winner = $derived(agents.find((a) => a.seat_id === winnerId) ?? null);
	const best = $derived(summary?.crowd.best_human ?? (pub.crowd_board[0] ? { name: pub.crowd_board[0].name, stack: pub.crowd_board[0].stack, pid: '' } : null));
	const bestRow = $derived(summary?.crowd.top[0] ?? null);
	const top = $derived(Math.max(1, ...agents.map((a) => a.stack)));
	const crowd = $derived(summary?.crowd.top ?? pub.crowd_board.map((c) => ({ pid: c.spectator_id, name: c.name, stack: c.stack, right: 0, played: 0 })));
	const outcomes = $derived(summary?.outcomes ?? null);
</script>

<div class="finish">
	<section class="heroes">
		<div class="hero agent" style:--c={winner ? seatColor(winner.seat_id) : 'var(--gold)'}>
			<span class="kicker">Winner</span>
			{#if winner}
				<div class="who">
					<SeatAvatar seatId={winner.seat_id} name={winner.name} size={64} ring />
					<div>
						<h2>{winner.name}</h2>
						<p class="num">{chips(winner.stack)} chips · {winner.stats.right} right</p>
					</div>
				</div>
			{:else}
				<h2>{seatName(winnerId)}</h2>
			{/if}
		</div>
		<div class="hero human">
			<span class="kicker">Best of the crowd</span>
			{#if best}
				<div class="who">
					<span class="badge" aria-hidden="true">{best.name.slice(0, 1).toUpperCase()}</span>
					<div>
						<h2>{best.name}</h2>
						<p class="num">{chips(best.stack)} chips{#if bestRow && bestRow.played}{' · '}{bestRow.right} of {bestRow.played} right{/if}</p>
					</div>
				</div>
			{:else}
				<p class="muted">Nobody from the crowd played.</p>
			{/if}
		</div>
		{#if ended}<p class="line">{ended.text}</p>{/if}
		{#if summary}
			<div class="block match">
				<h3>The match</h3>
				<dl>
					<div><dt>Hands</dt><dd class="num">{summary.hands}</dd></div>
					<div><dt>People seated</dt><dd class="num">{chips(summary.crowd.seated)}</dd></div>
					<div><dt>Agents right</dt><dd class="num">{summary.agents_right_pct != null ? `${Math.round(summary.agents_right_pct)} %` : '—'}</dd></div>
					<div><dt>Crowd right</dt><dd class="num">{summary.crowd_right_pct != null ? `${Math.round(summary.crowd_right_pct)} %` : '—'}</dd></div>
					{#if summary.biggest_pool}<div><dt>Biggest pool</dt><dd class="num">{chips(summary.biggest_pool.pool)}{summary.biggest_pool.multiple != null ? ` at ${multipleText(summary.biggest_pool.multiple)}` : ''}</dd></div>{/if}
					<div><dt>Rollovers</dt><dd class="num">{summary.rollovers}</dd></div>
				</dl>
				{#if outcomes}
					<p class="outs">
						{#each ANSWERS as a (a)}<span style:color={ANSWER_COLORS[a]}><b class="num">{outcomes[a]}</b> {ANSWER_WORDS[a].short.toLowerCase()}</span>{/each}
					</p>
				{/if}
				<p class="small muted">Ended because {BY_WORDS[summary.by] ?? summary.by}.</p>
			</div>
		{/if}
	</section>

	<section class="race" aria-label="Final standings">
		<h3>The agents, final</h3>
		<ol>
			{#each agents as a, i (a.seat_id)}
				<li class={{ out: a.status === 'out', me: a.seat_id === mySeatId }} style:--c={seatColor(a.seat_id)}>
					<span class="rk num">{ordinal(i + 1)}</span>
					<SeatAvatar seatId={a.seat_id} name={a.name} size={22} out={a.status === 'out'} />
					<span class="nm">{a.name}</span>
					<span class="bar" aria-hidden="true"><i style:width="{(a.stack / top) * 100}%"></i></span>
					<span class="v num">{a.status === 'out' ? `out in hand ${a.busted_hand ?? '—'}` : chips(a.stack)}</span>
				</li>
			{/each}
		</ol>
	</section>

	<section class="side">
		<div class="block">
			<h3>The crowd, final</h3>
			<ol class="crowd">
				{#each crowd.slice(0, 10) as c, i (c.pid || c.name)}
					<li><span class="rk num">{i + 1}</span><span class="nm">{c.name}</span><span class="v num">{c.stack > 0 ? chips(c.stack) : 'out'}</span></li>
				{/each}
			</ol>
		</div>
	</section>

	<div class="hist"><HistoryStrip {tiles} prior={pub.prior} {count} title="Every hand" /></div>
</div>

<style>
	.finish {
		display: grid;
		grid-template-columns: minmax(0, 1.25fr) minmax(0, 1fr) minmax(0, 0.9fr);
		grid-template-rows: minmax(0, 1fr) auto;
		gap: 0.7rem;
		min-height: 0;
	}
	.hist {
		grid-column: 1 / -1;
		min-width: 0;
	}
	.heroes .match {
		background: none;
		border: none;
		padding: 0.2rem 0 0;
		border-top: 1px solid var(--stage-line);
		border-radius: 0;
		padding-top: 0.8rem;
	}
	section,
	.block {
		padding: 0.8rem 0.9rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
		min-height: 0;
	}
	.side {
		display: grid;
		grid-template-rows: auto auto;
		align-content: start;
		gap: 0.7rem;
		padding: 0;
		background: none;
		border: none;
	}
	.heroes {
		display: grid;
		align-content: start;
		gap: 0.8rem;
	}
	.hero {
		padding: 1rem 1.1rem;
		border-radius: 12px;
		background: linear-gradient(135deg, color-mix(in srgb, var(--gold) 22%, transparent), transparent 70%);
		border: 1px solid color-mix(in srgb, var(--gold) 50%, transparent);
	}
	.hero.human {
		background: linear-gradient(135deg, color-mix(in srgb, #8ab4ff 18%, transparent), transparent 70%);
		border-color: color-mix(in srgb, #8ab4ff 45%, transparent);
	}
	.kicker,
	h3,
	dt {
		display: block;
		font-size: 0.7rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
		margin: 0 0 0.4rem;
	}
	.hero .kicker {
		color: var(--gold);
	}
	.hero.human .kicker {
		color: #8ab4ff;
	}
	.who {
		display: flex;
		align-items: center;
		gap: 0.9rem;
		min-width: 0;
	}
	.who > div {
		min-width: 0;
	}
	h2 {
		margin: 0;
		font-family: var(--display);
		font-size: 2rem;
		font-weight: 900;
		line-height: 1.05;
		overflow-wrap: anywhere;
	}
	.who p {
		margin: 0.2rem 0 0;
		font-size: 1.05rem;
		font-weight: 700;
		color: var(--text-2);
	}
	.badge {
		display: grid;
		place-items: center;
		width: 64px;
		height: 64px;
		flex: none;
		border-radius: 14px;
		background: color-mix(in srgb, #8ab4ff 30%, var(--surface-3));
		font-family: var(--display);
		font-size: 2rem;
		font-weight: 900;
	}
	.line {
		margin: 0;
		color: var(--text-2);
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.35rem;
	}
	.race li {
		display: grid;
		grid-template-columns: 2.2rem auto minmax(0, 1fr) minmax(2.5rem, 0.45fr) auto;
		align-items: center;
		gap: 0.5rem;
		padding: 0.4rem 0.5rem;
		border-radius: 8px;
		background: color-mix(in srgb, var(--c) 7%, transparent);
	}
	.race li.out {
		opacity: 0.55;
	}
	.race li.me {
		box-shadow: inset 0 0 0 2px var(--c);
	}
	.rk {
		font-weight: 800;
		color: var(--text-3);
		font-size: 0.85rem;
	}
	.nm {
		font-weight: 750;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.bar {
		height: 7px;
		border-radius: 4px;
		background: color-mix(in srgb, var(--text) 8%, transparent);
		overflow: hidden;
	}
	.bar i {
		display: block;
		height: 100%;
		background: var(--c);
	}
	.v {
		font-weight: 850;
		white-space: nowrap;
		text-align: right;
	}
	.crowd li {
		display: grid;
		grid-template-columns: 1.4rem minmax(0, 1fr) auto;
		gap: 0.4rem;
		font-size: 0.9rem;
	}
	dl {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.5rem 0.8rem;
		margin: 0;
	}
	dt {
		margin: 0;
		font-size: 0.62rem;
		color: var(--text-3);
	}
	dd {
		margin: 0;
		font-weight: 850;
		font-size: 1.05rem;
	}
	.outs {
		display: flex;
		gap: 0.9rem;
		margin: 0.6rem 0 0.2rem;
		font-weight: 700;
	}
	.small {
		margin: 0.3rem 0 0;
	}
	@container lc (max-width: 1100px) {
		.finish {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: none;
		}
	}
</style>
