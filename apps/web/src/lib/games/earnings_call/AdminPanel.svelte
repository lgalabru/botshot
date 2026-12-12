<script lang="ts">
	// The organizer's panel: the situation and the true value from the start, the sealed bids,
	// every referee verdict with the drafts it stopped, the credit check, and the organizer's
	// actions: skip a slot (bids or the winner paid back) and end the questions early.
	import type { GameAction, Json } from '../../api/types.ts';
	import ConfirmButton from '../../components/ConfirmButton.svelte';
	import type { EcAdmin, EcPublic } from './types.ts';
	import { askerName, change, credits, kindWords, pct, price } from './view.ts';

	let {
		admin,
		pub,
		act,
		enabled,
		seatName
	}: {
		admin: EcAdmin;
		pub: EcPublic;
		act: (action: GameAction) => Promise<Json>;
		/** False during a replay or outside a running stage. */
		enabled: boolean;
		seatName: (id: string | null) => string;
	} = $props();

	let done = $state<string | null>(null);
	const phase = $derived(pub.clock.phase);
	const skippable = $derived([...(pub.slot ? [pub.slot.no] : []), ...admin.sealed.map((s) => s.slot).filter((n) => n !== pub.slot?.no)].sort((a, b) => a - b));
	const rejected = $derived(admin.referee.filter((r) => r.verdict !== 'pass'));
	const balanced = $derived(Math.abs(admin.ledger.total - admin.ledger.expected) < 0.02);
	const toV = $derived(change(pub.market.mid, admin.v));

	async function send(action: GameAction, ok: string) {
		done = null;
		const r = await act(action);
		if (r != null) done = ok;
	}
</script>

<section class="admin" aria-label="Organizer">
	<h3>Organizer <span class="sub">sees everything, including what is sealed</span></h3>
	{#if done}<p class="done" role="status">{done}</p>{/if}

	<div class="actions">
		<span class="lbl">Slots</span>
		{#each skippable as n (n)}
			<ConfirmButton question="Skip slot {n}? Its sealed bids are dropped; nobody pays." confirmLabel="Skip slot {n}" onconfirm={() => send({ type: 'skip_slot', slot: n }, `Slot ${n} skipped.`)} disabled={!enabled}>Skip slot {n}</ConfirmButton>
		{:else}
			<span class="muted">No slot to skip right now.</span>
		{/each}
		<span class="lbl">Call</span>
		<ConfirmButton question="End the questions now? The open slot closes and the closing phase runs its full length." confirmLabel="End the questions" onconfirm={() => send({ type: 'end_call' }, 'Questions ended: closing now.')} disabled={!enabled || phase !== 'call'}>End the questions</ConfirmButton>
	</div>

	<div class="grid">
		<div class="block">
			<h4>The situation <span class="sub">{admin.situation.id}</span></h4>
			<p class="kind">{kindWords(admin.situation.kind)}</p>
			<p class="hidden">{admin.situation.hidden}</p>
			{#if admin.situation.facts.length}
				<span class="lab">Only the executive knows</span>
				<ul>{#each admin.situation.facts as f (f)}<li>{f}</li>{/each}</ul>
			{/if}
			{#if admin.situation.hints.length}
				<span class="lab">Lines it may let slip</span>
				<ul>{#each admin.situation.hints as h (h)}<li>{h}</li>{/each}</ul>
			{/if}
			<dl>
				<div><dt>True value</dt><dd class="num">{price(admin.v)}</dd></div>
				<div><dt>Multiplier</dt><dd class="num">×{admin.multiplier.toFixed(4)}</dd></div>
				<div><dt>Mid now</dt><dd class="num">{price(pub.market.mid)} <small>{pct(toV)} to true</small></dd></div>
			</dl>
			<p class="salt">Salt <code>{admin.salt.slice(0, 24)}…</code> · seal <code>{pub.call.commit.slice(0, 16)}…</code></p>
		</div>

		<div class="block">
			<h4>Sealed bids <span class="sub">open slots only; amounts hidden from everyone else</span></h4>
			{#each admin.sealed as s (s.slot)}
				<div class="slot">
					<b>Slot {s.slot}</b>
					<ol>
						{#each [...s.bids].sort((a, b) => b.amount - a.amount) as b, i (i)}
							<li><span class="num amt">{credits(b.amount)}</span> <span class="who">{askerName(b.who)}</span> <span class="q">{b.question}</span></li>
						{/each}
					</ol>
				</div>
			{:else}
				<p class="muted">No sealed bids waiting.</p>
			{/each}
			<h4>Credits</h4>
			<dl class="ledger">
				<div><dt>Seats</dt><dd class="num">{credits(admin.ledger.seats)}</dd></div>
				<div><dt>Crowd</dt><dd class="num">{credits(admin.ledger.crowd)}</dd></div>
				<div><dt>House</dt><dd class="num">{credits(admin.ledger.house)}</dd></div>
				<div><dt>Pot</dt><dd class="num">{credits(admin.ledger.pot)}</dd></div>
				<div><dt>Total</dt><dd class="num">{credits(admin.ledger.total)}</dd></div>
				<div><dt>Issued</dt><dd class="num">{credits(admin.ledger.expected)}</dd></div>
			</dl>
			<p class={['check', balanced ? 'ok' : 'bad']}>{balanced ? 'Every credit is accounted for.' : `Off by ${credits(admin.ledger.total - admin.ledger.expected)}.`}</p>
		</div>

		<div class="block wide">
			<h4>Referee <span class="sub">{admin.referee.length} checks · {rejected.length} stopped</span></h4>
			<ol class="verdicts">
				{#each [...admin.referee].reverse().slice(0, 12) as r, i (i)}
					<li class={r.verdict === 'pass' ? 'pass' : 'stop'}>
						<span class="vn num">A{r.no}{r.attempt > 1 ? `·${r.attempt}` : ''}</span>
						<span class={['v', r.verdict]}>{r.verdict === 'pass' ? 'pass' : r.verdict === 'leak' ? 'leak' : r.verdict === 'false' ? 'false' : r.verdict}</span>
						<div class="vb">
							<p class="draft">“{r.draft}”</p>
							<p class="reason">{r.reason}</p>
						</div>
					</li>
				{:else}
					<li class="muted">No answer checked yet.</li>
				{/each}
			</ol>
		</div>
	</div>
	<p class="foot">Seats by id: {pub.seats.map((s) => `${s.seat_id} ${seatName(s.seat_id)}`).join(' · ')}</p>
</section>

<style>
	.admin {
		display: grid;
		gap: 0.8rem;
	}
	h3 {
		margin: 0;
		font-size: 1rem;
	}
	.sub {
		font-size: 0.76rem;
		font-weight: 500;
		color: var(--text-3);
	}
	.done {
		margin: 0;
		padding: 0.4rem 0.6rem;
		border-radius: var(--radius-sm);
		background: var(--good-bg);
		font-size: 0.85rem;
	}
	.actions {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem;
	}
	.lbl {
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.lbl:not(:first-child) {
		margin-left: 0.8rem;
	}
	.muted {
		color: var(--text-3);
		font-size: 0.85rem;
	}
	.grid {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: 1rem;
	}
	.block {
		display: grid;
		align-content: start;
		gap: 0.45rem;
		padding: 0.75rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		min-width: 0;
	}
	.block.wide {
		grid-column: 1 / -1;
	}
	h4 {
		margin: 0;
		font-size: 0.9rem;
	}
	.kind {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 900;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--warn);
	}
	.hidden {
		margin: 0;
		font-size: 1rem;
		font-weight: 700;
	}
	.lab {
		font-size: 0.66rem;
		font-weight: 800;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	ul {
		margin: 0;
		padding-left: 1.1rem;
		font-size: 0.85rem;
		color: var(--text-2);
	}
	dl {
		margin: 0;
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 0.4rem;
	}
	dl.ledger {
		grid-template-columns: repeat(6, minmax(0, 1fr));
	}
	dt {
		font-size: 0.64rem;
		font-weight: 800;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	dd {
		margin: 0;
		font-weight: 800;
	}
	dd small {
		font-weight: 600;
		color: var(--text-3);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	.salt {
		margin: 0;
		font-size: 0.75rem;
		color: var(--text-3);
	}
	.slot ol,
	.verdicts {
		list-style: none;
		margin: 0.2rem 0 0;
		padding: 0;
		display: grid;
		gap: 0.2rem;
	}
	.slot li {
		display: flex;
		gap: 0.5rem;
		font-size: 0.82rem;
		min-width: 0;
	}
	.amt {
		flex: none;
		font-weight: 800;
		color: var(--warn);
		min-width: 3rem;
		text-align: right;
	}
	.who {
		flex: none;
		font-weight: 700;
		max-width: 12rem;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}
	.q {
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		color: var(--text-2);
		min-width: 0;
	}
	.check {
		margin: 0;
		font-size: 0.82rem;
		font-weight: 700;
	}
	.check.ok {
		color: var(--good);
	}
	.check.bad {
		color: var(--bad);
	}
	.verdicts li {
		display: grid;
		grid-template-columns: 2.6rem 3.4rem minmax(0, 1fr);
		gap: 0.5rem;
		align-items: start;
		padding: 0.3rem 0.45rem;
		border-radius: var(--radius-sm);
		background: var(--surface);
		font-size: 0.82rem;
	}
	.verdicts li.muted {
		display: block;
	}
	.verdicts li.stop {
		background: var(--bad-bg);
	}
	.vn {
		font-weight: 800;
		color: var(--text-3);
	}
	.v {
		font-size: 0.68rem;
		font-weight: 900;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		text-align: center;
		padding: 0.08rem 0.3rem;
		border-radius: 4px;
		background: var(--good-bg);
		color: var(--good);
	}
	.v.false,
	.v.leak {
		background: var(--bad);
		color: #1d0504;
	}
	.vb {
		display: grid;
		gap: 0.1rem;
		min-width: 0;
	}
	.draft,
	.reason {
		margin: 0;
	}
	.reason {
		color: var(--text-2);
		font-size: 0.78rem;
	}
	.foot {
		margin: 0;
		font-size: 0.72rem;
		color: var(--text-3);
	}
	@media (max-width: 900px) {
		.grid {
			grid-template-columns: minmax(0, 1fr);
		}
		dl.ledger {
			grid-template-columns: repeat(3, minmax(0, 1fr));
		}
	}
</style>
