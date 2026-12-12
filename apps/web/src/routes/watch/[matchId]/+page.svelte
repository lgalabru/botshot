<script lang="ts">
	import { page } from '$app/state';
	import WatchView from '#lib/watch/WatchView.svelte';
</script>

<div class="page">
	{#key page.params.matchId}
		<WatchView matchId={page.params.matchId ?? ''} />
	{/key}
</div>
