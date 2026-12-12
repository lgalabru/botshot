<script lang="ts">
	// The call so far, newest first: each question with who asked and paid, the answer, how it got
	// past the referee, and how far the price moved while the field was still waiting.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import type { TranscriptRow } from './view.ts';
	import { askerName, credits, pct } from './view.ts';

	let { rows, limit = 6, scroll = false }: { rows: TranscriptRow[]; limit?: number; scroll?: boolean } = $props();
</script>

<section class="tr" aria-label="Transcript">
	<h3>Transcript <span class="sub">{rows.length} answer{rows.length === 1 ? '' : 's'} · newest first</span></h3>
	<ol class={{ scroll }}>
		{#each rows.slice(0, limit) as r (r.answer.no)}
			{@const a = r.answer}
			<li class={{ embargoed: r.embargoed, refusal: a.outcome === 'refusal' }}>
				<span class="no num">{a.no}</span>
				<div class="body">
					<div class="q">
						{#if a.asker.kind === 'seat' && a.asker.id}<SeatAvatar seatId={a.asker.id} size={16} />{:else}<span class={['g', a.asker.kind]} aria-hidden="true"></span>{/if}
						<b class="who">{askerName(a.asker)}</b>
						{#if a.asker.kind !== 'house'}<span class="paid num">{credits(a.paid)}</span>{/if}
						<span class="qt">{a.question}</span>
					</div>
					<p class="a">{a.answer}</p>
				</div>
				<div class="tags">
					{#if r.embargoed}<span class="t emb">embargo</span>{/if}
					{#if a.outcome === 'retry_pass'}<span class="t warn">2nd try</span>{:else if a.outcome === 'refusal'}<span class="t bad">refused</span>{/if}
					<span class={['mv', 'num', r.move > 0.0005 ? 'up' : r.move < -0.0005 ? 'down' : '']}>{pct(r.move)}</span>
				</div>
			</li>
		{:else}
			<li class="none">No answer yet.</li>
		{/each}
	</ol>
</section>

<style>
	.tr {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.35rem;
		min-height: 0;
		min-width: 0;
		padding: 0.5rem 0.6rem;
		border-radius: var(--radius);
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
		overflow: hidden;
	}
	h3 {
		margin: 0;
		font-size: 0.72rem;
		font-weight: 850;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--text-2);
		white-space: nowrap;
	}
	.sub {
		margin-left: 0.4rem;
		font-weight: 600;
		letter-spacing: 0;
		text-transform: none;
		color: var(--text-3);
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		align-content: start;
		gap: 0.3rem;
		min-height: 0;
		overflow: hidden;
	}
	/* Off the broadcast the viewer can scroll back; on it a half-cut row would look broken. */
	ol.scroll {
		overflow-y: auto;
	}
	li {
		display: grid;
		grid-template-columns: 1.3rem minmax(0, 1fr) auto;
		gap: 0.5rem;
		align-items: start;
		padding: 0.3rem 0.45rem;
		border-radius: var(--radius-sm);
		background: color-mix(in srgb, var(--text) 4%, transparent);
	}
	li.embargoed {
		background: color-mix(in srgb, var(--gold) 8%, transparent);
	}
	li.none {
		display: block;
		color: var(--text-3);
		background: none;
		font-size: 0.85rem;
	}
	.no {
		font-family: var(--display);
		font-weight: 900;
		color: var(--text-3);
		text-align: right;
	}
	.body {
		display: grid;
		gap: 0.1rem;
		min-width: 0;
	}
	.q {
		display: flex;
		align-items: center;
		gap: 0.35rem;
		font-size: 0.76rem;
		color: var(--text-2);
		min-width: 0;
	}
	.g {
		flex: none;
		width: 16px;
		height: 16px;
		border-radius: 4px;
		background: color-mix(in srgb, var(--text) 14%, transparent);
	}
	.g.spectator {
		background: color-mix(in srgb, var(--accent-game, #c95fb3) 45%, transparent);
	}
	.who {
		flex: none;
		max-width: 12rem;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		color: var(--text);
	}
	.paid {
		flex: none;
		color: var(--gold);
		font-weight: 800;
	}
	.qt {
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
		min-width: 0;
	}
	.a {
		margin: 0;
		font-size: 0.85rem;
		line-height: 1.3;
		color: var(--text);
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}
	li.refusal .a {
		color: color-mix(in srgb, var(--down) 70%, var(--text));
		font-style: italic;
	}
	.tags {
		display: grid;
		justify-items: end;
		gap: 0.15rem;
	}
	.t {
		font-size: 0.6rem;
		font-weight: 850;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		padding: 0 0.3rem;
		border-radius: 3px;
	}
	.t.emb {
		background: color-mix(in srgb, var(--gold) 22%, transparent);
		color: var(--gold);
	}
	.t.warn {
		background: var(--warn-bg);
		color: var(--warn);
	}
	.t.bad {
		background: var(--bad-bg);
		color: var(--bad);
	}
	.mv {
		font-size: 0.78rem;
		font-weight: 800;
		color: var(--text-3);
	}
	.mv.up {
		color: var(--up);
	}
	.mv.down {
		color: var(--down);
	}
	.num {
		font-variant-numeric: tabular-nums;
	}
</style>
