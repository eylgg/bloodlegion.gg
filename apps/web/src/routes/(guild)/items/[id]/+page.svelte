<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, errorMessage } from '$lib/api';
	import { QUALITY_COLOR, QUALITY_LABEL } from '$lib/guild';
	import Button from '$lib/components/Button.svelte';
	import Alert from '$lib/components/Alert.svelte';
	import ConfirmButton from '$lib/components/ConfirmButton.svelte';
	import LootTable from '$lib/components/guild/LootTable.svelte';
	import ItemTooltip from '$lib/components/guild/ItemTooltip.svelte';
	import ItemForm from '../ItemForm.svelte';
	import type { Item, Quality } from '$lib/types';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	const gameItem = $derived(data.gameItem);
	// The guild's item, once won; edited in place, and reset when the page moves to another item.
	let item = $derived<Item | null>(data.detail?.item ?? null);
	let editing = $state(false);
	let error = $state('');

	const name = $derived(item?.name ?? gameItem?.name ?? `Item ${data.id}`);
	const quality = $derived((item?.quality ?? gameItem?.quality ?? 'epic') as Quality);
	const facts = $derived(
		[
			QUALITY_LABEL[quality],
			gameItem && [gameItem.item_subclass, gameItem.slot].filter(Boolean).join(' '),
			gameItem && `Item level ${gameItem.item_level}`,
			`Item ${data.id}`
		]
			.filter(Boolean)
			.join(' · ')
	);

	async function remove() {
		if (!item) return;
		error = '';
		try {
			await api.del(`/api/items/${item.id}`);
			await goto(resolve('/items'));
		} catch (err) {
			error = errorMessage(err, 'Removing failed. Please try again.');
		}
	}
</script>

<svelte:head>
	<title>{name} | Blood Legion</title>
</svelte:head>

<div class="page-head">
	<div>
		<p class="kicker">{facts}</p>
		<h1 style:color={QUALITY_COLOR[quality] ?? '#fff'}>{name}</h1>
		<p class="muted">
			{#if item}
				Won {item.drops} {item.drops === 1 ? 'time' : 'times'}
			{:else}
				Not won by the guild yet.
			{/if}
		</p>
	</div>
	{#if item && data.officer && !editing}
		<div class="actions">
			<Button variant="secondary" size="small" onclick={() => (editing = true)}>Edit</Button>
			{#if item.drops === 0}
				<ConfirmButton
					variant="danger"
					size="small"
					question="Remove {item.name}?"
					confirmLabel="Remove"
					onconfirm={remove}>Remove</ConfirmButton
				>
			{/if}
		</div>
	{/if}
</div>

{#if error}<Alert variant="error">{error}</Alert>{/if}

{#if gameItem?.preview}
	<section>
		<ItemTooltip
			preview={gameItem.preview}
			{name}
			quality={gameItem.quality}
			icon={gameItem.icon}
		/>
	</section>
{/if}

{#if item && editing}
	<ItemForm
		{item}
		onsaved={async (saved) => {
			editing = false;
			// A new game id is a new address.
			if (saved.game_item_id !== null && saved.game_item_id !== data.id) {
				await goto(resolve('/(guild)/items/[id]', { id: String(saved.game_item_id) }));
			} else if (saved.game_item_id === null) {
				await goto(resolve('/(guild)/items/guild/[id]', { id: String(saved.id) }));
			} else {
				item = saved;
			}
		}}
		oncancel={() => (editing = false)}
	/>
{/if}

{#if data.detail}
	<section>
		<h2>Won by</h2>
		<LootTable loot={data.detail.loot} empty="Nobody yet." />
	</section>
{/if}

<style>
	.actions {
		display: flex;
		gap: var(--space-2);
	}
</style>
