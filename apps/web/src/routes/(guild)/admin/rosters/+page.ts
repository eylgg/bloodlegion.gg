import { error } from '@sveltejs/kit';
import type { PageLoad } from './$types';
import type { RosterStanding, RosterUpload } from '$lib/types';
import { api, statusFrom } from '$lib/api';

/** The latest rosters the Blood Legion client sent, with what each changed. */
export const load: PageLoad = async ({ parent, fetch }) => {
	const { officer } = await parent();
	if (!officer) error(403, 'Only officers see the roster uploads.');
	try {
		const [uploads, standing] = await Promise.all([
			api.get<RosterUpload[]>('/api/admin/rosters', { fetch }),
			api.get<RosterStanding>('/api/admin/rosters/standing', { fetch })
		]);
		return { uploads, standing };
	} catch (err) {
		error(statusFrom(err, 503), 'The roster uploads are unavailable right now.');
	}
};
