<script lang="ts">
	import { api } from '#lib/api.ts';
	import { app, loadSession } from '#lib/app.svelte.ts';

	let registering = $state(app.setupNeeded);
	let email = $state('');
	let password = $state('');
	let visible = $state(false);
	let error = $state('');
	let busy = $state(false);
	let address: HTMLInputElement;

	function switchMode() {
		registering = !registering;
		password = error = '';
		visible = false;
		address.focus();
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		if (busy) return;
		busy = true;
		error = '';
		try {
			await api.post(registering ? '/register' : '/login', { email, password });
			await loadSession();
		} catch (e) {
			error = (e as Error).message;
		} finally {
			busy = false;
		}
	}
</script>

<main>
	<div class="door sheet">
		<div class="brand"><img src="/favicon.svg" width="34" height="34" alt="" />Portier</div>
		<h1>{app.setupNeeded ? 'Set up Portier' : registering ? 'Create your account' : 'Sign in'}</h1>
		<p class="muted">
			{#if app.setupNeeded}
				Create the first user to manage this installation. You can connect your mailboxes after setup.
			{:else if registering}
				Create a Portier login. Your mailbox settings come next.
			{:else}
				Use your Portier email and password to open your mail.
			{/if}
		</p>
		<form onsubmit={submit} aria-busy={busy}>
			<label class="field">
				Email address
				<input type="email" bind:this={address} bind:value={email} required autocomplete="username" autocapitalize="off" spellcheck="false" />
			</label>
			<div class="field">
				<label for="password">Password</label>
				<div class="password">
					<input id="password" type={visible ? 'text' : 'password'} bind:value={password} required
						minlength={registering ? 8 : undefined} aria-describedby={registering ? 'minimum' : undefined}
						autocomplete={registering ? 'new-password' : 'current-password'} spellcheck="false" autocapitalize="off" />
					<button type="button" class="btn small quiet" aria-controls="password" onclick={() => (visible = !visible)}>
						{visible ? 'Hide' : 'Show'}
					</button>
				</div>
				{#if registering}<span class="muted" id="minimum">At least 8 characters</span>{/if}
			</div>
			{#if error}<p class="error" role="alert">{error}</p>{/if}
			<button class="btn primary" disabled={busy}>
				{busy ? (registering ? 'Creating account…' : 'Signing in…') : registering ? 'Create account' : 'Sign in'}
			</button>
		</form>
		{#if app.openRegistration && !app.setupNeeded}
			<button class="btn quiet switch" disabled={busy} onclick={switchMode}>
				{registering ? 'Sign in instead' : 'Create an account'}
			</button>
		{/if}
	</div>
</main>

<style>
	main {
		min-height: 100dvh;
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		place-items: center;
		padding: calc(1.25rem + env(safe-area-inset-top)) 1rem calc(1.25rem + env(safe-area-inset-bottom));
	}
	.door {
		width: min(26rem, 100%);
		padding: clamp(1.35rem, 5vw, 2.2rem);
		box-shadow: var(--shadow);
		border-radius: 16px;
	}
	.brand { display: flex; align-items: center; gap: 0.6rem; margin-bottom: 2rem; font: 750 1.35rem var(--display); letter-spacing: -0.04em; }
	p { margin: 0.5rem 0 0; overflow-wrap: anywhere; }
	form { display: grid; grid-template-columns: minmax(0, 1fr); gap: 1rem; margin-top: 1.5rem; }
	.password { position: relative; }
	.password input { padding-right: 4.75rem; }
	.password button { position: absolute; right: 0.25rem; top: 50%; transform: translateY(-50%); color: var(--important); }
	#minimum { font-weight: 400; font-size: var(--small); }
	.primary, .switch { justify-content: center; width: 100%; min-height: 2.75rem; }
	.switch { margin-top: 0.65rem; color: var(--important); }
</style>
