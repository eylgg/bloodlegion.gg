<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { api, errorMessage } from '$lib/api';
	import {
		ARMORY_MIN_LEVEL,
		armoryUrl,
		characterPath,
		formatDateTime,
		rulesetLabel
	} from '$lib/guild';
	import { classIcon } from '$lib/wow/icons';
	import Button from '$lib/components/Button.svelte';
	import Alert from '$lib/components/Alert.svelte';
	import ConfirmButton from '$lib/components/ConfirmButton.svelte';
	import CharacterForm from '$lib/components/guild/CharacterForm.svelte';
	import LootTable from '$lib/components/guild/LootTable.svelte';
	import CharacterSpecs from '$lib/components/guild/CharacterSpecs.svelte';
	import PlayerAvailability from '$lib/components/guild/PlayerAvailability.svelte';
	import type { GuildCharacter, Note } from '$lib/types';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	// Edited in place after a save, and reset when the page moves to another character (the
	// component is reused): a writable derived does both.
	let character = $derived<GuildCharacter>(data.detail.character);
	let note = $derived<Note | null>(data.detail.note);
	let editing = $state(false);
	let writing = $state(false);
	let draft = $state('');
	let saving = $state(false);
	let error = $state('');

	const wowClass = $derived(data.classes.find((c) => c.slug === character.class));
	const race = $derived(data.races.find((r) => r.slug === character.race));
	// Officers pick the owner; a player editing their own character does not.
	const isPlayer = $derived(character.user_id === data.user.id);

	async function remove() {
		error = '';
		try {
			await api.del(`/api/characters/${character.id}`);
			await goto(resolve('/roster'));
		} catch (err) {
			error = errorMessage(err, 'Removing failed. Please try again.');
		}
	}

	async function saveNote(event: SubmitEvent) {
		event.preventDefault();
		saving = true;
		error = '';
		try {
			note = await api.put<Note | null>(`/api/characters/${character.id}/note`, { body: draft });
			writing = false;
		} catch (err) {
			error = errorMessage(err, 'Saving the note failed. Please try again.');
		} finally {
			saving = false;
		}
	}
</script>

<svelte:head>
	<title>{character.first_name} {character.last_name} | Blood Legion</title>
</svelte:head>

<div class="hero" style:--class-color={wowClass?.color ?? 'var(--foreground)'}>
	<img src={classIcon(character.class)} alt="" width="72" height="72" />
	<div>
		<p class="kicker">
			Level {character.level}
			{race ? `${race.name} ` : ''}{wowClass?.name ?? character.class} · {rulesetLabel(
				character.ruleset
			)}{character.is_main ? ' · Main' : character.user_id ? ' · Alt' : ''}
		</p>
		<h1>{character.first_name} {character.last_name}</h1>
		<p class="muted">
			<CharacterSpecs cls={character.class} specs={character.specs} />
			{character.username ? `Played by ${character.username} · ` : ''}{data.detail.raids_attended}
			{data.detail.raids_attended === 1 ? 'raid' : 'raids'} · {data.detail.loot.length}
			{data.detail.loot.length === 1 ? 'item' : 'items'}
			<!-- The armory has no page for a character below its lowest level. -->
			{#if character.level >= ARMORY_MIN_LEVEL}
				·
				<!-- eslint-disable svelte/no-navigation-without-resolve -- Blizzard's site -->
				<a
					href={armoryUrl(character.first_name, character.last_name)}
					target="_blank"
					rel="noreferrer">Armory</a
				>
				<!-- eslint-enable svelte/no-navigation-without-resolve -->
			{/if}
		</p>
	</div>
	{#if data.detail.can_edit && !editing}
		<div class="actions">
			<Button variant="secondary" size="small" onclick={() => (editing = true)}>Edit</Button>
			{#if data.officer}
				<ConfirmButton
					variant="danger"
					size="small"
					question="Remove {character.first_name} {character.last_name}?"
					confirmLabel="Remove"
					onconfirm={remove}>Remove</ConfirmButton
				>
			{/if}
		</div>
	{/if}
</div>

{#if error}<Alert variant="error">{error}</Alert>{/if}

{#if editing}
	<CharacterForm
		{character}
		owners={data.officer && !isPlayer ? data.owners : null}
		onsaved={(saved) => {
			character = saved;
			editing = false;
			// A new name is a new address.
			const path = characterPath(saved.first_name, saved.last_name);
			if (path !== page.url.pathname) goto(path, { replaceState: true, noScroll: true });
		}}
		oncancel={() => (editing = false)}
	/>
{/if}

<section>
	<h2>Loot</h2>
	<LootTable loot={data.detail.loot} winner={false} empty="Nothing won yet." />
</section>

{#if data.availability && character.username}
	<section>
		<h2>Availability</h2>
		<p class="muted">
			When {character.username} can raid, on the guild's clock: only officers see this.
		</p>
		<PlayerAvailability schedule={data.availability} today={data.today} name={character.username} />
	</section>
{/if}

{#if data.detail.can_write_note || note}
	<section>
		<h2>Notes</h2>
		<p class="muted">
			{data.detail.can_write_note
				? 'What you are saving for, when you can raid: only you and the officers see this.'
				: 'Only the player and the officers see this.'}
		</p>
		{#if writing}
			<form class="panel" onsubmit={saveNote}>
				<textarea bind:value={draft} maxlength="10000" aria-label="Notes"></textarea>
				<div class="form-actions">
					<Button type="button" variant="secondary" onclick={() => (writing = false)}>Cancel</Button
					>
					<Button type="submit" variant="primary" disabled={saving}>
						{saving ? 'Saving...' : 'Save'}
					</Button>
				</div>
			</form>
		{:else}
			{#if note}
				<div class="panel note">
					<p>{note.body}</p>
					<span class="muted small">Updated {formatDateTime(note.updated_at)}</span>
				</div>
			{/if}
			{#if data.detail.can_write_note}
				<div>
					<Button
						variant="secondary"
						onclick={() => {
							draft = note?.body ?? '';
							writing = true;
						}}
					>
						{note ? 'Edit notes' : 'Write notes'}
					</Button>
				</div>
			{/if}
		{/if}
	</section>
{/if}

<style>
	.hero {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-4);
	}

	.hero > div:not(.actions) {
		flex: 1;
	}

	.hero img {
		display: block;
		border-radius: var(--radius-lg);
		box-shadow: 0 0 0 1px color-mix(in oklch, var(--class-color) 60%, black);
	}

	.hero h1 {
		color: var(--class-color);
	}

	.actions {
		display: flex;
		gap: var(--space-2);
	}

	.note p {
		white-space: pre-wrap;
	}

	.small {
		font-size: var(--text-sm);
	}
</style>
