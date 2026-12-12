<script lang="ts">
	import { page } from '$app/state';
</script>

<div class="page narrow">
	<div class="card">
		<h1>{page.status === 404 ? 'No such page' : 'Something went wrong'}</h1>
		<p class="muted">{page.error?.message ?? ''}</p>
		<p><a href="/">Back to the start</a></p>
	</div>
</div>
