<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { api } from '$lib/api';
	import type { Snippet } from 'svelte';
	import type { User } from '$lib/types';
	import { isGuildMember, isOfficer } from '$lib/guild';

	// The guild's pages around their content: the wordmark, the pages, and who is signed in. The
	// front page uses it too for a member signed in, with no page picked.
	let { user, children }: { user: User; children: Snippet } = $props();
	const officer = $derived(isOfficer(user));
	let signingOut = $state(false);

	// The public see none of the guild's pages, only their profile.
	const member = $derived(isGuildMember(user));
	const links = $derived([
		...(member
			? [
					{ href: resolve('/roster'), label: 'Roster' },
					{ href: resolve('/raids'), label: 'Raids' },
					{ href: resolve('/loot'), label: 'Loot' },
					{ href: resolve('/bosses'), label: 'Bosses' },
					{ href: resolve('/items'), label: 'Items' },
					{ href: resolve('/questions'), label: 'Questions' },
					{ href: resolve('/availability'), label: 'Availability' }
				]
			: []),
		// The officers' and the superusers' own pages, after everyone's and in red, so they read as
		// a corner of their own rather than guild pages.
		...(member && officer
			? [{ href: resolve('/planner'), label: 'Planner', restricted: true }]
			: []),
		...(user.is_superuser
			? [{ href: resolve('/admin'), label: 'Administration', restricted: true }]
			: [])
	]);

	const under = (href: string) =>
		page.url.pathname === href || page.url.pathname.startsWith(href + '/');
	// A character's page (`/roster/first-last`) is under the roster, and a player's (`/@name`) is
	// the roster's too.
	const isActive = (href: string) =>
		under(href) || (href === resolve('/roster') && page.url.pathname.startsWith('/@'));

	// On a phone the links scroll sideways: fade the edge and show an arrow on whichever side has
	// more, so it is plain there is more to see.
	let nav = $state<HTMLElement>();
	let more = $state({ left: false, right: false });

	function measure() {
		if (!nav) return;
		more = {
			left: nav.scrollLeft > 1,
			right: nav.scrollLeft + nav.clientWidth < nav.scrollWidth - 1
		};
	}

	$effect(() => {
		if (!nav) return;
		measure();
		const observer = new ResizeObserver(measure);
		observer.observe(nav);
		return () => observer.disconnect();
	});

	// The current page's link in view, rather than scrolled off past the edge.
	$effect(() => {
		void page.url.pathname;
		nav
			?.querySelector('[aria-current="page"]')
			?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
	});

	const nudge = (direction: number) =>
		nav?.scrollBy({ left: direction * nav.clientWidth * 0.6, behavior: 'smooth' });

	async function signOut() {
		signingOut = true;
		try {
			await api.post('/api/auth/logout');
		} finally {
			window.location.assign('/');
		}
	}
</script>

{#snippet chevron()}
	<svg viewBox="0 0 8 12" width="8" height="12" aria-hidden="true">
		<path
			d="M1.5 1l5 5-5 5"
			fill="none"
			stroke="currentColor"
			stroke-width="1.75"
			stroke-linecap="round"
			stroke-linejoin="round"
		/>
	</svg>
{/snippet}

<div class="shell">
	<header>
		<a href={resolve('/')} class="brand">
			<img src="/wordmark-claws.svg" alt="Blood Legion" width="817" height="221" />
		</a>
		<div class="links" class:more-left={more.left} class:more-right={more.right}>
			<nav aria-label="Guild" bind:this={nav} onscroll={measure}>
				{#each links as link (link.href)}
					<a
						href={link.href}
						class:restricted={'restricted' in link}
						aria-current={isActive(link.href) ? 'page' : undefined}>{link.label}</a
					>
				{/each}
			</nav>
			<!-- Only a hint for the eye and the pointer: the links themselves are all reachable by
			     keyboard. -->
			{#if more.left}
				<button
					type="button"
					class="more prev"
					tabindex="-1"
					aria-hidden="true"
					onclick={() => nudge(-1)}
				>
					{@render chevron()}
				</button>
			{/if}
			{#if more.right}
				<button
					type="button"
					class="more next"
					tabindex="-1"
					aria-hidden="true"
					onclick={() => nudge(1)}
				>
					{@render chevron()}
				</button>
			{/if}
		</div>
		<div class="account">
			<a
				href={resolve('/profile')}
				aria-current={isActive(resolve('/profile')) ? 'page' : undefined}>{user.username}</a
			>
			<button type="button" onclick={signOut} disabled={signingOut}>Sign out</button>
		</div>
	</header>
	<main>
		{@render children()}
	</main>
</div>

<style>
	.shell {
		min-height: 100vh;
		min-height: 100dvh;
		background: radial-gradient(ellipse 80% 30rem at 50% -12rem, var(--red-glow), transparent);
	}

	header {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-2) var(--space-6);
		max-width: 72rem;
		margin: 0 auto;
		padding: var(--space-4) var(--space-4) 0;
	}

	/* Cropped to the artwork, so the lettering is as wide as the plain wordmark's at 7.5rem. */
	.brand img {
		display: block;
		width: 9.3rem;
		height: auto;
	}

	.links {
		--fade-left: 0px;
		--fade-right: 0px;
		position: relative;
		flex: 1;
		min-width: 0;
	}

	.links.more-left {
		--fade-left: 4rem;
	}

	.links.more-right {
		--fade-right: 4rem;
	}

	nav {
		display: flex;
		gap: var(--space-1);
		/* On a phone the links scroll sideways rather than wrapping into a wall, fading out at
		   whichever edge has more past it. */
		overflow-x: auto;
		scrollbar-width: none;
		mask-image: linear-gradient(
			to right,
			transparent,
			#000 var(--fade-left),
			#000 calc(100% - var(--fade-right)),
			transparent
		);
	}

	nav::-webkit-scrollbar {
		display: none;
	}

	/* Over the faded edge, which the arrow sits in. */
	.more {
		position: absolute;
		inset-block: 0;
		display: flex;
		align-items: center;
		padding: 0 var(--space-1);
		color: var(--grey-text-active);
		background: none;
		border: 0;
		cursor: pointer;
	}

	.more:hover {
		color: var(--foreground);
	}

	.more.prev {
		left: 0;
	}

	.more.prev svg {
		transform: scaleX(-1);
	}

	.more.next {
		right: 0;
	}

	nav a,
	.account a {
		padding: var(--space-1) var(--space-2);
		color: var(--grey-text);
		font-size: var(--text-md);
		font-weight: 500;
		text-decoration: none;
		white-space: nowrap;
		border-radius: var(--radius-md);
	}

	nav a:hover,
	.account a:hover {
		color: var(--foreground);
		background-color: var(--grey-bg);
	}

	nav a[aria-current='page'],
	.account a[aria-current='page'] {
		color: var(--foreground);
		background-color: var(--grey-surface);
	}

	nav a.restricted {
		color: var(--red-text);
	}

	nav a.restricted:hover {
		color: var(--red-text);
		background-color: var(--red-bg);
	}

	nav a.restricted[aria-current='page'] {
		color: var(--red-text);
		background-color: var(--red-surface);
	}

	.account {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		font-size: var(--text-md);
	}

	.account button {
		padding: 0;
		color: var(--grey-text);
		font: inherit;
		background: none;
		border: 0;
		cursor: pointer;
		text-decoration: underline;
		text-underline-offset: 0.2em;
	}

	.account button:hover {
		color: var(--grey-text-active);
	}

	@media (max-width: 48rem) {
		.links {
			order: 3;
			flex-basis: 100%;
		}

		.account {
			margin-left: auto;
		}
	}

	main {
		display: flex;
		flex-direction: column;
		gap: var(--space-8);
		max-width: 72rem;
		margin: 0 auto;
		padding: var(--space-8) var(--space-4) calc(var(--space-8) * 2);
	}

	/* Shared by every page under here: headings, sections, and plain form controls. */
	main :global(h1) {
		font-size: clamp(1.75rem, 5vw, 2.25rem);
		line-height: 1.1;
	}

	main :global(h2) {
		font-size: var(--text-xl);
	}

	main :global(.page-head) {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		justify-content: space-between;
		gap: var(--space-3);
	}

	main :global(.kicker) {
		color: var(--red-text);
		font-size: var(--text-sm);
		font-weight: 600;
		letter-spacing: 0.12em;
		text-transform: uppercase;
	}

	main :global(.muted) {
		color: var(--grey-text);
		font-size: var(--text-md);
	}

	main :global(section) {
		display: flex;
		flex-direction: column;
		gap: var(--space-4);
	}

	main :global(.panel) {
		display: flex;
		flex-direction: column;
		gap: var(--space-4);
		padding: var(--space-6);
		background-color: var(--grey-bg);
		border: 1px solid var(--grey-surface);
		border-radius: var(--radius-xl);
	}

	main :global(.row) {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		gap: var(--space-3);
	}

	main :global(.row > *) {
		flex: 1 1 10rem;
	}

	main :global(.row > .fit) {
		flex: 0 0 auto;
	}

	main :global(label.field) {
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
		font-size: var(--text-sm);
		font-weight: 500;
		color: var(--grey-text);
	}

	main :global(select),
	main :global(textarea),
	main :global(input[type='datetime-local']),
	main :global(input[type='time']),
	main :global(input[type='search']),
	main :global(input[type='text']),
	main :global(input[type='number']) {
		width: 100%;
		padding: var(--space-2) var(--space-3);
		color: var(--foreground);
		font: inherit;
		font-size: var(--text-md);
		background-color: var(--background);
		border: 1px solid var(--grey-soft);
		border-radius: var(--radius-md);
	}

	/* The native control draws its arrow against the border and indents the text on macOS; draw
	   our own chevron, inset like the text. */
	main :global(select) {
		appearance: none;
		padding-right: calc(var(--space-3) * 2 + 0.75rem);
		background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 12 8'%3E%3Cpath d='M1 1.5l5 5 5-5' fill='none' stroke='%239b9b9b' stroke-width='1.5' stroke-linecap='round' stroke-linejoin='round'/%3E%3C/svg%3E");
		background-repeat: no-repeat;
		background-position: right var(--space-3) center;
		background-size: 0.75rem;
		cursor: pointer;
	}

	main :global(select:focus),
	main :global(textarea:focus),
	main :global(input:focus) {
		outline: none;
		border-color: var(--accent-solid);
		box-shadow: 0 0 0 3px var(--accent-bg);
	}

	main :global(textarea) {
		min-height: 8rem;
		resize: vertical;
	}

	main :global(input[type='checkbox']) {
		accent-color: var(--accent-solid);
	}

	main :global(.form-actions) {
		display: flex;
		justify-content: flex-end;
		gap: var(--space-2);
	}
</style>
