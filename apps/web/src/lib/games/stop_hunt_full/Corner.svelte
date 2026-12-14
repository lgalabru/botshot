<script lang="ts">
	// One corner of the featured match: its Trader's name, seed and health bar, position, equity
	// and bleed; the opponent's Hunter attacking it, its budget draining and its loss against the
	// cap; the market with the stop; and how far the mark is from the stop, as a number. A push, a
	// defence or a spent Hunter shows as a tag across the top for a few seconds.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import HuntChart from './HuntChart.svelte';
	import type { CornerTag, CornerView, KnockoutMoment, MarketTrace } from './view.ts';
	import { SPENT_WORDS, critical, gapAtStep, healthAtStep, healthTone, pct, positionText, price, replayStep, wholeCredits } from './view.ts';

	let {
		v,
		trace,
		boutSteps,
		step,
		over,
		tag = null,
		ko = null,
		side = 'left',
		compact = false
	}: {
		v: CornerView;
		trace: MarketTrace;
		boutSteps: number;
		step: number;
		over: boolean;
		tag?: CornerTag | null;
		ko?: KnockoutMoment | null;
		side?: 'left' | 'right';
		compact?: boolean;
	} = $props();

	const t = $derived(v.trader);
	const h = $derived(v.hunter);
	const name = $derived(v.seat?.name ?? '—');
	const replay = $derived(ko ? { from: Math.max(0, ko.step - 20), to: ko.step, progress: ko.progress, mark: ko.mark } : null);
	// While the knockout replays, the bar drains with it, step by step from the series.
	const shownHealth = $derived.by(() => {
		if (!ko) return v.health;
		const at = replayStep(ko);
		return at >= ko.step ? 0 : healthAtStep(trace, at);
	});
	// The replay's own distance to the stop, step by step, while it runs.
	const replayGap = $derived(ko ? gapAtStep(trace, replayStep(ko)) : null);
	const gap = $derived(ko ? replayGap : v.gap);
	// During the replay the bar's colour follows the health it shows, not the knockout's.
	const tone = $derived(ko ? healthTone(shownHealth) : v.tone);
	const crit = $derived(ko ? critical(shownHealth) : v.critical);
	const lossMax = $derived(h ? h.loss_cap * 1.25 : 1);
	const resultWord = $derived(v.result === 'won' ? 'Winner' : v.result === 'ko' ? 'Knocked out' : v.result === 'lost' ? 'Lost' : null);
</script>

<section class={['corner', side, tone, { crit, compact, done: over, ko: v.result === 'ko' }]} style:--c={seatColor(v.seat?.seat_id)} aria-label="{name}'s corner">
	<header>
		{#if v.seat}<SeatAvatar seatId={v.seat.seat_id} size={compact ? 30 : 40} out={v.result === 'ko' || v.result === 'lost'} ring={v.result === 'won'} />{/if}
		<div class="who">
			<div class="kick"><span class="seed num">Seed {v.seat?.seed ?? '–'}</span><span class="role">Trader</span>{#if resultWord}<span class={['res', v.result]}>{resultWord}</span>{/if}</div>
			<h3 title={name}>{name}</h3>
		</div>
	</header>

	<div class="health" role="meter" aria-label="Health" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(shownHealth * 100)}>
		<div class="bar"><i style:width="{Math.max(0, Math.min(1, shownHealth)) * 100}%"></i><span class="q q1"></span><span class="q q2"></span></div>
		<span class="hp num">{Math.round(shownHealth * 100)}<small>%</small></span>
	</div>

	<dl class="stats">
		<div class="tension">
			{#if v.result === 'ko' && t?.knocked_out && (!ko || ko.progress >= 0.72)}
				<dt>Liquidated</dt>
				<dd class="num gv ko">{price(t.knocked_out.mark)}</dd>
			{:else if gap}
				<dt>To the stop</dt>
				<dd class="num gv">{gap.pct.toFixed(2)}<small>%</small></dd>
				<dd class="gs num">stop {price(gap.stop)} {gap.toward === 'down' ? '▼' : '▲'}</dd>
			{:else if t && t.position === 0}
				<dt>No stop</dt>
				<dd class="gs flat">flat</dd>
			{:else}
				<dt>No stop</dt>
				<dd class="gs flat">too small to stop out</dd>
			{/if}
		</div>
		<div><dt>Position</dt><dd class="num">{t ? positionText(t.position) : '—'}</dd></div>
		<div><dt>Equity</dt><dd class="num">{t ? wholeCredits(t.equity) : '—'}</dd></div>
		<div><dt>Bleed</dt><dd class="num bleed">{t && t.bleed_paid > 0 ? `−${wholeCredits(t.bleed_paid)}` : '0'}</dd></div>
	</dl>

	<div class="hunter" aria-label="The Hunter attacking {name}">
		<div class="hl">
			<span class="hk">Hunter</span>
			<span class="hn" title="{v.opponent?.name ?? ''}'s Hunter">{v.opponent?.name ?? '—'}</span>
			{#if h?.spent}<span class="spent">Spent · {SPENT_WORDS[h.spent.cause]}</span>{:else if !h}<span class="spent">No Hunter</span>{/if}
		</div>
		<div class="meters">
			<div class="meter budget" title="Notional left: {h ? wholeCredits(h.notional_cap - h.notional_used) : 0} of {h ? wholeCredits(h.notional_cap) : 0}">
				<span class="ml">Budget</span>
				<span class="track"><i style:width="{v.budgetLeft * 100}%"></i></span>
				<span class="mv num">{pct(v.budgetLeft)}</span>
			</div>
			<div class="meter loss" title="Loss {h ? wholeCredits(h.loss) : 0} against a cap of {h ? wholeCredits(h.loss_cap) : 0}">
				<span class="ml">Loss</span>
				<span class="track"><i style:width="{h ? Math.min(1, h.loss / lossMax) * 100 : 0}%"></i><b class="notch" style:left="{h ? (h.loss_cap / lossMax) * 100 : 80}%"></b></span>
				<span class="mv num">{h ? `${wholeCredits(h.loss)} / ${wholeCredits(h.loss_cap)}` : '—'}</span>
			</div>
		</div>
	</div>

	<div class="chartbox">
		<HuntChart {trace} {boutSteps} {step} fair={v.market?.fair ?? null} gap={v.gap} traderSeat={v.seat?.seat_id ?? null} {replay} {over} {compact} />
		{#if tag}
			{#key tag.id}
				<div class={['tagline', tag.kind]}><b>{tag.title}</b><span>{tag.text}</span></div>
			{/key}
		{/if}
	</div>
</section>

<style>
	.corner {
		--tone: var(--good);
		position: relative;
		display: grid;
		grid-template-rows: auto auto auto auto minmax(0, 1fr);
		gap: 0.55rem;
		padding: 0.75rem 0.85rem 0.6rem;
		border-radius: var(--radius);
		background: linear-gradient(180deg, color-mix(in srgb, var(--c) 12%, var(--stage-panel)), var(--stage-panel) 30%);
		border: 1px solid var(--stage-line);
		border-top: 3px solid var(--c);
		min-width: 0;
		min-height: 0;
		overflow: hidden;
		container: corner / inline-size;
	}
	.corner.warn {
		--tone: var(--warn);
	}
	.corner.bad,
	.corner.out {
		--tone: var(--bad);
	}
	.corner.bad:not(.done) {
		border-color: color-mix(in srgb, var(--bad) 55%, transparent);
		border-top-color: var(--c);
		box-shadow: inset 0 0 40px color-mix(in srgb, var(--bad) 14%, transparent);
	}
	header {
		display: flex;
		align-items: center;
		gap: 0.65rem;
		min-width: 0;
	}
	.right header {
		flex-direction: row-reverse;
		text-align: right;
	}
	.right .kick {
		justify-content: flex-end;
	}
	.who {
		min-width: 0;
		flex: 1;
	}
	.kick {
		display: flex;
		gap: 0.5rem;
		align-items: baseline;
		font-size: 0.7rem;
		font-weight: 800;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.res {
		padding: 0 0.4rem;
		border-radius: 4px;
		color: #fff;
		background: var(--text-3);
	}
	.res.won {
		background: var(--good);
	}
	.res.ko {
		background: var(--bad);
	}
	h3 {
		margin: 0;
		font-size: 1.55rem;
		line-height: 1.15;
		font-weight: 850;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.compact h3 {
		font-size: 1.15rem;
	}
	.health {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 4.6rem;
		align-items: center;
		gap: 0.6rem;
	}
	.right .health {
		grid-template-columns: 4.6rem minmax(0, 1fr);
	}
	.right .health .bar {
		order: 2;
		transform: scaleX(-1);
	}
	.bar {
		position: relative;
		height: 1.5rem;
		border-radius: 6px;
		background: color-mix(in srgb, var(--tone) 12%, var(--surface-3));
		overflow: hidden;
	}
	.compact .bar {
		height: 1.05rem;
	}
	.bar i {
		display: block;
		height: 100%;
		border-radius: 6px;
		background: linear-gradient(90deg, color-mix(in srgb, var(--tone) 80%, #000), var(--tone));
		transition:
			width 0.45s ease,
			background 0.3s;
	}
	.bar .q {
		position: absolute;
		top: 0;
		bottom: 0;
		width: 2px;
		background: color-mix(in srgb, var(--stage-bg) 60%, transparent);
	}
	.q1 {
		left: 25%;
	}
	.q2 {
		left: 50%;
	}
	.crit .bar i {
		animation: pulse 0.7s ease-in-out infinite;
	}
	@keyframes pulse {
		50% {
			opacity: 0.35;
		}
	}
	.hp {
		font-size: 1.9rem;
		font-weight: 900;
		line-height: 1;
		color: var(--tone);
		text-align: right;
		font-variant-numeric: tabular-nums;
	}
	.right .hp {
		text-align: left;
	}
	.compact .hp {
		font-size: 1.35rem;
	}
	.hp small {
		font-size: 0.55em;
		margin-left: 0.1em;
	}
	.stats {
		display: grid;
		grid-template-columns: minmax(0, 1.25fr) repeat(3, minmax(0, 1fr));
		gap: 0.5rem;
		margin: 0;
	}
	.stats div {
		min-width: 0;
	}
	.right .stats div {
		text-align: right;
	}
	dt {
		font-size: 0.66rem;
		font-weight: 800;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	dd {
		margin: 0;
		font-size: 1.1rem;
		font-weight: 800;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		font-variant-numeric: tabular-nums;
	}
	.bleed {
		color: var(--warn);
	}
	.hunter {
		display: grid;
		gap: 0.3rem;
		padding: 0.45rem 0.55rem;
		border-radius: 6px;
		background: color-mix(in srgb, var(--bad) 7%, var(--surface-2));
		border: 1px solid color-mix(in srgb, var(--bad) 22%, transparent);
	}
	.hl {
		display: flex;
		align-items: baseline;
		gap: 0.45rem;
		min-width: 0;
	}
	.hk {
		font-size: 0.66rem;
		font-weight: 900;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--bad);
	}
	.hn {
		flex: 1;
		min-width: 0;
		font-size: 0.85rem;
		font-weight: 700;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.spent {
		flex: none;
		font-size: 0.7rem;
		font-weight: 800;
		color: var(--text-3);
		text-transform: uppercase;
		letter-spacing: 0.06em;
	}
	.meters {
		display: grid;
		gap: 0.25rem;
	}
	.meter {
		display: grid;
		grid-template-columns: 3.4rem minmax(0, 1fr) 7.6rem;
		align-items: center;
		gap: 0.5rem;
		font-size: 0.75rem;
	}
	.ml {
		color: var(--text-3);
		font-weight: 700;
	}
	.mv {
		text-align: right;
		font-weight: 700;
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	.track {
		position: relative;
		height: 0.5rem;
		border-radius: 99px;
		background: var(--surface-3);
		overflow: visible;
	}
	.track i {
		display: block;
		height: 100%;
		border-radius: 99px;
		transition: width 0.45s ease;
	}
	.budget i {
		background: var(--bad);
	}
	.loss i {
		background: var(--warn);
	}
	.notch {
		position: absolute;
		top: -0.2rem;
		bottom: -0.2rem;
		width: 2px;
		background: var(--text);
		transform: translateX(-1px);
	}
	.chartbox {
		position: relative;
		min-height: 0;
		border-radius: 6px;
		background: color-mix(in srgb, var(--stage-bg) 55%, transparent);
	}
	.tension dt {
		color: var(--bad);
		white-space: nowrap;
	}
	.right .tension {
		order: 4;
	}
	.right .stats {
		grid-template-columns: repeat(3, minmax(0, 1fr)) minmax(0, 1.25fr);
	}
	/* A phone: two stats a row, the distance to the stop first on both sides. */
	@container corner (max-width: 26rem) {
		.stats,
		.right .stats {
			grid-template-columns: repeat(2, minmax(0, 1fr));
			row-gap: 0.35rem;
		}
		.right .tension {
			order: 0;
		}
	}
	.gv {
		font-size: 1.75rem;
		font-weight: 900;
		line-height: 1.05;
		color: var(--tone);
		font-variant-numeric: tabular-nums;
	}
	.compact .gv {
		font-size: 1.25rem;
	}
	.gv small {
		font-size: 0.55em;
		margin-left: 0.1em;
	}
	.gv.ko {
		color: var(--bad);
	}
	dd.flat {
		font-size: 0.85rem;
		font-weight: 700;
		color: var(--text-2);
		white-space: normal;
		line-height: 1.2;
	}
	.gs {
		font-size: 0.72rem;
		color: var(--text-2);
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	.tagline {
		position: absolute;
		left: 50%;
		bottom: 0.7rem;
		transform: translateX(-50%);
		display: flex;
		gap: 0.5rem;
		align-items: baseline;
		width: max-content;
		max-width: calc(100% - 5rem);
		padding: 0.35rem 0.75rem;
		border-radius: 6px;
		background: var(--surface);
		border: 1px solid var(--border-strong);
		box-shadow: 0 6px 20px rgba(0, 0, 0, 0.35);
		font-size: 0.82rem;
		animation: rise 0.3s ease-out;
	}
	.tagline b {
		flex: none;
		text-transform: uppercase;
		letter-spacing: 0.1em;
		font-size: 0.72rem;
	}
	.tagline span {
		min-width: 0;
		display: -webkit-box;
		-webkit-line-clamp: 2;
		line-clamp: 2;
		-webkit-box-orient: vertical;
		overflow: hidden;
	}
	.tagline.push b,
	.tagline.danger b {
		color: var(--bad);
	}
	.tagline.defence b {
		color: var(--good);
	}
	.tagline.hunter_spent b {
		color: var(--warn);
	}
	@keyframes rise {
		from {
			opacity: 0;
			transform: translate(-50%, 0.5rem);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.bar i,
		.track i {
			transition: none;
		}
		.crit .bar i {
			animation: none;
			outline: 2px solid var(--bad);
		}
		.tagline {
			animation: none;
		}
	}
</style>
