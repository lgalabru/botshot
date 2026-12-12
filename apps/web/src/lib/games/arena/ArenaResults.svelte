<script lang="ts">
	// The arena games' results, unchanged, behind the registry's `Results` props.
	import Results from '../../results/Results.svelte';
	import type { ResultsProps } from '../types.ts';

	let { match, mySeatId = null, download = null }: ResultsProps = $props();
</script>

<Results {match} {mySeatId} {download} />
