<script lang="ts">
	// What the crowd has riding on the round: the pot, what carried in from a round nobody won,
	// and the stakes on each seat, as bars against the biggest.
	import { seatColor } from '../../show/seats.ts';
	import TickNumber from '../../show/TickNumber.svelte';
	import type { PitPublic } from './types.ts';
	import { chips } from './view.ts';

	let { pub, seatName, untilBeat }: { pub: PitPublic; seatName: (id: string | null) => string; untilBeat: number } = $props();

	const rows = $derived(
		Object.entries(pub.crowd.stakes)
			.filter(([, n]) => n > 0)
			.map(([seat_id, stake]) => ({ seat_id, stake }))
			.sort((a, b) => b.stake - a.stake)
	);
	const top = $derived(Math.max(1, ...rows.map((r) => r.stake)));
	const backingWords = $derived(
		pub.clock.phase === 'over' || pub.clock.phase === 'reveal' ? 'backing closed' : pub.crowd.backing_open ? (untilBeat > 0 ? `backing open to beat ${untilBeat}` : 'backing open') : 'backing closed'
	);
</script>

<section class="crowd" aria-label="The crowd">
	<header>
		<h3>Crowd <span class="sub num">{pub.crowd.spectators} watching · {pub.crowd.posts} posts</span></h3>
		<div class="pot">
			<span class="lbl">Pot</span>
			<b class="num"><TickNumber value={pub.crowd.pot} format={chips} /></b>
		</div>
	</header>
	<p class="state">
		<span class={['dot', { on: pub.crowd.backing_open }]}></span>{backingWords}{#if pub.crowd.carried > 0}<span class="carried num"> · {chips(pub.crowd.carried)} carried in</span>{/if}
	</p>
	<ul>
		{#each rows.slice(0, 5) as r (r.seat_id)}
			<li style:--c={seatColor(r.seat_id)}>
				<span class="who">{seatName(r.seat_id)}</span>
				<span class="bar"><i style:width="{(r.stake / top) * 100}%"></i></span>
				<span class="num">{chips(r.stake)}</span>
			</li>
		{:else}
			<li class="none">Nobody has backed a seat yet.</li>
		{/each}
	</ul>
</section>

<style>
	.crowd {
		display: grid;
		gap: 0.3rem;
		align-content: start;
		min-height: 0;
		padding: 0.5rem 0.6rem;
		border-radius: var(--radius);
		background: linear-gradient(160deg, color-mix(in srgb, var(--gold) 9%, var(--stage-panel)), var(--stage-panel) 60%);
		border: 1px solid color-mix(in srgb, var(--gold) 30%, var(--stage-line));
		overflow: hidden;
	}
	header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5rem;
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
		margin-left: 0.3rem;
		font-size: 0.64rem;
		font-weight: 600;
		letter-spacing: 0;
		text-transform: none;
		color: var(--text-3);
	}
	.pot {
		display: flex;
		align-items: baseline;
		gap: 0.35rem;
	}
	.lbl {
		font-size: 0.6rem;
		font-weight: 800;
		letter-spacing: 0.12em;
		text-transform: uppercase;
		color: var(--text-3);
	}
	.pot b {
		font-size: 1.4rem;
		font-weight: 900;
		color: var(--gold);
	}
	.state {
		margin: 0;
		font-size: 0.7rem;
		color: var(--text-2);
	}
	.dot {
		display: inline-block;
		width: 7px;
		height: 7px;
		margin-right: 0.35rem;
		border-radius: 50%;
		background: var(--text-3);
	}
	.dot.on {
		background: var(--up);
	}
	.carried {
		color: var(--gold);
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 0.2rem;
	}
	li {
		display: grid;
		grid-template-columns: minmax(0, 7.5rem) minmax(0, 1fr) 2.6rem;
		align-items: center;
		gap: 0.4rem;
		font-size: 0.74rem;
	}
	li .num {
		text-align: right;
		font-weight: 800;
	}
	.who {
		font-weight: 700;
		color: color-mix(in srgb, var(--c) 50%, var(--text));
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.bar {
		height: 6px;
		border-radius: 3px;
		background: var(--stage-line);
		overflow: hidden;
	}
	.bar i {
		display: block;
		height: 100%;
		background: var(--c);
		transition: width 0.5s ease-out;
	}
	.none {
		display: block;
		color: var(--text-3);
	}
</style>
