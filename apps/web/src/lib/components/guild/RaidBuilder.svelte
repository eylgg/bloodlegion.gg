<script lang="ts">
	import { page } from '$app/state';
	import { api, errorMessage } from '$lib/api';
	import { ROLES, ROLE_LABEL } from '$lib/wow/icons';
	import {
		contention,
		coverage,
		member,
		playedSpec,
		provides,
		roles,
		type Coverage
	} from '$lib/wow/composition';
	import RoleIcon from '$lib/components/RoleIcon.svelte';
	import Alert from '$lib/components/Alert.svelte';
	import CharacterSpecs from './CharacterSpecs.svelte';
	import { drag, dragCharacter, hover } from '$lib/wow/drag.svelte';
	import type { Attendee, Effect, Placement, WowClass } from '$lib/types';

	/**
	 * A raid's groups of five, each with the group-only buffs it has, and what the whole raid
	 * covers: raid-wide buffs, debuffs, utility, and roles. Officers move people by dragging, or by clicking
	 * one then where they go; moving onto someone swaps the two. People come from outside (the
	 * roster, another raid) through `onincoming`, and leave by × or by being dragged back.
	 */
	let {
		raidId,
		size,
		attendees,
		onchange,
		effects,
		editable,
		onremove,
		compact = false,
		incoming = null,
		onincoming,
		hiddenGroups = [],
		onhidden
	}: {
		raidId: number;
		/** The zone's size: five per group. */
		size: number;
		attendees: Attendee[];
		/** The attendees with a new layout: shown at once, then as saved. */
		onchange: (attendees: Attendee[]) => void;
		effects: Effect[];
		editable: boolean;
		/** Takes someone off the raid. */
		onremove?: (attendee: Attendee) => void;
		/** Narrower groups, for raids stacked beside the roster. */
		compact?: boolean;
		/** A character picked outside this raid (the roster), to put down here. */
		incoming?: number | null;
		/** Someone not on this raid dropped or put down at a place. */
		onincoming?: (characterId: number, target: { group: number; slot: number }) => void;
		/** The groups hidden from everyone but officers (the raid's `hidden_groups`). */
		hiddenGroups?: number[];
		/** An officer hid or showed a group: the raid's hidden groups now, as saved. */
		onhidden?: (groups: number[]) => void;
	} = $props();

	const classes = $derived((page.data.classes as WowClass[] | undefined) ?? []);
	const color = (cls: string) => classes.find((c) => c.slug === cls)?.color;
	const groupNumbers = $derived(Array.from({ length: Math.floor(size / 5) }, (_, i) => i + 1));
	const SLOTS = [1, 2, 3, 4, 5];
	const at = (group: number, slot: number) =>
		attendees.find((a) => a.group_number === group && a.slot === slot);

	/* --- the drag preview --- */

	/* --- hidden groups --- */

	// Officers hide groups from everyone else (a smaller raid in a big zone, or one not ready to
	// show), empty or not: the server leaves a hidden group's people out for others. Officers still
	// see them, marked, and they count in what the raid brings.
	let hidden = $derived<number[]>(hiddenGroups);
	const isHidden = (group: number) => hidden.includes(group);
	const visibleGroups = $derived(groupNumbers.filter((g) => !isHidden(g)));
	/** The groups drawn: every one for officers, the shown ones for everyone else. */
	const drawn = $derived(editable ? groupNumbers : visibleGroups);

	async function setHidden(group: number, hide: boolean) {
		const before = hidden;
		const next = hide
			? [...hidden, group].sort((a, b) => a - b)
			: hidden.filter((g) => g !== group);
		hidden = next;
		error = '';
		try {
			await api.put(`/api/raids/${raidId}/hidden-groups`, { groups: next });
			onhidden?.(next);
		} catch (err) {
			hidden = before;
			error = errorMessage(err, 'Hiding the group failed. Please try again.');
		}
	}

	/** The first free place in `group`, else in another group (shown ones first); where someone
	 *  dropped on a taken one goes. */
	function freeSlot(group: number): Target | null {
		const others = [...visibleGroups, ...groupNumbers.filter(isHidden)].filter((g) => g !== group);
		for (const g of [group, ...others]) {
			for (const s of SLOTS) if (!at(g, s)) return { group: g, slot: s };
		}
		return null;
	}

	/**
	 * The raid as it would be if the drag under way dropped where the pointer is: someone of this
	 * raid moved (or swapped), or someone from outside standing where they would join. Everything
	 * below (the groups, their buffs, the coverage) shows it, so a drag tries the move out.
	 */
	const shown = $derived.by(() => {
		const dragged = drag.current;
		const over = drag.over;
		if (!editable || !dragged || over?.kind !== 'slot' || over.raidId !== raidId) {
			return attendees;
		}
		const target = { group: over.group, slot: over.slot };
		if (onRaid(dragged.characterId)) return moved(dragged.characterId, target) ?? attendees;
		const place = at(target.group, target.slot) ? freeSlot(target.group) : target;
		if (!place) return attendees;
		const joining: Attendee = {
			character_id: dragged.characterId,
			user_id: null,
			username: null,
			first_name: dragged.first_name,
			last_name: dragged.last_name,
			class: dragged.class,
			is_main: false,
			specs: dragged.specs,
			group_number: place.group,
			slot: place.slot,
			spec: null
		};
		return [...attendees, joining];
	});
	const shownAt = (group: number, slot: number) =>
		shown.find((a) => a.group_number === group && a.slot === slot);

	/** How a person shows while a drag is under way. */
	function dragRole(attendee: Attendee, group: number, slot: number) {
		const dragged = drag.current;
		if (!dragged || shown === attendees) {
			return dragged?.characterId === attendee.character_id && dragged.raidId === raidId
				? 'origin'
				: null;
		}
		const was = attendees.find((a) => a.character_id === attendee.character_id);
		const stays = was?.group_number === group && was.slot === slot;
		if (attendee.character_id === dragged.characterId) return stays ? 'origin' : 'landing';
		return stays ? null : 'shifted';
	}

	const members = $derived(shown.map(member));
	const covered = $derived(coverage(effects, members));
	const roleCounts = $derived(roles(classes, members));
	// The summary is the raid-wide effects, then each group's group-only ones.
	const raidWide = $derived(covered.filter((c) => c.effect.scope === 'raid'));
	const shared = $derived(
		contention(
			effects.filter((e) => e.scope === 'raid'),
			members
		)
	);
	const byKind = (kind: Effect['kind']) => raidWide.filter((c) => c.effect.kind === kind);
	/** The group-only effects someone in `group` brings it. */
	const partyBuffs = (group: number) =>
		covered
			.filter((c) => c.effect.scope === 'party')
			.map((c) => ({ ...c, providers: c.providers.filter((m) => m.group === group) }))
			.filter((c) => c.providers.length > 0);

	const SHARED_LABEL: Record<string, (casters: number, wanted: number) => string> = {
		blessing: (n, w) =>
			`Blessings: ${n} ${n === 1 ? 'paladin' : 'paladins'}, so ${Math.min(n, w)} of the ${w} blessings below on each class.`,
		curse: (n, w) =>
			`Curses: ${n} ${n === 1 ? 'warlock' : 'warlocks'}, so ${Math.min(n, w)} of the ${w} curses below on the target.`,
		armor: () => "Sunder Armor and Expose Armor don't stack.",
		'air-totem': (n, w) =>
			`Air totems: ${n} ${n === 1 ? 'shaman' : 'shamans'}, so ${Math.min(n, w)} of the ${w} air totems below.`,
		'earth-totem': (n, w) =>
			`Earth totems: ${n} ${n === 1 ? 'shaman' : 'shamans'}, so ${Math.min(n, w)} of the ${w} earth totems below.`
	};

	const status = (c: Coverage) => (c.providers.length === 0 ? 'missing' : 'covered');

	/**
	 * Who brings it, and with what when it has several sources (the 3% crit: "Lira Moonwell
	 * (Moonkin Form)").
	 */
	function providerNames(c: Coverage): string {
		const talents = new Set(c.effect.providers.map((p) => p.talent));
		return c.providers
			.map((m) => {
				const name = `${m.attendee.first_name} ${m.attendee.last_name}`;
				const by = c.effect.providers.find((p) => provides(p, m));
				if (talents.size < 2 || !by?.talent) return name;
				const talent = classes
					.find((cls) => cls.slug === by.class)
					?.talents.find((t) => t.slug === by.talent);
				return `${name} (${talent?.name ?? by.talent})`;
			})
			.join(', ');
	}

	/* --- moving people --- */

	let selected = $state<number | null>(null);
	let saving = $state(false);
	let error = $state('');

	type Target = { group: number; slot: number };

	/** Saves `next`, showing it at once and putting the old layout back on failure. */
	async function save(next: Attendee[]) {
		const previous = attendees;
		onchange(next);
		saving = true;
		error = '';
		const placements: Placement[] = next.map((a) => ({
			character_id: a.character_id,
			group_number: a.group_number,
			slot: a.slot,
			spec: a.spec
		}));
		try {
			onchange(await api.put<Attendee[]>(`/api/raids/${raidId}/layout`, { placements }));
		} catch (err) {
			onchange(previous);
			error = errorMessage(err, 'Saving the groups failed. Please try again.');
		} finally {
			saving = false;
		}
	}

	/** The attendees with a character moved to a slot, swapping with whoever is there. */
	function moved(characterId: number, target: Target): Attendee[] | null {
		const mover = attendees.find((a) => a.character_id === characterId);
		if (!mover) return null;
		const occupant = at(target.group, target.slot);
		if (occupant?.character_id === characterId) return null;
		return attendees.map((a) => {
			if (a.character_id === characterId) {
				return { ...a, group_number: target.group, slot: target.slot };
			}
			if (occupant && a.character_id === occupant.character_id) {
				return { ...a, group_number: mover.group_number, slot: mover.slot };
			}
			return a;
		});
	}

	function move(characterId: number, target: Target) {
		const next = moved(characterId, target);
		if (next) save(next);
	}

	/** Moves someone on to the next spec they play, for this raid. */
	function nextSpec(attendee: Attendee) {
		const specs = attendee.specs;
		const now = specs.findIndex((s) => s.spec === playing(attendee));
		const next = specs[(now + 1) % specs.length].spec;
		save(
			attendees.map((a) => (a.character_id === attendee.character_id ? { ...a, spec: next } : a))
		);
	}

	const onRaid = (id: number) => attendees.some((a) => a.character_id === id);

	/** A click on a person: select them, or swap the selected one with them. */
	function choose(attendee: Attendee) {
		if (!editable) return;
		if (selected === attendee.character_id) {
			selected = null;
		} else if (selected !== null) {
			move(selected, { group: attendee.group_number, slot: attendee.slot });
			selected = null;
		} else if (incoming !== null && !onRaid(incoming)) {
			onincoming?.(incoming, { group: attendee.group_number, slot: attendee.slot });
		} else {
			selected = attendee.character_id;
		}
	}

	/** A click on a free slot: put the selected (or incoming) person there. */
	function put(target: Target) {
		if (!editable) return;
		if (selected !== null) {
			move(selected, target);
			selected = null;
		} else if (incoming !== null) {
			if (onRaid(incoming)) move(incoming, target);
			else onincoming?.(incoming, target);
		}
	}

	/** A drop: someone from this raid moves; anyone else (the roster, another raid) joins. */
	function ondrop(event: DragEvent, target: Target) {
		event.preventDefault();
		const id = Number(event.dataTransfer?.getData('text/plain'));
		if (!Number.isInteger(id) || id <= 0) return;
		if (onRaid(id)) move(id, target);
		else onincoming?.(id, target);
	}

	function ondragstart(event: DragEvent, attendee: Attendee) {
		dragCharacter(event, { characterId: attendee.character_id, ...attendee }, raidId);
	}

	const playing = (a: Attendee) => playedSpec(a.specs, a.spec)?.spec ?? null;
	const picking = $derived(editable && (selected !== null || incoming !== null));
</script>

{#snippet person(attendee: Attendee, role: 'origin' | 'landing' | 'shifted' | null)}
	<div
		class="person {role}"
		class:selected={selected === attendee.character_id}
		style:--class-color={color(attendee.class) ?? 'var(--foreground)'}
		draggable={editable}
		role="button"
		tabindex={editable ? 0 : -1}
		aria-disabled={!editable}
		aria-pressed={selected === attendee.character_id}
		ondragstart={(e) => ondragstart(e, attendee)}
		onclick={() => choose(attendee)}
		onkeydown={(e) =>
			(e.key === 'Enter' || e.key === ' ') && (e.preventDefault(), choose(attendee))}
	>
		<span class="who">{attendee.first_name} {attendee.last_name}</span>
		{#if editable && attendee.specs.length > 1}
			<button
				type="button"
				class="plain"
				title="Switch the spec they play in this raid"
				onclick={(e) => {
					e.stopPropagation();
					nextSpec(attendee);
				}}
			>
				<CharacterSpecs
					cls={attendee.class}
					specs={attendee.specs}
					playing={playing(attendee)}
					size={18}
				/>
			</button>
		{:else}
			<CharacterSpecs
				cls={attendee.class}
				specs={attendee.specs}
				playing={playing(attendee)}
				size={18}
			/>
		{/if}
		{#if editable && onremove}
			<button
				type="button"
				class="plain remove"
				aria-label="Take {attendee.first_name} {attendee.last_name} off the raid"
				onclick={(e) => {
					e.stopPropagation();
					onremove(attendee);
				}}>×</button
			>
		{/if}
	</div>
{/snippet}

<div class="builder" class:compact>
	<div class="layout">
		{#if error}<Alert variant="error">{error}</Alert>{/if}
		{#if saving}<p class="muted small">Saving...</p>{/if}
		<div class="groups">
			{#each drawn as group (group)}
				<div class="group" class:hidden-group={isHidden(group)}>
					<div class="group-head">
						<h4>Group {group}</h4>
						{#if editable}
							{#if isHidden(group)}
								<span class="tag" title="Only officers see this group and anyone in it">Hidden</span
								>
							{/if}
							<button
								type="button"
								class="hide"
								title={isHidden(group)
									? `Show group ${group} to everyone`
									: `Hide group ${group} and anyone in it from everyone but officers`}
								onclick={() => setHidden(group, !isHidden(group))}
								>{isHidden(group) ? 'Show' : 'Hide'}</button
							>
						{/if}
					</div>
					<ol>
						{#each SLOTS as slot (slot)}
							{@const occupant = shownAt(group, slot)}
							{@const real = at(group, slot)}
							<!-- Where the dragged person stood shows them, faded, until someone takes the place: the
							     element they were picked up by stays in the page to the end of the drag. -->
							{@const who =
								occupant ??
								(real && real.character_id === drag.current?.characterId ? real : undefined)}
							<li
								class="slot"
								class:target={picking}
								ondragover={(e) => {
									if (!editable) return;
									e.preventDefault();
									hover({ kind: 'slot', raidId, group, slot });
								}}
								ondrop={(e) => ondrop(e, { group, slot })}
							>
								{#if who}
									{@render person(who, who === occupant ? dragRole(who, group, slot) : 'origin')}
								{:else if editable}
									<button type="button" class="empty" onclick={() => put({ group, slot })}
										>Empty</button
									>
								{:else}
									<span class="empty">Empty</span>
								{/if}
							</li>
						{/each}
					</ol>
				</div>
			{/each}
		</div>
	</div>

	<aside class="coverage" aria-label="What the raid brings">
		<div class="roles">
			{#each ROLES as role (role)}
				<span title={ROLE_LABEL[role]}>
					<RoleIcon {role} size={18} decorative />
					<strong>{roleCounts[role]}</strong>
					<span class="muted small">{ROLE_LABEL[role]}</span>
				</span>
			{/each}
		</div>
		{#if shown.length === 0}
			<p class="muted small">Put people in groups to see what the raid brings.</p>
		{:else}
			{#each shared.filter((s) => s.casters > 0 || s.key === 'armor') as s (s.key)}
				{#if SHARED_LABEL[s.key] && s.wanted > 0}
					<p class="muted small">{SHARED_LABEL[s.key](s.casters, s.wanted)}</p>
				{/if}
			{/each}
			{#each [['buff', 'Buffs'], ['debuff', 'Debuffs'], ['utility', 'Utility']] as const as [kind, title] (kind)}
				<section>
					<h4>{title}</h4>
					<ul>
						{#each byKind(kind) as c (c.effect.slug)}
							<li
								class={status(c)}
								title={[c.providers.length ? providerNames(c) : 'Nobody brings this', c.effect.note]
									.filter(Boolean)
									.join('. ')}
							>
								<span class="dot" aria-hidden="true"></span>
								<span class="name">
									{c.effect.name}
									{#if c.improved}<span class="tag">improved</span>{/if}
								</span>
								<span class="detail">{c.providers.length || 'none'}</span>
							</li>
						{/each}
					</ul>
				</section>
			{/each}
			<section>
				<h4>Group buffs</h4>
				<ul>
					{#each drawn as group (group)}
						{@const buffs = partyBuffs(group)}
						<li class="party">
							<span class="muted">Group {group}</span>
							{#each buffs as c (c.effect.slug)}
								<span
									class="buff"
									class:improved={c.improved}
									title={[providerNames(c), c.effect.note].filter(Boolean).join('. ')}
									>{c.effect.name}</span
								>
							{:else}
								<span class="muted">none</span>
							{/each}
						</li>
					{/each}
				</ul>
			</section>
		{/if}
	</aside>
</div>

<style>
	.builder {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 19rem;
		gap: var(--space-4);
		align-items: start;
	}

	@media (max-width: 60rem) {
		.builder {
			grid-template-columns: 1fr;
		}
	}

	/* Beside the groups, what the raid brings is no taller than they are and scrolls: sized to
	   nothing, it leaves the row to the groups, then fills it. Below them (narrow) it is as tall
	   as it is. */
	@media (min-width: 60.0625rem) {
		.coverage {
			align-self: stretch;
			height: 0;
			min-height: 100%;
			overflow-y: auto;
		}
	}

	.layout {
		display: flex;
		flex-direction: column;
		gap: var(--space-3);
	}

	.small {
		font-size: var(--text-sm);
	}

	h4 {
		margin: 0;
		font-size: var(--text-md);
	}

	.groups {
		/* People are picked up whole, never text-selected (a selection would be dragged along). */
		user-select: none;
		-webkit-user-select: none;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(13rem, 1fr));
		gap: var(--space-3);
	}

	.group-head {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: var(--space-2);
	}

	.hide {
		padding: 0;
		color: var(--grey-text);
		font: inherit;
		font-size: var(--text-xs);
		background: none;
		border: none;
		cursor: pointer;
	}

	.hide:hover {
		color: var(--foreground);
		text-decoration: underline;
	}

	/* Hidden from everyone but officers. */
	.group.hidden-group {
		border-style: dashed;
		opacity: 0.6;
	}

	.group-head .tag {
		margin-right: auto;
		padding: 0 4px;
		color: var(--grey-text);
		font-size: var(--text-xs);
		border: 1px solid var(--grey-surface);
		border-radius: var(--radius-sm);
	}

	.compact .groups {
		grid-template-columns: repeat(auto-fill, minmax(11.5rem, 1fr));
	}

	.group,
	.coverage {
		display: flex;
		flex-direction: column;
		gap: var(--space-2);
		padding: var(--space-3);
		background-color: var(--grey-bg);
		border: 1px solid var(--grey-surface);
		border-radius: var(--radius-lg);
	}

	ol,
	ul {
		display: flex;
		flex-direction: column;
		gap: var(--space-1);
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.slot {
		min-height: 2.25rem;
		border-radius: var(--radius-md);
	}

	.slot.target {
		outline: 1px dashed var(--grey-soft);
	}

	.empty {
		display: flex;
		align-items: center;
		width: 100%;
		height: 2.25rem;
		padding: 0 var(--space-2);
		color: var(--grey-text);
		font: inherit;
		font-size: var(--text-sm);
		background: none;
		border: 1px dashed var(--grey-surface);
		border-radius: var(--radius-md);
	}

	button.empty {
		cursor: pointer;
	}

	button.empty:hover {
		border-color: var(--grey-soft);
	}

	.person {
		display: flex;
		align-items: center;
		gap: var(--space-2);
		height: 2.25rem;
		padding: 0 var(--space-1) 0 var(--space-2);
		background-color: var(--background);
		border: 1px solid var(--grey-surface);
		border-left: 3px solid var(--class-color);
		border-radius: var(--radius-md);
	}

	.person[draggable='true'] {
		cursor: grab;
	}

	.person.selected {
		border-color: var(--accent-solid);
		box-shadow: 0 0 0 2px var(--accent-bg);
	}

	/* A drag under way: who was picked up fades where they stood, and the raid shows them where
	   they would land, and whoever they would swap with in their old place. */
	.person.origin {
		border-style: dashed;
		opacity: 0.4;
	}

	.person.landing {
		border-color: var(--accent-solid);
		box-shadow: 0 0 0 2px var(--accent-bg);
		animation: land 120ms ease-out;
	}

	.person.shifted {
		animation: land 120ms ease-out;
	}

	@keyframes land {
		from {
			transform: scale(0.94);
			opacity: 0.6;
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.person.landing,
		.person.shifted {
			animation: none;
		}
	}

	.who {
		flex: 1;
		overflow: hidden;
		color: var(--class-color);
		font-size: var(--text-md);
		font-weight: 600;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.plain {
		padding: 0;
		color: var(--grey-text);
		font: inherit;
		background: none;
		border: 0;
		cursor: pointer;
	}

	.remove {
		padding: 0 var(--space-1);
		font-size: var(--text-lg);
		line-height: 1;
	}

	.remove:hover {
		color: var(--red-text);
	}

	.coverage li.party {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 3px;
		font-size: var(--text-xs);
	}

	.party > .muted:first-child {
		min-width: 3.75rem;
	}

	.buff {
		padding: 0 5px;
		color: var(--green-text);
		background-color: var(--green-bg);
		border: 1px solid var(--green-soft);
		border-radius: var(--radius-sm);
	}

	.buff.improved {
		font-weight: 600;
	}

	.coverage {
		position: sticky;
		top: var(--space-4);
		gap: var(--space-3);
	}

	.roles {
		display: grid;
		grid-template-columns: repeat(2, 1fr);
		gap: var(--space-2);
	}

	.roles > span {
		display: flex;
		align-items: center;
		gap: var(--space-1);
	}

	.coverage section {
		gap: var(--space-1);
	}

	.coverage li {
		display: grid;
		grid-template-columns: auto 1fr auto;
		align-items: center;
		gap: var(--space-2);
		font-size: var(--text-sm);
	}

	.dot {
		width: 0.5rem;
		height: 0.5rem;
		border-radius: 50%;
	}

	.covered .dot {
		background-color: var(--green-text);
	}

	.missing .dot {
		background-color: var(--grey-soft);
	}

	.missing .name {
		color: var(--grey-text);
	}

	.tag {
		margin-left: var(--space-1);
		padding: 0 4px;
		color: var(--grey-text);
		font-size: var(--text-xs);
		border: 1px solid var(--grey-surface);
		border-radius: var(--radius-sm);
	}

	.detail {
		color: var(--grey-text);
		font-size: var(--text-xs);
		font-variant-numeric: tabular-nums;
	}
</style>
