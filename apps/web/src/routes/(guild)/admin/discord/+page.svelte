<script lang="ts">
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { RANK_LABEL } from '$lib/guild';
	import type { Rank } from '$lib/types';
	import { api, errorMessage } from '$lib/api';
	import Button from '$lib/components/Button.svelte';
	import Alert from '$lib/components/Alert.svelte';
	import ConfirmButton from '$lib/components/ConfirmButton.svelte';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	// Linking accounts, pointing a role at another, and giving the leader's or officers' role are
	// only superusers': whoever holds a linked Discord account can sign in as the member.
	const superuser = $derived(data.user.is_superuser);
	let checking = $state(false);

	async function recheck() {
		checking = true;
		try {
			await invalidateAll();
		} finally {
			checking = false;
		}
	}

	const overview = $derived(data.overview);
	const report = $derived(overview?.report ?? null);
	const status = $derived(overview?.status ?? null);

	/** The running instance writes every 15 seconds; a minute without means it has gone. */
	const SEEN_WITHIN_MS = 60_000;

	const botState = $derived.by(() => {
		if (!overview?.set_up) return 'unset';
		if (!status?.running_since) return 'stopped';
		const seen = status.seen_at ? Date.now() - new Date(status.seen_at).getTime() : Infinity;
		return seen < SEEN_WITHIN_MS ? 'running' : 'silent';
	});

	const relative = new Intl.RelativeTimeFormat(undefined, { numeric: 'auto' });
	/** "3 minutes ago", "yesterday". */
	function ago(iso: string): string {
		const seconds = (new Date(iso).getTime() - Date.now()) / 1000;
		const units: [Intl.RelativeTimeFormatUnit, number][] = [
			['day', 86_400],
			['hour', 3_600],
			['minute', 60]
		];
		for (const [unit, size] of units) {
			if (Math.abs(seconds) >= size) return relative.format(Math.round(seconds / size), unit);
		}
		return relative.format(Math.round(seconds), 'second');
	}

	let fixing = $state<string | null>(null);
	let fixError = $state('');
	let fixed = $state<string | null>(null);

	/**
	 * Runs one of the fixes (`roles`, `categories`, `create`, `announcements`, `permissions`,
	 * `administrators`, `colors`, `members/give`, `members/take`, `sync/<id>`, `rename/<key>`).
	 */
	async function fix(action: string) {
		fixing = action;
		fixError = '';
		fixed = null;
		try {
			await api.post(`/api/admin/discord/fix/${action}`);
			await invalidateAll();
			fixed = action;
		} catch (err) {
			fixError = errorMessage(err, 'That did not work. Please try again.');
		} finally {
			fixing = null;
		}
	}

	/** For each of the server's other roles, which of the bot's roles to give its holders. */
	let giveTo = $state<Record<string, string>>({});
	let given = $state<{ from: string; to: string; count: number } | null>(null);

	/** Gives the bot's role `to` (its key) to everyone holding the server's role `from`. */
	async function give(from: { id: string; name: string }, to: string) {
		fixing = `give/${from.id}`;
		fixError = '';
		fixed = null;
		given = null;
		try {
			const result = await api.post<{ given: number }>('/api/admin/discord/fix/give', {
				from: from.id,
				to
			});
			await invalidateAll();
			const name = report?.roles.find((r) => r.key === to)?.name ?? to;
			given = { from: from.name, to: name, count: result.given };
		} catch (err) {
			fixError = errorMessage(err, 'That did not work. Please try again.');
		} finally {
			fixing = null;
		}
	}

	/** The bot's role being pointed at another of the server's roles (its key), and the id typed. */
	let editingRole = $state<string | null>(null);
	let roleId = $state('');
	let roleSaved = $state<string | null>(null);

	/** Makes the server's role `roleId` the bot's role for `key`, renaming nothing. */
	async function saveRole(key: string) {
		fixing = `role/${key}`;
		fixError = '';
		fixed = null;
		roleSaved = null;
		try {
			await api.put(`/api/admin/discord/roles/${encodeURIComponent(key)}`, { id: roleId.trim() });
			await invalidateAll();
			editingRole = null;
			roleSaved = key;
		} catch (err) {
			fixError = errorMessage(err, 'That did not work. Please try again.');
		} finally {
			fixing = null;
		}
	}

	/** The site's accounts with no Discord account linked, which one can be linked to by hand. */
	const linkable = $derived(
		data.accounts.filter(
			(a) =>
				!a.disabled && !a.connections.some((c) => c.provider === 'discord' && !c.disconnected_at)
		)
	);
	/** For each person in the server, the id of the account picked to link them to. */
	let linkTo = $state<Record<string, string>>({});
	let linkDone = $state<{ discord: string; username: string | null } | null>(null);
	/** Shown by the lists the links are made from, which are far down the page. */
	let linkError = $state('');

	/** Links the Discord account to the account picked for it, as if they had linked it themselves. */
	async function link(person: { discord_id: string; discord_name: string }) {
		const account = linkable.find((a) => String(a.id) === linkTo[person.discord_id]);
		if (!account) return;
		fixing = `link/${person.discord_id}`;
		linkError = '';
		linkDone = null;
		try {
			await api.post('/api/admin/discord/links', {
				discord_id: person.discord_id,
				user_id: account.id
			});
			await invalidateAll();
			delete linkTo[person.discord_id];
			linkDone = { discord: person.discord_name, username: account.username };
		} catch (err) {
			linkError = errorMessage(err, 'That did not work. Please try again.');
		} finally {
			fixing = null;
		}
	}

	/** Takes the Discord account off the account it is linked to, free to be linked again. */
	async function unlink(person: { discord_id: string; discord_name: string }) {
		fixing = `link/${person.discord_id}`;
		linkError = '';
		linkDone = null;
		try {
			await api.del(`/api/admin/discord/links/${person.discord_id}`);
			await invalidateAll();
			linkDone = { discord: person.discord_name, username: null };
		} catch (err) {
			linkError = errorMessage(err, 'That did not work. Please try again.');
		} finally {
			fixing = null;
		}
	}

	/** The ranks a placeholder can be: not the public, nor the leader or an officer. */
	const PLACEHOLDER_RANKS: Rank[] = ['raider', 'trial', 'member', 'friend'];
	let placeholderDone = $state('');
	let placeholderError = $state('');
	/** A Discord user id typed to give a placeholder to someone not listed (not in the server). */
	let placeholderId = $state('');
	let placeholderRank = $state<Rank>('member');

	/**
	 * Sets the Discord account's placeholder rank, or removes it (`''`): the rank the bot takes them
	 * to have until their Discord account is linked to a site account, which then takes it.
	 */
	async function setPlaceholder(
		person: { discord_id: string; discord_name: string },
		rank: string
	) {
		fixing = `placeholder/${person.discord_id}`;
		placeholderError = '';
		placeholderDone = '';
		const path = `/api/admin/discord/placeholders/${encodeURIComponent(person.discord_id)}`;
		try {
			if (rank) await api.put(path, { rank });
			else await api.del(path);
			placeholderDone = rank
				? `${person.discord_name} has a placeholder rank: ${RANK_LABEL[rank as Rank]}.`
				: `${person.discord_name} has no placeholder rank now.`;
			return true;
		} catch (err) {
			placeholderError = errorMessage(err, 'That did not work. Please try again.');
			return false;
		} finally {
			// Read again either way, so a picker that failed shows what is stored.
			await invalidateAll();
			fixing = null;
		}
	}

	async function addPlaceholder(event: SubmitEvent) {
		event.preventDefault();
		const id = placeholderId.trim();
		if (
			await setPlaceholder({ discord_id: id, discord_name: `Discord user ${id}` }, placeholderRank)
		)
			placeholderId = '';
	}

	let purged = $state<number | null>(null);

	/** Takes the bot's roles from everyone with neither a linked account nor a placeholder. */
	async function purge() {
		fixing = 'purge';
		fixError = '';
		fixed = null;
		purged = null;
		try {
			purged = (await api.post<{ changed: number }>('/api/admin/discord/fix/purge')).changed;
			await invalidateAll();
		} catch (err) {
			fixError = errorMessage(err, 'That did not work. Please try again.');
		} finally {
			fixing = null;
		}
	}

	/** The bot's roles that are in the server, which can be given. */
	const givable = $derived(
		report?.roles.filter((r) => r.id && (superuser || !r.wants_administrator)) ?? []
	);

	/** The bot's roles, categories, and announcements channels the server lacks. */
	const missing = $derived(
		report
			? [
					...report.roles.filter((r) => !r.id).map((r) => `the ${r.name} role`),
					...report.categories.filter((c) => !c.id).map((c) => c.name),
					...report.announcements.filter((c) => !c.id).map((c) => `#${c.name}`)
				]
			: []
	);

	const announcementsToFix = $derived(
		report?.announcements.filter((channel) => channel.id && (channel.named || channel.category)) ??
			[]
	);
	/** The bot's categories and announcements channels whose permission entries differ. */
	const permissionsToFix = $derived(
		report?.permissions?.filter((channel) => channel.differing.length > 0) ?? []
	);
	/** Linked members in the server lacking their rank's role, and those holding others of the bot's. */
	const membersToGive = $derived(
		report?.members.filter((m) => m.discord_name !== null && !m.has_role) ?? []
	);
	const membersToTake = $derived(report?.members.filter((m) => m.other_roles.length > 0) ?? []);
	/** The bot's roles whose color is not their level's. */
	const colorsToFix = $derived(
		report?.roles.filter((r) => r.id && r.color !== r.expected_color) ?? []
	);
	/** The bot's roles that should have Administrator (Leader, Officer) and lack it. */
	const administratorsToSet = $derived(
		report?.roles.filter((r) => r.id && r.wants_administrator && !r.administrator) ?? []
	);
	const announcementsInPlace = $derived(
		!!report &&
			report.announcements_in_order &&
			report.announcements.every((c) => c.id && !c.named && !c.category)
	);

	/** The groups of everyone in the server, in the order the page lists them. */
	const groups = $derived(
		report
			? [
					{ title: 'Linked to the site', people: report.everyone.linked, bots: false },
					{
						title: "Not linked, with the bot's roles",
						people: report.everyone.unlinked_ours,
						bots: false
					},
					{
						title: 'Not linked, with other roles only',
						people: report.everyone.unlinked_others,
						bots: false
					},
					{ title: 'No roles', people: report.everyone.no_roles, bots: false },
					{ title: 'Bots', people: report.everyone.bots, bots: true }
				]
			: []
	);
</script>

{#snippet linkPicker(person: { discord_id: string; discord_name: string })}
	<div class="give">
		<select
			aria-label={`Account to link ${person.discord_name} to`}
			value={linkTo[person.discord_id] ?? ''}
			disabled={linkable.length === 0}
			onchange={(event) => (linkTo[person.discord_id] = event.currentTarget.value)}
		>
			<option value=""
				>{linkable.length === 0 ? 'No account without one' : 'Pick an account'}</option
			>
			{#each linkable as account (account.id)}
				<option value={String(account.id)}>{account.username}</option>
			{/each}
		</select>
		<Button
			size="small"
			variant="primary"
			disabled={!linkTo[person.discord_id] || fixing !== null}
			onclick={() => link(person)}
		>
			{fixing === `link/${person.discord_id}` ? 'Linking...' : 'Link'}
		</Button>
	</div>
{/snippet}

{#snippet placeholderPicker(
	person: { discord_id: string; discord_name: string },
	current: Rank | null
)}
	<select
		class="placeholder"
		aria-label={`Placeholder rank for ${person.discord_name}`}
		value={current ?? ''}
		disabled={fixing !== null}
		onchange={(event) => setPlaceholder(person, event.currentTarget.value)}
	>
		<option value="">No placeholder</option>
		{#each PLACEHOLDER_RANKS as rank (rank)}
			<option value={rank}>{RANK_LABEL[rank]}</option>
		{/each}
	</select>
{/snippet}

{#snippet placeholderOutcome()}
	{#if placeholderError}<Alert variant="error">{placeholderError}</Alert>{/if}
	{#if placeholderDone}<Alert variant="success">{placeholderDone}</Alert>{/if}
{/snippet}

{#snippet linkOutcome()}
	{#if linkError}<Alert variant="error">{linkError}</Alert>{/if}
	{#if linkDone}
		<Alert variant="success">
			{#if linkDone.username}
				Linked {linkDone.discord} to {linkDone.username}. It shows on their profile, where they can
				unlink it.
			{:else}
				Unlinked {linkDone.discord}.
			{/if}
		</Alert>
	{/if}
{/snippet}

{#snippet createMissing()}
	<ConfirmButton
		disabled={fixing !== null}
		question={`Make ${missing.join(', ')}? One already there under that name is taken over instead.`}
		confirmLabel="Create"
		confirmVariant="primary"
		onconfirm={() => fix('create')}
	>
		{fixing === 'create' ? 'Creating...' : 'Create missing'}
	</ConfirmButton>
{/snippet}

<svelte:head>
	<title>Discord | Blood Legion</title>
</svelte:head>

<div class="page-head">
	<div>
		<p class="kicker"><a href={resolve('/admin')}>Administration</a></p>
		<h1>Discord</h1>
	</div>
	<Button variant="secondary" disabled={checking} onclick={recheck}>
		{checking ? 'Checking...' : 'Check again'}
	</Button>
</div>

<p class="muted intro">
	How the bot and the server stand, read from Discord now. The bot changes nothing in Discord on its
	own, and never takes a role away or removes anything: fix what is listed here in Discord (or with
	a button here), then check again.
</p>

{#if data.failure}
	<Alert variant="error">{data.failure}</Alert>
{:else if overview && status}
	<section>
		<h2>The bot</h2>
		<dl class="facts">
			<div>
				<dt>State</dt>
				<dd>
					{#if botState === 'unset'}
						<span class="tag warn">Not set up</span>
						<a href={resolve('/admin')}>Set its token and server</a>
					{:else if botState === 'running'}
						<span class="tag ok">Running</span>
					{:else if botState === 'silent'}
						<span class="tag warn">Not seen lately</span>
						its server may have stopped
					{:else}
						<span class="tag warn">Stopped</span>
					{/if}
				</dd>
			</div>
			{#if status.bot_user}
				<div>
					<dt>Signed in as</dt>
					<dd>{status.bot_user}</dd>
				</div>
			{/if}
			{#if status.running_since}
				<div>
					<dt>Running since</dt>
					<dd>{ago(status.running_since)}</dd>
				</div>
			{/if}
			{#if status.seen_at}
				<div>
					<dt>Last seen</dt>
					<dd>{ago(status.seen_at)}</dd>
				</div>
			{/if}
			{#if status.checked_at}
				<div>
					<dt>Roles and categories checked</dt>
					<dd>{ago(status.checked_at)}</dd>
				</div>
			{/if}
			{#if status.last_error && status.last_error_at}
				<div class="wide">
					<dt>Last error, {ago(status.last_error_at)}</dt>
					<dd><code>{status.last_error}</code></dd>
				</div>
			{/if}
		</dl>
	</section>

	{#if overview.failure}
		<Alert variant="error">Discord could not be read: {overview.failure}</Alert>
	{/if}

	{#if report}
		<section>
			<h2>{report.server_name}</h2>
			<dl class="facts">
				<div>
					<dt>People</dt>
					<dd>{report.people}</dd>
				</div>
				<div>
					<dt>Bots</dt>
					<dd>{report.bots}</dd>
				</div>
				<div>
					<dt>Linked Discord on the site</dt>
					<dd>{report.linked}, {report.linked_in_server} of them in the server</dd>
				</div>
				<div>
					<dt>Posts kept for the site</dt>
					<dd>
						{overview.posts.stored}{overview.posts.latest
							? `, latest ${ago(overview.posts.latest)}`
							: ''}
					</dd>
				</div>
			</dl>
		</section>

		{#if fixError}<Alert variant="error">{fixError}</Alert>{/if}
		{#if fixed === 'create'}<Alert variant="success">What was missing is made.</Alert>{/if}

		<section>
			<div class="head">
				<h2>The bot's role</h2>
				{#if !report.bot_role}
					<span class="tag warn">None</span>
				{:else}
					{#if report.bot_role.above.length === 0}
						<span class="tag ok">At the top</span>
					{:else}
						<span class="tag warn">Not at the top</span>
					{/if}
					{#if report.bot_role.shown_separately}
						<span class="tag ok">Shown separately</span>
					{:else}
						<span class="tag warn">Not shown separately</span>
					{/if}
					{#if report.bot_role.mentionable}
						<span class="tag warn">Mentionable</span>
					{:else}
						<span class="tag ok">Not mentionable</span>
					{/if}
					{#if report.bot_is_administrator}
						<span class="tag ok">Administrator</span>
					{:else}
						<span class="tag warn">Not administrator</span>
					{/if}
				{/if}
			</div>
			<p class="muted">
				The bot's highest role should be the server's top role, since it can manage only the roles
				below it, shown separately in the member list, so the bot stands apart from everyone else,
				and not mentionable by anyone, since mentioning it only pings the bot. It needs Discord's
				Administrator permission: that is how it sees and manages the closed categories and channels
				(it keeps no permission entry for itself), and gives Administrator to the leader's and
				officers' roles.
			</p>
			{#if report.bot_role && !report.bot_is_administrator}
				<Alert variant="info">
					In Server Settings, Roles, the server's owner turns on Administrator for {report.bot_role
						.name}. No button: Discord lets no one give themselves a permission.
				</Alert>
			{/if}
			{#if report.bot_role}
				<dl class="facts">
					<div>
						<dt>Role</dt>
						<dd>{report.bot_role.name} <code class="id">{report.bot_role.id}</code></dd>
					</div>
					<div>
						<dt>Above it</dt>
						<dd>{report.bot_role.above.length ? report.bot_role.above.join(', ') : 'Nothing'}</dd>
					</div>
				</dl>
			{/if}
			{#if !report.bot_role || report.bot_role.above.length > 0}
				<Alert variant="info">
					There is no button for this: Discord lets no one move their own top role, the bot
					included, nor any role above it. In Server Settings, Roles, the server's owner (or someone
					with a role above the bot's) drags the bot's role to the top.
				</Alert>
			{/if}
			{#if report.bot_role && !report.bot_role.shown_separately}
				<Alert variant="info">
					There is no button for this either: Discord lets no one change their own top role. In
					Server Settings, Roles, the server's owner (or someone with a role above the bot's) opens
					{report.bot_role.name} and turns on "Display role members separately from online members".
				</Alert>
			{/if}
			{#if report.bot_role?.mentionable}
				<Alert variant="info">
					In Server Settings, Roles, the server's owner (or someone with a role above the bot's)
					opens {report.bot_role.name} and turns off "Allow anyone to mention this role". No button, for
					the same reason.
				</Alert>
			{/if}
		</section>

		<section>
			<div class="head">
				<h2>Roles</h2>
				{#if report.roles_in_order}
					<span class="tag ok">In order</span>
				{:else}
					<span class="tag warn">Out of order</span>
				{/if}
			</div>
			<p class="muted">
				The bot's roles, top to bottom, as they should stand in Server Settings, Roles, with Officer
				right under Leader (no other role between them). Holders: everyone in the server with the
				role. Linked: members in the server, linked to the site, whose rank calls for it (how many
				should hold it). The bot makes none on its own: Create missing makes them. Change
				(superusers only) points one at another of the server's roles instead, by its id
				(right-click the role in Server Settings, Roles, and Copy Role ID): it is not renamed, and
				the one it had stays as it is; Rename gives it the bot's name. The leader's and officers'
				roles should have Discord's Administrator permission: Give Administrator adds it, keeping
				whatever else they allow. Each role has its level's color (the game's item qualities, blood
				red for raiders, and a faded red for trials): Fix colors sets them.
			</p>
			{#if fixed === 'roles'}<Alert variant="success">The roles are in order.</Alert>{/if}
			{#if fixed?.startsWith('rename/')}<Alert variant="success">The role is renamed.</Alert>{/if}
			{#if fixed === 'colors'}<Alert variant="success">The roles have their colors.</Alert>{/if}
			{#if fixed === 'administrators'}
				<Alert variant="success">The leader's and officers' roles are administrators.</Alert>
			{/if}
			{#if administratorsToSet.length > 0 && !report.bot_is_administrator}
				<Alert variant="info">
					{administratorsToSet.map((r) => r.name).join(' and ')} should have Administrator, and Discord
					lets the bot give it only if it has it itself. In Server Settings, Roles, the server's owner
					turns on Administrator for {report.bot_role?.name ?? "the bot's role"}.
				</Alert>
			{/if}
			{#if roleSaved}
				{@const saved = report.roles.find((r) => r.key === roleSaved)}
				{#if saved}
					<Alert variant="success">
						The bot now uses {saved.name} as its {saved.expected_name} role. Set permissions and put the
						roles in order to bring it in line.
					</Alert>
				{/if}
			{/if}
			{#if report.roles_out_of_reach.length > 0}
				<Alert variant="info">
					The bot cannot move {report.roles_out_of_reach.join(', ')}: they are not below its own
					role (see the bot's role above).
				</Alert>
			{/if}
			<table>
				<thead>
					<tr>
						<th>Role</th><th>ID</th><th>Color</th><th class="num">Holders</th><th class="num"
							>Linked</th
						>
					</tr>
				</thead>
				<tbody>
					{#each report.roles as role (role.key)}
						<tr>
							<td>
								{role.name}
								{#if role.id && role.name !== role.expected_name}
									<span class="tag warn">Not named {role.expected_name}</span>
									<ConfirmButton
										size="small"
										disabled={fixing !== null}
										question={`Rename ${role.name} to ${role.expected_name}?`}
										confirmLabel="Rename"
										confirmVariant="primary"
										onconfirm={() => fix(`rename/${encodeURIComponent(role.key)}`)}
									>
										{fixing === `rename/${encodeURIComponent(role.key)}` ? 'Renaming...' : 'Rename'}
									</ConfirmButton>
								{/if}
								{#if role.id && role.wants_administrator}
									{#if role.administrator}
										<span class="tag ok">Administrator</span>
									{:else}
										<span class="tag warn">Not administrator</span>
									{/if}
								{/if}
							</td>
							<td>
								{#if editingRole === role.key}
									<form
										class="role-id"
										onsubmit={(event) => {
											event.preventDefault();
											saveRole(role.key);
										}}
									>
										<input
											aria-label={`Discord role id to use as ${role.expected_name}`}
											inputmode="numeric"
											autocomplete="off"
											bind:value={roleId}
										/>
										<Button size="small" type="submit" disabled={fixing !== null || !roleId.trim()}>
											Save
										</Button>
										<Button
											size="small"
											variant="secondary"
											type="button"
											onclick={() => (editingRole = null)}>Cancel</Button
										>
									</form>
								{:else}
									{#if role.id}<code class="id">{role.id}</code>{:else}<span class="tag warn"
											>Missing</span
										>{/if}
									{#if superuser}
										<Button
											size="small"
											variant="secondary"
											disabled={fixing !== null}
											onclick={() => {
												editingRole = role.key;
												roleId = role.id ?? '';
												roleSaved = null;
											}}>Change</Button
										>
									{/if}
								{/if}
							</td>
							<td>
								{#if role.id}
									<span class="color">
										<span
											class="swatch"
											class:none={!role.color}
											style:background={role.color ?? 'transparent'}
										></span>
										<code>{role.color ?? 'Default'}</code>
									</span>
									{#if role.color !== role.expected_color}
										<span class="tag warn">
											Should be
											<span class="swatch" style:background={role.expected_color}></span>
											{role.expected_color}
										</span>
									{/if}
								{:else}–{/if}
							</td>
							<td class="num">{role.id ? role.holders : '–'}</td>
							<td class="num">{role.linked}</td>
						</tr>
					{/each}
				</tbody>
			</table>
			{#if report.roles.some((r) => !r.id) || !report.roles_in_order || administratorsToSet.length > 0 || colorsToFix.length > 0}
				<div class="actions">
					{#if colorsToFix.length > 0}
						<ConfirmButton
							disabled={fixing !== null}
							question={`Give ${colorsToFix.map((r) => r.name).join(', ')} their colors?`}
							confirmLabel="Fix"
							confirmVariant="primary"
							onconfirm={() => fix('colors')}
						>
							{fixing === 'colors' ? 'Fixing...' : 'Fix colors'}
						</ConfirmButton>
					{/if}
					{#if report.roles.some((r) => !r.id)}{@render createMissing()}{/if}
					{#if administratorsToSet.length > 0}
						<ConfirmButton
							disabled={fixing !== null || !report.bot_is_administrator}
							question={`Give ${administratorsToSet.map((r) => r.name).join(' and ')} Administrator? It keeps what else they allow.`}
							confirmLabel="Give"
							confirmVariant="primary"
							onconfirm={() => fix('administrators')}
						>
							{fixing === 'administrators' ? 'Giving...' : 'Give Administrator'}
						</ConfirmButton>
					{/if}
					{#if !report.roles_in_order}
						<ConfirmButton
							disabled={fixing !== null}
							question="Put the bot's roles in order, Leader at the top and Friend at the bottom, with Officer right under Leader? The server's other roles stay where they are, except any between Leader and Officer, which move to just below Officer."
							confirmLabel="Fix"
							confirmVariant="primary"
							onconfirm={() => fix('roles')}
						>
							{fixing === 'roles' ? 'Fixing...' : 'Fix order'}
						</ConfirmButton>
					{/if}
				</div>
			{/if}
		</section>

		<section>
			<h2>Other roles</h2>
			<p class="muted">
				The server's roles that are not the bot's (nor ones an integration keeps, like the booster
				role). To move people off one, give everyone holding it one of the bot's roles here, then
				remove the old role by hand in Server Settings, Roles. Giving takes no role from anyone.
			</p>
			{#if given}
				<Alert variant="success">
					Gave {given.to} to {given.count}
					{given.count === 1 ? 'person' : 'people'} holding {given.from}.
				</Alert>
			{/if}
			{#if report.other_roles.length === 0}
				<p class="muted">None.</p>
			{:else}
				<table>
					<thead>
						<tr><th>Role</th><th>ID</th><th class="num">Holders</th><th>Give them</th></tr>
					</thead>
					<tbody>
						{#each report.other_roles as role (role.id)}
							{@const to = giveTo[role.id] ?? ''}
							{@const toName = givable.find((r) => r.key === to)?.name}
							<tr>
								<td>{role.name}</td>
								<td><code class="id">{role.id}</code></td>
								<td class="num">{role.holders}</td>
								<td class="give">
									<select
										aria-label={`Role to give everyone holding ${role.name}`}
										value={to}
										disabled={role.holders === 0 || givable.length === 0}
										onchange={(event) => (giveTo[role.id] = event.currentTarget.value)}
									>
										<option value="">Pick a role</option>
										{#each givable as ours (ours.key)}
											<option value={ours.key}>{ours.name}</option>
										{/each}
									</select>
									<ConfirmButton
										size="small"
										disabled={!to || fixing !== null}
										question={`Give ${toName} to everyone holding ${role.name}?`}
										confirmLabel="Give"
										confirmVariant="primary"
										onconfirm={() => give(role, to)}
									>
										{fixing === `give/${role.id}` ? 'Giving...' : 'Give'}
									</ConfirmButton>
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			{/if}
		</section>

		<section>
			<div class="head">
				<h2>Categories</h2>
				{#if report.categories_in_order}
					<span class="tag ok">In order</span>
				{:else}
					<span class="tag warn">Out of order</span>
				{/if}
			</div>
			<p class="muted">
				The bot's categories, top to bottom, as they should stand in the server. The bot makes none
				on its own: Create missing makes them, with the bot's permissions.
			</p>
			{#if fixed === 'categories'}<Alert variant="success">The categories are in order.</Alert>{/if}
			<table>
				<thead>
					<tr><th>Category</th><th>ID</th><th class="num">Channels</th></tr>
				</thead>
				<tbody>
					{#each report.categories as category (category.name)}
						<tr>
							<td>{category.name}</td>
							<td>
								{#if category.id}<code class="id">{category.id}</code>{:else}<span class="tag warn"
										>Missing</span
									>{/if}
							</td>
							<td class="num">{category.id ? category.channels : '–'}</td>
						</tr>
					{/each}
				</tbody>
			</table>
			{#if report.categories.some((c) => !c.id) || !report.categories_in_order}
				<div class="actions">
					{#if report.categories.some((c) => !c.id)}{@render createMissing()}{/if}
					{#if !report.categories_in_order}
						<ConfirmButton
							disabled={fixing !== null}
							question="Put the Officers, Trials, Raiders, Members, Friends, and Public categories in order? The server's other categories stay where they are."
							confirmLabel="Fix"
							confirmVariant="primary"
							onconfirm={() => fix('categories')}
						>
							{fixing === 'categories' ? 'Fixing...' : 'Fix order'}
						</ConfirmButton>
					{/if}
				</div>
			{/if}
		</section>

		<section>
			<div class="head">
				<h2>Announcements</h2>
				{#if announcementsInPlace}
					<span class="tag ok">In place</span>
				{:else}
					<span class="tag warn">Out of place</span>
				{/if}
			</div>
			<p class="muted">
				At the top of the channel list, in no category, in this order, where only the leader and
				officers post. #public-announcements shows on the site's front page. Under them
				#raid-helper, which raiders and trials (and up) read and only the Raid-Helper bot posts in:
				its sign-ups. The bot makes none on its own: Create missing makes them.
			</p>
			{#if !report.raid_helper_in_server}
				<Alert variant="info">
					The Raid-Helper bot (username Raid-Helper) is not in the server: once it is invited, Set
					permissions lets it post in #raid-helper.
				</Alert>
			{/if}
			{#if fixed === 'announcements'}
				<Alert variant="success">The announcements channels are in place.</Alert>
			{/if}
			{#if !report.announcements_in_order}
				<Alert variant="info">The ones at the top of the list are out of order.</Alert>
			{/if}
			<table>
				<thead>
					<tr><th>Channel</th><th>ID</th><th></th></tr>
				</thead>
				<tbody>
					{#each report.announcements as channel (channel.name)}
						<tr>
							<td>#{channel.name}</td>
							<td>
								{#if channel.id}<code class="id">{channel.id}</code>{:else}<span class="tag warn"
										>Missing</span
									>{/if}
							</td>
							<td>
								<!-- The flex layout on a wrapper: on the cell itself it would leave the table. -->
								<div class="needs">
									{#if channel.named}<span class="tag warn">Named #{channel.named}</span>{/if}
									{#if channel.category}<span class="tag warn">In {channel.category}</span>{/if}
								</div>
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
			{#if report.announcements.some((c) => !c.id) || announcementsToFix.length > 0 || !report.announcements_in_order}
				<div class="actions">
					{#if report.announcements.some((c) => !c.id)}{@render createMissing()}{/if}
					{#if announcementsToFix.length > 0 || !report.announcements_in_order}
						<ConfirmButton
							disabled={fixing !== null}
							question="Move the announcements channels to the top of the list, out of any category, under their own names, in this order? Only they move."
							confirmLabel="Fix"
							confirmVariant="primary"
							onconfirm={() => fix('announcements')}
						>
							{fixing === 'announcements' ? 'Fixing...' : 'Fix'}
						</ConfirmButton>
					{/if}
				</div>
			{/if}
		</section>

		<section>
			<div class="head">
				<h2>Permissions</h2>
				{#if !report.permissions}
					<span class="tag warn">Roles missing</span>
				{:else if permissionsToFix.length === 0}
					<span class="tag ok">All set</span>
				{:else}
					<span class="tag warn">{permissionsToFix.length} to set</span>
				{/if}
			</div>
			<p class="muted">
				The bot's own permission entries on its categories and announcements channels: who may see
				each, and who may post announcements. #raid-helper denies posting to everyone, with one
				entry letting the Raid-Helper bot post (and edit its sign-ups). #wowhead-news, found by its
				name, is read by everyone and posted in by nobody: Wowhead's news still arrives, since a
				follow posts through a webhook, which permissions don't stop. Entries added by hand are left
				alone, and these are set only with the button. None is for the bot itself: one it once kept
				there is removed (its role's Administrator permission lets it see the channels).
			</p>
			{#if fixed === 'permissions'}
				<Alert variant="success">The bot's permissions are set.</Alert>
			{/if}
			{#if !report.permissions}
				<Alert variant="info">
					They name the bot's roles, so they are checked once the server has all of them.
				</Alert>
			{:else}
				<ul class="list">
					{#each report.permissions as channel (channel.id)}
						<li>
							<div class="who">
								<span class="name">{channel.category ? channel.name : `#${channel.name}`}</span>
								<span class="muted small">
									{channel.category ? 'Category' : 'Channel'} · <code class="id">{channel.id}</code>
								</span>
							</div>
							<div class="needs">
								{#if channel.differing.length === 0}
									<span class="tag ok">Set</span>
								{:else}
									{#each channel.differing as who (who)}
										<span class="tag warn">{who}</span>
									{/each}
								{/if}
							</div>
						</li>
					{/each}
				</ul>
				{#if permissionsToFix.length > 0}
					<div class="actions">
						<ConfirmButton
							disabled={fixing !== null}
							question="Set the bot's entries where they differ? Only its own entries change; those added by hand stay."
							confirmLabel="Set"
							confirmVariant="primary"
							onconfirm={() => fix('permissions')}
						>
							{fixing === 'permissions' ? 'Setting...' : 'Set permissions'}
						</ConfirmButton>
					</div>
				{/if}
			{/if}
		</section>

		<section>
			<div class="head">
				<h2>Synced channels</h2>
				{#if report.unsynced.length === 0}
					<span class="tag ok">All synced</span>
				{:else}
					<span class="tag warn">{report.unsynced.length} not synced</span>
				{/if}
			</div>
			<p class="muted">
				Channels in the bot's categories follow the category's permissions while synced with it.
				These have permissions of their own, so they no longer follow who may see the category. Each
				line says how a permission stands here and in the category; "not set" falls back to the
				server's defaults. Sync makes the channel's permissions exactly the category's.
			</p>
			{#if fixed?.startsWith('sync/')}
				<Alert variant="success">Synced with its category.</Alert>
			{/if}
			{#if report.unsynced.length > 0}
				<ul class="list">
					{#each report.unsynced as channel (channel.id)}
						<li>
							<div class="who">
								<span class="name">#{channel.name}</span>
								<span class="muted small">
									in {channel.category} · <code class="id">{channel.id}</code>
								</span>
								{#if channel.differences.length > 0}
									<ul class="differences">
										{#each channel.differences as difference (difference)}
											<li>{difference}</li>
										{/each}
									</ul>
								{/if}
							</div>
							<ConfirmButton
								size="small"
								disabled={fixing !== null}
								question={`Sync #${channel.name} with ${channel.category}? Its own permissions are replaced with the category's.`}
								confirmLabel="Sync"
								confirmVariant="primary"
								onconfirm={() => fix(`sync/${channel.id}`)}
							>
								{fixing === `sync/${channel.id}` ? 'Syncing...' : 'Sync'}
							</ConfirmButton>
						</li>
					{/each}
				</ul>
			{/if}
		</section>

		<section>
			<div class="head">
				<h2>Members and placeholders</h2>
				{#if report.members.length === 0}
					<span class="tag ok">All have their role</span>
				{:else}
					<span class="tag warn">{report.members.length} out of line</span>
				{/if}
			</div>
			<p class="muted">
				Members who linked Discord on the site, and people with a placeholder rank, who are not in
				the server, lack their rank's role, or hold another of the bot's roles besides. Give missing
				roles gives each their rank's role; Remove other roles takes the bot's other roles from them
				(a demoted officer's Officer, say). Only they, and only the bot's roles: nobody else's roles
				change. Someone not in the server has to join it first.
			</p>
			{#if fixed === 'members/give'}
				<Alert variant="success">Members and placeholders have their ranks' roles.</Alert>
			{/if}
			{#if fixed === 'members/take'}
				<Alert variant="success">Members and placeholders hold only their ranks' roles.</Alert>
			{/if}
			{#if report.members.length > 0}
				<ul class="list">
					{#each report.members as member (member.discord_id)}
						<li>
							<div class="who">
								<span class="name">{member.username}</span>
								{#if member.placeholder}<span class="tag">Placeholder</span>{/if}
								<span class="muted small">
									{RANK_LABEL[member.rank]} · {member.discord_name ?? 'not in the server'}
								</span>
							</div>
							<div class="needs">
								{#if member.discord_name === null}
									<span class="tag">Not in the server</span>
								{:else if !member.has_role}
									<span class="tag warn">Give {member.role}</span>
								{/if}
								{#each member.other_roles as role (role)}
									<span class="tag extra">Also has {role}</span>
								{/each}
							</div>
						</li>
					{/each}
				</ul>
				{#if membersToGive.length > 0 || membersToTake.length > 0}
					<div class="actions">
						{#if membersToGive.length > 0}
							<ConfirmButton
								disabled={fixing !== null}
								question={`Give ${membersToGive.length === 1 ? membersToGive[0].username : `${membersToGive.length} people`} their rank's role?`}
								confirmLabel="Give"
								confirmVariant="primary"
								onconfirm={() => fix('members/give')}
							>
								{fixing === 'members/give' ? 'Giving...' : 'Give missing roles'}
							</ConfirmButton>
						{/if}
						{#if membersToTake.length > 0}
							<ConfirmButton
								disabled={fixing !== null}
								question={`Take the bot's roles their ranks do not call for from ${membersToTake.map((m) => m.username).join(', ')}? Only the bot's roles; their other roles stay.`}
								confirmLabel="Remove"
								confirmVariant="danger"
								onconfirm={() => fix('members/take')}
							>
								{fixing === 'members/take' ? 'Removing...' : 'Remove other roles'}
							</ConfirmButton>
						{/if}
					</div>
				{/if}
			{/if}
		</section>

		<section>
			<div class="head">
				<h2>Placeholder ranks</h2>
				<span class="tag">{report.placeholders.length}</span>
			</div>
			<p class="muted">
				A rank held for a Discord account until it is linked to a site account: the bot takes it for
				their rank, so they are given its role and keep it through a purge. When the account is
				linked, by its member or here, the site account takes the rank if it is higher than its own
				(a new account's is not) and the placeholder goes. Set one for anyone not linked in the
				lists below, or by Discord user id for someone not in the server. Leaders and officers need
				an account.
			</p>
			<p class="muted">
				Change a placeholder's rank with its picker. To move one to a site account, a superuser
				picks the account and links it: the account takes the rank and the placeholder goes.
			</p>
			{@render placeholderOutcome()}
			{@render linkOutcome()}
			{#if report.placeholders.length > 0}
				<ul class="list">
					{#each report.placeholders as person (person.discord_id)}
						<li>
							<div class="who">
								<span class="name">{person.discord_name}</span>
								<span class="muted small"><code class="id">{person.discord_id}</code></span>
							</div>
							<div class="needs">
								{#if !person.in_server}<span class="tag">Not in the server</span>{/if}
							</div>
							{@render placeholderPicker(person, person.rank)}
							{#if superuser}{@render linkPicker(person)}{/if}
						</li>
					{/each}
				</ul>
			{/if}
			<form class="give add" onsubmit={addPlaceholder}>
				<input
					aria-label="Discord user id"
					placeholder="Discord user id"
					inputmode="numeric"
					autocomplete="off"
					bind:value={placeholderId}
				/>
				<select aria-label="Placeholder rank" bind:value={placeholderRank}>
					{#each PLACEHOLDER_RANKS as rank (rank)}
						<option value={rank}>{RANK_LABEL[rank]}</option>
					{/each}
				</select>
				<Button size="small" type="submit" disabled={fixing !== null || !placeholderId.trim()}>
					Add
				</Button>
			</form>
		</section>

		<section>
			<div class="head">
				<h2>Roles without an account or placeholder</h2>
				{#if report.unlinked.length === 0}
					<span class="tag ok">None</span>
				{:else}
					<span class="tag warn">{report.unlinked.length}</span>
				{/if}
			</div>
			<p class="muted">
				People in the server holding one of the bot's roles who have neither linked Discord on the
				site nor a placeholder rank: the unaccounted. Give them a placeholder rank, or have a
				superuser link one to their account here, as if they had linked it themselves. The purge
				takes the bot's roles from everyone still listed, all but Leader and Officer, which run the
				server and are taken by hand; their other roles stay, and nobody is removed from the server.
			</p>
			{@render linkOutcome()}
			{#if purged !== null}
				<Alert variant="success">
					The purge took {purged}
					{purged === 1 ? 'role' : 'roles'}.
				</Alert>
			{/if}
			{#if report.purge > 0}
				<div class="actions">
					<ConfirmButton
						disabled={fixing !== null}
						question={`Take ${report.purge} ${report.purge === 1 ? 'role' : 'roles'} from the ${report.unlinked.length} people listed here? Everyone with no linked account and no placeholder loses the bot's roles (Leader and Officer aside). Giving them back is by hand.`}
						confirmLabel="Purge"
						confirmVariant="danger"
						onconfirm={purge}
					>
						{fixing === 'purge' ? 'Purging...' : `Purge ${report.purge} roles`}
					</ConfirmButton>
				</div>
			{/if}
			{#if report.unlinked.length > 0}
				<ul class="list">
					{#each report.unlinked as person (person.discord_id)}
						<li>
							<div class="who"><span class="name">{person.discord_name}</span></div>
							<div class="needs">
								{#each person.roles as role (role)}
									<span class="tag extra">{role}</span>
								{/each}
							</div>
							{@render placeholderPicker(person, null)}
							{#if superuser}{@render linkPicker(person)}{/if}
						</li>
					{/each}
				</ul>
			{/if}
		</section>

		<section>
			<h2>Everyone in the server</h2>
			<p class="muted">
				Everyone in the server, by how they stand with the site, with their roles top first. Anyone
				not linked can be linked to their account here, and a link taken off again, by a superuser.
			</p>
			{#each groups as group (group.title)}
				<details class="group">
					<summary>
						{group.title} <span class="muted">({group.people.length})</span>
					</summary>
					{#if group.people.length === 0}
						<p class="muted small">Nobody.</p>
					{:else}
						<ul class="list">
							{#each group.people as person (person.discord_id)}
								<li>
									<div class="who">
										<span class="name">{person.discord_name}</span>
										<span class="muted small">
											{#if person.username}{person.username} on the site ·
											{/if}<code class="id">{person.discord_id}</code>
										</span>
									</div>
									<div class="needs">
										{#each person.roles as role (role)}
											<span class="tag extra">{role}</span>
										{/each}
									</div>
									{#if person.username && superuser}
										<ConfirmButton
											size="small"
											disabled={fixing !== null}
											question={`Unlink ${person.discord_name} from ${person.username}? The bot stops treating them as that member.`}
											confirmLabel="Unlink"
											onconfirm={() => unlink(person)}
										>
											Unlink
										</ConfirmButton>
									{:else if !person.username && !group.bots}
										{@render placeholderPicker(person, person.placeholder)}
										{#if superuser}{@render linkPicker(person)}{/if}
									{/if}
								</li>
							{/each}
						</ul>
					{/if}
				</details>
			{/each}
		</section>
	{/if}
{/if}

<style>
	.intro,
	section {
		max-width: 44rem;
	}

	.kicker a {
		color: inherit;
	}

	.head {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: var(--space-2) var(--space-3);
	}

	.actions {
		display: flex;
		justify-content: flex-end;
		margin-top: var(--space-3);
	}

	.facts {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(12rem, 1fr));
		gap: var(--space-3) var(--space-4);
		margin: 0;
	}

	.facts .wide {
		grid-column: 1 / -1;
	}

	.facts dt {
		color: var(--grey-text);
		font-size: var(--text-sm);
	}

	.facts dd {
		margin: 0;
	}

	code {
		font-family: var(--font-mono);
		font-size: var(--text-sm);
		overflow-wrap: anywhere;
	}

	table {
		width: 100%;
		border-collapse: collapse;
	}

	th,
	td {
		padding: var(--space-1) var(--space-2);
		text-align: left;
		border-bottom: 1px solid var(--grey-surface);
	}

	th {
		color: var(--grey-text);
		font-size: var(--text-sm);
		font-weight: 500;
	}

	.num {
		text-align: right;
		font-variant-numeric: tabular-nums;
	}

	.differences {
		margin: var(--space-1) 0 0;
		padding-left: var(--space-4);
		color: var(--grey-text);
		font-size: var(--text-sm);
		list-style: disc;
	}

	.color {
		display: inline-flex;
		align-items: center;
		gap: var(--space-1);
	}

	.swatch {
		display: inline-block;
		width: 0.9em;
		height: 0.9em;
		border-radius: 50%;
		vertical-align: -0.1em;
		border: 1px solid var(--grey-soft);
	}

	.swatch.none {
		border-style: dashed;
	}

	.role-id {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-2);
		align-items: center;
	}

	.role-id input {
		width: 22ch;
		font-family: var(--font-mono);
	}

	/* Discord ids: long, and for copying into Discord's search or the API. */
	.id {
		color: var(--grey-text);
		user-select: all;
	}

	.list {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		margin: 0;
		padding: 0;
		list-style: none;
	}

	/* Direct children only: a list nested in an item (a channel's differences) is plain text. */
	.list > li {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-2) var(--space-3);
		padding: var(--space-3) var(--space-4);
		background-color: var(--grey-bg);
		border: 1px solid var(--grey-surface);
		border-radius: var(--radius-lg);
	}

	.who {
		display: flex;
		flex: 1;
		flex-direction: column;
	}

	.name {
		font-weight: 600;
	}

	.small {
		font-size: var(--text-sm);
	}

	.group {
		margin-top: var(--space-3);
	}

	.group summary {
		cursor: pointer;
		font-weight: 600;
	}

	/* Sized to its options: the site's selects fill their container otherwise. */
	.placeholder {
		width: auto;
	}

	.add {
		margin-top: var(--space-3);
	}

	.add input {
		width: 14rem;
	}

	.add select {
		width: auto;
	}

	.give {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-2);
	}

	.needs {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-1);
	}

	.tag {
		padding: 0 var(--space-2);
		color: var(--grey-text);
		font-size: var(--text-sm);
		white-space: nowrap;
		background-color: var(--grey-surface);
		border-radius: var(--radius-md);
	}

	.tag.ok {
		color: var(--green-text);
		background-color: var(--green-bg);
	}

	.tag.warn {
		color: var(--red-text);
		background-color: var(--red-bg);
	}

	.tag.extra {
		color: var(--accent-text);
		background-color: var(--accent-bg);
	}
</style>
