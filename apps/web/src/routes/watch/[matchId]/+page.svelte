<script lang="ts">
	import { page } from '$app/state';
	import WatchView from '#lib/watch/WatchView.svelte';
</script>

{#key page.params.matchId}
	<WatchView matchId={page.params.matchId ?? ''} />
{/key}
