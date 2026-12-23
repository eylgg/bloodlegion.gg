import { error } from '@sveltejs/kit';
import type { PageLoad } from './$types';

/** The armory check: officers only; it runs from the page, since it calls Blizzard. */
export const load: PageLoad = async ({ parent }) => {
	const { officer } = await parent();
	if (!officer) error(403, 'Only officers check the characters against the armory.');
	return {};
};
