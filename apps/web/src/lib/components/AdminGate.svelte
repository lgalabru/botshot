<script lang="ts" module>
	import type { AdminSession } from '../api/types.ts';

	export interface AdminContext {
		/** The organizer key to send, or null when the server does not use one. */
		key: string | null;
		session: AdminSession;
	}
</script>

<script lang="ts">
	// Organizer sign-in. Asks the server who we are; on 401 asks for the key and keeps it in this
	// browser.
	import type { Snippet } from 'svelte';
	import { onMount } from 'svelte';
	import { admin, ApiFailure } from '../api/client.ts';
	import { getAdminKey, setAdminKey } from '../credentials.ts';
	import ErrorBox from './ErrorBox.svelte';
	import Icon from './Icon.svelte';
	import Loading from './Loading.svelte';

	let { children }: { children: Snippet<[AdminContext]> } = $props();

	let step = $state<'checking' | 'need-key' | 'ok' | 'error'>('checking');
	let context = $state<AdminContext | null>(null);
	let problem = $state<unknown>(null);
	let keyInput = $state('');
	let refused = $state(false);
	const uid = $props.id();

	async function check(key: string | null, typed: boolean) {
		step = 'checking';
		try {
			const session = await admin.session(key);
			// A server that does not use keys answers without one; do not keep a stale one around.
			const used = session.via === 'key' ? key : null;
			if (typed) setAdminKey(used);
			context = { key: used, session };
			step = 'ok';
		} catch (error) {
			if (error instanceof ApiFailure && (error.code === 'unauthorized' || error.code === 'forbidden')) {
				refused = key != null;
				if (key && !typed) setAdminKey(null);
				step = 'need-key';
			} else {
				problem = error;
				step = 'error';
			}
		}
	}

	function signOut() {
		setAdminKey(null);
		context = null;
		refused = false;
		step = 'need-key';
	}

	onMount(() => {
		check(getAdminKey(), false);
	});
</script>

{#if step === 'checking'}
	<Loading label="Checking organizer access…" />
{:else if step === 'error'}
	<ErrorBox error={problem} title="Could not reach the server" retry={() => check(getAdminKey(), false)} />
{:else if step === 'need-key'}
	<form
		class="card key-form"
		onsubmit={(e) => {
			e.preventDefault();
			check(keyInput.trim(), true);
		}}
	>
		<h2><Icon name="lock" /> Organizer key</h2>
		<p class="muted">This server needs an organizer key. It is kept in this browser until you sign out.</p>
		<div class="field">
			<label for="{uid}-key">Key</label>
			<input id="{uid}-key" type="password" autocomplete="current-password" bind:value={keyInput} aria-invalid={refused} aria-describedby={refused ? `${uid}-refused` : undefined} />
			{#if refused}<span class="problem" id="{uid}-refused" role="alert">That key was not accepted.</span>{/if}
		</div>
		<div><button class="primary" type="submit" disabled={!keyInput.trim()}>Sign in</button></div>
	</form>
{:else if context}
	<div class="session">
		{#if context.session.via === 'open'}
			<div class="notice warn small" role="note">
				<Icon name="alert" />
				<span><strong>Open server.</strong> Anyone who can reach this server is an organizer. Fine for local development; not for an event.</span>
			</div>
		{:else}
			<div class="row small muted">
				{#if context.session.via === 'identity'}Signed in as {context.session.identity}{:else}Signed in with the organizer key{/if}
				{#if context.session.via === 'key'}<button class="ghost small" onclick={signOut}>Sign out</button>{/if}
			</div>
		{/if}
	</div>
	{@render children(context)}
{/if}

<style>
	.key-form {
		max-width: 28rem;
		display: grid;
		gap: 0.75rem;
	}
	.key-form h2 {
		display: flex;
		align-items: center;
		gap: 0.4rem;
		margin: 0;
	}
	.session {
		margin-bottom: 1rem;
	}
</style>
