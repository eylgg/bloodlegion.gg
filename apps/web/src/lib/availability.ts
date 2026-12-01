import type { Availability, Schedule } from '$lib/types';

/** The hours offered, on the guild's clock: 6 PM to 2 AM (the last two are the night after). */
export const HOURS = [18, 19, 20, 21, 22, 23, 0, 1];

/** The raid week's days, from the Tuesday reset: ISO weekdays. */
export const WEEKDAYS = [2, 3, 4, 5, 6, 7, 1];

export const WEEKDAY_LABEL: Record<number, string> = {
	1: 'Mon',
	2: 'Tue',
	3: 'Wed',
	4: 'Thu',
	5: 'Fri',
	6: 'Sat',
	7: 'Sun'
};

const clock = (hour: number) => {
	const h = hour % 12 === 0 ? 12 : hour % 12;
	return `${h}${hour < 12 ? 'a' : 'p'}`;
};

/** `6p – 7p`. */
export const hourLabel = (hour: number) => `${clock(hour)} – ${clock((hour + 1) % 24)}`;

/** A click's next state: not free, free, maybe, and round again. */
export const next = (state: Availability | null): Availability | null =>
	state === null ? 'free' : state === 'free' ? 'maybe' : null;

/** Dates are `2026-12-09`, read and written in UTC so no zone shifts them. */
const toDate = (date: string) => new Date(`${date}T00:00:00Z`);
const fromDate = (date: Date) => date.toISOString().slice(0, 10);

export const addDays = (date: string, days: number) =>
	fromDate(new Date(toDate(date).getTime() + days * 86_400_000));

/** ISO weekday, 1 Monday to 7 Sunday. */
export const weekdayOf = (date: string) => toDate(date).getUTCDay() || 7;

/** Today on the guild's clock; before 6 AM it is still last night. */
export function guildToday(timeZone: string): string {
	const parts = new Intl.DateTimeFormat('en-CA', {
		timeZone,
		year: 'numeric',
		month: '2-digit',
		day: '2-digit',
		hour: '2-digit',
		hourCycle: 'h23'
	}).formatToParts(new Date());
	const part = (type: string) => parts.find((p) => p.type === type)?.value ?? '';
	const today = `${part('year')}-${part('month')}-${part('day')}`;
	return Number(part('hour')) < 6 ? addDays(today, -1) : today;
}

/** The Tuesday a raid week starts on, for the week holding `date`. */
export const weekStart = (date: string) => addDays(date, -((weekdayOf(date) - 2 + 7) % 7));

/** `Wed, Dec 9`. */
export const dateLabel = (date: string) =>
	toDate(date).toLocaleDateString(undefined, {
		weekday: 'short',
		month: 'short',
		day: 'numeric',
		timeZone: 'UTC'
	});

/** Someone's state at `hour` on `date`: the date's own when they marked it, else the pattern's. */
export function stateOn(schedule: Schedule, date: string, hour: number): Availability | null {
	const day = schedule.days.find((d) => d.date === date);
	if (day) return day.hours.find((h) => h.hour === hour)?.state ?? null;
	const weekday = weekdayOf(date);
	return schedule.weekly.find((h) => h.weekday === weekday && h.hour === hour)?.state ?? null;
}

/** Whether someone said anything at all: a pattern, or a date. */
export const hasAny = (schedule: Schedule) =>
	schedule.weekly.length > 0 || schedule.days.some((d) => d.hours.length > 0);
