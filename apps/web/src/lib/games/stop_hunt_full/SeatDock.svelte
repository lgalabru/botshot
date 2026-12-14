<script lang="ts">
	// A team's own view: its two models, the digest of each, which market each is playing in this
	// round, and each one's last call: what it decided, whether it answered in time and how long
	// it took.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { HuntAdmin, HuntPublic, SeatMine } from './types.ts';
	import { callRows, myMatch, roundName } from './view.ts';

	let {
		mine,
		pub,
		seatId,
		timing,
		seatName
	}: {
		mine: SeatMine;
		pub: HuntPublic;
		seatId: string | null;
		/** Organizers seeing a seat's view also get each model's totals. */
		timing: HuntAdmin['timing'] | null;
		seatName: (id: string | null) => string;
	} = $props();

	const mm = $derived(myMatch(pub, seatId));
	const rows = $derived(callRows(mine, pub, seatId));
	const board = $derived(pub.board.find((b) => b.seat_id === seatId) ?? null);
	const opponent = $derived(mm ? mm.match.seats[mm.corner === 'a' ? 'b' : 'a'] : null);
	const STATUS: Record<string, string> = { ok: 'answered', late: 'late: its last action stood', invalid: 'invalid numbers', failed: 'failed' };
</script>

<section class="seat" aria-label="Your models" style:--c={seatColor(seatId)}>
	<header>
		{#if seatId}<SeatAvatar {seatId} size={30} out={board?.status === 'out'} ring={board?.status === 'winner'} />{/if}
		<div>
			<h3>{seatName(seatId)}</h3>
			<p class="small muted">
				{#if board?.status === 'winner'}Champion.
				{:else if board?.status === 'out'}Out of the bracket: {board.label}.
				{:else if mm}{roundName(pub.round, pub.rounds)}, match {mm.match.match}{opponent ? ` against ${opponent.name} (seed ${opponent.seed})` : ': a bye'}.
				{:else}Waiting for the draw.{/if}
			</p>
		</div>
	</header>
	<div class="models">
		{#each rows as r (r.role)}
			{@const t = timing?.[`${seatId}/${r.role}`]}
			<div class={['model', r.status]}>
				<div class="mh">
					<b>{r.role === 'trader' ? 'Trader' : 'Hunter'}</b>
					<code title="First twelve hex digits of the file's SHA-256">{r.digest || '—'}</code>
				</div>
				<p class="where small">
					{#if r.market && r.marketOwner}
						{r.role === 'trader' ? `Trades in its own market (${r.market.toUpperCase()}), holding the position the Hunter attacks.` : `Hunts in ${r.marketOwner}'s market (${r.market.toUpperCase()}), against its Trader's stop.`}
					{:else}
						Not playing this round.
					{/if}
				</p>
				<dl>
					<div><dt>Last call</dt><dd>{r.words}</dd></div>
					<div><dt>Answer</dt><dd class={['num', { warn: r.status !== 'ok' }]}>{STATUS[r.status]} · {r.micros.toLocaleString('en-US')} µs</dd></div>
					<div><dt>Raw action</dt><dd class="num">[{r.action[0].toFixed(3)}, {r.action[1].toFixed(3)}]</dd></div>
					{#if t}<div><dt>All calls</dt><dd class="num">{t.calls.toLocaleString('en-US')} · mean {t.mean_micros} µs · slowest {t.max_micros} µs</dd></div>{/if}
				</dl>
			</div>
		{/each}
	</div>
</section>

<style>
	.seat {
		display: grid;
		gap: 0.8rem;
		min-width: 0;
	}
	header {
		display: flex;
		align-items: center;
		gap: 0.7rem;
	}
	h3 {
		margin: 0;
	}
	header p {
		margin: 0;
	}
	.models {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(100%, 20rem), 1fr));
		gap: 0.7rem;
	}
	.model {
		display: grid;
		gap: 0.4rem;
		align-content: start;
		padding: 0.8rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--border);
		border-top: 3px solid var(--c);
		min-width: 0;
	}
	.mh {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 0.6rem;
	}
	.where {
		margin: 0;
		color: var(--text-2);
	}
	dl {
		margin: 0;
		display: grid;
		gap: 0.3rem;
	}
	dl div {
		display: grid;
		grid-template-columns: 6.5rem minmax(0, 1fr);
		gap: 0.5rem;
	}
	dt {
		font-size: 0.72rem;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		color: var(--text-3);
	}
	dd {
		margin: 0;
		font-size: 0.9rem;
		overflow-wrap: anywhere;
	}
	dd.warn {
		color: var(--warn);
	}
</style>
