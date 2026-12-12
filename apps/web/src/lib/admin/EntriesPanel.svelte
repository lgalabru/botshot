<script lang="ts">
	// Every seat's entry, and the organizer's way to write one for any seat: how one person tests
	// a whole match alone.
	import { admin } from '../api/client.ts';
	import type { Catalog, MatchAdminView, ModuleEntry, SeatId } from '../api/types.ts';
	import EntryCheck from '../games/generic/EntryCheck.svelte';
	import { isArenaGame } from '../games/meta.ts';
	import { uiFor } from '../games/registry.ts';
	import SeatBadge from '../show/SeatBadge.svelte';
	import Empty from '../components/Empty.svelte';
	import EntrySummary from '../entry/EntrySummary.svelte';
	import ModelUpload from '../entry/ModelUpload.svelte';
	import PromptBoard from '../entry/PromptBoard.svelte';
	import PromptEditor from '../entry/PromptEditor.svelte';
	import { promptsFor } from '../live/model.ts';
	import { entriesOpen, stageName } from '../phase.ts';

	let {
		match,
		catalog,
		adminKey,
		onchange
	}: { match: MatchAdminView; catalog: Catalog; adminKey: string | null; onchange: (m: MatchAdminView) => void } = $props();

	const uid = $props.id();
	let editing = $state<SeatId | null>(null);

	const open = $derived(entriesOpen(match));
	const teams = $derived(match.seats.filter((s) => s.kind === 'player' || s.kind === 'house'));
	const cap = $derived(typeof match.settings.prompt_cap_bytes === 'number' ? match.settings.prompt_cap_bytes : 700);
	const current = $derived(promptsFor(match.entries, match.stage));

	const moduleGame = $derived(!isArenaGame(match.game));
	const info = $derived(catalog.games.find((g) => g.id === match.game) ?? null);
	const ui = $derived(uiFor(match.game));
	const moduleOpen = $derived(match.phase === 'draft' || match.phase === 'registration' || (match.phase === 'intermission' && (info?.entry?.rewrite_between_stages ?? false)));
	const latestModule = (seatId: SeatId) =>
		(match.entries.filter((e): e is ModuleEntry => e.kind === 'module' && e.seat_id === seatId && e.stage <= match.stage).sort((a, b) => b.stage - a.stage)[0] ?? null);
	/** After an entry change the console fetches the match again: the route answers with the entry. */
	async function refresh() {
		onchange(await admin.get(adminKey, match.id));
	}

	function latest(seatId: SeatId) {
		if (match.game === 'fine_print') return current.get(seatId) ?? null;
		return match.entries.filter((e) => e.seat_id === seatId).at(-1) ?? null;
	}
</script>

{#if moduleGame && info}
<div class="stack">
	<section class="card" aria-labelledby="{uid}-mh">
		<h3 id="{uid}-mh">Entries for {stageName(match)}</h3>
		<p class="small muted">
			{#if !info.entry}Seats bring nothing to {info.name}.
			{:else if moduleOpen}Entries are open. You can write one for any seat; the game checks each one, and the stage does not lock until every check passes.
			{:else}Entries are closed in this phase.{/if}
		</p>
		{#if teams.length === 0}
			<Empty title="No seats yet">Add seats on the Seats tab first.</Empty>
		{:else if info.entry}
			<ul class="seats">
				{#each teams as seat (seat.id)}
					{@const entry = latestModule(seat.id)}
					<li>
						<div class="spread">
							<SeatBadge seatId={seat.id} name={seat.name} sub={entry ? entry.summary : 'no entry'} out={seat.eliminated} />
							<div class="row">
								{#if entry}<EntryCheck check={entry.check} />{/if}
								{#if moduleOpen && seat.kind === 'player'}
									<button class="small" aria-expanded={editing === seat.id} onclick={() => (editing = editing === seat.id ? null : seat.id)}>
										{editing === seat.id ? 'Close' : entry ? 'Edit entry' : 'Write entry'}
									</button>
								{/if}
							</div>
						</div>
						{#if editing === seat.id}
							<div class="editor">
								<ui.Entry
									{match}
									game={info}
									{entry}
									open={moduleOpen}
									author="organizer"
									save={async (body) => { await admin.putModuleEntry(adminKey, match.id, seat.id, body); await refresh(); }}
									upload={async (slot, file) => { await admin.putEntryFile(adminKey, match.id, seat.id, slot, file); await refresh(); }}
									remove={async (slot) => { await admin.removeEntryFile(adminKey, match.id, seat.id, slot); await refresh(); }}
								/>
							</div>
						{/if}
					</li>
				{/each}
			</ul>
		{/if}
	</section>
</div>
{:else}
<div class="stack">
	<section class="card" aria-labelledby="{uid}-h">
		<h3 id="{uid}-h">Entries for {stageName(match)}</h3>
		<p class="small muted">
			{#if open}Entries are open. You can write one for any team seat.
			{:else if match.game === 'stop_hunt' && match.phase !== 'draft'}Stop Hunt entries are fixed once the bracket is drawn.
			{:else if match.phase === 'draft'}Open registration to accept entries.
			{:else}Entries are closed in this phase.{/if}
		</p>
		{#if teams.length === 0}
			<Empty title="No seats yet">Add seats on the Seats tab first.</Empty>
		{:else}
			<ul class="seats">
				{#each teams as seat (seat.id)}
					{@const entry = latest(seat.id)}
					<li>
						<div class="spread">
							<strong>{seat.name}</strong>
							{#if open && seat.kind === 'player'}
								<button class="small" aria-expanded={editing === seat.id} onclick={() => (editing = editing === seat.id ? null : seat.id)}>
									{editing === seat.id ? 'Close' : entry ? 'Replace entry' : 'Write entry'}
								</button>
							{/if}
						</div>
						<EntrySummary {entry} {match} />
						{#if editing === seat.id}
							<div class="editor">
								{#if match.game === 'fine_print'}
									<PromptEditor
										{cap}
										initial={entry?.kind === 'prompt' ? entry.text : ''}
										label={`Prompt for ${seat.name}`}
										submitLabel="Save for this seat"
										onsubmit={async (text) => onchange(await admin.putEntry(adminKey, match.id, seat.id, { kind: 'prompt', text }))}
									/>
								{:else}
									<ModelUpload
										maxBytes={catalog.stop_hunt.max_model_bytes}
										houseTraders={catalog.house_traders}
										currentHouse={entry?.kind === 'house' ? entry.house_id : null}
										onupload={async (file) => onchange(await admin.putModel(adminKey, match.id, seat.id, file))}
										onhouse={async (houseId) => onchange(await admin.putEntry(adminKey, match.id, seat.id, { kind: 'house', house_id: houseId }))}
									/>
								{/if}
							</div>
						{/if}
					</li>
				{/each}
			</ul>
		{/if}
	</section>

	{#if match.game === 'fine_print' && match.entries.length}
		<section class="card"><PromptBoard {match} /></section>
	{/if}
</div>
{/if}

<style>
	.stack .card + .card {
		margin-top: 0;
	}
	.seats {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.6rem;
	}
	.seats li {
		border: 1px solid var(--border);
		border-radius: var(--radius-sm);
		padding: 0.6rem 0.75rem;
		display: grid;
		gap: 0.35rem;
	}
	.editor {
		border-top: 1px solid var(--border);
		padding-top: 0.6rem;
		margin-top: 0.2rem;
	}
</style>
