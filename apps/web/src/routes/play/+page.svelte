<script lang="ts">
	import HeldSeats from '#lib/play/HeldSeats.svelte';
	import JoinForm from '#lib/play/JoinForm.svelte';
</script>

<svelte:head><title>Play · botshot</title></svelte:head>

<div class="page narrow stack">
	<h1>Play</h1>
	<JoinForm />
	<HeldSeats />
</div>
