import { error } from '@sveltejs/kit';
import type { PageLoad } from './$types';
import type { AdminAccount, DiscordOverview } from '$lib/types';
import { api, errorMessage } from '$lib/api';

/** How the bot and the server stand, read from Discord now, and the site's accounts. */
export const load: PageLoad = async ({ parent, fetch }) => {
	const { officer, user } = await parent();
	if (!officer) error(403, 'Only officers see the Discord check.');
	// The accounts a Discord account can be linked to by hand; without them the page still shows.
	// Only superusers link them.
	const accounts = user.is_superuser
		? api.get<AdminAccount[]>('/api/admin/users', { fetch }).catch(() => [])
		: [];
	try {
		return {
			overview: await api.get<DiscordOverview>('/api/admin/discord/check', { fetch }),
			accounts: await accounts,
			failure: null
		};
	} catch (err) {
		return {
			overview: null,
			accounts: await accounts,
			failure: errorMessage(err, 'The check failed. Please try again.')
		};
	}
};
