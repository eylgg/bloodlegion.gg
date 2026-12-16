//! What the bot keeps in the server, as the site has it: a role for each access level (the leader,
//! officers, raiders, trials, members, friends; the public have none), and six categories that
//! follow the levels, each open to its level and the ones above it: Friends to everyone but the
//! public, Members to everyone but the public and the friends, and Trials (feedback on the
//! trials) to raiders and up, above Raiders. Three channels besides, at the top of the list in no category,
//! where only the leader and officers post:
//! #public-announcements, which everyone reads (and the site shows), #member-announcements, and
//! #raider-announcements, for the raiding roster. Under them #raid-helper, which the raiding roster
//! reads and only the Raid-Helper bot posts in (its sign-ups). And #wowhead-news, made by hand,
//! which everyone reads and nobody posts in: Wowhead's news reaches it by a follow.
//!
//! The bot hands out roles only when a superuser asks (`fix`); the role check (`check`) lists who
//! lacks theirs. Pure: the permission entries are worked out here, checked by `check`, and set by
//! `fix` when a superuser asks.

use serenity::all::{
    ChannelId, PermissionOverwrite, PermissionOverwriteType, Permissions, RoleId, UserId,
};

use crate::guild::Rank;

/// An access level, and the Discord role for it, highest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Access {
    Leader,
    Officer,
    Raider,
    Trial,
    Member,
    Friend,
}

impl Access {
    /// The roles that stand together at the top, no other role between them: Officer directly
    /// under Leader.
    pub const TOGETHER: [Access; 2] = [Access::Leader, Access::Officer];

    /// Whether the level's role should have Discord's Administrator permission: the leader and the
    /// officers run the server.
    pub fn is_administrator(self) -> bool {
        matches!(self, Access::Leader | Access::Officer)
    }

    /// The role's color, as `0xRRGGBB`: the game's item qualities, with blood red for the raiders
    /// and a faded one for the trials. The public, with no role, show in Discord's default.
    pub fn color(self) -> u32 {
        match self {
            Access::Leader => 0xFF8000,  // Legendary orange
            Access::Officer => 0xA335EE, // Epic purple
            Access::Raider => 0xC41F3B,  // Blood red
            Access::Trial => 0xDB7A88,   // Faded blood red
            Access::Member => 0x0070DD,  // Rare blue
            Access::Friend => 0x1EFF00,  // Uncommon green
        }
    }

    pub const ALL: [Access; 6] = [
        Access::Leader,
        Access::Officer,
        Access::Raider,
        Access::Trial,
        Access::Member,
        Access::Friend,
    ];

    /// The level a rank has; none for the public, who see what everyone does (`@everyone`).
    pub fn of(rank: Rank) -> Option<Access> {
        match rank {
            Rank::Leader => Some(Access::Leader),
            Rank::Officer => Some(Access::Officer),
            Rank::Raider => Some(Access::Raider),
            Rank::Trial => Some(Access::Trial),
            Rank::Member => Some(Access::Member),
            Rank::Friend => Some(Access::Friend),
            Rank::Public => None,
        }
    }

    /// The bot's key for the role (`discord_objects`).
    pub fn key(self) -> &'static str {
        match self {
            Access::Leader => "role:leader",
            Access::Officer => "role:officer",
            Access::Raider => "role:raider",
            Access::Trial => "role:trial",
            Access::Member => "role:member",
            Access::Friend => "role:friend",
        }
    }

    /// The role's name when the bot makes it; renaming it by hand afterwards is fine.
    pub fn role_name(self) -> &'static str {
        match self {
            Access::Leader => "Leader",
            Access::Officer => "Officer",
            Access::Raider => "Raider",
            Access::Trial => "Trial",
            Access::Member => "Member",
            Access::Friend => "Friend",
        }
    }
}

/// The ids of the roles, one per [`Access`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Roles(pub [RoleId; 6]);

impl Roles {
    pub fn get(&self, access: Access) -> RoleId {
        self.0[access as usize]
    }
}

/// Who a category is open to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Audience {
    /// Anyone in the server.
    Everyone,
    /// This level and the ones above it.
    AtLeast(Access),
}

/// A category the bot keeps.
pub struct Category {
    pub key: &'static str,
    pub name: &'static str,
    pub audience: Audience,
}

/// The bot's categories, top to bottom, the most closed first; made in this order, so they line up
/// that way in Discord.
pub const CATEGORIES: [Category; 6] = [
    Category {
        key: "category:officers",
        name: "Officers",
        audience: Audience::AtLeast(Access::Officer),
    },
    // Where raiders and up talk about the trials (feedback on them), so the trials don't see it.
    Category {
        key: "category:trials",
        name: "Trials",
        audience: Audience::AtLeast(Access::Raider),
    },
    Category {
        key: "category:raiders",
        name: "Raiders",
        audience: Audience::AtLeast(Access::Trial),
    },
    Category {
        key: "category:members",
        name: "Members",
        audience: Audience::AtLeast(Access::Member),
    },
    Category {
        key: "category:friends",
        name: "Friends",
        audience: Audience::AtLeast(Access::Friend),
    },
    Category {
        key: "category:public",
        name: "Public",
        audience: Audience::Everyone,
    },
];

/// A channel at the top of the list, in no category, so it stands apart: an announcements channel,
/// or #raid-helper. Read by `audience`, posted in by `posters`.
pub struct Announcements {
    pub key: &'static str,
    pub name: &'static str,
    pub audience: Audience,
    pub posters: Posters,
}

/// Who posts in one of the channels at the top.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Posters {
    /// The leader and officers.
    Officers,
    /// The Raid-Helper bot alone (see [`RAID_HELPER_BOT`]).
    RaidHelper,
}

/// The public one, which the site shows on its front page. Its key is the one #announcements had,
/// so the channel made under that name is this one, its posts kept.
pub const PUBLIC_ANNOUNCEMENTS: Announcements = Announcements {
    key: "channel:announcements",
    name: "public-announcements",
    audience: Audience::Everyone,
    posters: Posters::Officers,
};

pub const MEMBER_ANNOUNCEMENTS: Announcements = Announcements {
    key: "channel:member-announcements",
    name: "member-announcements",
    audience: Audience::AtLeast(Access::Member),
    posters: Posters::Officers,
};

pub const RAIDER_ANNOUNCEMENTS: Announcements = Announcements {
    key: "channel:raider-announcements",
    name: "raider-announcements",
    audience: Audience::AtLeast(Access::Trial),
    posters: Posters::Officers,
};

/// #raid-helper, where the Raid-Helper bot posts the raids' sign-ups: the raiding roster reads it
/// (and signs up with its buttons), and nobody else posts in it (the leader and officers still can:
/// they are Administrators, whom no entry stops).
pub const RAID_HELPER: Announcements = Announcements {
    key: "channel:raid-helper",
    name: "raid-helper",
    audience: Audience::AtLeast(Access::Trial),
    posters: Posters::RaidHelper,
};

/// The Raid-Helper bot's username, by which it is found among the server's bots.
pub const RAID_HELPER_BOT: &str = "Raid-Helper";

/// The channels at the top of the list, top to bottom: the announcements channels, the most closed
/// first, as the categories go, then #raid-helper.
pub const ANNOUNCEMENTS: [&Announcements; 4] = [
    &RAIDER_ANNOUNCEMENTS,
    &MEMBER_ANNOUNCEMENTS,
    &PUBLIC_ANNOUNCEMENTS,
    &RAID_HELPER,
];

/// #wowhead-news, which someone made by hand to follow Wowhead's news channel, so the bot knows it
/// by its name rather than keeping it. A follow posts through a webhook, which no permission entry
/// stops, so everyone reads it and nobody posts in it (the leader and officers still can: they are
/// Administrators, whom no entry stops either).
pub const WOWHEAD_NEWS: &str = "wowhead-news";

/// Where everything the bot keeps is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Layout {
    /// #public-announcements; `None` until it is made.
    pub announcements: Option<ChannelId>,
}

fn role(id: RoleId, allow: Permissions, deny: Permissions) -> PermissionOverwrite {
    PermissionOverwrite {
        allow,
        deny,
        kind: PermissionOverwriteType::Role(id),
    }
}

/// The permission entries the bot keeps on one of its categories. It sets only these, leaving any
/// others someone adds by hand. `everyone` is the server's @everyone role (its id is the server's).
/// None is for the bot itself: its role's Administrator permission lets it see and manage the
/// closed categories, as it does every channel.
pub fn category_overwrites(
    audience: Audience,
    roles: &Roles,
    everyone: RoleId,
) -> Vec<PermissionOverwrite> {
    let view = Permissions::VIEW_CHANNEL;
    match audience {
        Audience::Everyone => vec![role(everyone, view, Permissions::empty())],
        Audience::AtLeast(level) => {
            let mut overwrites = vec![role(everyone, Permissions::empty(), view)];
            overwrites.extend(
                Access::ALL
                    .into_iter()
                    .filter(|access| *access <= level)
                    .map(|access| role(roles.get(access), view, Permissions::empty())),
            );
            overwrites
        }
    }
}

/// Those of `wanted` (the bot's entries for a channel) that `actual` (the channel's entries now)
/// lacks or has otherwise: each is the bot's for one role or member, which it sets whole.
pub fn differing<'a>(
    wanted: &'a [PermissionOverwrite],
    actual: &[PermissionOverwrite],
) -> Vec<&'a PermissionOverwrite> {
    wanted
        .iter()
        .filter(|entry| {
            !actual.iter().any(|now| {
                now.kind == entry.kind && now.allow == entry.allow && now.deny == entry.deny
            })
        })
        .collect()
}

/// Whether `actual` (a channel's entries) has one for the bot itself, which it once kept on its
/// closed channels to see them; its role's Administrator permission does that now, so the entry
/// goes (`fix::fix_permissions`).
pub fn has_own_entry(actual: &[PermissionOverwrite], bot: UserId) -> bool {
    actual
        .iter()
        .any(|entry| entry.kind == PermissionOverwriteType::Member(bot))
}

const READ: Permissions = Permissions::VIEW_CHANNEL.union(Permissions::READ_MESSAGE_HISTORY);
const POST: Permissions = Permissions::SEND_MESSAGES
    .union(Permissions::SEND_MESSAGES_IN_THREADS)
    .union(Permissions::CREATE_PUBLIC_THREADS)
    .union(Permissions::CREATE_PRIVATE_THREADS);

/// #wowhead-news's permission entry: everyone reads it, and nobody posts (see [`WOWHEAD_NEWS`]).
pub fn news_overwrites(everyone: RoleId) -> Vec<PermissionOverwrite> {
    vec![role(everyone, READ, POST)]
}

/// What the Raid-Helper bot may do in #raid-helper: post its sign-ups, keep them up to date, and
/// ping for them.
const RAID_HELPER_BOT_ALLOW: Permissions = READ
    .union(POST)
    .union(Permissions::EMBED_LINKS)
    .union(Permissions::ATTACH_FILES)
    .union(Permissions::ADD_REACTIONS)
    .union(Permissions::USE_EXTERNAL_EMOJIS)
    .union(Permissions::MENTION_EVERYONE)
    .union(Permissions::MANAGE_MESSAGES)
    .union(Permissions::MANAGE_THREADS);

/// The permission entries of one of the channels at the top. `raid_helper` is the Raid-Helper
/// bot's user id, when it is in the server: #raid-helper has an entry for it then.
pub fn top_channel_overwrites(
    channel: &Announcements,
    roles: &Roles,
    everyone: RoleId,
    raid_helper: Option<UserId>,
) -> Vec<PermissionOverwrite> {
    match channel.posters {
        Posters::Officers => announcements_overwrites(channel.audience, roles, everyone),
        Posters::RaidHelper => {
            raid_helper_overwrites(channel.audience, roles, everyone, raid_helper)
        }
    }
}

/// #raid-helper's permission entries: its readers read it and nobody posts (or starts threads) but
/// the Raid-Helper bot.
pub fn raid_helper_overwrites(
    audience: Audience,
    roles: &Roles,
    everyone: RoleId,
    raid_helper: Option<UserId>,
) -> Vec<PermissionOverwrite> {
    let mut overwrites = match audience {
        Audience::Everyone => vec![role(everyone, READ, POST)],
        Audience::AtLeast(level) => {
            let mut overwrites = vec![role(everyone, Permissions::empty(), READ | POST)];
            overwrites.extend(
                Access::ALL
                    .into_iter()
                    .filter(|access| *access <= level)
                    .map(|access| role(roles.get(access), READ, POST)),
            );
            overwrites
        }
    };
    if let Some(bot) = raid_helper {
        overwrites.push(PermissionOverwrite {
            allow: RAID_HELPER_BOT_ALLOW,
            deny: Permissions::empty(),
            kind: PermissionOverwriteType::Member(bot),
        });
    }
    overwrites
}

/// An announcements channel's permission entries: its readers (by `audience`) read it, and only the
/// leader and officers post (or start threads). Its own, not a category's: it is in none.
pub fn announcements_overwrites(
    audience: Audience,
    roles: &Roles,
    everyone: RoleId,
) -> Vec<PermissionOverwrite> {
    let (read, post) = (READ, POST);
    let mut overwrites = match audience {
        Audience::Everyone => vec![role(everyone, read, post)],
        Audience::AtLeast(level) => {
            let mut overwrites = vec![role(everyone, Permissions::empty(), read | post)];
            overwrites.extend(
                Access::ALL
                    .into_iter()
                    .filter(|access| *access <= level)
                    .map(|access| role(roles.get(access), read, post)),
            );
            overwrites
        }
    };
    // The posters' entries come last and allow posting, overriding their reader entries' deny.
    for access in [Access::Leader, Access::Officer] {
        overwrites.retain(|o| o.kind != PermissionOverwriteType::Role(roles.get(access)));
        overwrites.push(role(roles.get(access), read | post, Permissions::empty()));
    }
    overwrites
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEADER: RoleId = RoleId::new(1);
    const OFFICER: RoleId = RoleId::new(2);
    const RAIDER: RoleId = RoleId::new(3);
    const TRIAL: RoleId = RoleId::new(4);
    const MEMBER: RoleId = RoleId::new(5);
    const FRIEND: RoleId = RoleId::new(6);
    const ROLES: Roles = Roles([LEADER, OFFICER, RAIDER, TRIAL, MEMBER, FRIEND]);
    const EVERYONE: RoleId = RoleId::new(100);
    const BOT: UserId = UserId::new(200);

    #[test]
    fn only_the_raid_helper_bot_posts_in_raid_helper() {
        let helper = UserId::new(300);
        let entries = top_channel_overwrites(&RAID_HELPER, &ROLES, EVERYONE, Some(helper));
        let entry = |kind| entries.iter().find(|o| o.kind == kind).unwrap();
        // Nobody but the raiding roster reads it.
        let everyone = entry(PermissionOverwriteType::Role(EVERYONE));
        assert!(everyone.deny.contains(READ | POST));
        for (role, reads) in [
            (LEADER, true),
            (OFFICER, true),
            (RAIDER, true),
            (TRIAL, true),
        ]
        .into_iter()
        .chain([(MEMBER, false), (FRIEND, false)])
        {
            let found = entries
                .iter()
                .find(|o| o.kind == PermissionOverwriteType::Role(role));
            assert_eq!(found.is_some(), reads);
            if let Some(found) = found {
                assert_eq!(found.allow, READ);
                assert!(found.deny.contains(POST), "nobody types there");
            }
        }
        let bot = entry(PermissionOverwriteType::Member(helper));
        assert!(bot.allow.contains(READ | POST | Permissions::EMBED_LINKS));
        // Without the bot in the server, no entry for it.
        let without = top_channel_overwrites(&RAID_HELPER, &ROLES, EVERYONE, None);
        assert_eq!(without.len(), entries.len() - 1);
        // The announcements channels are as before.
        assert_eq!(
            top_channel_overwrites(&RAIDER_ANNOUNCEMENTS, &ROLES, EVERYONE, Some(helper)),
            announcements_overwrites(RAIDER_ANNOUNCEMENTS.audience, &ROLES, EVERYONE)
        );
    }

    #[test]
    fn each_rank_has_its_role() {
        assert_eq!(Access::of(Rank::Leader), Some(Access::Leader));
        assert_eq!(Access::of(Rank::Officer), Some(Access::Officer));
        assert_eq!(Access::of(Rank::Raider), Some(Access::Raider));
        assert_eq!(Access::of(Rank::Trial), Some(Access::Trial));
        assert_eq!(Access::of(Rank::Member), Some(Access::Member));
        assert_eq!(Access::of(Rank::Friend), Some(Access::Friend));
        assert_eq!(Access::of(Rank::Public), None);
        for (n, access) in Access::ALL.into_iter().enumerate() {
            assert_eq!(ROLES.get(access), ROLES.0[n]);
        }
    }

    fn viewers(overwrites: &[PermissionOverwrite]) -> Vec<PermissionOverwriteType> {
        overwrites
            .iter()
            .filter(|o| o.allow.contains(Permissions::VIEW_CHANNEL))
            .map(|o| o.kind)
            .collect()
    }

    #[test]
    fn each_category_opens_to_its_level_and_those_above() {
        use PermissionOverwriteType::Role;
        let audience = |key: &str| CATEGORIES.iter().find(|c| c.key == key).unwrap().audience;

        let public = category_overwrites(audience("category:public"), &ROLES, EVERYONE);
        assert_eq!(viewers(&public), vec![Role(EVERYONE)]);

        let raiders = category_overwrites(audience("category:raiders"), &ROLES, EVERYONE);
        assert!(
            raiders
                .iter()
                .any(|o| o.kind == Role(EVERYONE) && o.deny.contains(Permissions::VIEW_CHANNEL))
        );
        assert_eq!(
            viewers(&raiders),
            vec![Role(LEADER), Role(OFFICER), Role(RAIDER), Role(TRIAL)]
        );

        let officers = category_overwrites(audience("category:officers"), &ROLES, EVERYONE);
        assert_eq!(viewers(&officers), vec![Role(LEADER), Role(OFFICER)]);

        // Feedback on the trials: raiders and up, not the trials themselves.
        let trials = category_overwrites(audience("category:trials"), &ROLES, EVERYONE);
        assert_eq!(
            viewers(&trials),
            vec![Role(LEADER), Role(OFFICER), Role(RAIDER)]
        );
        let order: Vec<_> = CATEGORIES.iter().map(|c| c.name).collect();
        assert_eq!(
            order,
            [
                "Officers", "Trials", "Raiders", "Members", "Friends", "Public"
            ]
        );

        let members = category_overwrites(audience("category:members"), &ROLES, EVERYONE);
        assert_eq!(
            viewers(&members),
            vec![
                Role(LEADER),
                Role(OFFICER),
                Role(RAIDER),
                Role(TRIAL),
                Role(MEMBER)
            ]
        );

        // Everyone but the public; the friends see it, and not Members above.
        let friends = category_overwrites(audience("category:friends"), &ROLES, EVERYONE);
        assert!(
            friends
                .iter()
                .any(|o| o.kind == Role(EVERYONE) && o.deny.contains(Permissions::VIEW_CHANNEL))
        );
        assert_eq!(
            viewers(&friends),
            vec![
                Role(LEADER),
                Role(OFFICER),
                Role(RAIDER),
                Role(TRIAL),
                Role(MEMBER),
                Role(FRIEND)
            ]
        );
    }

    #[test]
    fn finds_the_entries_that_differ() {
        let public = category_overwrites(Audience::Everyone, &ROLES, EVERYONE);
        assert!(differing(&public, &public).is_empty());
        assert_eq!(differing(&public, &[]).len(), 1);
        // @everyone's entry there, but denying the view instead.
        let wrong = role(EVERYONE, Permissions::empty(), Permissions::VIEW_CHANNEL);
        assert_eq!(differing(&public, &[wrong]), vec![&public[0]]);
        // An entry of someone else's is no matter.
        let extra = role(
            RoleId::new(42),
            Permissions::VIEW_CHANNEL,
            Permissions::empty(),
        );
        assert!(differing(&public, &[public[0].clone(), extra]).is_empty());
    }

    #[test]
    fn the_bot_keeps_no_entry_for_itself() {
        for category in &CATEGORIES {
            let entries = category_overwrites(category.audience, &ROLES, EVERYONE);
            assert!(!has_own_entry(&entries, BOT), "{}", category.name);
        }
        for channel in ANNOUNCEMENTS {
            let entries = announcements_overwrites(channel.audience, &ROLES, EVERYONE);
            assert!(!has_own_entry(&entries, BOT), "{}", channel.name);
        }
        let old = PermissionOverwrite {
            allow: Permissions::VIEW_CHANNEL,
            deny: Permissions::empty(),
            kind: PermissionOverwriteType::Member(BOT),
        };
        assert!(has_own_entry(&[old], BOT));
    }

    #[test]
    fn only_the_leader_and_officers_post_announcements() {
        let entry = |overwrites: &[PermissionOverwrite], id| {
            overwrites
                .iter()
                .find(|o| o.kind == PermissionOverwriteType::Role(id))
                .cloned()
        };
        let public = announcements_overwrites(Audience::Everyone, &ROLES, EVERYONE);
        let everyone = entry(&public, EVERYONE).unwrap();
        assert!(everyone.allow.contains(Permissions::VIEW_CHANNEL));
        assert!(everyone.deny.contains(Permissions::SEND_MESSAGES));

        let raider = announcements_overwrites(RAIDER_ANNOUNCEMENTS.audience, &ROLES, EVERYONE);
        assert!(
            entry(&raider, EVERYONE)
                .unwrap()
                .deny
                .contains(Permissions::VIEW_CHANNEL)
        );
        let trial = entry(&raider, TRIAL).unwrap();
        assert!(trial.allow.contains(Permissions::VIEW_CHANNEL));
        assert!(trial.deny.contains(Permissions::SEND_MESSAGES));
        assert_eq!(entry(&raider, MEMBER), None);
        assert_eq!(entry(&raider, FRIEND), None);

        let member = announcements_overwrites(MEMBER_ANNOUNCEMENTS.audience, &ROLES, EVERYONE);
        assert!(
            entry(&member, MEMBER)
                .unwrap()
                .allow
                .contains(Permissions::VIEW_CHANNEL)
        );
        assert_eq!(entry(&member, FRIEND), None);

        let news = news_overwrites(EVERYONE);
        assert_eq!(news.len(), 1);
        assert!(news[0].allow.contains(Permissions::VIEW_CHANNEL));
        assert!(news[0].deny.contains(Permissions::SEND_MESSAGES));

        for overwrites in [&public, &member, &raider] {
            for poster in [LEADER, OFFICER] {
                let poster = entry(overwrites, poster).unwrap();
                assert!(poster.allow.contains(Permissions::SEND_MESSAGES));
                assert!(poster.deny.is_empty());
            }
        }
    }
}
