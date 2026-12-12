import { error } from '@sveltejs/kit';
import type { PageLoad } from './$types';
import type { GameItem, ItemDetail } from '$lib/types';
import { ApiError, api, statusFrom } from '$lib/api';

/**
 * An item by the game's own item id, as the game and Wowhead number it: the item database's entry
 * (its tooltip) and, once the guild has won it, who won it. Either can be missing, not both.
 */
export const load: PageLoad = async ({ params, fetch }) => {
	// A 404 is "not there"; anything else is a failure.
	const orNull = <T>(request: Promise<T>) =>
		request.catch((err) => {
			if (err instanceof ApiError && err.status === 404) return null;
			throw err;
		});
	try {
		const [gameItem, detail] = await Promise.all([
			orNull(api.get<GameItem>(`/api/game-items/${params.id}`, { fetch })),
			orNull(api.get<ItemDetail>(`/api/items/game/${params.id}`, { fetch }))
		]);
		if (gameItem || detail) return { id: Number(params.id), gameItem, detail };
	} catch (err) {
		error(statusFrom(err, 503), 'That item could not be loaded.');
	}
	error(404, 'That item is not in the database.');
};
