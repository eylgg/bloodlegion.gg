<script module lang="ts">
	/** A column of the grid: a weekday or a date. */
	export type Column = {
		key: string;
		label: string;
		/** Under the label, e.g. "Weekly" for a date not marked. */
		note?: string;
		/** Faded: the date shows the weekly pattern, not its own. */
		faded?: boolean;
		/** Not paintable (a past date). */
		locked?: boolean;
	};
	export type Cell = { column: string; hour: number };
</script>

<script lang="ts">
	import type { Snippet } from 'svelte';
	import { HOURS, hourLabel, next } from '$lib/availability';
	import type { Availability } from '$lib/types';

	/**
	 * Hours down, columns across, each cell free (green), maybe (yellow), or not free. Editable,
	 * a click cycles a cell and dragging paints the cells passed over the same way; `onpaint` gets
	 * them all when the button comes up. Read only, `cell` draws each cell's content (the guild's
	 * counts) and `onpick` hears which was clicked.
	 */
	let {
		columns,
		stateOf,
		onpaint,
		cell,
		onpick,
		picked = null,
		header
	}: {
		columns: Column[];
		stateOf: (column: string, hour: number) => Availability | null;
		onpaint?: (cells: Cell[], state: Availability | null) => void;
		cell?: Snippet<[Cell]>;
		onpick?: (cell: Cell) => void;
		picked?: Cell | null;
		/** Under each column's label, e.g. a button to go back to the weekly pattern. */
		header?: Snippet<[Column]>;
	} = $props();

	// A drag paints the block from the cell it began on to the one under the pointer, as a
	// spreadsheet selects: however fast the pointer moves, nothing between is skipped.
	let painting = $state<{ state: Availability | null; from: Cell; to: Cell } | null>(null);

	const block = (from: Cell, to: Cell): Cell[] => {
		const keys = columns.map((c) => c.key);
		const [c1, c2] = [keys.indexOf(from.column), keys.indexOf(to.column)].sort((a, b) => a - b);
		const [h1, h2] = [HOURS.indexOf(from.hour), HOURS.indexOf(to.hour)].sort((a, b) => a - b);
		return columns
			.slice(c1, c2 + 1)
			.filter((c) => !c.locked)
			.flatMap((c) => HOURS.slice(h1, h2 + 1).map((hour) => ({ column: c.key, hour })));
	};
	const painted = $derived(painting ? block(painting.from, painting.to) : []);

	const shown = (column: string, hour: number) =>
		painting && painted.some((c) => c.column === column && c.hour === hour)
			? painting.state
			: stateOf(column, hour);

	function start(event: PointerEvent, c: Cell) {
		if (!onpaint) return;
		event.preventDefault();
		painting = { state: next(stateOf(c.column, c.hour)), from: c, to: c };
	}

	function over(c: Cell) {
		if (painting) painting.to = c;
	}

	function finish() {
		if (!painting) return;
		const { state } = painting;
		const cells = painted;
		painting = null;
		onpaint?.(cells, state);
	}

	/** On a touch screen the finger stays with the cell it went down on: find the one under it. */
	function move(event: PointerEvent) {
		if (!painting) return;
		const target = document.elementFromPoint(event.clientX, event.clientY);
		const el = target?.closest<HTMLElement>('[data-cell]');
		if (el?.dataset.column && el.dataset.hour) {
			over({ column: el.dataset.column, hour: Number(el.dataset.hour) });
		}
	}
</script>

<svelte:window onpointerup={finish} onpointercancel={finish} />

<div class="scroll">
	<table class:editable={!!onpaint} style:--columns={columns.length}>
		<thead>
			<tr>
				<th></th>
				{#each columns as column (column.key)}
					<th scope="col" class:faded={column.faded}>
						<span class="label">{column.label}</span>
						{#if column.note}<span class="note">{column.note}</span>{/if}
						{@render header?.(column)}
					</th>
				{/each}
			</tr>
		</thead>
		<tbody onpointermove={move}>
			{#each HOURS as hour (hour)}
				<tr>
					<th scope="row">{hourLabel(hour)}</th>
					{#each columns as column (column.key)}
						{@const state = shown(column.key, hour)}
						{@const c = { column: column.key, hour }}
						<td
							class={state ?? 'off'}
							class:faded={column.faded}
							class:locked={column.locked}
							class:picked={picked?.column === column.key && picked.hour === hour}
						>
							{#if onpaint && !column.locked}
								<button
									type="button"
									data-cell
									data-column={column.key}
									data-hour={hour}
									aria-label="{column.label} {hourLabel(hour)}: {state ?? 'not free'}"
									onpointerdown={(e) => start(e, c)}
									onpointerenter={() => over(c)}
									onkeydown={(e) => {
										if (e.key === 'Enter' || e.key === ' ') {
											e.preventDefault();
											onpaint?.([c], next(stateOf(c.column, c.hour)));
										}
									}}
								></button>
							{:else if onpick}
								<button type="button" onclick={() => onpick?.(c)}>
									{@render cell?.(c)}
								</button>
							{:else}
								{@render cell?.(c)}
							{/if}
						</td>
					{/each}
				</tr>
			{/each}
		</tbody>
	</table>
</div>

<style>
	.scroll {
		overflow-x: auto;
	}

	table {
		width: 100%;
		min-width: calc(5rem + var(--columns) * 3.5rem);
		border-collapse: separate;
		border-spacing: 3px;
		font-size: var(--text-sm);
		table-layout: fixed;
	}

	th {
		padding: var(--space-1);
		color: var(--grey-text);
		font-weight: 600;
		text-align: center;
		vertical-align: bottom;
	}

	thead th {
		font-size: var(--text-xs);
	}

	thead th:first-child {
		width: 5rem;
	}

	th[scope='row'] {
		font-weight: 400;
		font-variant-numeric: tabular-nums;
		text-align: right;
		white-space: nowrap;
	}

	.label {
		display: block;
		color: var(--foreground);
		overflow-wrap: anywhere;
	}

	.note {
		display: block;
		font-weight: 400;
	}

	th.faded .label {
		color: var(--grey-text);
	}

	td {
		height: 2rem;
		padding: 0;
		border-radius: var(--radius-sm);
		touch-action: none;
	}

	td.off {
		background-color: var(--grey-bg);
		border: 1px solid var(--grey-surface);
	}

	td.free {
		background-color: oklch(0.38 0.1 150);
		border: 1px solid oklch(0.55 0.13 150);
	}

	/* The site has no yellow: one at the green's lightness. */
	td.maybe {
		background-color: oklch(0.42 0.09 90);
		border: 1px solid oklch(0.62 0.12 90);
	}

	td.faded {
		opacity: 0.55;
	}

	td.locked {
		opacity: 0.35;
	}

	td.picked {
		outline: 2px solid var(--foreground);
		outline-offset: 1px;
	}

	td button {
		display: flex;
		align-items: center;
		justify-content: center;
		width: 100%;
		height: 100%;
		padding: 0;
		color: inherit;
		font: inherit;
		background: none;
		border: none;
		cursor: pointer;
		user-select: none;
		-webkit-user-select: none;
	}
</style>
