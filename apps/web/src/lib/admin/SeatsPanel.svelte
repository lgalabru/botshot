<script lang="ts">
	import { admin, describeFailure } from '../api/client.ts';
	import type { Catalog, MatchAdminView } from '../api/types.ts';
	import ConfirmButton from '../components/ConfirmButton.svelte';
	import CopyButton from '../components/CopyButton.svelte';
	import Empty from '../components/Empty.svelte';
	import Icon from '../components/Icon.svelte';
	import { joinLink, signInLink } from '../credentials.ts';
	import { ago } from '../format.ts';

	let {
		match,
		catalog,
		adminKey,
		onchange
	}: { match: MatchAdminView; catalog: Catalog; adminKey: string | null; onchange: (m: MatchAdminView) => void } = $props();

	const uid = $props.id();
	let name = $state('');
	let kind = $state<'player' | 'house'>('player');
	// Built-in entries: Stop Hunt's traders, or a module game's `GameInfo.house`.
	const houseOptions = $derived(
		match.game === 'stop_hunt' ? catalog.house_traders : (catalog.games.find((g) => g.id === match.game)?.house ?? [])
	);
	// svelte-ignore state_referenced_locally
	let houseId = $state((match.game === 'stop_hunt' ? catalog.house_traders : (catalog.games.find((g) => g.id === match.game)?.house ?? []))[0]?.id ?? '');
	let busy = $state(false);
	let error = $state<string | null>(null);

	const origin = typeof window === 'undefined' ? '' : window.location.origin;
	// Seats can change until the first lock; the server refuses after that.
	const seatsOpen = $derived(match.phase === 'draft' || match.phase === 'registration');
	const canHouse = $derived(houseOptions.length > 0);
	const teams = $derived(match.seats.filter((s) => s.kind !== 'baseline'));
	const baselines = $derived(match.seats.filter((s) => s.kind === 'baseline'));

	async function run(task: () => Promise<MatchAdminView>) {
		busy = true;
		error = null;
		try {
			onchange(await task());
			return true;
		} catch (e) {
			error = describeFailure(e);
			return false;
		} finally {
			busy = false;
		}
	}

	async function add(event: SubmitEvent) {
		event.preventDefault();
		const label = kind === 'house' && !name.trim() ? (houseOptions.find((h) => h.id === houseId)?.label ?? '') : name.trim();
		if (!label) return;
		const ok = await run(() =>
			admin.addSeat(adminKey, match.id, kind === 'house' ? { name: label, kind: 'house', house_id: houseId } : { name: label, kind: 'player' })
		);
		if (ok) name = '';
	}
</script>

<div class="stack">
	<section class="card join" aria-labelledby="{uid}-join">
		<h3 id="{uid}-join">Join code</h3>
		{#if match.join_code}
			<div class="code-row">
				<code class="code">{match.join_code}</code>
				<CopyButton text={match.join_code} label="Copy code" />
				<CopyButton text={joinLink(origin, match.join_code)} label="Copy join link" />
			</div>
			<p class="small muted">
				{#if match.join_open}Teams can join now at <code>{joinLink(origin, match.join_code)}</code>.
				{:else if match.phase === 'draft'}Hand it out now; it works once you open registration.
				{:else}Joining is closed: the match is full.{/if}
			</p>
		{:else}
			<p class="small muted">Joining is closed in this phase.</p>
		{/if}
	</section>

	<section class="card" aria-labelledby="{uid}-seats">
		<h3 id="{uid}-seats">Seats <span class="muted small">{teams.length} {teams.length === 1 ? 'team' : 'teams'}</span></h3>
		{#if teams.length === 0}
			<Empty title="No seats yet">Teams appear here as they join. You can also add a seat yourself and hand its sign-in link over, or keep it to test the match alone.</Empty>
		{:else}
			<div class="table-wrap">
				<table>
					<thead><tr><th>Seat</th><th>Kind</th><th>Entry</th><th>Joined</th><th><span class="visually-hidden">Actions</span></th></tr></thead>
					<tbody>
						{#each teams as seat (seat.id)}
							{@const token = match.seat_tokens[seat.id]}
							<tr>
								<td><strong>{seat.name}</strong>{#if seat.eliminated}{' '}<span class="tag">out</span>{/if}</td>
								<td class="small">{seat.kind === 'house' ? (match.game === 'stop_hunt' ? 'built-in trader' : 'built-in') : 'team'}</td>
								<td>{#if seat.has_entry}<span class="tag good"><Icon name="check" size={12} /> has entry</span>{:else}<span class="tag warn">no entry</span>{/if}</td>
								<td class="small muted">{ago(seat.joined_at)}</td>
								<td>
									<div class="actions">
										{#if token}<CopyButton text={signInLink(origin, match.id, token)} label="Copy sign-in link" />{/if}
										{#if seatsOpen}
											<ConfirmButton
												small
												question={`Remove ${seat.name}? Its entry goes with it, and its sign-in link stops working.`}
												confirmLabel="Remove seat"
												onconfirm={() => run(() => admin.removeSeat(adminKey, match.id, seat.id))}
												disabled={busy}
											>
												<Icon name="trash" size={14} /> Remove
											</ConfirmButton>
										{/if}
									</div>
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
			<p class="tiny muted">A sign-in link is the seat’s only credential. Give it only to that team.</p>
		{/if}
		{#if baselines.length}
			<p class="small muted">Baselines (reference, never ranked): {baselines.map((s) => s.name).join(', ')}.</p>
		{/if}
	</section>

	{#if seatsOpen}
		<form class="card add" onsubmit={add} aria-labelledby="{uid}-add">
			<h3 id="{uid}-add">Add a seat</h3>
			<div class="add-row">
				{#if canHouse}
					<div class="field">
						<label for="{uid}-kind">Kind</label>
						<select id="{uid}-kind" bind:value={kind}>
							<option value="player">Team (gets a sign-in link)</option>
							<option value="house">{match.game === 'stop_hunt' ? 'Built-in trader' : 'Built-in entry'}</option>
						</select>
					</div>
				{/if}
				{#if kind === 'house'}
					<div class="field">
						<label for="{uid}-house">{match.game === 'stop_hunt' ? 'Trader' : 'Built-in'}</label>
						<select id="{uid}-house" bind:value={houseId}>
							{#each houseOptions as h (h.id)}<option value={h.id}>{h.label}: {h.description}</option>{/each}
						</select>
					</div>
				{/if}
				<div class="field">
					<label for="{uid}-name">Name{kind === 'house' ? ' (optional)' : ''}</label>
					<input id="{uid}-name" bind:value={name} maxlength="40" placeholder={kind === 'house' ? 'Uses the built-in’s name' : 'Team name'} />
				</div>
				<button type="submit" disabled={busy || (kind === 'player' && !name.trim())}><Icon name="plus" /> Add seat</button>
			</div>
		</form>
	{:else}
		<p class="small muted">Seats are fixed after the first lock.</p>
	{/if}

	{#if error}<div class="notice bad" role="alert">{error}</div>{/if}
</div>

<style>
	.stack .card + .card {
		margin-top: 0;
	}
	.code-row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.6rem;
		margin-bottom: 0.4rem;
	}
	.code {
		font-size: 1.6rem;
		font-weight: 700;
		letter-spacing: 0.15em;
		padding: 0.15rem 0.6rem;
		background: var(--surface-2);
		border-radius: var(--radius-sm);
	}
	.actions {
		display: flex;
		gap: 0.4rem;
		flex-wrap: wrap;
		justify-content: flex-end;
	}
	.add-row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.75rem;
		align-items: flex-end;
	}
	.add-row .field {
		flex: 1 1 12rem;
	}
</style>
