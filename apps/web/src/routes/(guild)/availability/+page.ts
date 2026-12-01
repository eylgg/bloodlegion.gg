import { error } from '@sveltejs/kit';
import type { PageLoad } from './$types';
import type { PlayerSchedule, Schedule } from '$lib/types';
import { api, statusFrom } from '$lib/api';
import { addDays, guildToday, weekStart } from '$lib/availability';

/**
 * Availability: members and above keep their own (a weekly pattern, and dates that replace it);
 * officers also see the guild's (`?view=guild`). `?week=2026-12-08` picks the raid week (its
 * Tuesday) the dates show; the default is this one.
 */
export const load: PageLoad = async ({ parent, url, fetch }) => {
	const { user, officer, settings } = await parent();
	const keeps = user.is_superuser || !['friend', 'public'].includes(user.guild_rank);
	const today = guildToday(settings.time_zone);
	const param = url.searchParams.get('week');
	const week = weekStart(param && /^\d{4}-\d{2}-\d{2}$/.test(param) ? param : today);
	const view = officer && url.searchParams.get('view') === 'guild' ? 'guild' : 'mine';
	try {
		const [own, guild] = await Promise.all([
			keeps ? api.get<Schedule>('/api/availability/self', { fetch }) : null,
			view === 'guild'
				? api.get<PlayerSchedule[]>(`/api/availability?from=${week}&to=${addDays(week, 6)}`, {
						fetch
					})
				: null
		]);
		return { keeps, today, week, view, own, guild };
	} catch (err) {
		error(statusFrom(err, 503), 'Availability is unavailable right now.');
	}
};
