<script lang="ts">
	import { describeFailure } from '../api/client.ts';
	import Icon from './Icon.svelte';

	let {
		error,
		title = 'That did not work',
		retry = null
	}: { error: unknown; title?: string; retry?: (() => void) | null } = $props();
</script>

<div class="notice bad" role="alert">
	<Icon name="alert" />
	<div>
		<strong>{title}.</strong>
		{describeFailure(error)}
		{#if retry}
			<div style="margin-top: 0.5rem"><button class="small" onclick={retry}>Try again</button></div>
		{/if}
	</div>
</div>
