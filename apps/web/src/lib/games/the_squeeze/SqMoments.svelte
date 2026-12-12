<script lang="ts">
	// Banners for The Squeeze: the game's events (start, ring 1, drops, model faults, rulings, the
	// winner) and one the document does not carry as an event: a seat falling below the cut line in
	// the last fifth of a ring, seen by comparing each update's zones with the last.
	import { untrack } from 'svelte';
	import type { DocEvent } from '../../api/types.ts';
	import Banner from '../../show/Banner.svelte';
	import Confetti from '../../show/Confetti.svelte';
	import type { Moment } from '../../show/moments.ts';
	import type { SqPublic, Zone } from './types.ts';
	import { intoTheRed, redMoment, sqMoments } from './view.ts';

	let {
		events,
		stage,
		seatName,
		bytesOf,
		pub
	}: {
		events: DocEvent[];
		stage: number;
		seatName: (id: string | null) => string;
		bytesOf: (seatId: string, rung: number) => number | null;
		pub: SqPublic;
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
			for (const m of sqMoments(list, seen, { seatName, bytesOf, caps: pub.caps, mult: pub.drop.mult })) banner?.push(m);
			seen = last;
		});
	});

	// Zones from the last update, and the seats already called into the red this ring.
	let zones: Map<string, Zone> | null = null;
	let called = new Set<string>();
	let calledRing = -1;
	let count = 0;
	$effect(() => {
		const p = pub;
		untrack(() => {
			if (p.ring !== calledRing) {
				called = new Set();
				calledRing = p.ring;
			}
			if (zones) {
				for (const s of intoTheRed(zones, p)) {
					if (called.has(s.seat_id)) continue;
					called.add(s.seat_id);
					banner?.push(redMoment(s, p, ++count));
				}
			}
			zones = new Map(p.seats.map((s) => [s.seat_id, s.zone]));
		});
	});

	function onshow(m: Moment) {
		if (m.kind === 'winner') fire += 1;
	}
</script>

<Banner bind:this={banner} {onshow} />
<Confetti {fire} />
