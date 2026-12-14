<script lang="ts">
	// Fine Print's banners: heats starting and ending, windows, rewrites, the Copycat, picks, void
	// turns, outages, voided heats, rulings and the winner, with confetti for the winner. Crowd
	// lines get their notices in the crowd's column.
	import { untrack } from 'svelte';
	import type { DocEvent } from '../../api/types.ts';
	import Banner from '../../show/Banner.svelte';
	import Confetti from '../../show/Confetti.svelte';
	import type { Moment } from '../../show/moments.ts';
	import { fpMoments } from './view.ts';

	let { events, stage, seatName, now }: { events: DocEvent[]; stage: number; seatName: (id: string | null) => string; now: number } = $props();

	let banner: ReturnType<typeof Banner> | undefined = $state();
	let fire = $state(0);
	// History is not replayed: only events that arrive after the view opens become banners, so a
	// late joiner or a replay seek does not get a burst of old news.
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
			for (const m of fpMoments(list, seen, { seatName, now })) banner?.push(m);
			seen = last;
		});
	});

	function onshow(m: Moment) {
		if (m.kind === 'winner') fire += 1;
	}
</script>

<Banner bind:this={banner} {onshow} />
<Confetti {fire} />
