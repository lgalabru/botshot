<script lang="ts">
	// What the models said, newest first along the bottom: the seat, the copy, its line. A new
	// line slides in from the left; nothing moves otherwise, and once the match is over the
	// strip says so instead of looking live.
	import { prefersReducedMotion } from 'svelte/motion';
	import { fly } from 'svelte/transition';
	import { seatColor } from '../../show/seats.ts';
	import type { SayItem } from './view.ts';

	let { items, over }: { items: SayItem[]; over: boolean } = $props();
</script>

<section class={['say', { over }]} aria-label="What the models said">
	<span class="tag">{over ? 'Said' : 'Say'}</span>
	<ol>
		{#each items as s (`${s.seat_id}:${s.at_ms}`)}
			<li style:--c={seatColor(s.seat_id)} in:fly={{ x: -24, duration: prefersReducedMotion.current ? 0 : 300 }}>
				<i></i><b>{s.name} #{s.k}</b> <span class="q" dir="auto">“{s.text}”</span>
			</li>
		{:else}
			<li class="none">{over ? 'Nothing was said.' : 'The models have not said anything yet.'}</li>
		{/each}
	</ol>
</section>

<style>
	.say {
		display: flex;
		align-items: stretch;
		height: 2.35rem;
		border-radius: var(--radius);
		overflow: hidden;
		background: var(--stage-panel);
		border: 1px solid var(--stage-line);
	}
	.tag {
		display: grid;
		place-items: center;
		padding: 0 0.8rem;
		background: var(--fp);
		color: var(--accent-ink);
		font-weight: 900;
		font-size: 0.72rem;
		letter-spacing: 0.16em;
		text-transform: uppercase;
	}
	.over .tag {
		background: var(--surface-3);
		color: var(--text-2);
	}
	ol {
		list-style: none;
		margin: 0;
		padding: 0 0.6rem;
		display: flex;
		align-items: center;
		gap: 1.4rem;
		min-width: 0;
		overflow: hidden;
		mask-image: linear-gradient(90deg, #000 92%, transparent);
	}
	li {
		flex: none;
		display: flex;
		align-items: center;
		gap: 0.4rem;
		white-space: nowrap;
		font-size: 0.92rem;
		max-width: 34rem;
		min-width: 0;
	}
	i {
		flex: none;
		width: 0.55rem;
		height: 0.55rem;
		border-radius: 2px;
		background: var(--c);
	}
	b {
		flex: none;
		color: var(--text);
		font-weight: 800;
		max-width: 12rem;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.q {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		color: var(--text-2);
		unicode-bidi: isolate;
	}
	.none {
		color: var(--text-3);
	}
</style>
