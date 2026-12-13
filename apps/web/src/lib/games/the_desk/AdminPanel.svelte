<script lang="ts">
	// The organizer's panel: the actions (a ruling, giving a desk back to its house desk head,
	// disqualifying a seat), the hidden schedule with what has landed, the markets' real
	// characters and fair values, the ledger checks, every desk's scout reports, how each desk is
	// run and what its house desk head was last shown, and the house calls of finished stages.
	import type { DocEvent, GameAction, Json, ModuleStageResult } from '../../api/types.ts';
	import ConfirmButton from '../../components/ConfirmButton.svelte';
	import type { DeskAdmin, DeskPublic } from './types.ts';
	import { allScoutReports, credits, deskColor, detailWords, kindWord, readDetail, secs } from './view.ts';

	let {
		admin,
		pub,
		events,
		now,
		results,
		act,
		enabled,
		seatName
	}: {
		admin: DeskAdmin;
		pub: DeskPublic;
		events: DocEvent[];
		now: number;
		results: ModuleStageResult[];
		act: (action: GameAction) => Promise<Json>;
		enabled: boolean;
		seatName: (id: string | null) => string;
	} = $props();

	const uid = $props.id();
	let ruling = $state('');
	let dqSeat = $state('');
	let dqReason = $state('');
	let promptDesk = $state('A');
	let done = $state<string | null>(null);

	const seated = $derived(pub.desks.filter((d) => d.seat_id != null));
	const reports = $derived(allScoutReports(events, pub.desks, now).slice(0, 8));
	const checks = $derived([
		['Ledger mirrors the exchange', admin.ledger.mirrors],
		['Exchange cash sums to zero', admin.ledger.exchange_cash_zero],
		['Positions net to zero', admin.ledger.positions_net_zero]
	] as const);
	const liveUsage = $derived(
		pub.desks.map((d) => {
			const u = admin.usage[d.desk];
			const call = admin.last_calls[d.desk] ?? null;
			const answer = call?.answer && typeof call.answer === 'object' && !Array.isArray(call.answer) ? (call.answer as Record<string, Json>) : null;
			const orders = Array.isArray(answer?.orders) ? answer.orders.filter((o) => o && typeof o === 'object' && (o as Record<string, Json>).op != null).length : 0;
			return { d, u, call, radio: typeof answer?.radio === 'string' ? answer.radio : '', orders };
		})
	);
	const totals = $derived(
		liveUsage.reduce((t, x) => ({ calls: t.calls + (x.u?.calls ?? 0), tokens: t.tokens + (x.u ? x.u.prompt_tokens + x.u.completion_tokens : 0), cost: t.cost + (x.u?.cost_usd ?? 0) }), { calls: 0, tokens: 0, cost: 0 })
	);
	const usage = $derived(
		results
			.filter((r) => !r.voided)
			.flatMap((r) => r.rows.map((row) => ({ stage: r.label, seat: row.seat_id, d: readDetail(row.detail) })))
	);

	async function send(action: GameAction, ok: string) {
		done = null;
		const r = await act(action);
		if (r != null) done = ok;
	}
</script>

<section class="admin" aria-label="Organizer">
	<h3>Organizer</h3>
	{#if done}<p class="done" role="status">{done}</p>{/if}

	<div class="actions">
		<form
			class="act"
			onsubmit={(e) => {
				e.preventDefault();
				if (ruling.trim()) send({ type: 'ruling', text: ruling.trim() }, 'Ruling announced.').then(() => (ruling = ''));
			}}
		>
			<label for="{uid}-ruling">Ruling</label>
			<input id="{uid}-ruling" bind:value={ruling} placeholder="Announced to every desk" maxlength="400" disabled={!enabled} />
			<button class="primary" disabled={!enabled || !ruling.trim()}>Announce</button>
		</form>
		<div class="act">
			<span class="lbl">Desks</span>
			<ul class="ctl">
				{#each seated as d (d.desk)}
					<li style:--c={deskColor(d.desk)}>
						<span class="letter">{d.desk}</span>
						<span class="name">{d.name}</span>
						<span class={['by', d.control]}>{d.control === 'console' ? 'LIVE' : d.thinking ? 'house · thinking' : 'house'}</span>
						<button type="button" class="small" disabled={!enabled || d.control !== 'console'} title={d.control === 'console' ? 'Give the desk back to its house desk head' : 'Already run by the house'} onclick={() => send({ type: 'release_desk', seat_id: d.seat_id }, `Desk ${d.desk} goes back to the house.`)}>Give back</button>
					</li>
				{/each}
			</ul>
		</div>
		<div class="act">
			<label for="{uid}-dq">Disqualify</label>
			<select id="{uid}-dq" bind:value={dqSeat} disabled={!enabled}>
				<option value="">Pick a seat</option>
				{#each seated as d (d.desk)}<option value={d.seat_id}>{d.desk} · {d.name}</option>{/each}
			</select>
			<input bind:value={dqReason} placeholder="Reason, shown to everyone" maxlength="200" disabled={!enabled} aria-label="Reason" />
			<ConfirmButton question="Disqualify {seatName(dqSeat)}? Its agents are recalled without fee and the desk ranks last." confirmLabel="Disqualify" onconfirm={() => send({ type: 'disqualify', seat_id: dqSeat, reason: dqReason.trim() }, `${seatName(dqSeat)} is disqualified.`)} disabled={!enabled || !dqSeat}>Disqualify</ConfirmButton>
		</div>
	</div>

	<div class="grid">
		<div class="block wide">
			<span class="lbl">The schedule <small>hidden from every desk; opened in the record at the end</small></span>
			<table>
				<thead><tr><th>At</th><th>Change</th><th>On</th><th>Detail</th><th></th></tr></thead>
				<tbody>
					{#each admin.schedule as c (c.id)}
						<tr class={{ landed: c.landed, soon: !c.landed && c.at_ms - now < 20_000 }}>
							<td class="num">{secs(c.at_ms)}</td>
							<td>{kindWord(c.kind)}</td>
							<td><b>{c.target}</b></td>
							<td class="muted">{detailWords(c.kind, c.detail) ?? ''}</td>
							<td class="r">{c.landed ? 'landed' : c.at_ms > now ? `in ${secs(c.at_ms - now)}` : 'now'}</td>
						</tr>
					{:else}
						<tr><td colspan="5" class="muted">No changes drawn.</td></tr>
					{/each}
				</tbody>
			</table>
		</div>

		<div class="block">
			<span class="lbl">Ledger <small class={admin.ledger.ok ? 'good' : 'bad'}>{admin.ledger.ok ? 'every check holds' : 'a check failed'}</small></span>
			<ul class="checks">
				{#each checks as [label, ok] (label)}<li class={ok ? 'good' : 'bad'}>{ok ? '✓' : '✕'} {label}</li>{/each}
			</ul>
			<dl class="ledger">
				<div><dt>Treasuries</dt><dd class="num">{credits(admin.ledger.treasuries)}</dd></div>
				<div><dt>In agents</dt><dd class="num">{credits(admin.ledger.agents)}</dd></div>
				<div><dt>Wages</dt><dd class="num">{credits(admin.ledger.wages)}</dd></div>
				<div><dt>Order fees</dt><dd class="num">{credits(admin.ledger.order_fees)}</dd></div>
				<div><dt>Total</dt><dd class="num">{credits(admin.ledger.total)}</dd></div>
			</dl>
		</div>

		<div class="block">
			<span class="lbl">Markets <small>character · fair</small></span>
			<ul class="chars">
				{#each Object.entries(admin.characters) as [sym, c] (sym)}
					<li><b>{sym}</b><span>{c}</span><span class="num">{admin.fair[sym]?.toFixed(2) ?? '—'}</span></li>
				{/each}
			</ul>
			<p class="muted tiny">Pair gaps: {Object.entries(admin.gaps).map(([p, g]) => `${p} ${g.toFixed(2)}%`).join(' · ')}</p>
		</div>

		<div class="block">
			<span class="lbl">Scout reports <small>each desk's own</small></span>
			<ul class="reports">
				{#each reports as r (r.key)}
					<li style:--c={r.desk ? deskColor(r.desk) : 'var(--text-3)'}><span class="letter">{r.desk ?? '?'}</span>{r.text}</li>
				{:else}
					<li class="muted">No scout has reported yet.</li>
				{/each}
			</ul>
		</div>

		<div class="block wide">
			<span class="lbl">House calls this stage <small>{totals.calls} calls · {credits(totals.tokens)} tokens · ${totals.cost.toFixed(4)}</small></span>
			<div class="scroll">
				<table class="calls">
					<thead><tr><th>Desk</th><th class="r">Calls</th><th class="r">Late</th><th class="r">Invalid</th><th class="r">Failed</th><th class="r">Set aside</th><th class="r">Tokens</th><th class="r">Cost</th><th>Last call</th></tr></thead>
					<tbody>
						{#each liveUsage as x (x.d.desk)}
							<tr style:--c={deskColor(x.d.desk)}>
								<td class="desk"><span class="letter">{x.d.desk}</span><span class="name">{x.d.name}</span></td>
								<td class="r num">{x.u?.calls ?? 0}</td>
								<td class="r num">{x.u?.late ?? 0}</td>
								<td class="r num">{x.u?.invalid ?? 0}</td>
								<td class="r num">{x.u?.failed ?? 0}</td>
								<td class="r num">{(x.u?.superseded ?? 0) + (x.u?.discarded ?? 0)}</td>
								<td class="r num">{credits(x.u ? x.u.prompt_tokens + x.u.completion_tokens : 0)}</td>
								<td class="r num">${(x.u?.cost_usd ?? 0).toFixed(4)}</td>
								<td class="last">
									{#if x.call}
										<span class={['st', x.call.status]}>{x.call.status}</span>
										<span class="muted num">answered in {(x.call.latency_ms / 1000).toFixed(1)} s · {secs(Math.max(0, now - x.call.at_ms))} ago</span>
										<span class="said">{x.orders} order{x.orders === 1 ? '' : 's'}{x.radio ? ` · “${x.radio}”` : ''}</span>
									{:else}
										<span class="muted">{x.d.control === 'console' ? 'A person has the desk' : 'No call yet'}</span>
									{/if}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</div>

		<div class="block wide">
			<span class="lbl">What a house desk head was last shown</span>
			<div class="tabs" role="group" aria-label="Desk">
				{#each pub.desks as d (d.desk)}
					<button type="button" class={['small', { on: promptDesk === d.desk }]} onclick={() => (promptDesk = d.desk)}>{d.desk} · {d.name} · {d.orders} orders</button>
				{/each}
			</div>
			<pre class="prompt">{admin.last_prompts[promptDesk] || 'No call yet.'}</pre>
		</div>

		{#if usage.length}
			<div class="block wide">
				<span class="lbl">House calls in finished stages</span>
				<table>
					<thead><tr><th>Stage</th><th>Seat</th><th class="r">Calls</th><th class="r">Late</th><th class="r">Invalid</th><th class="r">Failed</th><th class="r">Set aside</th><th class="r">Tokens</th><th class="r">Cost</th><th class="r">At the console</th></tr></thead>
					<tbody>
						{#each usage as u (`${u.stage}-${u.seat}`)}
							<tr>
								<td>{u.stage}</td>
								<td>{seatName(u.seat)}</td>
								<td class="r num">{u.d.house_calls}</td>
								<td class="r num">{u.d.late}</td>
								<td class="r num">{u.d.invalid}</td>
								<td class="r num">{u.d.failed}</td>
								<td class="r num">{u.d.superseded}</td>
								<td class="r num">{credits(u.d.prompt_tokens + u.d.completion_tokens)}</td>
								<td class="r num">${u.d.cost_usd.toFixed(4)}</td>
								<td class="r num">{secs(u.d.console_ms)}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		{/if}
	</div>
</section>

<style>
	.admin {
		display: grid;
		gap: 0.7rem;
	}
	h3 {
		margin: 0;
	}
	.done {
		margin: 0;
		color: var(--up);
		font-weight: 700;
	}
	.actions {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 0.7rem;
	}
	.act {
		display: grid;
		gap: 0.35rem;
		align-content: start;
		min-width: 0;
	}
	.act label,
	.lbl {
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.1em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.lbl small {
		margin-left: 0.3rem;
		font-weight: 600;
		letter-spacing: 0;
		text-transform: none;
		color: var(--text-3);
	}
	.ctl,
	.checks,
	.chars,
	.reports {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.25rem;
	}
	.ctl li {
		display: grid;
		grid-template-columns: 1.3rem minmax(0, 1fr) auto auto;
		align-items: center;
		gap: 0.4rem;
		font-size: 0.85rem;
	}
	.letter {
		display: inline-grid;
		place-items: center;
		width: 1.3rem;
		height: 1.3rem;
		border-radius: 4px;
		background: var(--c);
		color: #0b0e13;
		font-size: 0.7rem;
		font-weight: 900;
		margin-right: 0.3rem;
	}
	.name {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		font-weight: 700;
	}
	.by {
		font-size: 0.66rem;
		font-weight: 800;
		color: var(--text-3);
		text-transform: uppercase;
	}
	.by.console {
		color: var(--down);
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(3, minmax(0, 1fr));
		gap: 0.7rem;
	}
	.block {
		display: grid;
		align-content: start;
		gap: 0.35rem;
		padding: 0.6rem 0.7rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		min-width: 0;
	}
	.wide {
		grid-column: 1 / -1;
	}
	table {
		width: 100%;
		font-size: 0.8rem;
	}
	.r {
		text-align: right;
	}
	tr.landed {
		opacity: 0.55;
	}
	tr.soon td {
		color: var(--warn);
	}
	.good {
		color: var(--up);
	}
	.bad {
		color: var(--down);
	}
	.ledger {
		display: grid;
		grid-template-columns: repeat(2, minmax(0, 1fr));
		gap: 0.2rem 0.6rem;
		margin: 0;
	}
	.ledger dt {
		font-size: 0.66rem;
		color: var(--text-3);
	}
	.ledger dd {
		margin: 0;
		font-weight: 700;
	}
	.chars li {
		display: grid;
		grid-template-columns: 2.6rem minmax(0, 1fr) auto;
		gap: 0.4rem;
		font-size: 0.78rem;
	}
	.reports li {
		font-size: 0.8rem;
	}
	.tabs {
		display: flex;
		flex-wrap: wrap;
		gap: 0.3rem;
	}
	.tabs .on {
		background: var(--desk-accent);
		color: #0b0e13;
		border-color: var(--desk-accent);
	}
	.scroll {
		overflow-x: auto;
	}
	.calls td {
		vertical-align: top;
	}
	.calls .desk {
		white-space: nowrap;
	}
	.calls .last {
		display: grid;
		gap: 0.1rem;
		min-width: 14rem;
	}
	.calls .said {
		font-size: 0.76rem;
		color: var(--text-2);
		overflow-wrap: anywhere;
	}
	.st {
		font-size: 0.66rem;
		font-weight: 800;
		text-transform: uppercase;
		color: var(--up);
	}
	.st.late,
	.st.invalid,
	.st.failed {
		color: var(--down);
	}
	.st.superseded {
		color: var(--text-3);
	}
	.muted {
		color: var(--text-3);
	}
	.prompt {
		margin: 0;
		max-height: 14rem;
		overflow: auto;
		white-space: pre-wrap;
		word-break: break-word;
		font-size: 0.72rem;
		padding: 0.5rem;
		border-radius: 8px;
		background: var(--stage-bg);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
	@media (max-width: 900px) {
		.actions,
		.grid {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
