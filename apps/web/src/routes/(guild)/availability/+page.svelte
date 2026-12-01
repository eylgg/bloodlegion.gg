<script lang="ts">
	import { goto, invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, errorMessage } from '$lib/api';
	import { RANK_LABEL } from '$lib/guild';
	import {
		HOURS,
		WEEKDAYS,
		WEEKDAY_LABEL,
		addDays,
		dateLabel,
		hasAny,
		hourLabel,
		stateOn,
		weekdayOf
	} from '$lib/availability';
	import Alert from '$lib/components/Alert.svelte';
	import Button from '$lib/components/Button.svelte';
	import AvailabilityGrid, {
		type Cell,
		type Column
	} from '$lib/components/guild/AvailabilityGrid.svelte';
	import type { Availability, DayHour, Rank, Schedule, WeeklyHour } from '$lib/types';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	// Edited in place after each change; a new load (another week) starts again from the server's.
	let own = $derived<Schedule>(data.own ?? { weekly: [], days: [] });
	let error = $state('');

	const days = $derived(Array.from({ length: 7 }, (_, i) => addDays(data.week, i)));
	const weekSpan = $derived(`${dateLabel(days[0])} – ${dateLabel(days[6])}`);

	const link = (params: { view?: string; week?: string }) => {
		const view = params.view ?? data.view;
		const week = params.week ?? data.week;
		return `${resolve('/availability')}?${view === 'guild' ? 'view=guild&' : ''}week=${week}`;
	};

	function go(params: { view?: string; week?: string }) {
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved in `link`
		goto(link(params), { noScroll: true });
	}

	async function save(request: () => Promise<unknown>) {
		error = '';
		try {
			await request();
		} catch (err) {
			error = errorMessage(err, 'Saving failed. Please try again.');
			await invalidateAll();
		}
	}

	// The weekly pattern.
	const weekdayColumns: Column[] = WEEKDAYS.map((d) => ({
		key: String(d),
		label: WEEKDAY_LABEL[d]
	}));

	function paintWeekly(cells: Cell[], state: Availability | null) {
		const hit = (h: WeeklyHour) =>
			cells.some((c) => Number(c.column) === h.weekday && c.hour === h.hour);
		const weekly = [
			...own.weekly.filter((h) => !hit(h)),
			...(state ? cells.map((c) => ({ weekday: Number(c.column), hour: c.hour, state })) : [])
		];
		own = { ...own, weekly };
		save(() => api.put('/api/availability/self/weekly', { hours: weekly }));
	}

	// Dates: each shows the weekly pattern until marked, then its own hours.
	const marked = (date: string) => own.days.some((d) => d.date === date);
	const dateColumns = $derived<Column[]>(
		days.map((date) => {
			const ahead = Math.round(
				(Date.parse(`${date}T00:00:00Z`) - Date.parse(`${data.today}T00:00:00Z`)) / 86_400_000
			);
			return {
				key: date,
				label: dateLabel(date),
				note: marked(date) ? 'This date' : 'Weekly',
				faded: !marked(date),
				locked: ahead < -1 || ahead > 92
			};
		})
	);

	function paintDates(cells: Cell[], state: Availability | null) {
		for (const date of new Set(cells.map((c) => c.column))) {
			// A date not marked yet starts from the pattern for its weekday.
			const weekday = weekdayOf(date);
			const base: DayHour[] =
				own.days.find((d) => d.date === date)?.hours ??
				own.weekly.filter((h) => h.weekday === weekday).map(({ hour, state }) => ({ hour, state }));
			const hit = cells.filter((c) => c.column === date).map((c) => c.hour);
			const hours = [
				...base.filter((h) => !hit.includes(h.hour)),
				...(state ? hit.map((hour) => ({ hour, state })) : [])
			];
			own = {
				...own,
				days: [...own.days.filter((d) => d.date !== date), { date, hours }].sort((a, b) =>
					a.date.localeCompare(b.date)
				)
			};
			save(() => api.put(`/api/availability/self/days/${date}`, { hours }));
		}
	}

	function unmark(date: string) {
		own = { ...own, days: own.days.filter((d) => d.date !== date) };
		save(() => api.del(`/api/availability/self/days/${date}`));
	}

	// The guild's: everyone's, counted.
	const MEMBER_RANKS: Rank[] = ['leader', 'officer', 'raider', 'trial', 'member'];
	let ranks = $state<Record<string, boolean>>(
		Object.fromEntries(MEMBER_RANKS.map((r) => [r, true]))
	);
	const players = $derived((data.guild ?? []).filter((p) => ranks[p.guild_rank]));
	const answered = $derived(players.filter(hasAny));
	const silent = $derived(players.filter((p) => !hasAny(p)));
	const count = (date: string, hour: number) => {
		const free = answered.filter((p) => stateOn(p, date, hour) === 'free');
		const maybe = answered.filter((p) => stateOn(p, date, hour) === 'maybe');
		return { free, maybe };
	};
	const most = $derived(
		Math.max(1, ...days.flatMap((date) => HOURS.map((hour) => count(date, hour).free.length)))
	);
	let picked = $state<Cell | null>(null);
	const pickedCount = $derived(picked ? count(picked.column, picked.hour) : null);
	const names = (list: { username: string }[]) => list.map((p) => p.username).join(', ');
</script>

<svelte:head>
	<title>Availability | Blood Legion</title>
</svelte:head>

<div class="page-head">
	<div>
		<h1>Availability</h1>
		{#if data.view === 'mine'}
			<p class="muted">
				When you can raid, an hour at a time on the guild's clock: click an hour for free (green),
				again for maybe (yellow), again to clear it, or drag across several.
			</p>
		{:else}
			<p class="muted">When the guild can raid, to pick the nights.</p>
		{/if}
	</div>
</div>

{#if data.officer}
	<nav class="tabs" aria-label="Availability">
		{#each [{ view: 'mine', label: 'Yours' }, { view: 'guild', label: 'The guild' }] as tab (tab.view)}
			<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved in `link` -->
			<a href={link(tab)} aria-current={data.view === tab.view ? 'page' : undefined}>{tab.label}</a>
		{/each}
	</nav>
{/if}

{#if error}<Alert variant="error">{error}</Alert>{/if}

{#snippet weekNav()}
	<div class="week-nav">
		<Button size="small" variant="secondary" onclick={() => go({ week: addDays(data.week, -7) })}
			>Previous week</Button
		>
		<strong>{weekSpan}</strong>
		<Button size="small" variant="secondary" onclick={() => go({ week: addDays(data.week, 7) })}
			>Next week</Button
		>
	</div>
{/snippet}

{#if data.view === 'mine'}
	{#if !data.keeps}
		<p class="muted">Availability is for the guild's members and above.</p>
	{:else}
		<section class="panel">
			<h2>Every week</h2>
			<p class="muted small">
				Your general availability, from the Tuesday reset: it holds every week, except on the dates
				you mark below.
			</p>
			<AvailabilityGrid
				columns={weekdayColumns}
				stateOf={(column, hour) =>
					own.weekly.find((h) => h.weekday === Number(column) && h.hour === hour)?.state ?? null}
				onpaint={paintWeekly}
			/>
		</section>

		<section class="panel">
			<h2>Dates</h2>
			<p class="muted small">
				A date shows your weekly hours, faded, until you change one: then it has its own, and the
				weekly ones no longer count that day.
			</p>
			{@render weekNav()}
			<AvailabilityGrid
				columns={dateColumns}
				stateOf={(date, hour) => stateOn(own, date, hour)}
				onpaint={paintDates}
			>
				{#snippet header(column)}
					{#if marked(column.key) && !column.locked}
						<button type="button" class="link" onclick={() => unmark(column.key)}>Use weekly</button
						>
					{/if}
				{/snippet}
			</AvailabilityGrid>
		</section>
	{/if}
{:else}
	<section class="panel">
		<h2>The guild</h2>
		<div class="filters">
			{#each MEMBER_RANKS as rank (rank)}
				<label class="toggle">
					<input type="checkbox" bind:checked={ranks[rank]} />
					{RANK_LABEL[rank]}
				</label>
			{/each}
		</div>
		{@render weekNav()}
		<p class="muted small">
			Each hour: how many are free, and how many more maybe, of the {answered.length} who said. Click
			one for who.
		</p>
		<AvailabilityGrid
			columns={days.map((date) => ({ key: date, label: dateLabel(date) }))}
			stateOf={() => null}
			onpick={(c) => (picked = picked?.column === c.column && picked.hour === c.hour ? null : c)}
			{picked}
		>
			{#snippet cell(c)}
				{@const n = count(c.column, c.hour)}
				<span class="count" style:background-color="oklch(0.42 0.12 150 / {n.free.length / most})">
					{#if n.free.length || n.maybe.length}
						{#if n.free.length}<strong>{n.free.length}</strong>{/if}
						{#if n.maybe.length}<span class="maybe">+{n.maybe.length}</span>{/if}
					{/if}
				</span>
			{/snippet}
		</AvailabilityGrid>
		{#if picked && pickedCount}
			<div class="who">
				<h3>{dateLabel(picked.column)}, {hourLabel(picked.hour)}</h3>
				<p><span class="free">Free</span> {names(pickedCount.free) || 'nobody'}</p>
				<p><span class="maybe">Maybe</span> {names(pickedCount.maybe) || 'nobody'}</p>
				<p class="muted">
					Not free: {names(
						answered.filter((p) => !pickedCount.free.includes(p) && !pickedCount.maybe.includes(p))
					) || 'nobody'}
				</p>
			</div>
		{/if}
		{#if silent.length > 0}
			<p class="muted small">Not filled in yet: {names(silent)}.</p>
		{/if}
	</section>
{/if}

<style>
	.tabs {
		display: flex;
		gap: var(--space-1);
		border-bottom: 1px solid var(--grey-surface);
	}

	.tabs a {
		margin-bottom: -1px;
		padding: var(--space-2) var(--space-3);
		color: var(--grey-text);
		text-decoration: none;
		border-bottom: 2px solid transparent;
	}

	.tabs a[aria-current='page'] {
		color: var(--foreground);
		border-bottom-color: var(--accent-solid);
	}

	.small {
		font-size: var(--text-sm);
	}

	.week-nav,
	.filters {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-2) var(--space-3);
	}

	.toggle {
		display: flex;
		align-items: center;
		gap: var(--space-1);
		font-size: var(--text-sm);
	}

	.link {
		padding: 0;
		color: var(--accent-text);
		font: inherit;
		font-size: var(--text-xs);
		font-weight: 400;
		background: none;
		border: none;
		cursor: pointer;
	}

	.count {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 2px;
		width: 100%;
		height: 100%;
		border-radius: var(--radius-sm);
		font-variant-numeric: tabular-nums;
	}

	.count .maybe {
		color: oklch(0.82 0.11 90);
		font-size: var(--text-xs);
	}

	.who {
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
		font-size: var(--text-sm);
	}

	.who h3 {
		font-size: var(--text-md);
	}

	.who p {
		margin: 0;
	}

	.who .free,
	.who .maybe {
		display: inline-block;
		min-width: 3.5rem;
		font-weight: 600;
	}

	.who .free {
		color: var(--green-text);
	}

	.who .maybe {
		color: oklch(0.82 0.11 90);
	}
</style>
