<script lang="ts">
	// Banners for Secret Ingredient's moments: the reveal, a new leader at a tasting, a big jump in
	// val, a failed upload, the buzzer, a pit stop and its return, a model fault, the ingredient
	// opened, the winner and its model. Only events that arrive while the page is open become
	// banners: a seek or a reconnect does not replay history.
	import { untrack } from 'svelte';
	import type { DocEvent } from '../../api/types.ts';
	import Banner from '../../show/Banner.svelte';
	import Confetti from '../../show/Confetti.svelte';
	import type { Moment } from '../../show/moments.ts';
	import type { SeatView } from './types.ts';
	import { siMoments } from './view.ts';

	let {
		events,
		stage,
		seatName,
		seats
	}: {
		events: DocEvent[];
		stage: number;
		seatName: (id: string | null) => string;
		seats: SeatView[];
	} = $props();

	let banner: ReturnType<typeof Banner> | undefined = $state();
	let fire = $state(0);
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
			const ctx = { seatName, seat: (id: string) => seats.find((s) => s.seat_id === id) ?? null };
			for (const m of siMoments(list, seen, ctx)) banner?.push(m);
			seen = last;
		});
	});

	function onshow(m: Moment) {
		if (m.kind === 'winner') fire += 1;
	}
</script>

<Banner bind:this={banner} {onshow} />
<Confetti {fire} />
