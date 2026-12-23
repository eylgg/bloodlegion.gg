import { error } from '@sveltejs/kit';
import type { PageLoad } from './$types';
import type { DiscordSettings, GameRank, RankMismatch, RosterStanding } from '$lib/types';
import { api } from '$lib/api';

export const load: PageLoad = async ({ parent, fetch }) => {
	const { officer, user } = await parent();
	if (!officer) error(403, 'Only officers change the guild settings.');
	const [discord, standing, ranks, mismatches] = await Promise.all([
		// The bot's token and server are the superusers'.
		user.is_superuser ? api.get<DiscordSettings>('/api/admin/discord', { fetch }) : null,
		api.get<RosterStanding>('/api/admin/rosters/standing', { fetch }),
		api.get<GameRank[]>('/api/admin/rosters/ranks', { fetch }),
		api.get<RankMismatch[]>('/api/admin/rosters/rank-mismatches', { fetch })
	]);
	return { discord, standing, ranks, mismatches };
};
