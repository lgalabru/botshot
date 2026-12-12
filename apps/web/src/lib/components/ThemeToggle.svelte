<script lang="ts">
	import { setTheme, theme } from '../theme.svelte.ts';
	import Icon from './Icon.svelte';
</script>

<button
	class="ghost small"
	type="button"
	onclick={() => setTheme(theme.name === 'dark' ? 'light' : 'dark')}
	aria-label={theme.name === 'dark' ? 'Switch to light theme' : 'Switch to dark theme'}
>
	<Icon name={theme.name === 'dark' ? 'sun' : 'moon'} />
	<span class="label">{theme.name === 'dark' ? 'Light' : 'Dark'}</span>
</button>

<style>
	@media (max-width: 560px) {
		.label {
			display: none;
		}
	}
</style>
