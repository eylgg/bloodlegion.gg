<script lang="ts">
	import {
		WEEKDAYS,
		WEEKDAY_LABEL,
		addDays,
		dateLabel,
		hasAny,
		stateOn,
		weekStart
	} from '$lib/availability';
	import Button from '$lib/components/Button.svelte';
	import AvailabilityGrid, { type Column } from '$lib/components/guild/AvailabilityGrid.svelte';
	import type { Schedule } from '$lib/types';

	/**
	 * A player's availability, read only, for officers: a raid week of dates (from this one on),
	 * each its own hours when they marked it, else their weekly pattern's, faded; and the pattern.
	 */
	let { schedule, today, name }: { schedule: Schedule; today: string; name: string } = $props();

	const first = $derived(weekStart(today));
	let offset = $state(0);
	const days = $derived(Array.from({ length: 7 }, (_, i) => addDays(first, offset * 7 + i)));
	const marked = (date: string) => schedule.days.some((d) => d.date === date);

	const dateColumns = $derived<Column[]>(
		days.map((date) => ({
			key: date,
			label: dateLabel(date),
			note: marked(date) ? 'This date' : 'Weekly',
			faded: !marked(date)
		}))
	);
	const weekdayColumns: Column[] = WEEKDAYS.map((d) => ({
		key: String(d),
		label: WEEKDAY_LABEL[d]
	}));

	let showWeekly = $state(false);
</script>

{#if !hasAny(schedule)}
	<p class="muted">{name} has not filled in their availability yet.</p>
{:else}
	<div class="week-nav">
		<Button size="small" variant="secondary" disabled={offset === 0} onclick={() => offset--}
			>Previous week</Button
		>
		<strong>{dateLabel(days[0])} – {dateLabel(days[6])}</strong>
		<Button size="small" variant="secondary" disabled={offset >= 12} onclick={() => offset++}
			>Next week</Button
		>
		<label class="toggle">
			<input type="checkbox" bind:checked={showWeekly} />
			Their weekly pattern
		</label>
	</div>
	{#if showWeekly}
		<AvailabilityGrid
			columns={weekdayColumns}
			stateOf={(column, hour) =>
				schedule.weekly.find((h) => h.weekday === Number(column) && h.hour === hour)?.state ?? null}
		/>
	{:else}
		<AvailabilityGrid
			columns={dateColumns}
			stateOf={(date, hour) => stateOn(schedule, date, hour)}
		/>
	{/if}
	<p class="legend muted small">
		<span class="swatch free"></span> Free <span class="swatch maybe"></span> Maybe
		<span class="swatch off"></span> Not free · Faded dates follow the weekly pattern.
	</p>
{/if}

<style>
	.week-nav {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-2) var(--space-3);
		margin-bottom: var(--space-2);
	}

	.toggle {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		margin-left: auto;
		font-size: var(--text-sm);
		cursor: pointer;
	}

	.legend {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--space-1) var(--space-2);
		margin-top: var(--space-2);
	}

	.small {
		font-size: var(--text-sm);
	}

	.swatch {
		display: inline-block;
		width: 0.75rem;
		height: 0.75rem;
		border: 1px solid var(--grey-surface);
		border-radius: 2px;
	}

	.swatch.free {
		background-color: oklch(0.38 0.1 150);
	}

	.swatch.maybe {
		background-color: oklch(0.42 0.09 90);
	}
</style>
