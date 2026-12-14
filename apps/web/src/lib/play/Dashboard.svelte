<script lang="ts">
	// A player's dashboard for their seat.
	import { onDestroy, onMount } from 'svelte';
	import { ApiFailure, getMe, myEntry as myModuleEntry, putMyEntry, putMyModel } from '../api/client.ts';
	import type { Catalog, MatchView, ModuleEntry, SeatId } from '../api/types.ts';
	import { loadCatalog } from '../catalog.ts';
	import ConfirmButton from '../components/ConfirmButton.svelte';
	import ErrorBox from '../components/ErrorBox.svelte';
	import FeedBadge from '../components/FeedBadge.svelte';
	import Icon from '../components/Icon.svelte';
	import Loading from '../components/Loading.svelte';
	import PhaseBadge from '../components/PhaseBadge.svelte';
	import Tabs from '../components/Tabs.svelte';
	import { forgetSeat, saveSeat, type HeldSeat } from '../credentials.ts';
	import EntrySummary from '../entry/EntrySummary.svelte';
	import ModelContract from '../entry/ModelContract.svelte';
	import ModelUpload from '../entry/ModelUpload.svelte';
	import PromptBoard from '../entry/PromptBoard.svelte';
	import PromptEditor from '../entry/PromptEditor.svelte';
	import { LiveFeed } from '../feed/feed.svelte.ts';
	import LiveView from '../live/LiveView.svelte';
	import { promptsFor } from '../live/model.ts';
	import { entriesOpen, gameName, isLivePhase, playerGuidance, stageName } from '../phase.ts';
	import { makeAct, makeUpload } from '../games/act.ts';
	import { isArenaGame } from '../games/meta.ts';
	import { uiFor } from '../games/registry.ts';

	let { held }: { held: HeldSeat } = $props();

	let match = $state.raw<MatchView | null>(null);
	let seatId = $state<SeatId | null>(null);
	let catalog = $state.raw<Catalog | null>(null);
	let error = $state<unknown>(null);
	let refused = $state(false);
	let feed = $state.raw<LiveFeed | null>(null);
	let tab = $state<string | null>(null);

	async function load() {
		error = null;
		try {
			const [me, c] = await Promise.all([getMe(held.token), loadCatalog()]);
			match = me.match;
			seatId = me.seat_id;
			catalog = c;
			saveSeat({ ...held, seat_id: me.seat_id, match_name: me.match.name });
		} catch (e) {
			if (e instanceof ApiFailure && (e.code === 'unauthorized' || e.code === 'forbidden')) refused = true;
			else error = e;
		}
	}

	onMount(() => {
		load();
		feed = new LiveFeed(held.match_id, () => ({ type: 'hello', token: held.token }));
	});
	onDestroy(() => feed?.close());

	$effect(() => {
		const m = feed?.data.match;
		if (m && (!match || m.updated_at >= match.updated_at || m.phase !== match.phase)) match = m;
	});

	const seat = $derived(match?.seats.find((s) => s.id === seatId) ?? null);
	const open = $derived(match ? entriesOpen(match) : false);
	const cap = $derived(typeof match?.settings.prompt_cap_bytes === 'number' ? match.settings.prompt_cap_bytes : 700);
	// Players may pick a built-in trader only in a match set up to allow it.
	const houseChoice = $derived(match?.settings.house_choice === true);
	const myPrompt = $derived(match && seatId ? (promptsFor(match.entries, match.stage).get(seatId) ?? null) : null);
	const myEntry = $derived(match && seatId ? (match.entries.filter((e) => e.seat_id === seatId).at(-1) ?? null) : null);
	const shown = $derived(tab ?? (match && (isLivePhase(match.phase) ? 'live' : match.phase === 'finished' ? 'results' : 'entry')) ?? 'entry');

	const ui = $derived(match ? uiFor(match.game) : null);
	const moduleGame = $derived(match ? !isArenaGame(match.game) : false);
	const game = $derived(catalog?.games.find((g) => g.id === match?.game) ?? null);
	const moduleOpen = $derived(
		!!match && (match.phase === 'registration' || (match.phase === 'intermission' && (game?.entry?.rewrite_between_stages ?? false)))
	);
	const myModule = $derived(
		match && seatId
			? (match.entries.filter((e): e is ModuleEntry => e.kind === 'module' && e.seat_id === seatId && e.stage <= match!.stage).sort((a, b) => b.stage - a.stage)[0] ?? null)
			: null
	);
	const gameAct = $derived(makeAct(held.match_id, held.token));
	const gameUpload = $derived(makeUpload(held.match_id, held.token));
	/** After a module entry change, fetch the seat's view again: it carries the entry and its check. */
	async function refreshMe() {
		const me = await getMe(held.token);
		match = me.match;
	}

	async function update(task: Promise<{ match: MatchView }>) {
		const me = await task;
		match = me.match;
	}
</script>

{#if refused}
	<div class="card stack">
		<h1>Your seat was not recognised</h1>
		<p class="muted">The server did not accept this browser’s sign-in for the match. The seat may have been removed by the organizer.</p>
		<div class="row">
			<a class="button" href="/play">Join again</a>
			<ConfirmButton question="Forget this seat in this browser?" confirmLabel="Forget seat" onconfirm={() => { forgetSeat(held.match_id); window.location.href = '/play'; }}>Forget this seat</ConfirmButton>
		</div>
	</div>
{:else if error && !match}
	<ErrorBox {error} title="Could not load your seat" retry={load} />
{:else if !match || !catalog}
	<Loading label="Loading your seat…" />
{:else}
	<header class="head card">
		<div class="spread">
			<div>
				<div class="tiny muted">{gameName(match.game)}</div>
				<h1>{match.name}</h1>
				<div class="row small">
					<span>Playing as <strong>{seat?.name ?? held.team_name}</strong></span>
					{#if seat?.eliminated}<span class="tag">out of the bracket</span>{/if}
				</div>
			</div>
			<div class="status">
				<PhaseBadge phase={match.phase} large />
				<span class="small">{stageName(match)}</span>
				{#if feed}<FeedBadge status={feed.status} problem={feed.problem} />{/if}
			</div>
		</div>
		<div class="now notice info" role="status">
			<Icon name="clock" />
			<span>{playerGuidance(match, seat, myEntry)}</span>
		</div>
	</header>

	<Tabs
		label="Your match"
		tabs={[
			...(moduleGame && !game?.entry ? [] : [{ id: 'entry', label: moduleGame ? 'Entry' : match.game === 'fine_print' ? 'Prompt' : 'Model' }]),
			{ id: 'live', label: 'Live', live: isLivePhase(match.phase) },
			{ id: 'results', label: 'Results', badge: match.results.length + (match.module_results?.length ?? 0) ? String(match.results.length + (match.module_results?.length ?? 0)) : null }
		]}
		selected={shown}
		onselect={(id) => (tab = id)}
	>
		{#if shown === 'entry' && moduleGame && game && ui}
			<section class="card">
				<ui.Entry
					{match}
					{game}
					entry={myModule}
					open={moduleOpen}
					author="seat"
					save={async (body) => { await myModuleEntry.put(held.token, body); await refreshMe(); }}
					upload={async (slot, file) => { await myModuleEntry.putFile(held.token, slot, file); await refreshMe(); }}
					remove={async (slot) => { await myModuleEntry.removeFile(held.token, slot); await refreshMe(); }}
				/>
			</section>
		{:else if shown === 'entry'}
			<div class="entry-grid">
				{#if match.game === 'fine_print'}
					<section class="card">
						{#if open}
							<PromptEditor
								{cap}
								initial={myPrompt?.text ?? ''}
								label={match.stage > 0 ? `Prompt for ${stageName(match, false)}` : 'Your prompt'}
								submitLabel={myPrompt ? 'Save new version' : 'Submit prompt'}
								onsubmit={(text) => update(putMyEntry(held.token, { kind: 'prompt', text }))}
							/>
							{#if match.stage > 0}<p class="tiny muted">Post nothing and your previous prompt carries over to the next {match.stage_label.toLowerCase()}.</p>{/if}
						{:else}
							<h3>Your prompt</h3>
							<EntrySummary entry={myPrompt} {match} />
							<p class="small muted">Entries are closed right now.</p>
						{/if}
						{#if myPrompt}
							<div class="current"><h4>In force</h4><EntrySummary entry={myPrompt} {match} showText={false} /></div>
						{/if}
					</section>
					<section class="card">
						<details>
							<summary><strong>Fixed instructions</strong> <span class="muted small">every prompt is appended to these; they do not count toward your cap</span></summary>
							<pre class="fixed">{catalog.fine_print.fixed_instructions}</pre>
						</details>
						<details>
							<summary><strong>Answer format</strong> <span class="muted small">the JSON the model must give each turn</span></summary>
							<pre class="fixed">{JSON.stringify(catalog.fine_print.answer_schema, null, 2)}</pre>
						</details>
					</section>
					<section class="card wide"><PromptBoard {match} mySeatId={seatId} /></section>
				{:else}
					<section class="card">
						<h3>Your entry</h3>
						<EntrySummary entry={myEntry} {match} />
						{#if open}
							<div class="upload">
								<ModelUpload
									maxBytes={catalog.stop_hunt.max_model_bytes}
									houseTraders={houseChoice ? catalog.house_traders : []}
									currentHouse={myEntry?.kind === 'house' ? myEntry.house_id : null}
									onupload={(file) => update(putMyModel(held.token, file))}
									onhouse={(houseId) => update(putMyEntry(held.token, { kind: 'house', house_id: houseId }))}
								/>
							</div>
						{:else}
							<p class="small muted">Entries are fixed once the bracket is drawn.</p>
						{/if}
					</section>
					<section class="card"><ModelContract contract={catalog.stop_hunt} /></section>
				{/if}
			</div>
		{:else if shown === 'live' && feed}
			<LiveView {feed} {match} {game} mySeatId={seatId} act={gameAct} upload={gameUpload} showStatus={false} />
		{:else if shown === 'results' && ui}
			<ui.Results {match} mySeatId={seatId} />
		{/if}
	</Tabs>
{/if}

<style>
	.head {
		display: grid;
		gap: 0.75rem;
	}
	.head h1 {
		margin: 0.1rem 0 0.2rem;
	}
	.status {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		flex-wrap: wrap;
	}
	.entry-grid {
		display: grid;
		grid-template-columns: minmax(0, 1.3fr) minmax(0, 1fr);
		gap: 1rem;
		align-items: start;
	}
	.entry-grid .card + .card {
		margin-top: 0;
	}
	.wide {
		grid-column: 1 / -1;
	}
	@media (max-width: 860px) {
		.entry-grid {
			grid-template-columns: minmax(0, 1fr);
		}
	}
	.fixed {
		font-size: 0.82rem;
		background: var(--surface-2);
		padding: 0.6rem;
		border-radius: var(--radius-sm);
		margin: 0.4rem 0 0.8rem;
	}
	details summary {
		cursor: pointer;
		padding: 0.3rem 0;
	}
	.current {
		margin-top: 1rem;
		border-top: 1px solid var(--border);
		padding-top: 0.6rem;
	}
	.upload {
		margin-top: 1rem;
	}
</style>
