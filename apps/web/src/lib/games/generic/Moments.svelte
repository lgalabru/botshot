<script lang="ts">
	// Turns new doc events into banners and a winner into confetti. Shared by the generic live view
	// and any game's own: drop it inside a positioned container.
	import type { DocEvent } from '../../api/types.ts';
	import Banner from '../../show/Banner.svelte';
	import Confetti from '../../show/Confetti.svelte';
	import { docMoment, freshMoments, type Moment } from '../../show/moments.ts';

	let {
		events,
		stage = null,
		seatName,
		confetti = true,
		pick = null
	}: {
		events: DocEvent[];
		stage?: number | null;
		seatName: (id: string | null) => string;
		confetti?: boolean;
		/** A game's own choice of moments among the events newer than `afterId`; the shared
		 *  vocabulary (moments.ts) when left out. */
		pick?: ((events: DocEvent[], afterId: number) => Moment[]) | null;
	} = $props();

	let banner: ReturnType<typeof Banner> | undefined = $state();
	let fire = $state(0);
	// History is not replayed: only events that arrive after the view opens become moments.
	let seen: number | null = null;
	let seenStage: number | null = null;

	$effect(() => {
		const list = events;
		const last = list.length ? list[list.length - 1].id : 0;
		// Event ids restart with each stage: a new stage seen live starts from its first event,
		// so its start banner shows.
		if (seen != null && stage != null && seenStage != null && stage !== seenStage) {
			banner?.clear();
			seen = 0;
		}
		seenStage = stage;
		if (seen == null || last < seen) {
			// First render, or a replay seek backwards: start from here.
			if (seen != null) banner?.clear();
			seen = last;
			return;
		}
		for (const m of pick ? pick(list, seen) : freshMoments(list, seen, (e) => docMoment(e, seatName))) banner?.push(m);
		seen = last;
	});

	function onshow(m: Moment) {
		if (confetti && m.kind === 'winner') fire += 1;
	}
</script>

<Banner bind:this={banner} {onshow} />
{#if confetti}<Confetti {fire} />{/if}
