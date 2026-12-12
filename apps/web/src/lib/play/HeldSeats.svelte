<script lang="ts">
	import { onMount } from 'svelte';
	import ConfirmButton from '../components/ConfirmButton.svelte';
	import { forgetSeat, heldSeats, type HeldSeat } from '../credentials.ts';
	import { ago } from '../format.ts';

	let seats = $state<HeldSeat[]>([]);
	onMount(() => (seats = heldSeats()));
</script>

<section class="card" aria-labelledby="held-h">
	<h2 id="held-h">Your seats in this browser</h2>
	{#if seats.length === 0}
		<p class="muted small">None yet. Join a match, or open the sign-in link your organizer gave you.</p>
	{:else}
		<ul class="held">
			{#each seats as seat (seat.match_id)}
				<li>
					<a href={`/play/${seat.match_id}`}><strong>{seat.match_name ?? 'Match'}</strong></a>
					<span class="muted small">as {seat.team_name} · saved {ago(seat.saved_at)}</span>
					<ConfirmButton
						small
						question={`Forget the seat for ${seat.team_name} in this browser? Without its sign-in link you cannot get back in.`}
						confirmLabel="Forget seat"
						onconfirm={() => {
							forgetSeat(seat.match_id);
							seats = heldSeats();
						}}>Forget</ConfirmButton
					>
				</li>
			{/each}
		</ul>
	{/if}
</section>

<style>
	.held {
		list-style: none;
		padding: 0;
		margin: 0;
		display: grid;
		gap: 0.5rem;
	}
	.held li {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		flex-wrap: wrap;
	}
	.held li :global(button) {
		margin-left: auto;
	}
</style>
