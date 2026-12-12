<script lang="ts">
	// The live view any module game gets before it has components of its own, drawn only from the
	// conventions of docs/platform.md section 6: `public.clock`, `public.board`, the event
	// timeline, `chat` events and numeric series. Everything else the game publishes is shown in a
	// collapsible inspector, and organizers see the admin tier and can send actions by hand.
	import JsonInspector from '../../components/JsonInspector.svelte';
	import Board from '../../show/Board.svelte';
	import ChatFeed from '../../show/ChatFeed.svelte';
	import Countdown from '../../show/Countdown.svelte';
	import { compact } from '../../show/format.ts';
	import PriceChart from '../../show/PriceChart.svelte';
	import { seatColor } from '../../show/seats.ts';
	import StageStrip from '../../show/StageStrip.svelte';
	import Ticker from '../../show/Ticker.svelte';
	import type { LiveProps } from '../types.ts';
	import ActionComposer from './ActionComposer.svelte';
	import { chatMessages, otherPublic, readBoard, readClock, seriesGroups, titleCase } from './doc.ts';
	import Moments from './Moments.svelte';

	let { match, doc, viewer, act, replay, seatName, rate, broadcast }: LiveProps = $props();

	const clock = $derived(readClock(doc.public));
	const board = $derived(readBoard(doc.public));
	const chat = $derived(chatMessages(doc.events));
	const timeline = $derived(doc.events.filter((e) => e.kind !== 'chat'));
	const seatIds = $derived(new Set(match.seats.map((s) => s.id)));
	const groups = $derived(seriesGroups(doc.series, seatIds).slice(0, 3));
	const other = $derived(otherPublic(doc.public));
	// Tick the numbers when the game's labels are plain whole numbers; otherwise show its labels.
	const tickable = $derived(board.length > 0 && board.every((r) => r.label === Math.round(r.value).toLocaleString('en-US')));
	const running = $derived(match.phase !== 'paused');
	const name = (id: string | null) => seatName(id);
</script>

<div class={['stage', { broadcast }]}>
	<header class="bar">
		<StageStrip count={match.stage_count} current={doc.stage} label={match.stage_label} phase={clock?.label || (match.phase === 'paused' ? 'Paused' : '')} />
		<div class="clocks">
			{#if clock?.stage_ends_in_ms != null}
				<Countdown ms={clock.stage_ends_in_ms} label={match.stage_label} size={broadcast ? 84 : 64} {running} {rate} urgentBelow={0} />
			{/if}
			<Countdown ms={clock?.ends_in_ms ?? null} label={clock?.phase || 'clock'} size={broadcast ? 112 : 88} {running} {rate} />
		</div>
	</header>

	<div class={['main', { 'has-chat': chat.length > 0 }]}>
		<div class="left">
			{#if board.length}
				<Board rows={board} seatName={name} mySeatId={viewer.seat_id} format={tickable ? compact : null} dense={board.length > 8} />
			{:else}
				<div class="panel empty">This game publishes no leaderboard.</div>
			{/if}
			{#each groups as g (g.name)}
				<section class="panel chart">
					<h3>{titleCase(g.name)}</h3>
					<PriceChart
						label="{titleCase(g.name)} over the stage"
						height={broadcast ? 170 : 150}
						legend={g.lines.length > 1}
						lines={g.lines.map((l, i) => ({ label: l.seatId ? name(l.seatId) : titleCase(l.key), points: l.points, color: l.seatId ? seatColor(l.seatId) : `var(--series-${(i % 8) + 1})`, fill: g.lines.length === 1 }))}
					/>
				</section>
			{/each}
		</div>
		<aside class="right">
			{#if chat.length}
				<section class="panel grow">
					<h3>Table talk</h3>
					<ChatFeed messages={chat} mySeatId={viewer.seat_id} />
				</section>
			{/if}
			<section class="panel grow">
				<h3>Timeline</h3>
				<Ticker items={timeline} mode="log" limit={broadcast ? 30 : 80} />
			</section>
		</aside>
	</div>

	<Ticker items={timeline} mode="crawl" label="Latest" tag={replay ? 'REPLAY' : match.phase === 'paused' ? 'PAUSED' : 'LIVE'} />
	<Moments events={doc.events} stage={doc.stage} seatName={name} />
</div>

{#if !broadcast}
	<div class="extras">
		{#if viewer.tier !== 'public' && doc.mine != null}
			<section class="card">
				<h3>Your view <span class="tiny muted">only {viewer.tier === 'seat' ? 'your seat' : 'you'} can see this</span></h3>
				<JsonInspector value={doc.mine} open />
			</section>
		{/if}
		{#if Object.keys(other).length}
			<details class="card">
				<summary><strong>Everything else on the public board</strong> <span class="tiny muted">raw, until this game has its own view</span></summary>
				<JsonInspector value={other} open />
			</details>
		{/if}
		{#if viewer.tier === 'admin'}
			<section class="card admin">
				<h3>Organizer</h3>
				<ActionComposer {act} disabled={replay} />
				<details>
					<summary>The admin tier of the document <span class="tiny muted">everything, including what is hidden</span></summary>
					<JsonInspector value={doc.admin} />
				</details>
			</section>
		{/if}
	</div>
{/if}

<style>
	.stage {
		position: relative;
		display: grid;
		grid-template-rows: auto minmax(0, 1fr) auto;
		gap: 0.75rem;
		padding: 0.9rem;
		border-radius: var(--radius);
		background:
			radial-gradient(120% 80% at 0% 0%, color-mix(in srgb, var(--accent) 9%, transparent), transparent 60%),
			radial-gradient(90% 70% at 100% 100%, color-mix(in srgb, var(--info) 7%, transparent), transparent 60%),
			var(--stage-bg);
		border: 1px solid var(--stage-line);
		min-height: 640px;
		overflow: hidden;
	}
	.broadcast {
		height: 100%;
		min-height: 0;
		border-radius: 0;
		border: none;
		padding: 1.25rem 1.5rem;
		gap: 1rem;
	}
	.bar {
		display: flex;
		align-items: center;
		gap: 1.25rem;
	}
	.bar > :global(:first-child) {
		flex: 1;
	}
	.clocks {
		display: flex;
		align-items: center;
		gap: 0.75rem;
	}
	.main {
		display: grid;
		grid-template-columns: minmax(0, 1.55fr) minmax(0, 1fr);
		gap: 0.75rem;
		min-height: 0;
	}
	.left,
	.right {
		display: grid;
		gap: 0.75rem;
		align-content: start;
		min-height: 0;
	}
	.right {
		grid-template-rows: minmax(0, 1fr);
		align-content: stretch;
		max-height: 560px;
	}
	.broadcast .right {
		max-height: none;
	}
	.has-chat .right {
		grid-template-rows: minmax(0, 1.2fr) minmax(0, 1fr);
	}
	.panel {
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		border-radius: var(--radius);
		padding: 0.6rem 0.7rem;
		min-width: 0;
		min-height: 0;
	}
	.grow {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		overflow: hidden;
	}
	.panel h3 {
		margin: 0 0 0.45rem;
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.14em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	.empty {
		color: var(--text-3);
		font-size: 0.9rem;
		padding: 1.2rem;
		text-align: center;
	}
	.extras {
		display: grid;
		gap: 1rem;
		margin-top: 1rem;
	}
	.extras .card + .card {
		margin-top: 0;
	}
	.extras details summary {
		cursor: pointer;
		padding: 0.2rem 0;
	}
	.admin {
		display: grid;
		gap: 0.75rem;
		border-color: color-mix(in srgb, var(--warn) 40%, var(--border));
	}
	@media (max-width: 860px) {
		.main {
			grid-template-columns: minmax(0, 1fr);
		}
		.right {
			max-height: none;
		}
		.bar {
			flex-wrap: wrap;
		}
	}
</style>
