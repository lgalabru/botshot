<script lang="ts">
	// The organizer's panel: which match is on screen and a button for each, the round's price
	// path ahead (players never see it), the ledger checks per market and for the crowd's chips,
	// each model's timing, and the organizer's other actions: a ruling, ending a bout and
	// disqualifying a team.
	import type { GameAction, Json } from '../../api/types.ts';
	import ConfirmButton from '../../components/ConfirmButton.svelte';
	import { countdownText } from '../../show/format.ts';
	import { seatColor } from '../../show/seats.ts';
	import type { HuntAdmin, HuntPublic, HuntSettings } from './types.ts';
	import { chips, featuredMatch, pathWords } from './view.ts';

	let {
		admin,
		pub,
		settings,
		act,
		enabled,
		seatName
	}: {
		admin: HuntAdmin;
		pub: HuntPublic;
		settings: HuntSettings;
		act: (action: GameAction) => Promise<Json>;
		/** False during a replay or outside a running stage. */
		enabled: boolean;
		seatName: (id: string | null) => string;
	} = $props();

	const uid = $props.id();
	let ruling = $state('');
	let rulingSeat = $state('');
	let dqSeat = $state('');
	let dqReason = $state('');
	let endMatch = $state('');
	let done = $state<string | null>(null);

	const feat = $derived(featuredMatch(pub)?.match ?? null);
	const inBout = $derived(pub.clock.phase === 'bout');
	const live = $derived(pub.matches.filter((m) => m.status !== 'over' && m.seats.a && m.seats.b));
	const liveSeats = $derived(live.flatMap((m) => [m.seats.a!, m.seats.b!]));
	const ahead = $derived(admin.path.filter((p) => p.step > pub.step));
	const past = $derived(admin.path.length - ahead.length);
	const ledgersBad = $derived(admin.ledgers.filter((l) => !l.ok));
	const timing = $derived(
		Object.entries(admin.timing)
			.map(([key, t]) => {
				const [seat, role] = key.split('/');
				return { key, seat, role, t };
			})
			.sort((x, y) => y.t.max_micros - x.t.max_micros)
	);
	const deadlineUs = $derived(settings.deadline_ms * 1000);

	async function send(action: GameAction, ok: string) {
		done = null;
		const r = await act(action);
		if (r != null) done = ok;
	}
</script>

<section class="admin" aria-label="Organizer">
	<header>
		<h3>Organizer</h3>
		{#if done}<span class="small ok" role="status">{done}</span>{/if}
	</header>

	<div class="block">
		<h4>On screen <span class="tiny muted">{pub.featured.by === 'organizer' ? 'chosen by you' : 'the game chooses: the closest fight'}</span></h4>
		<div class="feature">
			{#each pub.matches.filter((m) => m.seats.a && m.seats.b) as m (m.match)}
				<button
					class={['small', 'fm', { on: m.match === feat }]}
					disabled={!enabled || m.match === feat}
					onclick={() => send({ type: 'feature', match: m.match }, `Match ${m.match} is on screen.`)}
				>
					<b class="num">{m.match}</b>
					<span class="fn">{m.seats.a?.name} v {m.seats.b?.name}</span>
					<span class="tiny muted">{m.status === 'over' ? 'over' : m.status === 'live' ? `${Math.round(m.danger * 100)} % health` : 'waiting'}</span>
				</button>
			{/each}
			<button class="small" disabled={!enabled || pub.featured.by === 'auto'} onclick={() => send({ type: 'feature', auto: true }, 'The game chooses the match on screen again.')}>Let the game choose</button>
		</div>
	</div>

	<div class="cols">
		<div class="block">
			<h4>The path ahead <span class="tiny muted">every market of the round follows it; players never see this</span></h4>
			{#if ahead.length}
				<table>
					<thead><tr><th>Step</th><th class="r">In</th><th>What</th></tr></thead>
					<tbody>
						{#each ahead.slice(0, 10) as item (`${item.step}-${item.kind}`)}
							<tr class={item.kind}>
								<td class="num">{item.step}</td>
								<td class="r num">{inBout || pub.clock.phase === 'picks' ? countdownText((item.step - pub.step) * settings.step_ms) : '—'}</td>
								<td>{pathWords(item)}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			{:else}
				<p class="small muted">Nothing left on the path this round.</p>
			{/if}
			<p class="tiny muted">{past} of {admin.path.length} already passed.</p>
		</div>

		<div class="block">
			<h4>Ledger checks</h4>
			<ul class="checks">
				<li class={ledgersBad.length || !admin.ledger_ok ? 'bad' : 'ok'}>
					<b>{ledgersBad.length || !admin.ledger_ok ? 'A market is out of balance' : `All ${admin.ledgers.length} markets balance`}</b>
					<span class="num">
						{#if ledgersBad.length}
							{ledgersBad.map((l) => `match ${l.match} market ${l.market}: cash ${l.cash_sum.toFixed(2)}, net ${l.positions_net}`).join(' · ')}
						{:else}
							cash sums 0 · net positions 0 in every market, at every check so far
						{/if}
					</span>
				</li>
				<li class={admin.crowd_ledger.ok ? 'ok' : 'bad'}>
					<b>{admin.crowd_ledger.ok ? 'Crowd chips add up' : 'Crowd chips do not add up'}</b>
					<span class="num">balances {chips(admin.crowd_ledger.balances)} + pools {chips(admin.crowd_ledger.pools)} + bracket {chips(admin.crowd_ledger.bracket_pool)} + house {chips(admin.crowd_ledger.house)} = {chips(admin.crowd_ledger.total)}</span>
				</li>
			</ul>
			<h4>Model timing <span class="tiny muted">deadline {settings.deadline_ms} ms a call</span></h4>
			<div class="tw">
				<table>
					<thead><tr><th>Team</th><th>Model</th><th class="r">Calls</th><th class="r">Mean</th><th class="r">Slowest</th></tr></thead>
					<tbody>
						{#each timing.slice(0, 16) as row (row.key)}
							<tr style:--c={seatColor(row.seat)}>
								<td class="nm">{seatName(row.seat)}</td>
								<td>{row.role === 'hunter' ? 'Hunter' : 'Trader'}</td>
								<td class="r num">{row.t.calls.toLocaleString('en-US')}</td>
								<td class="r num">{row.t.mean_micros} µs</td>
								<td class={['r', 'num', { slow: row.t.max_micros > deadlineUs / 2 }]}>{row.t.max_micros} µs</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</div>
	</div>

	<div class="block actions">
		<h4>Actions</h4>
		<div class="row">
			<label for="{uid}-end">End a bout</label>
			<select id="{uid}-end" bind:value={endMatch} disabled={!enabled || !inBout}>
				<option value="">Every match</option>
				{#each live as m (m.match)}<option value={String(m.match)}>Match {m.match}: {m.seats.a?.name} v {m.seats.b?.name}</option>{/each}
			</select>
			<ConfirmButton
				question={endMatch ? `End match ${endMatch} now? It is decided on equity as it stands.` : 'End every bout now? Each match still running is decided on equity as it stands.'}
				confirmLabel="End it"
				disabled={!enabled || !inBout}
				small
				onconfirm={() => send(endMatch ? { type: 'end_bout', match: Number(endMatch) } : { type: 'end_bout' }, endMatch ? `Match ${endMatch} ends on equity.` : 'Every bout ends on equity.')}
			>
				Ring the bell
			</ConfirmButton>
			{#if !inBout}<span class="tiny muted">only during the bout</span>{/if}
		</div>
		<div class="row">
			<label for="{uid}-ruling">Ruling</label>
			<input id="{uid}-ruling" type="text" maxlength="280" placeholder="What the organizer decided, in a sentence" bind:value={ruling} disabled={!enabled} />
			<select bind:value={rulingSeat} disabled={!enabled} aria-label="About team">
				<option value="">No team</option>
				{#each pub.board as s (s.seat_id)}<option value={s.seat_id}>{s.name}</option>{/each}
			</select>
			<button class="small" disabled={!enabled || !ruling.trim()} onclick={() => send(rulingSeat ? { type: 'ruling', text: ruling.trim(), seat_id: rulingSeat } : { type: 'ruling', text: ruling.trim() }, 'Ruling posted.')}>Post</button>
		</div>
		<div class="row">
			<label for="{uid}-dq">Disqualify</label>
			<select id="{uid}-dq" bind:value={dqSeat} disabled={!enabled}>
				<option value="">Choose a team…</option>
				{#each liveSeats as s (s.seat_id)}<option value={s.seat_id}>{s.name}</option>{/each}
			</select>
			<input type="text" placeholder="Reason" bind:value={dqReason} disabled={!enabled} aria-label="Reason" />
			<ConfirmButton
				question="Disqualify {seatName(dqSeat)}? Its match ends at once, its opponent goes through and picks on the match are refunded."
				confirmLabel="Disqualify"
				disabled={!enabled || !dqSeat || !dqReason.trim()}
				small
				onconfirm={() => send({ type: 'disqualify', seat_id: dqSeat, reason: dqReason.trim() }, `${seatName(dqSeat)} is disqualified.`)}
			>
				Disqualify
			</ConfirmButton>
		</div>
		{#if !enabled}<p class="small muted">Actions work while the match is live.</p>{/if}
	</div>
</section>

<style>
	.admin {
		display: grid;
		gap: 0.8rem;
		min-width: 0;
	}
	header {
		display: flex;
		align-items: baseline;
		gap: 1rem;
	}
	h3,
	h4 {
		margin: 0;
	}
	h4 {
		display: flex;
		align-items: baseline;
		gap: 0.6rem;
		flex-wrap: wrap;
	}
	.ok {
		color: var(--good);
	}
	.cols {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		gap: 0.8rem;
	}
	.block {
		display: grid;
		gap: 0.55rem;
		align-content: start;
		padding: 0.8rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		min-width: 0;
	}
	.block > p {
		margin: 0;
	}
	.feature {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
	}
	.fm {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr);
		column-gap: 0.4rem;
		text-align: left;
		max-width: 18rem;
	}
	.fm .tiny {
		grid-column: 2;
	}
	.fm.on {
		border-color: var(--bad);
		background: color-mix(in srgb, var(--bad) 12%, var(--surface));
	}
	.fn {
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.85rem;
	}
	th,
	td {
		padding: 0.25rem 0.4rem;
		text-align: left;
		border-bottom: 1px solid var(--border);
	}
	th {
		font-size: 0.7rem;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		color: var(--text-3);
	}
	.r {
		text-align: right;
	}
	tr.shake td:last-child {
		color: var(--bad);
	}
	tr.thin td:last-child {
		color: var(--warn);
	}
	.tw {
		max-height: 18rem;
		overflow: auto;
	}
	td.nm {
		border-left: 3px solid var(--c);
		max-width: 10rem;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	td.slow {
		color: var(--bad);
		font-weight: 800;
	}
	.checks {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.4rem;
	}
	.checks li {
		display: grid;
		gap: 0.1rem;
		padding-left: 0.6rem;
		border-left: 3px solid var(--good);
		font-size: 0.85rem;
	}
	.checks li.bad {
		border-left-color: var(--bad);
		color: var(--bad);
	}
	.row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.5rem;
	}
	.row label {
		min-width: 6.5rem;
		font-weight: 700;
	}
	.row input[type='text'] {
		flex: 1 1 14rem;
		min-width: 0;
	}
	@container huntdock (max-width: 900px) {
		.cols {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
