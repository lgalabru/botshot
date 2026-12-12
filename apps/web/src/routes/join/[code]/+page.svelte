<script lang="ts">
	import { page } from '$app/state';
	import HeldSeats from '#lib/play/HeldSeats.svelte';
	import JoinForm from '#lib/play/JoinForm.svelte';
</script>

<svelte:head><title>Join · botshot</title></svelte:head>

<div class="page narrow stack">
	<h1>Play</h1>
	<JoinForm code={page.params.code ?? ''} />
	<HeldSeats />
</div>
