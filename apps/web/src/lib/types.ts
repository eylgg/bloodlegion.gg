export type User = {
	id: number;
	username: string;
	is_superuser: boolean;
	disabled: boolean;
	/** The primary email, or null: a Battle.net account has none. */
	email: string | null;
	is_email_verified: boolean;
	is_email_federated: boolean;
	first_name: string | null;
	last_name: string | null;
	guild_rank: Rank;
	created_at: string;
	updated_at: string;
};

export type LoginProvider =
	| { kind: 'local' }
	/**
	 * `multiple_connections_allowed`: a member may link more than one account there (Battle.net).
	 * `connection_only`: accounts there are only linked from the profile, never a way to sign in
	 * (Discord). `registration_allowed`: signing in there can make a new account; the front page
	 * offers only these (Battle.net).
	 */
	| {
			kind: 'oauth2';
			slug: string;
			name: string;
			multiple_connections_allowed: boolean;
			connection_only: boolean;
			registration_allowed: boolean;
	  };

/** The Discord bot's settings, as a superuser sees them: never the token, only whether one is set. */
export type DiscordSettings = {
	/** A string: Discord ids do not fit a JavaScript number. */
	guild_id: string | null;
	has_bot_token: boolean;
};

/** A roster the Blood Legion client sent, from `GET /api/admin/rosters`, latest first. */
/** A character a Battle.net listing linked or added, from `GET /api/admin/battlenet-characters`. */
/** A sign-in account linked to a member. */
export type Connection = {
	/** The provider's slug, such as `battlenet` or `discord`. */
	provider: string;
	provider_name: string;
	subject: string;
	/** How the provider names the account (a BattleTag, a Discord username), when it said. */
	label: string | null;
	/** Null while connected. */
	disconnected_at: string | null;
};

/** An account on the superusers' users page. */
export type AdminAccount = {
	id: number;
	username: string;
	first_name: string | null;
	last_name: string | null;
	guild_rank: Rank;
	is_superuser: boolean;
	disabled: boolean;
	/** Every character linked to them, main first, then guilded ones. */
	characters: {
		first_name: string;
		last_name: string;
		class: string;
		level: number;
		is_main: boolean;
		/** Named by the latest roster upload of the guild. */
		in_guild: boolean;
	}[];
	/** Every sign-in account ever linked, connected ones first. */
	connections: Connection[];
	created_at: string;
};

/** The guild as the latest roster upload saw it. */
/** A rank in game as roster uploads saw it, and the site rank it stands for (null: not compared). */
export type GameRank = {
	/** The game's number for it: 0 is the guild master. */
	rank: number;
	/** Its name in game, from the latest upload that sent it. */
	name: string | null;
	site_rank: Rank | null;
	characters: number;
};

/** A member whose site rank is not the one their characters have in game. */
export type RankMismatch = {
	user_id: number;
	username: string;
	rank: Rank;
	/** The highest site rank their characters in the guild stand for; null when none is in it. */
	expected: Rank | null;
	characters: {
		first_name: string;
		last_name: string;
		class: string;
		guild_rank: number | null;
		guild_rank_name: string | null;
	}[];
};

/** A character as the superusers' characters page shows it, guilded or not. */
export type AdminCharacter = {
	id: number;
	first_name: string;
	last_name: string;
	class: string;
	race: string | null;
	level: number;
	/** Who plays it; null for an unclaimed one. */
	user_id: number | null;
	username: string | null;
	is_main: boolean;
	/** Named by the latest roster upload of the guild. */
	in_guild: boolean;
	/** Its rank in the guild in game by number (0 the guild master), and that rank's name. */
	guild_rank: number | null;
	guild_rank_name: string | null;
	/** When a Battle.net sign-in last listed it; null if none has. */
	battlenet_seen_at: string | null;
	created_at: string;
};

export type RosterStanding = {
	/** The latest upload that decides who is in the guild; null before any did. */
	latest: {
		id: number;
		created_at: string;
		username: string | null;
		members: number;
		matched: number;
	} | null;
	/** Characters on the site in the guild, and on the site at all. */
	in_guild: number;
	characters: number;
};

/** What reading one Battle.net account's characters did. */
export type BattlenetRead = {
	account: string | null;
	synced: {
		listed: number;
		linked: number;
		added: number;
		claimed: number;
		removed: number;
	} | null;
	error: string | null;
};

export type BattlenetCharacter = {
	id: number;
	/** The Battle.net account's BattleTag. */
	account: string | null;
	/** Who plays it on the site; null before the account's member picks a username. */
	username: string | null;
	first_name: string;
	last_name: string;
	class: string;
	race: string | null;
	/** Null while nobody has recorded it. */
	sex: Sex | null;
	/** Null while nobody knows it. */
	ruleset: Ruleset | null;
	level: number;
	/** Named by the guild's latest roster upload. */
	in_guild: boolean;
	/** When Battle.net last listed it; null once it stopped. */
	seen_at: string | null;
};

/** A roster member an upload could not add and the site still lacks, for superusers to add. */
export type NotAddedMember = {
	/** As the roster shows it. */
	name: string;
	level: number;
	/** The class as the roster shows it ("Warrior"). */
	class: string | null;
	/** When the latest upload naming it was sent. */
	seen_at: string;
};

/** One character as the armory check found it, from `POST /api/admin/armory-check`. */
export type ArmoryChecked = {
	id: number;
	first_name: string;
	last_name: string;
	class: string;
	/** Its level on the site: the armory shows no character below `ARMORY_MIN_LEVEL`. */
	level: number;
	/** Whether the armory has a character of its name. */
	found: boolean;
	armory: {
		level: number | null;
		class: string | null;
		race: string | null;
		sex: Sex | null;
		ruleset: Ruleset | null;
		guild: string | null;
	} | null;
	/** Where the site has something the armory disagrees with. */
	differences: { field: string; site: string; armory: string }[];
	/** What filling in took from the armory: race, sex, level. */
	filled: string[];
	/** Why the lookup failed, when it did (not "no such character"). */
	error: string | null;
};

export type RosterUpload = {
	id: number;
	/** Who sent it; null once their account is gone. */
	username: string | null;
	created_at: string;
	/** How many members it named, and how many of those matched a character. */
	members: number;
	matched: number;
	unmatched: { name: string; level: number; class: string | null }[];
	/** The characters it changed, by name. */
	changes: RosterChange[];
	/** The members it added as characters (`revealed`: a hidden one brought out, which only uploads
	 * from before characters stopped being hidden did). */
	added: {
		character_id: number;
		first_name: string;
		last_name: string;
		class: string;
		revealed: boolean;
	}[];
	undone_at: string | null;
	undone_by: string | null;
};

/** A character a roster upload changed. */
export type RosterChange = {
	character_id: number;
	first_name: string;
	last_name: string;
	class: string;
	old_level: number;
	old_reached_60_at: string | null;
	new_level: number;
	new_reached_60_at: string | null;
	/** Still as the upload left it, so undoing it puts it back. */
	current: boolean;
};

/** How the Discord bot and server stand, for a superuser (the backend's `discord::check`). */
export type DiscordOverview = {
	/** Whether both the bot's token and the server are set. */
	set_up: boolean;
	/** What the bot last said about itself. */
	status: {
		bot_user: string | null;
		/** `null` while it is not running. */
		running_since: string | null;
		/** Written every few seconds while it runs. */
		seen_at: string | null;
		/** When it last checked its roles and categories. */
		checked_at: string | null;
		last_error: string | null;
		last_error_at: string | null;
	};
	/** The posts stored from #public-announcements. */
	posts: { stored: number; latest: string | null };
	/** `null` when the bot is not set up or Discord could not be read (`failure` says why). */
	report: DiscordReport | null;
	failure: string | null;
};

export type DiscordReport = {
	server_name: string;
	people: number;
	bots: number;
	/** Members who linked Discord, and how many of them are in the server. */
	linked: number;
	linked_in_server: number;
	/**
	 * The bot's roles, top first: its key (`role:member`), its Discord id (a string; `null` when the
	 * server lacks it), who holds it, and how many linked members' ranks call for it.
	 */
	roles: {
		key: string;
		id: string | null;
		name: string;
		expected_name: string;
		holders: number;
		linked: number;
		/** Whether it has Discord's Administrator permission, and whether it should (Leader, Officer). */
		administrator: boolean;
		wants_administrator: boolean;
		/** Its color now (`#rrggbb`), null for Discord's default; and the one its level should have. */
		color: string | null;
		expected_color: string;
	}[];
	/** Whether the bot's roles stand in that order in Discord's list. */
	roles_in_order: boolean;
	/**
	 * The bot's own highest role: the server's roles above it (top first; none at the top), whether
	 * the member list shows it separately, and whether anyone may mention it (it should not be).
	 */
	bot_role: {
		id: string;
		name: string;
		above: string[];
		shown_separately: boolean;
		mentionable: boolean;
	} | null;
	/** The bot's roles not below its own highest role, which it cannot move or give. */
	roles_out_of_reach: string[];
	/** Whether the bot has Administrator, without which it cannot give it to a role. */
	bot_is_administrator: boolean;
	/**
	 * The server's roles besides the bot's, `@everyone`, and those integrations keep, top first, with
	 * how many people hold each: one of the bot's roles can be given to all of them.
	 */
	other_roles: { id: string; name: string; holders: number }[];
	/** The bot's categories, in the order it keeps them. */
	categories: { id: string | null; name: string; channels: number }[];
	categories_in_order: boolean;
	/**
	 * The channels at the top (the announcements channels, then #raid-helper), top first: the name each should have, its id (`null` when
	 * missing), its name now when that differs (`named`), and the category it is in, if any.
	 */
	announcements: {
		name: string;
		id: string | null;
		named: string | null;
		category: string | null;
	}[];
	/** Whether those at the top of the list stand in that order. */
	announcements_in_order: boolean;
	/** Whether the Raid-Helper bot is in the server: #raid-helper has an entry for it only then. */
	raid_helper_in_server: boolean;
	/**
	 * The bot's permission entries on its categories and announcements channels, categories first,
	 * then #wowhead-news's:
	 * whose are missing or set otherwise (`differing`: `@everyone`, a role's name, or "the bot").
	 * `null` until the server has all the bot's roles.
	 */
	permissions: { id: string; name: string; category: boolean; differing: string[] }[] | null;
	/** Channels in the bot's categories not synced with them (permissions of their own). */
	/** `differences`: how its entries differ from the category's, one line each. */
	unsynced: { id: string; name: string; category: string; differences: string[] }[];
	/** Linked members out of line: not in the server, lacking their role, or holding another. */
	members: {
		username: string;
		rank: Rank;
		discord_id: string;
		/** `null` when they are not in the server. */
		discord_name: string | null;
		/** The role their rank calls for, as the server names it; `null` for the public. */
		role: string | null;
		has_role: boolean;
		other_roles: string[];
		/** A placeholder's rank, not a linked member's; `username` is then their Discord name. */
		placeholder: boolean;
	}[];
	/** People in the server holding one of the bot's roles with no linked account. */
	/** Every placeholder rank: one held for a Discord account until it is linked to a site account. */
	placeholders: { discord_id: string; discord_name: string; rank: Rank; in_server: boolean }[];
	/** In the server with one of the bot's roles and neither a linked account nor a placeholder. */
	unlinked: { discord_id: string; discord_name: string; roles: string[] }[];
	/** How many roles a purge would take from them (Leader and Officer are left). */
	purge: number;
	/** Everyone in the server, grouped by how they stand with the site, each group by name. */
	everyone: {
		linked: DiscordPerson[];
		/** Not linked, holding one of the bot's roles. */
		unlinked_ours: DiscordPerson[];
		/** Not linked, holding only the server's other roles. */
		unlinked_others: DiscordPerson[];
		no_roles: DiscordPerson[];
		bots: DiscordPerson[];
	};
};

/** Someone in the Discord server: their linked site account, if any, and their roles, top first. */
export type DiscordPerson = {
	discord_id: string;
	discord_name: string;
	/** Their placeholder rank, when they are linked to no one and have one. */
	placeholder: Rank | null;
	username: string | null;
	roles: string[];
};

/** A post from the Discord server's #public-announcements, rendered by the backend. */
export type Announcement = {
	/** The Discord message id: a string, as it does not fit a JavaScript number. */
	id: string;
	author: string;
	/** Safe to put on the page: the backend escapes all of the post. */
	html: string;
	posted_at: string;
	edited_at: string | null;
	/** Hidden from the site by a superuser; only superusers are sent these. */
	hidden: boolean;
};

export type LoginOptions = {
	providers: LoginProvider[];
};

export type ProviderConnection = {
	kind: 'oauth2';
	slug: string;
	name: string;
	connected: boolean;
};

export type AuthMethods = {
	local_enabled: boolean;
	password_set: boolean;
	providers: ProviderConnection[];
};

export type SessionInfo = {
	id: number;
	created_at: string;
	last_used_at: string;
	ip_address: string;
	user_agent: string | null;
	is_current: boolean;
};

/** A first sign-in through a provider that asserted no usable username: the person picks one. */
export type Registration = {
	provider_slug: string;
	provider_name: string;
	/** How the provider identifies the person (e.g. a BattleTag), for the page to say who it is. */
	identity: string | null;
	/** A username to prefill, derived from `identity`, or null when nothing usable was asserted. */
	suggestion: string | null;
};

/** A spec's place in a raid: the in-game tank and healer, with damage split by range. */
export type Role = 'tank' | 'healer' | 'melee' | 'ranged';

export type Spec = { slug: string; name: string; roles: Role[] };

/** A talent that changes what a character brings a raid; `tree` is the spec slug it sits in. */
export type Talent = { slug: string; name: string; tree: string };

/** A WoW: Forever class, from `GET /api/wow/classes`; `color` is the official class color. */
export type WowClass = {
	slug: string;
	name: string;
	color: string;
	specs: Spec[];
	/** The notable talents, Classic's until Forever's are known. */
	talents: Talent[];
};

export type Faction = 'alliance' | 'horde';

/** A WoW: Forever race, from `GET /api/wow/races`: Classic's eight and the two Skyborne. */
export type Race = { slug: string; name: string; faction: Faction };

/** A character's sex, which picks its race's portrait (none shows without one). */
export type Sex = 'female' | 'male';

/** A WoW: Forever ruleset, which it has instead of realms. */
export type Ruleset = 'normal' | 'pvp' | 'roleplay' | 'roleplay-pvp' | 'hardcore';

/* --- the guild --- */

/** A guild rank, highest first (see `RANKS`). Leaders and officers run the guild's records. */
export type Rank = 'leader' | 'officer' | 'raider' | 'trial' | 'member' | 'friend' | 'public';

/** One account at a provider linked to the signed-in member, from `GET /api/auth/linked-accounts`. */
export type LinkedAccount = {
	id: number;
	provider_slug: string;
	provider_name: string;
	/** How the provider names the account (a BattleTag), when it said. */
	identity: string | null;
	can_unlink: boolean;
	linked_at: string;
};

/** A WoW: Forever character: a first and a last name, no realm. */
export type GuildCharacter = {
	id: number;
	/** The member who plays it; null for an unclaimed character (a pug). */
	user_id: number | null;
	username: string | null;
	first_name: string;
	last_name: string;
	class: string;
	/** Its race's slug, or null while nobody has recorded it. */
	race: string | null;
	/** Null while nobody has recorded it. */
	sex: Sex | null;
	/** Null while nobody knows it: Battle.net does not say, so a character a sign-in added has
	 * none until the armory does. */
	ruleset: Ruleset | null;
	/** 1 to 60, as an officer last recorded it. */
	level: number;
	/** When it reached 60, or null below it: of two at 60, the earlier got there first. */
	reached_60_at: string | null;
	is_main: boolean;
	/** Named by the guild's roster (an addon upload): counts like a member's even while nobody plays it. */
	in_guild: boolean;
	/** The guild and rank in game the latest roster upload saw it with: the game's number for the
	 * rank (0 the guild master), as the armory has it. Both null while no upload of the guild named it. */
	guild: string | null;
	guild_rank: number | null;
	/** That rank's name in game ("Officer"), when an upload has sent it. */
	guild_rank_name: string | null;
	/** The specs it plays, its main (if it has one) first. */
	specs: CharacterSpec[];
	created_at: string;
	updated_at: string;
};

/** A spec a character plays, with the notable talents it takes there. */
export type CharacterSpec = { spec: string; talents: string[]; is_main: boolean };

/** `PUT /api/characters/{id}/specs`: every spec it plays, and its main (or none). */
export type SpecsInput = { specs: { spec: string; talents: string[] }[]; main: string | null };

export type GuildCharacterInput = {
	first_name: string;
	last_name: string;
	class: string;
	/** Its race's slug, or null for none recorded. Sent with every save: leaving it out clears it. */
	race: string | null;
	/** Null while nobody has recorded it. */
	sex: Sex | null;
	/** Omit to keep the one it has; a new character without one has none (unknown). */
	ruleset?: Ruleset;
	/** 1 to 60. */
	level: number;
	/** When it reached 60, from the screenshot: null keeps the time it has (or is now). */
	reached_60_at?: string | null;
	is_main: boolean;
	/** Officers only: omit for yourself, a member's id, or null for an unclaimed character. */
	user_id?: number | null;
};

export type Member = {
	id: number;
	username: string;
	guild_rank: Rank;
	characters: GuildCharacter[];
};

export type Note = { character_id: number; body: string; updated_at: string };

export type NoteListing = {
	character_id: number;
	first_name: string;
	last_name: string;
	class: string;
	username: string;
	body: string;
	updated_at: string;
};

export type CharacterDetail = {
	character: GuildCharacter;
	raids_attended: number;
	loot: LootEntry[];
	note: Note | null;
	can_edit: boolean;
	can_write_note: boolean;
};

/* --- raids and loot --- */

export type Zone = { slug: string; name: string; size: number };

export type Boss = { id: number; zone: string; name: string };

export type Quality = 'poor' | 'common' | 'uncommon' | 'rare' | 'epic' | 'legendary';

export type Item = {
	id: number;
	name: string;
	quality: Quality;
	game_item_id: number | null;
	/** Its icon in the item mirror, when the mirror has it. */
	icon: string | null;
	/** How many times it has been won. */
	drops: number;
};

/** An item in the mirror of the game's item database, from `GET /api/game-items`. */
export type GameItemSummary = {
	id: number;
	name: string;
	/** The game's quality, lowercased; poor through legendary in Classic. */
	quality: string;
	item_level: number;
	required_level: number;
	slot: string;
	item_subclass: string;
	icon: string | null;
	/** The guild's item for it, once won (or added by an officer). */
	guild_item_id: number | null;
	/** How many times the guild has won it. */
	drops: number;
};

/** A page of the item mirror, from `GET /api/game-items`. */
export type GameItemPage = { items: GameItemSummary[]; total: number };

/** One display line of the game's tooltip data. */
type Display = { display_string: string; color?: { r: number; g: number; b: number } };

/**
 * The tooltip, as Blizzard's Game Data API gives it (`preview_item`): the game's own display
 * strings. Only the fields the tooltip draws are typed.
 */
export type ItemPreview = {
	name?: string;
	binding?: { name: string };
	unique_equipped?: string;
	inventory_type?: { type: string; name: string };
	item_subclass?: { name: string };
	is_subclass_hidden?: boolean;
	armor?: { display: Display };
	shield_block?: { display: Display };
	weapon?: {
		damage?: { display_string: string };
		attack_speed?: { display_string: string };
		dps?: { display_string: string };
	};
	stats?: { display: Display; is_negated?: boolean }[];
	spells?: { description?: string }[];
	requirements?: Record<string, { display_string?: string } | undefined>;
	durability?: { display_string: string };
	set?: {
		display_string: string;
		items: { item: { id: number; name: string } }[];
		effects: { display_string: string; required_count: number }[];
	};
	description?: string;
	sell_price?: {
		display_strings: { header: string; gold: string; silver: string; copper: string };
	};
};

export type GameItem = GameItemSummary & {
	preview: ItemPreview | null;
};

/** The guild's settings: the zone raids are scheduled in, and when they usually start there. */
export type GuildSettings = {
	/** An IANA name, `America/New_York`. */
	time_zone: string;
	/** `20:00`. */
	default_raid_time: string;
	/** The faction the guild plays: its races come first when picking one. */
	faction: Faction;
	/** The guild's realm's ruleset, which the characters a roster upload names take when nobody
	 * knows theirs; null while unset. */
	ruleset: Ruleset | null;
	/** The guild's name in game, `BL`: roster uploads from a guild of another name are turned down. */
	guild_name: string;
};

/** One raiding week: `[starts_at, ends_at)`. Week 1 runs from the release to the first reset. */
export type Week = { number: number; starts_at: string; ends_at: string };

/** When the raids open and how the weeks reset, from `GET /api/raids/calendar`. */
export type Calendar = {
	/** The release as its own zone's clock reads it, e.g. `2026-12-09T18:00:00`. */
	release_local: string;
	release_time_zone: string;
	release_at: string;
	reset_weekday: string;
	/** `15:00`: the reset is fixed in UTC, so its local time moves with daylight saving. */
	reset_time_utc: string;
	current_week: Week | null;
	/** Weeks 1 through the current one. */
	weeks: Week[];
};

/** `GET /api/raids/weeks/{number}`: a raid week and when its raids start unless said otherwise. */
export type WeekPlan = {
	week: Week;
	/** The week's first evening at the guild's default raid time, on the guild's clock. */
	default_start_local: string;
};

export type Raid = {
	id: number;
	zone: string;
	/** When it starts, as `time_zone`'s clock reads it (`2026-12-09T20:00`): what was scheduled. */
	starts_local: string;
	time_zone: string;
	/** The same moment as an instant. */
	starts_at: string;
	/** The groups hidden from everyone but officers (their people are left out for others). */
	hidden_groups: number[];
	attendee_count: number;
	loot_count: number;
	/** Null before the release. */
	week: Week | null;
};

export type Attendee = {
	character_id: number;
	user_id: number | null;
	username: string | null;
	first_name: string;
	last_name: string;
	class: string;
	is_main: boolean;
	/** The specs the character plays, its main first. */
	specs: CharacterSpec[];
	/** Where they stand: a group, and a slot in it. */
	group_number: number;
	slot: number;
	/** The spec they play that night; null for their main (or their only one). */
	spec: string | null;
};

/** One attendee's place, as `PUT /api/raids/{id}/layout` takes it. */
export type Placement = {
	character_id: number;
	group_number: number;
	slot: number;
	spec: string | null;
};

/** Who provides an effect: a class, while playing a spec or with a talent if named. */
export type EffectProvider = { class: string; spec: string | null; talent: string | null };

/** A buff, debuff, or utility a raid can bring, from `GET /api/raids/effects`. */
export type Effect = {
	slug: string;
	name: string;
	kind: 'buff' | 'debuff' | 'utility';
	/** The whole raid, or only the provider's own group. */
	scope: 'raid' | 'party';
	category: string;
	providers: EffectProvider[];
	improved_by: EffectProvider[];
	/** Effects sharing a key compete for the same casters (blessings, auras, curses). */
	exclusive: string | null;
	note: string | null;
};

/** One item won. No boss for trash; no character when nobody took it (disenchanted, banked). */
export type LootEntry = {
	id: number;
	raid_id: number;
	zone: string;
	raid_starts_local: string;
	raid_time_zone: string;
	raid_starts_at: string;
	boss_id: number | null;
	boss_name: string | null;
	item_id: number;
	item_name: string;
	item_quality: Quality;
	game_item_id: number | null;
	item_icon: string | null;
	character_id: number | null;
	first_name: string | null;
	last_name: string | null;
	class: string | null;
	raid_week: number | null;
};

export type RaidDetail = { raid: Raid; attendees: Attendee[]; loot: LootEntry[] };

/** An item a boss drops: how often it was recorded from the boss (0 when only planned). */
export type BossDrop = {
	item_id: number;
	item_name: string;
	item_quality: Quality;
	game_item_id: number | null;
	item_icon: string | null;
	count: number;
};

/** An item a boss drops, for the fields that name its loot: its loot table first, then others. */
export type BossItem = {
	/** Always set for a loot table drop. */
	game_item_id: number | null;
	/** The guild's item, once won or planned. */
	item_id: number | null;
	name: string;
	quality: Quality;
	icon: string | null;
	item_level: number | null;
	slot: string | null;
	item_subclass: string | null;
	/** How often the guild has won it from this boss. */
	count: number;
	/** Whether the boss's loot table lists it. */
	listed: boolean;
};

/** One drop of a boss's loot table: an item id `data/raids.json` lists, from the item mirror. */
export type TableDrop = {
	game_item_id: number;
	/** The mirror's name; `#18563` until the mirror has the item. */
	name: string;
	quality: Quality;
	item_level: number | null;
	slot: string | null;
	item_subclass: string | null;
	icon: string | null;
	/** The guild's item, once won. */
	item_id: number | null;
	/** How often the guild has won it from this boss. */
	count: number;
};

export type BossDetail = {
	boss: Boss;
	table: TableDrop[];
	kills: number;
	drops: BossDrop[];
	loot: LootEntry[];
};

export type ItemDetail = { item: Item; loot: LootEntry[] };

/** A character in line for an item, in a loot priority. */
export type InLine = {
	character_id: number;
	user_id: number | null;
	username: string | null;
	first_name: string;
	last_name: string;
	class: string;
	/** What they want it for ("dm"). */
	note: string | null;
	/** Whether they have won the item already. */
	received: boolean;
};

/**
 * The officers' plan for an item a zone drops, or a kind of item (`label`, "caster trinket"):
 * who is in line for it, first to last. From `GET /api/loot-priorities`, officers only.
 */
export type LootPriority = {
	id: number;
	zone: string;
	boss_id: number | null;
	boss_name: string | null;
	label: string | null;
	item_id: number | null;
	item_name: string | null;
	item_quality: Quality | null;
	game_item_id: number | null;
	item_icon: string | null;
	characters: InLine[];
};

export type Question = {
	id: number;
	title: string;
	body: string;
	yes: number;
	no: number;
	/** The signed-in member's own answer. */
	answer: boolean | null;
	created_at: string;
};

export type QuestionDetail = {
	question: Question;
	/** Who said what; officers only. */
	answers: { user_id: number; username: string; choice: boolean; updated_at: string }[] | null;
};

/** An hour someone can raid: free, or maybe. An hour not listed is not free. */
export type Availability = 'free' | 'maybe';

/** An hour of the weekly pattern: ISO weekday (1 is Monday) and hour on the guild's clock (below
 * 6 is the night after the weekday: 1 AM Thursday is Wednesday's `1`). */
export type WeeklyHour = { weekday: number; hour: number; state: Availability };

export type DayHour = { hour: number; state: Availability };

/** A date someone marked: it replaces their weekly pattern that day, its unlisted hours not free. */
export type AvailabilityDay = { date: string; hours: DayHour[] };

/** `GET /api/availability/self`: the caller's pattern, and the dates they marked from yesterday. */
export type Schedule = { weekly: WeeklyHour[]; days: AvailabilityDay[] };

/** A member's availability, for officers (`GET /api/availability`). */
export type PlayerSchedule = Schedule & { user_id: number; username: string; guild_rank: Rank };
