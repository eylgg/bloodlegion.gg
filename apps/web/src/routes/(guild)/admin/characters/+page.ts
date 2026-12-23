import { error } from '@sveltejs/kit';
import type { PageLoad } from './$types';
import type { AdminCharacter } from '$lib/types';
import { api, statusFrom } from '$lib/api';

/** Every character on the site, guilded or not. */
export const load: PageLoad = async ({ parent, fetch }) => {
	const { officer } = await parent();
	if (!officer) error(403, 'Only officers see every character.');
	try {
		return { characters: await api.get<AdminCharacter[]>('/api/admin/characters', { fetch }) };
	} catch (err) {
		error(statusFrom(err, 503), 'The characters are unavailable right now.');
	}
};
