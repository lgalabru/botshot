<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { describeFailure, getMe } from '#lib/api/client.ts';
	import Empty from '#lib/components/Empty.svelte';
	import Loading from '#lib/components/Loading.svelte';
	import { saveSeat, seatFor, tokenFromHash, type HeldSeat } from '#lib/credentials.ts';
	import Dashboard from '#lib/play/Dashboard.svelte';

	const matchId = $derived(page.params.matchId ?? '');
	let held = $state<HeldSeat | null>(null);
	let checked = $state(false);
	let linkError = $state<string | null>(null);

	onMount(async () => {
		const token = tokenFromHash(window.location.hash);
		if (token) {
			// A sign-in link: keep the token, then take it out of the address bar so it is not
			// left in history or shared by copying the URL.
			try {
				const me = await getMe(token);
				if (me.match.id !== matchId) {
					linkError = 'This sign-in link is for a different match.';
				} else {
					const seat = me.match.seats.find((s) => s.id === me.seat_id);
					saveSeat({ match_id: matchId, seat_id: me.seat_id, token, team_name: seat?.name ?? 'Your team', match_name: me.match.name, saved_at: new Date().toISOString() });
				}
			} catch (error) {
				linkError = `This sign-in link did not work: ${describeFailure(error)}`;
			}
			await goto(`/play/${matchId}`, { replace: true });
		}
		held = seatFor(matchId);
		checked = true;
	});
</script>

<svelte:head><title>Your match · botshot</title></svelte:head>

<div class="page">
	{#if linkError}<div class="notice bad" role="alert" style="margin-bottom: 1rem">{linkError}</div>{/if}
	{#if !checked}
		<Loading />
	{:else if held}
		{#key held.token}
			<Dashboard {held} />
		{/key}
	{:else}
		<Empty title="This browser holds no seat for this match">
			Join with the match’s code, or open the sign-in link your organizer gave you. You can also <a href={`/watch/${matchId}`}>watch it</a>.
		</Empty>
		<p style="margin-top: 1rem"><a class="button primary" href="/play">Join a match</a></p>
	{/if}
</div>
