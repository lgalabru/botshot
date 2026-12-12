<script lang="ts">
	// The organizer's panel: bring the next level forward, the ledger with its conservation flag,
	// the news still to come with the true moves, and the last prompt each agent was sent.
	import { showClock } from '../../show/format.ts';
	import type { AgentView, BurnAdmin } from './types.ts';
	import { classInfo, credits, pct, SYM_COLOR } from './view.ts';

	let {
		admin,
		agents,
		now,
		canAdvance,
		nextMult,
		advance
	}: {
		admin: BurnAdmin;
		agents: AgentView[];
		now: number;
		/** False during a replay, outside a running stage, or after the bell. */
		canAdvance: boolean;
		nextMult: number | null;
		advance: () => Promise<void>;
	} = $props();

	let busy = $state(false);
	let promptSeat = $state('');
	const seatsWithPrompts = $derived(agents.filter((a) => admin.last_prompts[a.seat_id]));
	const chosen = $derived(promptSeat || seatsWithPrompts[0]?.seat_id || '');
	const LEDGER: [keyof BurnAdmin['ledger'], string][] = [
		['seats', 'Seats'],
		['escrow', 'Escrow'],
		['thinking', 'Thinking'],
		['desk', 'Desk'],
		['fees', 'Exchange fees'],
		['house', 'House traders'],
		['total', 'Total']
	];

	async function onAdvance() {
		busy = true;
		try {
			await advance();
		} finally {
			busy = false;
		}
	}
</script>

<section class="admin" aria-label="Organizer">
	<div class="head">
		<h3>Organizer</h3>
		<button class="primary" disabled={!canAdvance || busy} onclick={onAdvance}>
			Advance level{nextMult ? ` to ×${nextMult}` : ''}
		</button>
	</div>
	<div class="grid">
		<div class="block">
			<h4>
				Ledger
				{#if admin.ledger.conserved}<span class="tag good">conserved</span>{:else}<span class="tag bad">not conserved</span>{/if}
			</h4>
			<dl>
				{#each LEDGER as [k, label] (k)}
					<div class={{ total: k === 'total' }}><dt>{label}</dt><dd class="num">{credits(admin.ledger[k] as number)}</dd></div>
				{/each}
			</dl>
		</div>
		<div class="block">
			<h4>News to come <span class="muted">true moves</span></h4>
			{#if admin.news_queue.length}
				<ol class="queue">
					{#each admin.news_queue.slice(0, 8) as q (q.id)}
						<li>
							<span class="num at">{q.at_ms > now ? `in ${showClock(q.at_ms - now)}` : 'now'}</span>
							<b style:color={SYM_COLOR[q.sym]}>{q.sym}</b>
							<span class={['cls', classInfo(q.class).tone]}>{classInfo(q.class).word}</span>
							<span class={['num', 'imp', q.impact_pct >= 0 ? 'up' : 'down']}>{pct(q.impact_pct)}</span>
						</li>
					{/each}
				</ol>
				{#if admin.news_queue.length > 8}<p class="tiny muted">and {admin.news_queue.length - 8} more</p>{/if}
			{:else}
				<p class="muted small">Nothing left on the schedule.</p>
			{/if}
		</div>
		<div class="block prompts">
			<h4>Last prompt sent</h4>
			{#if seatsWithPrompts.length}
				<select aria-label="Agent" value={chosen} onchange={(e) => (promptSeat = (e.currentTarget as HTMLSelectElement).value)}>
					{#each seatsWithPrompts as a (a.seat_id)}<option value={a.seat_id}>{a.name}</option>{/each}
				</select>
				<pre>{admin.last_prompts[chosen] ?? ''}</pre>
			{:else}
				<p class="muted small">No agent has thought yet.</p>
			{/if}
		</div>
	</div>
</section>

<style>
	.admin {
		display: grid;
		gap: 0.7rem;
	}
	.head {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 1rem;
	}
	h3 {
		margin: 0;
	}
	.grid {
		display: grid;
		grid-template-columns: minmax(0, 0.8fr) minmax(0, 1fr) minmax(0, 1.4fr);
		gap: 0.8rem;
	}
	.block {
		display: grid;
		align-content: start;
		gap: 0.45rem;
		min-width: 0;
		padding: 0.7rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
	}
	h4 {
		margin: 0;
		display: flex;
		align-items: center;
		gap: 0.5rem;
		font-size: 0.72rem;
		font-weight: 800;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-2);
	}
	h4 .muted {
		font-weight: 600;
		letter-spacing: 0.04em;
		text-transform: none;
	}
	dl {
		display: grid;
		gap: 0.2rem;
		margin: 0;
	}
	dl > div {
		display: flex;
		justify-content: space-between;
		font-size: 0.85rem;
	}
	dl > div.total {
		border-top: 1px solid var(--border);
		padding-top: 0.2rem;
		font-weight: 800;
	}
	dt {
		color: var(--text-2);
	}
	dd {
		margin: 0;
	}
	.queue {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.2rem;
		font-size: 0.85rem;
	}
	.queue li {
		display: grid;
		grid-template-columns: 4.5rem 2.6rem minmax(0, 1fr) auto;
		align-items: center;
		gap: 0.4rem;
	}
	.at {
		color: var(--text-3);
		font-size: 0.78rem;
	}
	.cls {
		font-size: 0.7rem;
		font-weight: 700;
		text-transform: uppercase;
		letter-spacing: 0.05em;
		color: var(--text-2);
	}
	.cls.warn {
		color: var(--warn);
	}
	.cls.bad {
		color: var(--bad);
	}
	.cls.info {
		color: var(--info);
	}
	.imp {
		font-weight: 800;
	}
	.up {
		color: var(--up);
	}
	.down {
		color: var(--bad);
	}
	pre {
		margin: 0;
		padding: 0.5rem;
		border-radius: 6px;
		background: var(--surface);
		border: 1px solid var(--border);
		font-size: 0.72rem;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
		max-height: 14rem;
		overflow: auto;
	}
	@media (max-width: 1100px) {
		.grid {
			grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
		}
		.prompts {
			grid-column: 1 / -1;
		}
	}
	@media (max-width: 700px) {
		.grid {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
