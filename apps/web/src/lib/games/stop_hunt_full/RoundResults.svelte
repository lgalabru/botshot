<script lang="ts">
	// After the round's last bell: every match's result, winner first, and how it was decided.
	// The bracket beside it has already filled in. After the final it gives way to the champion.
	import SeatAvatar from '../../show/SeatAvatar.svelte';
	import { seatColor } from '../../show/seats.ts';
	import type { Corner, HuntPublic, MatchView } from './types.ts';
	import { BY_WORDS, roundName, stepClock, wholeCredits } from './view.ts';

	let { pub, stepMs }: { pub: HuntPublic; stepMs: number } = $props();

	const rows = $derived(
		pub.matches.map((m) => {
			const wc: Corner | null = m.winner ? (m.seats.a?.seat_id === m.winner ? 'a' : 'b') : null;
			const lc: Corner | null = wc ? (wc === 'a' ? 'b' : 'a') : null;
			return { m, w: wc ? m.seats[wc] : null, l: lc ? m.seats[lc] : null, we: wc ? m.markets?.[wc].trader.equity : null, le: lc ? m.markets?.[lc].trader.equity : null };
		})
	);
	const next = $derived(pub.round < pub.rounds ? roundName(pub.round + 1, pub.rounds) : null);
	const how = (m: MatchView) => {
		if (!m.by) return '';
		if ((m.by === 'knockout' || m.by === 'double_knockout') && m.ended_step != null) return `${BY_WORDS[m.by]} at ${stepClock(m.ended_step, stepMs)}`;
		return BY_WORDS[m.by];
	};
</script>

<section class={['res', { dense: rows.length > 4, few: rows.length <= 2 }]} aria-label="{pub.round_label} results">
	<header>
		<div class="eyebrow">{pub.round_label} · results</div>
		<h2>{next ? `${next} set` : 'The final is over'}</h2>
	</header>
	<ol>
		{#each rows as r (r.m.match)}
			<li>
				<span class="no num">{r.m.match}</span>
				<span class="w" style:--c={seatColor(r.w?.seat_id)}>
					{#if r.w}<SeatAvatar seatId={r.w.seat_id} size={24} />{/if}
					<b title={r.w?.name}>{r.w?.name ?? '—'}</b>
				</span>
				<span class="how">{how(r.m)}</span>
				<span class="l">
					<span title={r.l?.name}>{r.l?.name ?? ''}</span>
				</span>
				<span class="eq num">{r.we != null ? wholeCredits(r.we) : ''}{r.le != null ? ` – ${wholeCredits(r.le)}` : ''}</span>
			</li>
		{/each}
	</ol>
</section>

<style>
	.res {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		gap: 0.8rem;
		height: 100%;
		padding: 1.1rem 1.3rem;
		border-radius: var(--radius);
		background: radial-gradient(70% 60% at 50% 0%, color-mix(in srgb, var(--good) 10%, transparent), transparent 70%), var(--stage-panel);
		border: 1px solid var(--stage-line);
		min-height: 0;
		overflow: hidden;
	}
	.eyebrow {
		font-size: 0.78rem;
		font-weight: 900;
		letter-spacing: 0.16em;
		text-transform: uppercase;
		color: var(--good);
	}
	h2 {
		margin: 0;
		font-size: 2.1rem;
		font-weight: 900;
		line-height: 1.1;
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		align-content: start;
		gap: 0.5rem;
		min-height: 0;
	}
	/* A semi-final or a final has one or two rows: bigger, so the panel does not sit empty. */
	.few ol {
		gap: 0.8rem;
		margin-top: 1rem;
	}
	.few li {
		padding: 1rem 1.1rem;
		font-size: 1.15rem;
	}
	.dense ol {
		gap: 0.3rem;
	}
	li {
		display: grid;
		grid-template-columns: 1.4rem minmax(0, 1.3fr) auto minmax(0, 1fr) 8.5rem;
		align-items: center;
		gap: 0.7rem;
		padding: 0.55rem 0.8rem;
		border-radius: var(--radius);
		background: var(--surface-2);
		border: 1px solid var(--stage-line);
	}
	.dense li {
		padding: 0.35rem 0.7rem;
	}
	.no {
		color: var(--text-3);
		font-weight: 900;
	}
	.w {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		min-width: 0;
		padding-left: 0.5rem;
		border-left: 3px solid var(--c);
	}
	.w b {
		font-size: 1.1rem;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.how {
		font-size: 0.75rem;
		font-weight: 900;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--good);
		white-space: nowrap;
	}
	.l {
		min-width: 0;
		color: var(--text-3);
		text-decoration: line-through;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.eq {
		text-align: right;
		font-size: 0.85rem;
		color: var(--text-2);
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	@container hunt (max-width: 760px) {
		li {
			grid-template-columns: 1.2rem minmax(0, 1fr) auto;
		}
		.l,
		.eq {
			display: none;
		}
		h2 {
			font-size: 1.3rem;
		}
	}
</style>
