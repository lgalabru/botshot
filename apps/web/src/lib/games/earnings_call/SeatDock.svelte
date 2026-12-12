<script lang="ts">
	// A seat's own view of the call: its bankroll, position against its limit and the target its
	// analyst set; each answer marked heard (and when) or embargoed for it until when; its sealed
	// bids; and how its analyst's recent calls went.
	import { countdownText, showClock } from '../../show/format.ts';
	import type { EcPublic, EcSettings, SeatMine } from './types.ts';
	import { askerName, credits, positionText, signedCredits } from './view.ts';

	let {
		mine,
		pub,
		now,
		settings,
		seatName,
		seatId
	}: { mine: SeatMine; pub: EcPublic; now: number; settings: EcSettings; seatName: (id: string | null) => string; seatId: string | null } = $props();

	const row = $derived(pub.board.find((r) => r.seat_id === seatId) ?? null);
	const seat = $derived(pub.seats.find((s) => s.seat_id === seatId) ?? null);
	const targetPos = $derived(Math.round(mine.target * mine.limit));
	const fill = $derived(mine.limit > 0 ? Math.max(-1, Math.min(1, mine.position / mine.limit)) : 0);
	const failed = $derived(mine.calls.filter((c) => c.status !== 'ok').length);
</script>

<section class="seat" aria-label="Your seat">
	<header>
		<h3>{seatName(seatId)} <span class="sub">your analyst's view of call {pub.call.no}</span></h3>
		<dl>
			<div><dt>Bankroll</dt><dd class="num big">{credits(mine.bankroll)}</dd></div>
			<div><dt>This call</dt><dd class={['num', (row?.delta ?? 0) > 0.5 ? 'up' : (row?.delta ?? 0) < -0.5 ? 'down' : '']}>{signedCredits(row?.delta ?? 0)}</dd></div>
			<div><dt>Cash</dt><dd class="num">{credits(mine.cash)}</dd></div>
			<div><dt>Status</dt><dd>{seat?.status === 'silent' ? 'silent: three failed calls in a row' : seat?.status === 'out' ? 'out of the match' : 'playing'}</dd></div>
		</dl>
	</header>

	<div class="gauge" aria-label="Position {positionText(mine.position)} of a limit of {mine.limit}; target {positionText(targetPos)}">
		<span class="end">short {mine.limit}</span>
		<div class="track">
			<i class="zero"></i>
			<i class={['fill', fill >= 0 ? 'long' : 'short']} style:left="{fill >= 0 ? 50 : 50 + fill * 50}%" style:width="{Math.abs(fill) * 50}%"></i>
			<i class="target" style:left="{50 + mine.target * 50}%" title="Target {positionText(targetPos)}"></i>
		</div>
		<span class="end">long {mine.limit}</span>
		<span class="now"><b>{positionText(mine.position)}</b> · target {positionText(targetPos)}</span>
	</div>

	<div class="cols">
		<div class="block">
			<h4>Answers, as your analyst gets them</h4>
			<ol class="answers">
				{#each [...mine.answers].reverse() as a (a.no)}
					{@const waiting = a.received_ms == null}
					<li class={{ waiting, mine: a.mine }}>
						<span class="no num">{a.no}</span>
						<div class="body">
							<div class="meta">
								{#if a.mine}<span class="t you">your question</span>{/if}
								<span class="who">{askerName(a.asker)}</span>
								{#if waiting}
									<span class="t emb num">embargoed for you until {showClock(a.field_ms)} · {countdownText(Math.max(0, a.field_ms - now))}</span>
								{:else}
									<span class="t heard num">heard {showClock(a.received_ms ?? a.field_ms)}</span>
								{/if}
							</div>
							<p class="q">“{a.question}”</p>
							<p class="a">{a.answer}</p>
						</div>
					</li>
				{:else}
					<li class="none">No answer yet this call.</li>
				{/each}
			</ol>
		</div>
		<div class="block">
			<h4>Your bids <span class="sub">each cut to your largest bid</span></h4>
			<ol class="bids">
				{#each [...mine.bids].reverse().slice(0, 8) as b (b.slot)}
					<li class={{ won: b.won }}>
						<b>Slot {b.slot}</b>
						<span class="num">{b.amount ? credits(b.amount) : 'no bid'}</span>
						{#if b.won}<span class="t you">won</span>{/if}
						<span class="bq">{b.question}</span>
					</li>
				{:else}
					<li class="none">No bids yet.</li>
				{/each}
			</ol>
			<h4>Analyst calls <span class="sub">{mine.calls.length ? `last ${mine.calls.length}${failed ? ` · ${failed} not ok` : ' · all ok'}` : 'none yet'}</span></h4>
			<div class="calls">
				{#each mine.calls as c, i (i)}
					<span class={['call', c.status, c.purpose]} title="{showClock(c.at_ms)} {c.purpose} call: {c.status}">{c.purpose === 'slot' ? 'B' : 'T'}</span>
				{/each}
			</div>
			<p class="key">B a bid call, T a trade call; red ones were late, invalid or failed. Every {settings.trade_every_ms / 1000} s and on each answer it hears, the analyst sets a target.</p>
		</div>
	</div>
</section>

<style>
	.seat {
		display: grid;
		gap: 0.8rem;
	}
	header {
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		align-items: center;
		gap: 0.6rem 1.5rem;
	}
	h3 {
		margin: 0;
		font-size: 1rem;
	}
	.sub {
		font-size: 0.78rem;
		font-weight: 500;
		color: var(--text-3);
	}
	dl {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem 1.6rem;
		margin: 0;
	}
	dt {
		font-size: 0.66rem;
		font-weight: 800;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	dd {
		margin: 0;
		font-weight: 800;
	}
	dd.big {
		font-family: var(--display);
		font-size: 1.5rem;
	}
	.up {
		color: var(--good);
	}
	.down {
		color: var(--bad);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	.gauge {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.3rem 0.6rem;
		font-size: 0.75rem;
		color: var(--text-3);
	}
	.track {
		position: relative;
		height: 12px;
		border-radius: 6px;
		background: var(--surface-3);
	}
	.zero {
		position: absolute;
		left: 50%;
		top: -3px;
		bottom: -3px;
		width: 1px;
		background: var(--text-3);
	}
	.fill {
		position: absolute;
		top: 0;
		bottom: 0;
		border-radius: 6px;
		transition:
			left 0.4s,
			width 0.4s;
	}
	.fill.long {
		background: var(--good);
	}
	.fill.short {
		background: var(--bad);
	}
	.target {
		position: absolute;
		top: -4px;
		bottom: -4px;
		width: 3px;
		margin-left: -1.5px;
		border-radius: 2px;
		background: var(--text);
		transition: left 0.4s;
	}
	.now {
		grid-column: 1 / -1;
		text-align: center;
		color: var(--text-2);
		font-size: 0.85rem;
	}
	.now b {
		color: var(--text);
		text-transform: capitalize;
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1.5fr) minmax(0, 1fr);
		gap: 1rem;
	}
	.block {
		display: grid;
		align-content: start;
		gap: 0.5rem;
		padding: 0.75rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		min-width: 0;
	}
	h4 {
		margin: 0;
		font-size: 0.9rem;
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.4rem;
	}
	.answers {
		max-height: 24rem;
		overflow: auto;
	}
	.answers li {
		display: grid;
		grid-template-columns: 1.4rem minmax(0, 1fr);
		gap: 0.5rem;
		padding: 0.45rem 0.55rem;
		border-radius: var(--radius-sm);
		background: var(--surface);
		border-left: 3px solid var(--good);
	}
	.answers li.waiting {
		border-left-color: var(--warn);
	}
	.answers li.none {
		display: block;
		color: var(--text-3);
		font-size: 0.85rem;
	}
	.no {
		font-weight: 900;
		color: var(--text-3);
	}
	.body {
		display: grid;
		gap: 0.15rem;
		min-width: 0;
	}
	.meta {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.4rem;
		font-size: 0.78rem;
		color: var(--text-2);
	}
	.who {
		font-weight: 700;
		color: var(--text);
	}
	.t {
		font-size: 0.68rem;
		font-weight: 800;
		padding: 0.05rem 0.35rem;
		border-radius: 4px;
	}
	.t.you {
		background: color-mix(in srgb, var(--accent) 22%, transparent);
		color: var(--accent);
	}
	.t.emb {
		background: var(--warn-bg);
		color: var(--warn);
	}
	.t.heard {
		background: var(--good-bg);
		color: var(--good);
	}
	.q {
		margin: 0;
		font-size: 0.82rem;
		color: var(--text-2);
	}
	.a {
		margin: 0;
		font-size: 0.9rem;
	}
	.bids li {
		display: flex;
		gap: 0.5rem;
		align-items: center;
		font-size: 0.82rem;
		min-width: 0;
	}
	.bids li > b,
	.bids li > .num {
		flex: none;
		white-space: nowrap;
	}
	.bq {
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		min-width: 0;
		color: var(--text-2);
	}
	.calls {
		display: flex;
		flex-wrap: wrap;
		gap: 3px;
	}
	.call {
		display: grid;
		place-items: center;
		width: 1.3rem;
		height: 1.3rem;
		border-radius: 4px;
		font-size: 0.66rem;
		font-weight: 900;
		background: var(--good-bg);
		color: var(--good);
	}
	.call.late,
	.call.invalid,
	.call.failed {
		background: var(--bad-bg);
		color: var(--bad);
	}
	.key {
		margin: 0;
		font-size: 0.75rem;
		color: var(--text-3);
	}
	@media (max-width: 760px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.fill,
		.target {
			transition: none;
		}
	}
</style>
