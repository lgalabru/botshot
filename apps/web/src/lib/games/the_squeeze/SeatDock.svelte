<script lang="ts">
	// A seat's own view: Drop now with the window's countdown and what the drop would mean; the
	// ladder it entered with each file's size and digest and the slot each ring will really run;
	// the auto-drop rule; its last observation and action; and how long its model takes.
	import { act as send, describeFailure } from '../../api/client.ts';
	import type { GameAction, Json } from '../../api/types.ts';
	import { seatFor } from '../../credentials.ts';
	import { shortHash } from '../../format.ts';
	import { countdownText } from '../../show/format.ts';
	import type { SeatMine, SeatView, SqPublic, SqSettings } from './types.ts';
	import { autoDropWords, credits, dropPreview, kib, multText, refusalWords, signedCredits, ZONE_WORD, type RingClock } from './view.ts';

	let {
		mine,
		seat,
		pub,
		clock,
		settings,
		matchId,
		act,
		enabled,
		rate,
		timing = null
	}: {
		mine: SeatMine;
		seat: SeatView | null;
		pub: SqPublic;
		clock: RingClock;
		settings: SqSettings;
		matchId: string;
		act: (action: GameAction) => Promise<Json>;
		enabled: boolean;
		rate: number;
		timing?: { calls: number; max_micros: number; mean_micros: number } | null;
	} = $props();

	const OBS = ['time left', ...Array.from({ length: 16 }, (_, i) => `return ${i + 1}`), 'spread', 'imbalance', 'position', 'equity', 'margin ratio', 'unrealized', 'idle fee'];
	const preview = $derived(dropPreview(pub, seat, mine));
	let busy = $state(false);
	let note = $state<{ text: string; tone: 'good' | 'bad' } | null>(null);
	// Calls seen while this page is open, for the timing line.
	let worst = $state(0);
	$effect(() => {
		const m = mine.last?.micros ?? 0;
		if (m > worst) worst = m;
	});
	const deadlineUs = $derived(settings.deadline_ms * 1000);

	async function drop() {
		if (preview.why) return;
		busy = true;
		note = null;
		const held = seatFor(matchId);
		let r: Json | null = null;
		try {
			r = held ? await send(matchId, { type: 'drop' }, held.token) : await act({ type: 'drop' });
		} catch (e) {
			note = { text: refusalWords(describeFailure(e)), tone: 'bad' };
		}
		const d = r as { to_rung?: number; at_step?: number } | null;
		if (d) note = { text: `Dropping to ring ${d.to_rung}'s model from step ${d.at_step}. What you make from there counts ${multText(preview.mult)}.`, tone: 'good' };
		busy = false;
	}
</script>

<section class="dock" aria-label="Your seat">
	<header>
		<h3>{seat?.name ?? 'Your seat'}</h3>
		{#if seat}
			<span class={['zone', seat.zone]}>{ZONE_WORD[seat.zone]}</span>
			<span class="facts num">rank {seat.rank} · score {signedCredits(seat.score)} · this ring {signedCredits(seat.ring_score)}{seat.margin != null ? ` · ${seat.margin >= 0 ? `${credits(seat.margin)} above` : `${credits(-seat.margin)} below`} the line` : ''}</span>
		{/if}
	</header>

	<div class="cols">
		<div class="block drop">
			<h4>Drop a rung early</h4>
			<div class="dropline">
				<button class="primary big" disabled={!enabled || !!preview.why || busy} onclick={drop}>
					{busy ? 'Dropping…' : preview.toBytes != null && !preview.why ? `Drop now to ${kib(preview.toBytes)}` : 'Drop now'}
				</button>
				{#if clock.dropOpen && clock.dropClosesInMs != null}
					<span class={['closes', { urgent: clock.dropClosesInMs < 5000 }]}><span>window closes in</span><b class="num">{countdownText(clock.dropClosesInMs)}</b></span>
				{/if}
			</div>
			{#if preview.why}
				<p class="why">{preview.why}</p>
			{:else}
				<p class="means">
					From the next step you run ring {preview.toRung}'s model{preview.toBytes != null ? ` (${kib(preview.toBytes)}, down from ${kib(preview.fromBytes)})` : ''} for the
					rest of ring {preview.ring}: about <b class="num">{preview.stepsLeft}</b> steps. Whatever you make from then counts <b>{multText(preview.mult)}</b>, losses too.
					{#if preview.margin != null}You are <b class="num">{preview.margin >= 0 ? `${credits(preview.margin)} above` : `${credits(-preview.margin)} below`}</b> the cut line.{:else}Nobody is cut this ring.{/if}
				</p>
			{/if}
			<p class="rule">Auto-drop: {autoDropWords(mine.auto_drop.rule, mine.auto_drop.margin, mine.auto_drop.after)}</p>
			{#if note}<p class={['note', note.tone]} role="status">{note.text}</p>{/if}
		</div>

		<div class="block">
			<h4>Your ladder</h4>
			<table class="ladder">
				<thead><tr><th>Ring</th><th class="r">Cap</th><th class="r">File</th><th class="sha">SHA-256</th><th>Runs</th></tr></thead>
				<tbody>
					{#each mine.ladder as r (r.ring)}
						{@const running = seat != null && seat.rung === r.ring && seat.zone !== 'out'}
						<tr class={{ running, past: r.ring < pub.ring && !running }}>
							<td><b>{r.ring}</b></td>
							<td class="r num nw">{kib(pub.caps[r.ring - 1] ?? 0)}</td>
							<td class="r num nw">{r.bytes ? kib(r.bytes) : 'empty'}</td>
							<td class="sha"><code title={r.digest}>{r.digest ? shortHash(r.digest, 12) : '—'}</code></td>
							<td>{r.resolved === r.slot ? 'its own' : r.resolved === 'dark' ? 'nothing: dark' : `${r.resolved}'s model`}{running ? ' · running' : ''}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	</div>

	<div class="cols">
		<div class="block">
			<h4>Last call</h4>
			{#if mine.last}
				<p class="act num">
					target <b>{mine.last.action[0].toFixed(2)}</b> · urgency <b>{mine.last.action[1].toFixed(2)}</b> ·
					<span class={['st', mine.last.status]}>{mine.last.status}</span> · {mine.last.micros} µs
					{#if mine.orders[0]}· working {mine.orders[0].side} {mine.orders[0].size} @ {mine.orders[0].price.toFixed(2)}{/if}
				</p>
				<ol class="obs">
					{#each mine.last.observation as v, i (i)}
						<li><span>{OBS[i] ?? i}</span><b class="num">{v.toFixed(i >= 1 && i <= 16 ? 3 : 2)}</b></li>
					{/each}
				</ol>
			{:else}
				<p class="muted small">Your model has not been called yet.</p>
			{/if}
		</div>
		<div class="block">
			<h4>Timing</h4>
			<p class="small">Every call must answer within <b class="num">{settings.deadline_ms} ms</b>; a late answer is thrown away and your last action stands.</p>
			<dl class="timing num">
				<div><dt>Last call</dt><dd>{mine.last ? `${mine.last.micros} µs` : '—'}</dd></div>
				<div><dt>Slowest seen</dt><dd>{worst ? `${worst} µs` : '—'}</dd></div>
				{#if timing}<div><dt>Mean</dt><dd>{timing.mean_micros} µs</dd></div><div><dt>Calls</dt><dd>{timing.calls.toLocaleString('en-US')}</dd></div>{/if}
				<div><dt>Faults</dt><dd>{seat ? seat.faults.late + seat.faults.invalid + seat.faults.failed : 0}</dd></div>
			</dl>
			<div class="meter" aria-hidden="true"><i style:width="{Math.min(100, ((mine.last?.micros ?? 0) / deadlineUs) * 100)}%"></i></div>
		</div>
	</div>
</section>

<style>
	.dock {
		display: grid;
		gap: 0.8rem;
	}
	header {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.4rem 0.8rem;
	}
	h3,
	h4 {
		margin: 0;
	}
	.zone {
		padding: 0.05rem 0.5rem;
		border-radius: 999px;
		font-size: 0.75rem;
		font-weight: 800;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		background: var(--good-bg);
		color: var(--good);
	}
	.zone.line {
		background: var(--warn-bg);
		color: var(--warn);
	}
	.zone.danger,
	.zone.out {
		background: var(--bad-bg);
		color: var(--bad);
	}
	.facts {
		color: var(--text-2);
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: 1rem;
	}
	.block {
		display: grid;
		align-content: start;
		gap: 0.55rem;
		padding: 0.8rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		min-width: 0;
	}
	.block p {
		margin: 0;
	}
	.dropline {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.6rem 0.8rem;
	}
	.big {
		font-size: 1.1rem;
		padding: 0.6rem 1.2rem;
	}
	.closes {
		display: grid;
		white-space: nowrap;
		line-height: 1.1;
		font-size: 0.72rem;
		font-weight: 700;
		color: var(--text-3);
		text-transform: uppercase;
		letter-spacing: 0.08em;
	}
	.closes b {
		font-size: 1.6rem;
		color: var(--text);
		letter-spacing: 0;
	}
	.closes.urgent b {
		color: var(--danger);
	}
	.why {
		color: var(--warn);
	}
	.means b {
		color: var(--text);
	}
	.rule {
		font-size: 0.85rem;
		color: var(--text-2);
	}
	.note {
		padding: 0.45rem 0.7rem;
		border-radius: var(--radius);
	}
	.note.good {
		background: var(--good-bg);
		color: var(--good);
	}
	.note.bad {
		background: var(--bad-bg);
		color: var(--bad);
	}
	.ladder {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.88rem;
	}
	.ladder th {
		font-size: 0.68rem;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--text-3);
		text-align: left;
		padding: 0.15rem 0.35rem;
	}
	.ladder td {
		padding: 0.2rem 0.35rem;
		border-top: 1px solid var(--border);
	}
	.ladder .r {
		text-align: right;
	}
	.ladder tr.running td {
		background: color-mix(in srgb, var(--accent) 14%, transparent);
		font-weight: 700;
	}
	.ladder tr.past td {
		color: var(--text-3);
	}
	code {
		font-size: 0.8rem;
	}
	.act b {
		color: var(--text);
	}
	.st.ok {
		color: var(--good);
	}
	.st.late,
	.st.invalid,
	.st.failed {
		color: var(--bad);
	}
	.obs {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(8.5rem, 1fr));
		gap: 0.15rem 0.6rem;
		font-size: 0.8rem;
	}
	.obs li {
		display: flex;
		justify-content: space-between;
		gap: 0.4rem;
		border-bottom: 1px dotted var(--border);
	}
	.obs span {
		color: var(--text-3);
	}
	.timing {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem 1.4rem;
		margin: 0;
	}
	.timing dt {
		font-size: 0.66rem;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--text-3);
	}
	.timing dd {
		margin: 0;
		font-weight: 800;
	}
	.meter {
		height: 0.4rem;
		border-radius: 999px;
		background: var(--surface-3);
		overflow: hidden;
	}
	.meter i {
		display: block;
		height: 100%;
		background: var(--good);
	}
	@media (max-width: 900px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	.nw {
		white-space: nowrap;
	}
	@container sqdock (max-width: 640px) {
		.sha {
			display: none;
		}
	}
</style>
