import { error, redirect } from '@sveltejs/kit';
import type { PageLoad } from './$types';
import type { ItemDetail } from '$lib/types';
import { api, statusFrom } from '$lib/api';

/**
 * One of the guild's items by the guild's own number: for an item named without the game's id.
 * One with the game's id has its page there, `/items/{game id}`.
 */
export const load: PageLoad = async ({ params, fetch }) => {
	let detail: ItemDetail;
	try {
		detail = await api.get<ItemDetail>(`/api/items/${params.id}`, { fetch });
	} catch (err) {
		error(statusFrom(err, 503), 'That item could not be loaded.');
	}
	if (detail.item.game_item_id !== null) redirect(308, `/items/${detail.item.game_item_id}`);
	return { detail };
};
