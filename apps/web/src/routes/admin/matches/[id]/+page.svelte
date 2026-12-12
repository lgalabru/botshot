<script lang="ts">
	import { page } from '$app/state';
	import Console from '#lib/admin/Console.svelte';
	import AdminGate from '#lib/components/AdminGate.svelte';
</script>

<svelte:head><title>Console · botshot</title></svelte:head>

<div class="page">
	<AdminGate>
		{#snippet children({ key, session })}
			{#key page.params.id}
				<Console matchId={page.params.id!} adminKey={key} {session} />
			{/key}
		{/snippet}
	</AdminGate>
</div>
