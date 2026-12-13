<script lang="ts">
	// The three answers. While betting is open: each with the bank's base rate, and how many have
	// staked (never how much: stakes are sealed). At the close the bars rise per answer, crowd and
	// agents apart, with what one chip on each would pay. In the hour the answer the price sits in
	// is marked; at the payout the right answer takes the pool, with its multiple, the winners and
	// who was confidently wrong.
	import type { Answer, LcPublic, Payout, Phase } from './types.ts';
	import { ANSWER_COLORS, ANSWER_WORDS, answerFor, chips, multipleText, shortChips, type AnswerRow, type ChartModel } from './view.ts';

	let {
		rows,
		pub,
		phase,
		payout,
		chart,
		compact = false
	}: {
		rows: AnswerRow[];
		pub: LcPublic;
		phase: Phase;
		payout: Payout | null;
		chart: ChartModel | null;
		/** The viewer's own stake control is open above: keep this short. */
		compact?: boolean;
	} = $props();

	const shown = $derived(pub.pool != null && (phase === 'closed' || phase === 'playback' || phase === 'payout' || phase === 'break'));
	const nowIn = $derived(phase === 'playback' && chart?.nowRatio != null ? answerFor(chart.nowRatio) : null);
	const c = $derived(pub.counts);
	const staking = $derived(phase === 'deal' || phase === 'betting');
	const settledOn = $derived(payout && !payout.returned && !payout.rolled ? payout.answer : null);
</script>

<section class={['answers', phase, { compact }]} aria-label="The three answers">
	<header>
		<h3>{settledOn ? 'The answer' : 'Where was it an hour later?'}</h3>
		{#if shown && pub.pool}
			<span class="pool num">Pool <b>{chips(pub.pool.total)}</b></span>
		{:else if pub.carry > 0}
			<span class="pool num carry">+{chips(pub.carry)} rolled over</span>
		{/if}
	</header>

	<ol class="rows">
		{#each rows as r (r.answer)}
			<li class={['row', r.answer, { right: r.right === true, wrong: r.right === false, now: nowIn === r.answer }]} style:--c={ANSWER_COLORS[r.answer]}>
				<div class="top">
					<span class="title">{r.title}</span>
					<span class="band">{r.band}</span>
					{#if r.right === true}<span class="tag win">Right</span>{:else if nowIn === r.answer}<span class="tag now">Now</span>{/if}
					<span class="prior num" title="The bank's share of hands with this answer">{r.prior} %</span>
				</div>
				{#if shown && settledOn}
					<div class="nums">
						<span class="num amt">{chips(r.total)}</span>
						<!-- After the payout a missed answer's line has "would have paid" to fit: the split is left to the right answer. -->
						{#if r.right}<span class="split num">crowd {shortChips(r.crowd)} · agents {shortChips(r.agents)}</span>{/if}
						<span class="pays num">{r.right ? `paid ${r.pays != null ? multipleText(r.pays) : '—'}` : r.pays != null ? `would have paid ${multipleText(r.pays)}` : 'nobody'}</span>
					</div>
				{:else if shown}
					<div class="bar" aria-hidden="true">
						<i class="crowd" style:width="{r.total ? (r.scale * r.crowd * 100) / r.total : 0}%"></i>
						<i class="agents" style:width="{r.total ? (r.scale * r.agents * 100) / r.total : 0}%"></i>
					</div>
					<div class="nums">
						<span class="num amt">{chips(r.total)}</span>
						<span class="split num">crowd {shortChips(r.crowd)} · agents {shortChips(r.agents)}</span>
						<span class="pays num">{r.pays != null ? `pays ${multipleText(r.pays)}` : 'nobody'}</span>
					</div>
				{:else}
					<div class="bar prior-bar" aria-hidden="true"><i style:width="{r.prior}%"></i></div>
				{/if}
			</li>
		{/each}
	</ol>

	{#if staking}
		<div class="foot">
			{#if phase === 'deal'}
				<p class="hint">Betting opens in a moment. The bank's shares are how often each answer came up in its hands.</p>
			{:else}
				<div class="staked">
					<span class="sl">Staked so far · amounts sealed</span>
					<div class="meter">
						<span class="mk">Agents</span>
						<span class="mb"><i style:width="{(c.staked_agents / Math.max(1, c.agents_in)) * 100}%"></i></span>
						<span class="mv num">{c.staked_agents}/{c.agents_in}</span>
					</div>
					<div class="meter">
						<span class="mk">People</span>
						<span class="mb"><i style:width="{(c.staked_humans / Math.max(1, c.humans_in)) * 100}%"></i></span>
						<span class="mv num">{chips(c.staked_humans)}/{chips(c.humans_in)}</span>
					</div>
				</div>
			{/if}
		</div>
	{:else if payout && (phase === 'payout' || phase === 'break')}
		<div class="foot payout">
			{#if payout.rolled}
				<p class="big roll">Nobody called it. <b class="num">{chips(pub.carry || payout.pool)}</b> rolls over to the next hand.</p>
			{:else if payout.returned}
				<p class="big roll">Nobody called it. The pool goes back to the stakes.</p>
			{:else}
				<p class="big">
					<b class="num mult">{payout.multiple != null ? multipleText(payout.multiple) : '—'}</b>
					<span>{chips(payout.winners)} {payout.winners === 1 ? 'winner splits' : 'winners split'} <b class="num">{chips(payout.pool)}</b></span>
				</p>
				{#if payout.top.length}
					<ul class="who">
						{#each payout.top.slice(0, compact ? 2 : 3) as w (w.pid)}
							<li><span class="nm">{w.name}</span>{#if w.pid.startsWith('seat:')}<span class="ag">agent</span>{/if}<span class="num good">+{chips(w.won)}</span></li>
						{/each}
					</ul>
				{/if}
			{/if}
			{#if payout.confidently_wrong.length && !compact}
				<div class="wrongs">
					<span class="sl">Confidently wrong</span>
					<ul class="who">
						{#each payout.confidently_wrong as w (w.pid)}
							<li><span class="nm">{w.name}</span><span class="on">{Math.round(w.share * 100)} % on {ANSWER_WORDS[w.on].short.toLowerCase()}</span><span class="num bad">−{chips(w.lost)}</span></li>
						{/each}
					</ul>
				</div>
			{/if}
		</div>
	{:else if shown && pub.pool}
		<div class="foot">
			<p class="hint num">
				<span class="key crowd"></span> crowd <span class="key agents"></span> agents
				{#if pub.pool.dead > 0}· {chips(pub.pool.dead)} dead money from players who did not stake{/if}
				{#if pub.carry > 0}· {chips(pub.carry)} rolled in{/if}
			</p>
		</div>
	{/if}
</section>

<style>
	.answers {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 0.45rem;
		padding: 0.6rem 0.75rem 0.65rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-width: 0;
	}
	header {
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		align-items: baseline;
		gap: 0 0.6rem;
		min-width: 0;
	}
	h3,
	.sl {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
	}
	header h3 {
		flex: 1 1 10rem;
		min-width: 0;
		white-space: normal;
	}
	.pool {
		flex: none;
		font-size: 0.9rem;
		color: var(--text-2);
		white-space: nowrap;
	}
	.pool b {
		font-size: 1.25rem;
		color: var(--gold);
	}
	.pool.carry {
		color: #7fd1ff;
		font-weight: 800;
	}
	.rows {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.4rem;
	}
	.row {
		display: grid;
		gap: 0.28rem;
		padding: 0.45rem 0.6rem;
		border-radius: 9px;
		background: color-mix(in srgb, var(--c) 8%, transparent);
		border: 1px solid color-mix(in srgb, var(--c) 30%, transparent);
		border-left: 4px solid var(--c);
		transition:
			opacity 0.5s,
			background 0.5s,
			box-shadow 0.5s;
	}
	.row.right {
		background: color-mix(in srgb, var(--c) 22%, transparent);
		box-shadow: 0 0 0 2px var(--c), 0 0 24px color-mix(in srgb, var(--c) 40%, transparent);
	}
	.row.wrong {
		opacity: 0.45;
	}
	.row.now {
		box-shadow: 0 0 0 1px var(--c);
	}
	.top {
		display: flex;
		align-items: baseline;
		gap: 0.5rem;
		min-width: 0;
	}
	.title {
		font-weight: 900;
		font-size: 1.05rem;
		white-space: nowrap;
	}
	.band {
		font-size: 0.74rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.prior {
		margin-left: auto;
		font-size: 0.8rem;
		font-weight: 800;
		color: var(--text-2);
		white-space: nowrap;
	}
	.prior::before {
		content: 'bank ';
		font-weight: 600;
		color: var(--text-3);
	}
	.tag {
		font-size: 0.62rem;
		font-weight: 900;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		padding: 0.05rem 0.4rem;
		border-radius: 999px;
		white-space: nowrap;
	}
	.tag.win {
		background: var(--c);
		color: #0b0f14;
	}
	.tag.now {
		border: 1px solid var(--c);
		color: var(--c);
	}
	.bar {
		display: flex;
		height: 12px;
		border-radius: 6px;
		background: color-mix(in srgb, var(--text) 8%, transparent);
		overflow: hidden;
	}
	.bar i {
		display: block;
		height: 100%;
		transition: width 0.9s cubic-bezier(0.2, 0.8, 0.2, 1);
	}
	.bar .crowd {
		background: var(--c);
	}
	.bar .agents {
		background: repeating-linear-gradient(135deg, var(--c) 0 4px, color-mix(in srgb, var(--c) 45%, transparent) 4px 8px);
	}
	.prior-bar {
		height: 6px;
	}
	.prior-bar i {
		background: color-mix(in srgb, var(--c) 70%, transparent);
	}
	.nums {
		display: flex;
		align-items: baseline;
		gap: 0.5rem;
		min-width: 0;
	}
	.amt {
		font-weight: 900;
		font-size: 1rem;
	}
	.split {
		font-size: 0.72rem;
		color: var(--text-3);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
	}
	.pays {
		margin-left: auto;
		font-weight: 900;
		color: var(--c);
		white-space: nowrap;
	}
	.foot {
		display: grid;
		gap: 0.35rem;
	}
	.hint {
		margin: 0;
		font-size: 0.78rem;
		color: var(--text-3);
	}
	.key {
		display: inline-block;
		width: 0.8rem;
		height: 0.55rem;
		border-radius: 2px;
		vertical-align: middle;
		background: var(--text-2);
	}
	.key.agents {
		background: repeating-linear-gradient(135deg, var(--text-2) 0 3px, transparent 3px 6px);
	}
	.staked {
		display: grid;
		gap: 0.3rem;
	}
	.meter {
		display: grid;
		grid-template-columns: 4rem minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.5rem;
	}
	.mk {
		font-size: 0.8rem;
		font-weight: 750;
		color: var(--text-2);
	}
	.mb {
		height: 8px;
		border-radius: 4px;
		background: color-mix(in srgb, var(--text) 10%, transparent);
		overflow: hidden;
	}
	.mb i {
		display: block;
		height: 100%;
		background: #f0b44c;
		transition: width 0.4s ease;
	}
	.mv {
		font-weight: 850;
		min-width: 5.5rem;
		text-align: right;
	}
	.big {
		margin: 0;
		display: flex;
		align-items: baseline;
		gap: 0.6rem;
		flex-wrap: wrap;
		font-size: 0.95rem;
	}
	.mult {
		font-family: var(--display);
		font-size: 2.1rem;
		font-weight: 900;
		color: var(--gold);
		line-height: 1;
	}
	.roll {
		font-size: 1rem;
		font-weight: 750;
		color: #7fd1ff;
	}
	.who {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.15rem;
	}
	.who li {
		display: flex;
		gap: 0.5rem;
		align-items: baseline;
		font-size: 0.85rem;
		min-width: 0;
	}
	.nm {
		font-weight: 700;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		min-width: 0;
	}
	.ag {
		font-size: 0.6rem;
		font-weight: 850;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: #f0b44c;
	}
	.on {
		font-size: 0.74rem;
		color: var(--text-3);
		white-space: nowrap;
	}
	.who .num {
		margin-left: auto;
		font-weight: 850;
		white-space: nowrap;
	}
	.good {
		color: var(--up);
	}
	.bad {
		color: var(--down);
	}
	.wrongs {
		display: grid;
		gap: 0.15rem;
		padding-top: 0.3rem;
		border-top: 1px solid var(--stage-line);
	}
	.compact .row {
		padding: 0.3rem 0.55rem;
	}
	@media (prefers-reduced-motion: reduce) {
		.bar i,
		.mb i,
		.row {
			transition: none;
		}
	}
</style>
