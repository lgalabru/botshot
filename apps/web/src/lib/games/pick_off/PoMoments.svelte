<script lang="ts">
	// Banners for Pick-Off's moments: a tip going out, the jump (and a maker that pulled in time),
	// the worst pick-off, a swarm, the flow bonus, faults, rulings and the winner, with confetti.
	import { untrack } from 'svelte';
	import type { DocEvent } from '../../api/types.ts';
	import Banner from '../../show/Banner.svelte';
	import Confetti from '../../show/Confetti.svelte';
	import type { Moment } from '../../show/moments.ts';
	import { freshPoMoments } from './view.ts';

	let {
		events,
		stage,
		seatName,
		bytesOf
	}: {
		events: DocEvent[];
		stage: number;
		seatName: (id: string | null) => string;
		bytesOf: (seatId: string) => number | null;
	} = $props();

	let banner: ReturnType<typeof Banner> | undefined = $state();
	let fire = $state(0);
	// History is not replayed: only events that arrive after the view opens become moments.
	let seen: number | null = null;
	let seenStage: number | null = null;

	$effect(() => {
		const list = events;
		untrack(() => {
			const last = list.length ? list[list.length - 1].id : 0;
			if (seen != null && seenStage != null && stage !== seenStage) {
				banner?.clear();
				seen = 0;
			}
			seenStage = stage;
			if (seen == null || last < seen) {
				if (seen != null) banner?.clear();
				seen = last;
				return;
			}
			for (const m of freshPoMoments(list, seen, { seatName, bytesOf, all: list })) banner?.push(m);
			seen = last;
		});
	});

	function onshow(m: Moment) {
		if (m.kind === 'winner') fire += 1;
	}
</script>

<Banner bind:this={banner} {onshow} />
<Confetti {fire} />
