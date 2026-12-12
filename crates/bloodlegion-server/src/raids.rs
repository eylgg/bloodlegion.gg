//! Raids and loot, ported from the old site's loot tracker. A raid is one night in a zone: the
//! characters who came (at most the zone's size) and the loot they won, boss by boss. Bosses and
//! items are entered by officers as the guild meets them, since Forever's raids are new and there
//! is no database of their encounters to load.
//!
//! Everyone signed in reads; officers write.

pub mod api;
pub mod calendar;
pub mod catalog;
mod db;
pub mod effects;
pub mod priorities;
pub mod seed;

use sqlx::PgPool;
use time::{OffsetDateTime, PrimitiveDateTime, serde::iso8601};

use crate::users::UserId;
use crate::{Error, Problem, Result};

pub use api::router;

#[derive(Debug, thiserror::Error, Problem)]
pub enum RaidError {
    #[error("unknown zone")]
    #[problem(
        status = UNPROCESSABLE_ENTITY,
        title = "Unknown Zone",
        detail = "That is not a WoW: Forever raid."
    )]
    UnknownZone,
    #[error("raid not found")]
    #[problem(status = NOT_FOUND, title = "Not Found", detail = "No such raid.")]
    RaidNotFound,
    #[error("raid full")]
    #[problem(
        status = CONFLICT,
        title = "Raid Full",
        detail = "The raid already has as many characters as its zone holds."
    )]
    RaidFull,
    #[error("zone too small")]
    #[problem(
        status = CONFLICT,
        title = "Zone Too Small",
        detail = "More characters came to this raid than that zone holds."
    )]
    ZoneTooSmall,
    #[error("zone has loot")]
    #[problem(
        status = CONFLICT,
        title = "Raid Has Loot",
        detail = "Loot from this raid's bosses is recorded, so its zone cannot change."
    )]
    ZoneHasLoot,
    #[error("invalid placement")]
    #[problem(
        status = UNPROCESSABLE_ENTITY,
        title = "Invalid Placement",
        detail = "Each character goes in a group the raid has, one per slot."
    )]
    InvalidPlacement,
    #[error("player busy: {0}")]
    #[problem(
        status = CONFLICT,
        title = "Already Raiding",
        detail = _0.clone()
    )]
    PlayerBusy(String),
    #[error("locked out: {0}")]
    #[problem(
        status = CONFLICT,
        title = "Saved This Week",
        detail = _0.clone()
    )]
    LockedOut(String),
    #[error("unknown spec")]
    #[problem(
        status = UNPROCESSABLE_ENTITY,
        title = "Unknown Spec",
        detail = "That character does not play that spec."
    )]
    UnknownSpec,
    #[error("unknown character")]
    #[problem(
        status = UNPROCESSABLE_ENTITY,
        title = "Unknown Character",
        detail = "No such character."
    )]
    UnknownCharacter,
    #[error("boss not found")]
    #[problem(status = NOT_FOUND, title = "Not Found", detail = "No such boss.")]
    BossNotFound,
    #[error("boss not in zone")]
    #[problem(
        status = UNPROCESSABLE_ENTITY,
        title = "Wrong Zone",
        detail = "That boss is not in this raid's zone."
    )]
    BossNotInZone,
    #[error("invalid item")]
    #[problem(
        status = UNPROCESSABLE_ENTITY,
        title = "Invalid Item",
        detail = "An item needs a name of 1 to 128 characters, a quality, and, if given, a \
                  positive item id."
    )]
    InvalidItem,
    #[error("item name taken")]
    #[problem(
        status = CONFLICT,
        title = "Item Exists",
        detail = "An item of that name already exists."
    )]
    ItemNameTaken,
    #[error("ambiguous item")]
    #[problem(
        status = CONFLICT,
        title = "Which Item?",
        detail = "More than one item has that name; pick the one that dropped from the list."
    )]
    AmbiguousItem,
    #[error("item id taken")]
    #[problem(
        status = CONFLICT,
        title = "Item Id Taken",
        detail = "Another item already has that item id."
    )]
    ItemIdTaken,
    #[error("item not found")]
    #[problem(status = NOT_FOUND, title = "Not Found", detail = "No such item.")]
    ItemNotFound,
    #[error("item has loot")]
    #[problem(
        status = CONFLICT,
        title = "Item Has Loot",
        detail = "This item has been won; remove that loot first."
    )]
    ItemHasLoot,
    #[error("loot not found")]
    #[problem(status = NOT_FOUND, title = "Not Found", detail = "No such loot.")]
    LootNotFound,
    #[error("priority not found")]
    #[problem(status = NOT_FOUND, title = "Not Found", detail = "No such loot priority.")]
    PriorityNotFound,
    #[error("priority exists")]
    #[problem(
        status = CONFLICT,
        title = "Already Planned",
        detail = "That item already has a line in this zone."
    )]
    PriorityExists,
    #[error("invalid priority")]
    #[problem(
        status = UNPROCESSABLE_ENTITY,
        title = "Invalid Priority",
        detail = "A line is for an item, or a kind of item named in 1 to 64 characters."
    )]
    InvalidPriority,
    #[error("invalid line")]
    #[problem(
        status = UNPROCESSABLE_ENTITY,
        title = "Invalid Line",
        detail = "Each character is in a line once, with a note of at most 32 characters."
    )]
    InvalidLine,
}

fn external<T>(error: RaidError) -> Result<T, RaidError> {
    Err(Error::External(error))
}

fn classify(error: sqlx::Error) -> Error<RaidError> {
    crate::error::classify_db_error(error, |constraint| match constraint {
        "raid_attendees_within_size_check" => Some(RaidError::RaidFull),
        "raid_attendees_character_id_spec_fkey" => Some(RaidError::UnknownSpec),
        "raid_attendees_group_in_zone_check"
        | "raid_attendees_slot_check"
        | "raid_attendees_placed_check"
        | "raid_attendees_raid_id_group_number_slot_key" => Some(RaidError::InvalidPlacement),
        "raids_within_size_check" => Some(RaidError::ZoneTooSmall),
        "raids_zone_loot_consistent_check" => Some(RaidError::ZoneHasLoot),
        "raid_attendees_character_id_fkey"
        | "loot_character_id_fkey"
        | "loot_priority_characters_character_id_fkey" => Some(RaidError::UnknownCharacter),
        "loot_boss_id_fkey" => Some(RaidError::BossNotFound),
        "loot_boss_zone_consistent_check" => Some(RaidError::BossNotInZone),
        "items_name_normalized_unlinked_idx" => Some(RaidError::ItemNameTaken),
        "items_game_item_id_key" => Some(RaidError::ItemIdTaken),
        "loot_item_id_fkey" | "loot_priorities_item_id_fkey" => Some(RaidError::ItemNotFound),
        "loot_priorities_zone_item_id_key" => Some(RaidError::PriorityExists),
        "loot_priorities_label_check" => Some(RaidError::InvalidPriority),
        "loot_priority_characters_note_check" | "loot_priority_characters_position_check" => {
            Some(RaidError::InvalidLine)
        }
        _ => None,
    })
}

fn zone(slug: &str) -> Result<&'static catalog::Zone, RaidError> {
    catalog::find(slug.trim()).ok_or(Error::External(RaidError::UnknownZone))
}

/* --- bosses --- */

#[derive(Debug, serde::Serialize)]
pub struct Boss {
    pub id: i64,
    pub zone: String,
    pub name: String,
}

/// Every boss: each zone's in encounter order (see [`catalog`]), then any the catalog no longer
/// has, kept for their loot.
pub async fn bosses(pool: &PgPool) -> sqlx::Result<Vec<Boss>> {
    db::list_bosses(pool).await
}

/// How often a boss dropped an item: of the raids that recorded loot from it, how many had it.
#[derive(Debug, serde::Serialize)]
pub struct Drop {
    pub item_id: i64,
    pub item_name: String,
    pub item_quality: String,
    pub game_item_id: Option<i32>,
    pub item_icon: Option<String>,
    pub count: i64,
}

/// One drop of a boss's loot table (`data/raids.json`), with what the item mirror and the guild
/// know of it.
#[derive(Debug, serde::Serialize)]
pub struct TableDrop {
    pub game_item_id: i32,
    /// The mirror's name; `#18563` until the mirror has the item.
    pub name: String,
    /// The mirror's, else the guild's item's, else epic.
    pub quality: String,
    pub item_level: Option<i32>,
    pub slot: Option<String>,
    pub item_subclass: Option<String>,
    pub icon: Option<String>,
    /// The guild's item, once it has been won.
    pub item_id: Option<i64>,
    /// How often the guild has won it from this boss.
    pub count: i64,
}

#[derive(Debug, serde::Serialize)]
pub struct BossDetail {
    pub boss: Boss,
    /// What it drops, as the loot table lists it.
    pub table: Vec<TableDrop>,
    /// Raids that recorded loot from it: the kills the site knows of.
    pub kills: i64,
    /// Most dropped first.
    pub drops: Vec<Drop>,
    pub loot: Vec<LootEntry>,
}

pub async fn boss_detail(pool: &PgPool, id: i64) -> Result<BossDetail, RaidError> {
    let Some(boss) = db::find_boss(pool, id).await? else {
        return external(RaidError::BossNotFound);
    };
    Ok(BossDetail {
        table: db::boss_table(pool, id, catalog::loot(&boss.zone, &boss.name)).await?,
        kills: db::boss_kills(pool, id).await?,
        drops: db::boss_drops(pool, id).await?,
        loot: db::loot(
            pool,
            &LootFilter {
                boss_id: Some(id),
                ..LootFilter::default()
            },
        )
        .await?,
        boss,
    })
}

/// An item a boss drops, for the item fields that name its loot.
#[derive(Debug, PartialEq, serde::Serialize)]
pub struct BossItem {
    /// The game's item id, when known: always for a loot table drop.
    pub game_item_id: Option<i32>,
    /// The guild's item, once won (or planned).
    pub item_id: Option<i64>,
    pub name: String,
    pub quality: String,
    pub icon: Option<String>,
    pub item_level: Option<i32>,
    pub slot: Option<String>,
    pub item_subclass: Option<String>,
    /// How often the guild has won it from this boss.
    pub count: i64,
    /// Whether the boss's loot table (`data/raids.json`) lists it.
    pub listed: bool,
}

/// What a boss drops, for the item fields that name its loot: its loot table, in order, then any
/// other item recorded from it or planned under it, most dropped first.
pub async fn boss_items(pool: &PgPool, id: i64) -> Result<Vec<BossItem>, RaidError> {
    let Some(boss) = db::find_boss(pool, id).await? else {
        return external(RaidError::BossNotFound);
    };
    let table = db::boss_table(pool, id, catalog::loot(&boss.zone, &boss.name)).await?;
    let listed: std::collections::HashSet<i32> = table.iter().map(|d| d.game_item_id).collect();
    let mut items: Vec<BossItem> = table
        .into_iter()
        .map(|d| BossItem {
            game_item_id: Some(d.game_item_id),
            item_id: d.item_id,
            name: d.name,
            quality: d.quality,
            icon: d.icon,
            item_level: d.item_level,
            slot: d.slot,
            item_subclass: d.item_subclass,
            count: d.count,
            listed: true,
        })
        .collect();
    items.extend(
        db::boss_items(pool, id)
            .await?
            .into_iter()
            .filter(|d| d.game_item_id.is_none_or(|g| !listed.contains(&g)))
            .map(|d| BossItem {
                game_item_id: d.game_item_id,
                item_id: Some(d.item_id),
                name: d.item_name,
                quality: d.item_quality,
                icon: d.item_icon,
                item_level: None,
                slot: None,
                item_subclass: None,
                count: d.count,
                listed: false,
            }),
    );
    Ok(items)
}

/* --- items --- */

pub const QUALITIES: &[&str] = &["poor", "common", "uncommon", "rare", "epic", "legendary"];

#[derive(Debug, serde::Serialize)]
pub struct Item {
    pub id: i64,
    pub name: String,
    pub quality: String,
    /// The game's own item id, once officers know it.
    pub game_item_id: Option<i32>,
    /// Its icon in the item mirror (`game_items`), when the mirror has the item.
    pub icon: Option<String>,
    /// How many times it has been won.
    pub drops: i64,
}

#[derive(Debug, serde::Deserialize)]
pub struct ItemInput {
    pub name: String,
    pub quality: String,
    #[serde(default)]
    pub game_item_id: Option<i32>,
}

struct ValidItem<'a> {
    name: &'a str,
    quality: &'static str,
    game_item_id: Option<i32>,
}

fn validate_item(input: &ItemInput) -> Result<ValidItem<'_>, RaidError> {
    let name = input.name.trim();
    let quality = QUALITIES.iter().find(|q| **q == input.quality.trim());
    match quality {
        Some(quality)
            if (1..=128).contains(&name.chars().count())
                && input.game_item_id.is_none_or(|id| id > 0) =>
        {
            Ok(ValidItem {
                name,
                quality,
                game_item_id: input.game_item_id,
            })
        }
        _ => external(RaidError::InvalidItem),
    }
}

/// Every item, by name.
pub async fn items(pool: &PgPool) -> sqlx::Result<Vec<Item>> {
    db::list_items(pool).await
}

pub async fn create_item(pool: &PgPool, input: &ItemInput) -> Result<Item, RaidError> {
    let valid = validate_item(input)?;
    let mut conn = pool.acquire().await?;
    let id = db::insert_item(&mut conn, valid.name, valid.quality, valid.game_item_id)
        .await
        .map_err(classify)?;
    Ok(db::find_item(pool, id)
        .await?
        .expect("the item was just created"))
}

pub async fn update_item(pool: &PgPool, id: i64, input: &ItemInput) -> Result<Item, RaidError> {
    let valid = validate_item(input)?;
    if !db::update_item(pool, id, valid.name, valid.quality, valid.game_item_id)
        .await
        .map_err(classify)?
    {
        return external(RaidError::ItemNotFound);
    }
    Ok(db::find_item(pool, id)
        .await?
        .expect("the item was just updated"))
}

pub async fn delete_item(pool: &PgPool, id: i64) -> Result<(), RaidError> {
    match db::delete_item_without_loot(pool, id).await? {
        db::Deleted::Yes => Ok(()),
        db::Deleted::InUse => external(RaidError::ItemHasLoot),
        db::Deleted::Missing => external(RaidError::ItemNotFound),
    }
}

#[derive(Debug, serde::Serialize)]
pub struct ItemDetail {
    pub item: Item,
    /// Every time it was won, latest first.
    pub loot: Vec<LootEntry>,
}

pub async fn item_detail(pool: &PgPool, id: i64) -> Result<ItemDetail, RaidError> {
    let Some(item) = db::find_item(pool, id).await? else {
        return external(RaidError::ItemNotFound);
    };
    let loot = db::loot(
        pool,
        &LootFilter {
            item_id: Some(id),
            ..LootFilter::default()
        },
    )
    .await?;
    Ok(ItemDetail { item, loot })
}

/// The guild's item for the game's item `game_item_id`, with who won it.
pub async fn item_detail_by_game_item(
    pool: &PgPool,
    game_item_id: i32,
) -> Result<ItemDetail, RaidError> {
    let mut conn = pool.acquire().await?;
    match db::item_id_by_game_item(&mut conn, game_item_id).await? {
        Some(id) => item_detail(pool, id).await,
        None => external(RaidError::ItemNotFound),
    }
}

/* --- raids --- */

/// A raid as stored, with the counts the listings show.
#[derive(Debug, serde::Serialize)]
pub struct RaidRow {
    pub id: i64,
    pub zone: String,
    /// When it starts, as a clock in `time_zone` reads it: what was scheduled.
    #[serde(with = "crate::local_time::minute")]
    pub starts_local: PrimitiveDateTime,
    pub time_zone: String,
    /// The same moment as an instant, derived by the database.
    #[serde(with = "iso8601")]
    pub starts_at: OffsetDateTime,
    /// The groups officers hid: only they see them, and anyone in them. Ascending.
    pub hidden_groups: Vec<i16>,
    pub attendee_count: i64,
    /// Of them, those in hidden groups: left out of the count for anyone not an officer, and
    /// never sent.
    #[serde(skip)]
    pub hidden_attendee_count: i64,
    pub loot_count: i64,
}

/// A raid with the raiding week it falls in (`None` before the release), serialized flat.
#[derive(Debug, serde::Serialize)]
pub struct Raid {
    #[serde(flatten)]
    pub row: RaidRow,
    pub week: Option<calendar::Week>,
}

impl From<RaidRow> for Raid {
    fn from(row: RaidRow) -> Self {
        Raid {
            week: calendar::week_of(row.starts_at),
            row,
        }
    }
}

impl Raid {
    /// As someone who is not an officer sees it: not counting the hidden groups' people.
    pub fn without_hidden(mut self) -> Self {
        self.row.attendee_count -= self.row.hidden_attendee_count;
        self.row.hidden_attendee_count = 0;
        self
    }
}

impl std::ops::Deref for Raid {
    type Target = RaidRow;

    fn deref(&self) -> &RaidRow {
        &self.row
    }
}

#[derive(Debug, serde::Deserialize)]
pub struct RaidInput {
    pub zone: String,
    /// As the guild's clock reads it; the raid is in the guild's time zone of the moment it is
    /// scheduled, and keeps that zone.
    #[serde(with = "crate::local_time::minute")]
    pub starts_local: PrimitiveDateTime,
}

/// Every raid, latest first.
pub async fn raids(pool: &PgPool) -> sqlx::Result<Vec<Raid>> {
    db::list_raids(pool).await
}

pub async fn create_raid(pool: &PgPool, input: &RaidInput) -> Result<Raid, RaidError> {
    let zone = zone(&input.zone)?;
    let time_zone = crate::guild::settings(pool).await?.time_zone;
    let id = db::insert_raid(pool, &zone.slug, input.starts_local, &time_zone).await?;
    Ok(db::find_raid(pool, id)
        .await?
        .expect("the raid was just created"))
}

/// Changes a raid's zone or time (on the clock of the time zone it was scheduled in). A new
/// zone must hold everyone who came, and a raid with boss loot keeps its zone.
pub async fn update_raid(pool: &PgPool, id: i64, input: &RaidInput) -> Result<Raid, RaidError> {
    let zone = zone(&input.zone)?;
    if !db::update_raid(pool, id, &zone.slug, input.starts_local)
        .await
        .map_err(classify)?
    {
        return external(RaidError::RaidNotFound);
    }
    Ok(db::find_raid(pool, id)
        .await?
        .expect("the raid was just updated"))
}

/// Hides these groups (and anyone in them) from everyone but officers, and shows the rest. Each
/// must be a group the raid's zone has.
pub async fn set_hidden_groups(pool: &PgPool, id: i64, groups: &[i16]) -> Result<Raid, RaidError> {
    let Some(raid) = db::find_raid(pool, id).await? else {
        return external(RaidError::RaidNotFound);
    };
    let count = zone(&raid.zone)?.size / 5;
    if groups.iter().any(|&g| !(1..=count).contains(&i64::from(g))) {
        return external(RaidError::InvalidPlacement);
    }
    let mut groups = groups.to_vec();
    groups.sort_unstable();
    groups.dedup();
    db::set_hidden_groups(pool, id, &groups).await?;
    Ok(db::find_raid(pool, id)
        .await?
        .expect("the raid was just updated"))
}

impl RaidDetail {
    /// As someone who is not an officer sees it: without the hidden groups' people.
    pub fn without_hidden(mut self) -> Self {
        let hidden = &self.raid.hidden_groups;
        self.attendees.retain(|a| !hidden.contains(&a.group_number));
        self.raid = self.raid.without_hidden();
        self
    }
}

/// Deletes a raid with its attendance and loot.
pub async fn delete_raid(pool: &PgPool, id: i64) -> Result<(), RaidError> {
    if db::delete_raid(pool, id).await? {
        Ok(())
    } else {
        external(RaidError::RaidNotFound)
    }
}

/// A character who came to a raid.
#[derive(Debug, serde::Serialize)]
pub struct Attendee {
    pub character_id: i64,
    pub user_id: Option<UserId>,
    pub username: Option<String>,
    pub first_name: String,
    pub last_name: String,
    pub class: String,
    pub is_main: bool,
    /// The specs the character plays, its main first.
    pub specs: sqlx::types::Json<Vec<crate::characters::CharacterSpec>>,
    /// Where they stand: a group, and a slot in it.
    pub group_number: i16,
    pub slot: i16,
    /// The spec they play that night; `None` for their main (or their only one).
    pub spec: Option<String>,
}

/// One attendee's place in a layout.
#[derive(Debug, serde::Deserialize)]
pub struct Placement {
    pub character_id: i64,
    pub group_number: i16,
    pub slot: i16,
    /// One of the character's specs, or `None` for their main.
    #[serde(default)]
    pub spec: Option<String>,
}

#[derive(Debug, serde::Serialize)]
pub struct RaidDetail {
    pub raid: Raid,
    /// By class, then name.
    pub attendees: Vec<Attendee>,
    /// By boss (in the order they were added, trash last), then item.
    pub loot: Vec<LootEntry>,
}

pub async fn raid_detail(pool: &PgPool, id: i64) -> Result<RaidDetail, RaidError> {
    let Some(raid) = db::find_raid(pool, id).await? else {
        return external(RaidError::RaidNotFound);
    };
    let mut loot = db::loot(
        pool,
        &LootFilter {
            raid_id: Some(id),
            ..LootFilter::default()
        },
    )
    .await?;
    loot.sort_by(|a, b| {
        (a.boss_id.is_none(), a.boss_id, &a.item_name).cmp(&(
            b.boss_id.is_none(),
            b.boss_id,
            &b.item_name,
        ))
    });
    Ok(RaidDetail {
        attendees: db::attendees(pool, id).await?,
        loot,
        raid,
    })
}

/// Adds characters to a raid, each in the first free place; ones already there are skipped. All
/// or nothing: a raid that would overflow its zone takes none of them.
pub async fn add_attendees(
    pool: &PgPool,
    raid_id: i64,
    character_ids: &[i64],
) -> Result<Vec<Attendee>, RaidError> {
    let mut tx = pool.begin().await?;
    let Some(raid) = db::lock_raid_info(&mut tx, raid_id).await? else {
        return external(RaidError::RaidNotFound);
    };
    for character_id in character_ids {
        join(&mut tx, raid_id, &raid, *character_id, None).await?;
    }
    tx.commit().await.map_err(classify)?;
    Ok(db::attendees(pool, raid_id).await?)
}

/// Raids that start within this long of each other overlap: a player is in one of them.
pub const RAID_LENGTH: time::Duration = time::Duration::hours(3);

/// Puts a character on the raid at `place` (a group and slot; the first free one when `None`),
/// unless their player is on another raid at the same time (any of their characters) or the
/// character is saved to the zone this week. Returns whether they joined: `false` when already on
/// it.
async fn join(
    conn: &mut sqlx::PgConnection,
    raid_id: i64,
    raid: &db::LockedRaid,
    character_id: i64,
    place: Option<(i16, i16)>,
) -> Result<bool, RaidError> {
    if db::is_attending(conn, raid_id, character_id).await? {
        return Ok(false);
    }
    let busy = db::player_busy(
        conn,
        raid_id,
        character_id,
        raid.starts_at - RAID_LENGTH + time::Duration::SECOND,
        raid.starts_at + RAID_LENGTH,
    )
    .await?;
    if let Some(busy) = busy {
        let zone = catalog::find(&busy.zone).map_or(busy.zone.as_str(), |z| z.name.as_str());
        return external(RaidError::PlayerBusy(format!(
            "{} is already in {zone}, which overlaps this raid.",
            busy.who
        )));
    }
    if let Some(week) = calendar::week_of(raid.starts_at)
        && db::locked_out(
            conn,
            raid_id,
            character_id,
            &raid.zone,
            week.starts_at,
            week.ends_at,
        )
        .await?
    {
        let zone = catalog::find(&raid.zone).map_or(raid.zone.as_str(), |z| z.name.as_str());
        return external(RaidError::LockedOut(format!(
            "That character is already saved to {zone} in week {}.",
            week.number
        )));
    }
    let place = match place {
        Some(place) => place,
        None => match db::free_slot(conn, raid_id).await? {
            Some(place) => place,
            None => return external(RaidError::RaidFull),
        },
    };
    db::insert_attendee(conn, raid_id, character_id, place)
        .await
        .map_err(classify)?;
    Ok(true)
}

/// Puts a character on the raid (see [`join`]) at a group and slot, or moves them there when
/// already on it. Answers with everyone on the raid.
pub async fn place_attendee(
    pool: &PgPool,
    raid_id: i64,
    placement: &Placement,
) -> Result<Vec<Attendee>, RaidError> {
    let mut tx = pool.begin().await?;
    let Some(raid) = db::lock_raid_info(&mut tx, raid_id).await? else {
        return external(RaidError::RaidNotFound);
    };
    let place = (placement.group_number, placement.slot);
    join(&mut tx, raid_id, &raid, placement.character_id, Some(place)).await?;
    db::place(
        &mut tx,
        raid_id,
        placement.character_id,
        placement.group_number,
        placement.slot,
        placement.spec.as_deref(),
    )
    .await
    .map_err(classify)?;
    tx.commit().await.map_err(classify)?;
    Ok(db::attendees(pool, raid_id).await?)
}

/// Rearranges the raid: where each attendee named stands and which spec they play. Anyone left
/// out stays where they are; two people may swap. All or nothing.
pub async fn set_layout(
    pool: &PgPool,
    raid_id: i64,
    placements: &[Placement],
) -> Result<Vec<Attendee>, RaidError> {
    let mut tx = pool.begin().await?;
    if !db::lock_raid(&mut tx, raid_id).await? {
        return external(RaidError::RaidNotFound);
    }
    for placement in placements {
        let placed = db::place(
            &mut tx,
            raid_id,
            placement.character_id,
            placement.group_number,
            placement.slot,
            placement.spec.as_deref(),
        )
        .await
        .map_err(classify)?;
        if !placed {
            return external(RaidError::UnknownCharacter);
        }
    }
    tx.commit().await.map_err(classify)?;
    Ok(db::attendees(pool, raid_id).await?)
}

/// Takes a character off a raid. Loot they won there stays theirs.
pub async fn remove_attendee(
    pool: &PgPool,
    raid_id: i64,
    character_id: i64,
) -> Result<(), RaidError> {
    if db::delete_attendee(pool, raid_id, character_id).await? {
        Ok(())
    } else {
        external(RaidError::UnknownCharacter)
    }
}

/// How many raids the character came to.
/// How many raids a character was on; `with_hidden` (for officers) counts those where they are
/// in a hidden group.
pub async fn raids_attended(
    pool: &PgPool,
    character_id: i64,
    with_hidden: bool,
) -> sqlx::Result<i64> {
    db::raids_attended(pool, character_id, with_hidden).await
}

/* --- loot --- */

/// One item won: in which raid, from which boss (none for trash), by whom (none when nobody took
/// it: disenchanted, or banked).
#[derive(Debug, serde::Serialize)]
pub struct LootRow {
    pub id: i64,
    pub raid_id: i64,
    pub zone: String,
    #[serde(with = "crate::local_time::minute")]
    pub raid_starts_local: PrimitiveDateTime,
    pub raid_time_zone: String,
    #[serde(with = "iso8601")]
    pub raid_starts_at: OffsetDateTime,
    pub boss_id: Option<i64>,
    pub boss_name: Option<String>,
    pub item_id: i64,
    pub item_name: String,
    pub item_quality: String,
    pub game_item_id: Option<i32>,
    pub item_icon: Option<String>,
    pub character_id: Option<i64>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub class: Option<String>,
}

/// A loot row with the number of the raiding week its raid fell in, serialized flat.
#[derive(Debug, serde::Serialize)]
pub struct LootEntry {
    #[serde(flatten)]
    pub row: LootRow,
    pub raid_week: Option<i64>,
}

impl From<LootRow> for LootEntry {
    fn from(row: LootRow) -> Self {
        LootEntry {
            raid_week: calendar::week_of(row.raid_starts_at).map(|week| week.number),
            row,
        }
    }
}

impl std::ops::Deref for LootEntry {
    type Target = LootRow;

    fn deref(&self) -> &LootRow {
        &self.row
    }
}

/// Which loot to list; every field narrows it, and an absent one matches anything.
#[derive(Debug, Default, serde::Deserialize)]
pub struct LootFilter {
    pub raid_id: Option<i64>,
    pub boss_id: Option<i64>,
    pub item_id: Option<i64>,
    pub character_id: Option<i64>,
    pub zone: Option<String>,
    pub class: Option<String>,
    pub quality: Option<String>,
    /// The raiding week (see [`calendar`]) the raid fell in.
    pub week: Option<i64>,
    /// At most this many, latest first (default and ceiling [`LOOT_LIMIT`]).
    pub limit: Option<i64>,
}

pub const LOOT_LIMIT: i64 = 500;

pub async fn loot(pool: &PgPool, filter: &LootFilter) -> sqlx::Result<Vec<LootEntry>> {
    db::loot(pool, filter).await
}

pub async fn loot_for_character(pool: &PgPool, character_id: i64) -> sqlx::Result<Vec<LootEntry>> {
    db::loot(
        pool,
        &LootFilter {
            character_id: Some(character_id),
            ..LootFilter::default()
        },
    )
    .await
}

/// Loot as an officer records it. The item is one of the guild's (`item_id`); or the game's
/// (`game_item_id`), reusing the guild's item for it or creating one from the item mirror; or
/// named: the guild's item of that name, else the mirror's, else a new item with the given quality
/// (epic when omitted).
#[derive(Debug, serde::Deserialize)]
pub struct LootInput {
    #[serde(default)]
    pub boss_id: Option<i64>,
    #[serde(default)]
    pub character_id: Option<i64>,
    #[serde(default)]
    pub item_id: Option<i64>,
    #[serde(default)]
    pub item_name: Option<String>,
    #[serde(default)]
    pub item_quality: Option<String>,
    #[serde(default)]
    pub game_item_id: Option<i32>,
}

pub async fn record_loot(
    pool: &PgPool,
    raid_id: i64,
    input: &LootInput,
) -> Result<LootEntry, RaidError> {
    let mut tx = pool.begin().await?;
    if !db::lock_raid(&mut tx, raid_id).await? {
        return external(RaidError::RaidNotFound);
    }
    let item_id = resolve_item(&mut tx, input).await?;
    let id = db::insert_loot(&mut tx, raid_id, input.boss_id, item_id, input.character_id)
        .await
        .map_err(classify)?;
    tx.commit().await?;
    Ok(db::find_loot(pool, id)
        .await?
        .expect("the loot was just recorded"))
}

/// The guild's item `input` names, created when it is new (see [`LootInput`]).
async fn resolve_item(conn: &mut sqlx::PgConnection, input: &LootInput) -> Result<i64, RaidError> {
    if let Some(id) = input.item_id {
        return Ok(id);
    }
    let name = input
        .item_name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty());
    let game_item_id = match (input.game_item_id, name) {
        (Some(game_item_id), _) => Some(game_item_id),
        (None, Some(name)) => {
            // A name the guild already has is that item; two of them is a question.
            let ours = db::item_ids_by_name(conn, name).await?;
            match ours.as_slice() {
                [id] => return Ok(*id),
                [] => {}
                _ => return external(RaidError::AmbiguousItem),
            }
            // Else the mirror's item of that name, when exactly one has it.
            match db::game_item_ids_by_name(conn, name).await?.as_slice() {
                [id] => Some(*id),
                [] => None,
                _ => return external(RaidError::AmbiguousItem),
            }
        }
        (None, None) => return external(RaidError::InvalidItem),
    };
    if let Some(game_item_id) = game_item_id {
        if let Some(id) = db::item_id_by_game_item(conn, game_item_id).await? {
            return Ok(id);
        }
        if let Some(mirrored) = db::mirrored_item(conn, game_item_id).await? {
            // The guild's qualities stop at legendary, as Classic's do.
            let quality = QUALITIES
                .iter()
                .find(|q| **q == mirrored.quality)
                .unwrap_or(&"epic");
            return db::insert_item(conn, &mirrored.name, quality, Some(game_item_id))
                .await
                .map_err(classify);
        }
    }
    // An item the mirror does not know (a Forever newcomer), as typed.
    let Some(name) = name else {
        return external(RaidError::ItemNotFound);
    };
    let item = ItemInput {
        name: name.to_string(),
        quality: input.item_quality.clone().unwrap_or_else(|| "epic".into()),
        game_item_id,
    };
    let valid = validate_item(&item)?;
    db::insert_item(conn, valid.name, valid.quality, valid.game_item_id)
        .await
        .map_err(classify)
}

/// What can change about recorded loot: who won it and which boss dropped it. The item is fixed;
/// recording the wrong one is a delete and a new entry.
#[derive(Debug, serde::Deserialize)]
pub struct LootUpdate {
    #[serde(default)]
    pub boss_id: Option<i64>,
    #[serde(default)]
    pub character_id: Option<i64>,
}

pub async fn update_loot(
    pool: &PgPool,
    id: i64,
    input: &LootUpdate,
) -> Result<LootEntry, RaidError> {
    if !db::update_loot(pool, id, input.boss_id, input.character_id)
        .await
        .map_err(classify)?
    {
        return external(RaidError::LootNotFound);
    }
    Ok(db::find_loot(pool, id)
        .await?
        .expect("the loot was just updated"))
}

pub async fn delete_loot(pool: &PgPool, id: i64) -> Result<(), RaidError> {
    if db::delete_loot(pool, id).await? {
        Ok(())
    } else {
        external(RaidError::LootNotFound)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::characters::tests::input as character;
    use crate::guild::{Rank, tests::member};

    fn raid(zone: &str) -> RaidInput {
        RaidInput {
            zone: zone.into(),
            starts_local: time::macros::datetime!(2026-12-10 20:00),
        }
    }

    fn named(item: &str, boss_id: Option<i64>, character_id: Option<i64>) -> LootInput {
        LootInput {
            boss_id,
            character_id,
            item_id: None,
            item_name: Some(item.into()),
            item_quality: None,
            game_item_id: None,
        }
    }

    /// `count` characters of a fresh member, for filling raids.
    async fn characters(pool: &PgPool, count: usize) -> Vec<i64> {
        let admin = crate::guild::tests::admin(pool, "Admin").await;
        let mut ids = Vec::new();
        for i in 0..count {
            // Letters only: a two-letter suffix per character.
            let suffix: String = [b'a' + (i / 26) as u8, b'a' + (i % 26) as u8]
                .iter()
                .map(|b| *b as char)
                .collect();
            let mut input = character("Raider", &format!("Num{suffix}"), "warrior", false);
            input.user_id = Some(None);
            ids.push(
                crate::characters::create(pool, &admin, &input)
                    .await
                    .unwrap()
                    .id,
            );
        }
        ids
    }

    #[sqlx::test]
    async fn a_raid_holds_at_most_its_zones_size(pool: PgPool) {
        let ids = characters(&pool, 21).await;
        let deeps = create_raid(&pool, &raid("barrow-deeps")).await.unwrap();

        // Eleven into a ten-player raid: refused, and none of them taken.
        assert!(matches!(
            add_attendees(&pool, deeps.id, &ids[..11]).await,
            Err(Error::External(RaidError::RaidFull))
        ));
        assert!(
            raid_detail(&pool, deeps.id)
                .await
                .unwrap()
                .attendees
                .is_empty()
        );

        // Ten fit, and adding one of them again is a no-op.
        assert_eq!(
            add_attendees(&pool, deeps.id, &ids[..10])
                .await
                .unwrap()
                .len(),
            10
        );
        assert_eq!(
            add_attendees(&pool, deeps.id, &ids[..1])
                .await
                .unwrap()
                .len(),
            10
        );

        // Hyjal Summit holds twenty.
        // Another night: the same people cannot be in two raids at once.
        let hyjal = create_raid(
            &pool,
            &RaidInput {
                starts_local: time::macros::datetime!(2026-12-12 20:00),
                ..raid("hyjal-summit")
            },
        )
        .await
        .unwrap();
        add_attendees(&pool, hyjal.id, &ids[..20]).await.unwrap();
        assert!(matches!(
            add_attendees(&pool, hyjal.id, &ids[20..]).await,
            Err(Error::External(RaidError::RaidFull))
        ));
        // ...so it cannot move to the Barrow Deeps; Onyxia's Lair is fine.
        assert!(matches!(
            update_raid(
                &pool,
                hyjal.id,
                &RaidInput {
                    starts_local: hyjal.starts_local,
                    ..raid("barrow-deeps")
                }
            )
            .await,
            Err(Error::External(RaidError::ZoneTooSmall))
        ));
        let moved = update_raid(
            &pool,
            hyjal.id,
            &RaidInput {
                starts_local: hyjal.starts_local,
                ..raid("onyxias-lair")
            },
        )
        .await
        .unwrap();
        assert_eq!(
            (moved.zone.as_str(), moved.attendee_count),
            ("onyxias-lair", 20)
        );

        assert!(matches!(
            create_raid(&pool, &raid("molten-core")).await,
            Err(Error::External(RaidError::UnknownZone))
        ));
        assert_eq!(raids_attended(&pool, ids[0], true).await.unwrap(), 2);
    }

    #[sqlx::test]
    async fn a_bosses_known_items_are_its_drops_then_its_plans(pool: PgPool) {
        let ids = characters(&pool, 1).await;
        let onyxia = bosses(&pool)
            .await
            .unwrap()
            .into_iter()
            .find(|b| b.name == "Onyxia")
            .expect("Onyxia is seeded");
        let lair = create_raid(&pool, &raid("onyxias-lair")).await.unwrap();
        for item in ["Head of Onyxia", "Head of Onyxia", "Onyxia Hide Backpack"] {
            record_loot(&pool, lair.id, &named(item, Some(onyxia.id), Some(ids[0])))
                .await
                .unwrap();
        }
        // Trash is not hers.
        record_loot(&pool, lair.id, &named("Runecloth", None, None))
            .await
            .unwrap();
        priorities::create(
            &pool,
            &priorities::PriorityInput {
                zone: "onyxias-lair".into(),
                boss_id: Some(onyxia.id),
                label: None,
                item_id: None,
                item_name: Some("Planned Helm".into()),
                item_quality: None,
                game_item_id: None,
            },
        )
        .await
        .unwrap();

        let known = boss_items(&pool, onyxia.id).await.unwrap();
        assert_eq!(
            known
                .iter()
                .map(|d| (d.name.as_str(), d.count))
                .collect::<Vec<_>>(),
            [
                ("Head of Onyxia", 2),
                ("Onyxia Hide Backpack", 1),
                ("Planned Helm", 0)
            ]
        );
        let chillhowl = bosses(&pool)
            .await
            .unwrap()
            .into_iter()
            .find(|b| b.name == "Chillhowl")
            .expect("Chillhowl is seeded");
        assert!(boss_items(&pool, chillhowl.id).await.unwrap().is_empty());
        assert!(matches!(
            boss_items(&pool, i64::MAX).await,
            Err(Error::External(RaidError::BossNotFound))
        ));
    }

    #[sqlx::test]
    async fn a_bosses_loot_table_comes_first_and_records_by_id(pool: PgPool) {
        crate::game_items::load(&pool).await.unwrap();
        let ids = characters(&pool, 1).await;
        let council = bosses(&pool)
            .await
            .unwrap()
            .into_iter()
            .find(|b| b.name == "Council of Thorns")
            .expect("Council of Thorns is seeded");
        let listed = catalog::loot(&council.zone, &council.name);
        assert!(!listed.is_empty(), "data/raids.json lists its loot");
        let hyjal = create_raid(&pool, &raid("hyjal-summit")).await.unwrap();
        // Something won from it that the table does not list comes after the table.
        record_loot(
            &pool,
            hyjal.id,
            &named("Stray Ring", Some(council.id), None),
        )
        .await
        .unwrap();

        let shown = |items: Vec<BossItem>| {
            items
                .into_iter()
                .map(|d| (d.game_item_id, d.listed, d.count))
                .collect::<Vec<_>>()
        };
        let mut expected: Vec<_> = listed.iter().map(|&id| (Some(id), true, 0)).collect();
        expected.push((None, false, 1));
        assert_eq!(
            shown(boss_items(&pool, council.id).await.unwrap()),
            expected
        );
        let first = &boss_items(&pool, council.id).await.unwrap()[0];
        assert!(
            first.icon.is_some() && first.item_level.is_some(),
            "{first:?}"
        );

        // Picking a table drop records it by its game id; it is still listed once, now counted.
        record_loot(
            &pool,
            hyjal.id,
            &LootInput {
                boss_id: Some(council.id),
                character_id: Some(ids[0]),
                item_id: None,
                item_name: None,
                item_quality: None,
                game_item_id: Some(listed[0]),
            },
        )
        .await
        .unwrap();
        expected[0].2 = 1;
        assert_eq!(
            shown(boss_items(&pool, council.id).await.unwrap()),
            expected
        );
        // Its page is found by the game's id.
        let detail = item_detail_by_game_item(&pool, listed[0]).await.unwrap();
        assert_eq!(
            (detail.item.game_item_id, detail.loot.len()),
            (Some(listed[0]), 1)
        );
        assert!(matches!(
            item_detail_by_game_item(&pool, 1).await,
            Err(Error::External(RaidError::ItemNotFound))
        ));
    }

    #[sqlx::test]
    async fn loot_is_recorded_by_boss_and_counted(pool: PgPool) {
        let ids = characters(&pool, 2).await;
        let onyxia = bosses(&pool)
            .await
            .unwrap()
            .into_iter()
            .find(|b| b.name == "Onyxia")
            .expect("Onyxia is seeded");
        let deeps_boss = bosses(&pool)
            .await
            .unwrap()
            .into_iter()
            .find(|b| b.zone == "barrow-deeps")
            .expect("the Barrow Deeps have bosses");

        let first = create_raid(&pool, &raid("onyxias-lair")).await.unwrap();
        let second = create_raid(&pool, &raid("onyxias-lair")).await.unwrap();

        // A named item is created on first sight and reused (whatever the capitals) after.
        let won = record_loot(
            &pool,
            first.id,
            &named("Head of Onyxia", Some(onyxia.id), Some(ids[0])),
        )
        .await
        .unwrap();
        assert_eq!(won.item_quality, "epic");
        assert_eq!(won.first_name.as_deref(), Some("Raider"));
        let again = record_loot(
            &pool,
            second.id,
            &named("head of onyxia", Some(onyxia.id), None),
        )
        .await
        .unwrap();
        assert_eq!(again.item_id, won.item_id);
        record_loot(
            &pool,
            second.id,
            &named("Onyxia Hide Backpack", None, Some(ids[1])),
        )
        .await
        .unwrap();

        // Another zone's boss cannot drop loot here.
        assert!(matches!(
            record_loot(
                &pool,
                first.id,
                &named("Barrow Crown", Some(deeps_boss.id), None)
            )
            .await,
            Err(Error::External(RaidError::BossNotInZone))
        ));
        // A raid with boss loot keeps its zone.
        assert!(matches!(
            update_raid(&pool, first.id, &raid("hyjal-summit")).await,
            Err(Error::External(RaidError::ZoneHasLoot))
        ));

        let detail = boss_detail(&pool, onyxia.id).await.unwrap();
        assert_eq!(detail.kills, 2);
        assert_eq!(detail.drops.len(), 1);
        assert_eq!(detail.drops[0].count, 2);

        // Trash loot sorts last on the raid.
        let raid_loot = raid_detail(&pool, second.id).await.unwrap().loot;
        assert_eq!(raid_loot.last().unwrap().boss_id, None);

        // Filters narrow the history.
        let filter = |class: &str| LootFilter {
            class: Some(class.into()),
            ..LootFilter::default()
        };
        assert_eq!(loot(&pool, &filter("warrior")).await.unwrap().len(), 2);
        assert_eq!(loot(&pool, &filter("mage")).await.unwrap().len(), 0);
        assert_eq!(loot_for_character(&pool, ids[0]).await.unwrap().len(), 1);

        // Reassigning, then deleting.
        let given = update_loot(
            &pool,
            again.id,
            &LootUpdate {
                boss_id: Some(onyxia.id),
                character_id: Some(ids[1]),
            },
        )
        .await
        .unwrap();
        assert_eq!(given.character_id, Some(ids[1]));
        assert!(matches!(
            delete_item(&pool, won.item_id).await,
            Err(Error::External(RaidError::ItemHasLoot))
        ));
        delete_loot(&pool, again.id).await.unwrap();

        let items = items(&pool).await.unwrap();
        assert_eq!(
            items
                .iter()
                .map(|i| (i.name.as_str(), i.drops))
                .collect::<Vec<_>>(),
            vec![("Head of Onyxia", 1), ("Onyxia Hide Backpack", 1)]
        );
        // The character that won loot keeps its history.
        let officer = member(&pool, "Leader", Rank::Leader).await;
        assert!(matches!(
            crate::characters::delete(&pool, &officer, ids[0]).await,
            Err(Error::External(
                crate::characters::CharacterError::HasHistory
            ))
        ));
    }

    #[sqlx::test]
    async fn raids_and_loot_carry_their_week(pool: PgPool) {
        use time::macros::datetime;
        let at = |starts_local| RaidInput {
            zone: "onyxias-lair".into(),
            starts_local,
        };
        // Before the release (a test run), on release night, and the night after the first reset:
        // 8 PM in New York, the guild's default zone.
        let beta = create_raid(&pool, &at(datetime!(2026-11-19 20:00)))
            .await
            .unwrap();
        let launch = create_raid(&pool, &at(datetime!(2026-12-09 20:00)))
            .await
            .unwrap();
        assert_eq!(launch.starts_at, datetime!(2026-12-10 01:00 UTC));
        let second = create_raid(&pool, &at(datetime!(2026-12-15 20:00)))
            .await
            .unwrap();
        assert_eq!(beta.week, None);
        assert_eq!(launch.week.map(|w| w.number), Some(1));
        assert_eq!(second.week.map(|w| w.number), Some(2));

        for raid in [&launch, &second] {
            record_loot(&pool, raid.id, &named("Head of Onyxia", None, None))
                .await
                .unwrap();
        }
        let week = |week| LootFilter {
            week: Some(week),
            ..LootFilter::default()
        };
        let in_week_two = loot(&pool, &week(2)).await.unwrap();
        assert_eq!(in_week_two.len(), 1);
        assert_eq!(
            (in_week_two[0].raid_id, in_week_two[0].raid_week),
            (second.id, Some(2))
        );
        assert!(loot(&pool, &week(0)).await.unwrap().is_empty());
        assert_eq!(loot(&pool, &LootFilter::default()).await.unwrap().len(), 2);
    }

    #[sqlx::test]
    async fn raids_keep_the_time_zone_they_were_scheduled_in(pool: PgPool) {
        use time::macros::datetime;
        let new_york = create_raid(&pool, &raid("onyxias-lair")).await.unwrap();
        assert_eq!(new_york.time_zone, "America/New_York");
        assert_eq!(new_york.starts_at, datetime!(2026-12-11 01:00 UTC));
        assert_eq!(
            serde_json::to_value(&new_york).unwrap()["starts_local"],
            "2026-12-10T20:00"
        );

        // The guild moves to Berlin: the New York raid stays put, and new ones are in Berlin.
        crate::guild::set_settings(
            &pool,
            &crate::guild::Settings {
                time_zone: "Europe/Berlin".into(),
                default_raid_time: time::macros::time!(20:00),
                faction: Default::default(),
                ruleset: None,
                guild_name: "BL".into(),
            },
        )
        .await
        .unwrap();
        let berlin = create_raid(&pool, &raid("onyxias-lair")).await.unwrap();
        assert_eq!(berlin.starts_at, datetime!(2026-12-10 19:00 UTC));
        let unchanged = raid_detail(&pool, new_york.id).await.unwrap().raid;
        assert_eq!(unchanged.starts_at, new_york.starts_at);

        // Editing moves the time on the raid's own clock.
        let mut later = raid("onyxias-lair");
        later.starts_local = datetime!(2026-12-10 21:30);
        let moved = update_raid(&pool, new_york.id, &later).await.unwrap();
        assert_eq!(moved.time_zone, "America/New_York");
        assert_eq!(moved.starts_at, datetime!(2026-12-11 02:30 UTC));
    }

    #[sqlx::test]
    async fn loot_links_to_the_item_mirror(pool: PgPool) {
        for (id, name) in [
            (18563, "Bindings of the Windseeker"),
            (18564, "Bindings of the Windseeker"),
            (16800, "Arcanist Boots"),
        ] {
            sqlx::query!(
                r#"
                INSERT INTO game_items
                    (id, name, quality, item_level, required_level, inventory_type, slot,
                     item_class, item_subclass, is_equippable)
                VALUES ($1, $2, $3, 66, 60, 'feet', 'Feet', 'Armor', 'Cloth', true)
                "#,
                id,
                name,
                if id == 16800 { "epic" } else { "legendary" },
            )
            .execute(&pool)
            .await
            .unwrap();
        }
        let raid = create_raid(&pool, &raid("onyxias-lair")).await.unwrap();
        let by_game_id = |id| LootInput {
            boss_id: None,
            character_id: None,
            item_id: None,
            item_name: None,
            item_quality: None,
            game_item_id: Some(id),
        };

        // Picked from the mirror: the guild's item is made from it, and reused after.
        let left = record_loot(&pool, raid.id, &by_game_id(18563))
            .await
            .unwrap();
        assert_eq!(
            (left.item_name.as_str(), left.item_quality.as_str()),
            ("Bindings of the Windseeker", "legendary")
        );
        let right = record_loot(&pool, raid.id, &by_game_id(18564))
            .await
            .unwrap();
        assert_ne!(left.item_id, right.item_id, "the same name, two items");
        assert_eq!(
            record_loot(&pool, raid.id, &by_game_id(18563))
                .await
                .unwrap()
                .item_id,
            left.item_id
        );

        // Typed: a name the mirror has once links to it; a shared name asks which.
        let boots = record_loot(&pool, raid.id, &named("arcanist boots", None, None))
            .await
            .unwrap();
        assert_eq!(
            (boots.item_name.as_str(), boots.game_item_id),
            ("Arcanist Boots", Some(16800))
        );
        assert!(matches!(
            record_loot(
                &pool,
                raid.id,
                &named("Bindings of the Windseeker", None, None)
            )
            .await,
            Err(Error::External(RaidError::AmbiguousItem))
        ));
        // A name the mirror lacks is a new item of the guild's own.
        let new = record_loot(&pool, raid.id, &named("Barrow Crown", None, None))
            .await
            .unwrap();
        assert_eq!(new.game_item_id, None);
    }

    #[sqlx::test]
    async fn hidden_groups_and_their_people_show_only_to_officers(pool: PgPool) {
        let ids = characters(&pool, 2).await;
        let deeps = create_raid(&pool, &raid("barrow-deeps")).await.unwrap();
        add_attendees(&pool, deeps.id, &ids).await.unwrap();
        set_layout(
            &pool,
            deeps.id,
            &[Placement {
                character_id: ids[1],
                group_number: 2,
                slot: 1,
                spec: None,
            }],
        )
        .await
        .unwrap();
        assert!(
            deeps.hidden_groups.is_empty(),
            "every group is shown at first"
        );

        let raid = set_hidden_groups(&pool, deeps.id, &[2, 2]).await.unwrap();
        assert_eq!(raid.hidden_groups, vec![2]);
        let detail = raid_detail(&pool, deeps.id).await.unwrap();
        assert_eq!(detail.attendees.len(), 2, "officers see everyone");
        assert_eq!(detail.raid.attendee_count, 2);
        let seen = detail.without_hidden();
        assert_eq!(seen.attendees.len(), 1);
        assert_eq!(seen.raid.attendee_count, 1, "nor counted");
        let listed = raids(&pool).await.unwrap().remove(0);
        assert_eq!(listed.attendee_count, 2);
        assert_eq!(listed.without_hidden().attendee_count, 1);
        assert_eq!(raids_attended(&pool, ids[1], true).await.unwrap(), 1);
        assert_eq!(raids_attended(&pool, ids[1], false).await.unwrap(), 0);
        assert_eq!(seen.attendees[0].character_id, ids[0]);

        // Ten players: groups 1 and 2 only.
        assert!(matches!(
            set_hidden_groups(&pool, deeps.id, &[3]).await,
            Err(Error::External(RaidError::InvalidPlacement))
        ));
        let shown = set_hidden_groups(&pool, deeps.id, &[]).await.unwrap();
        assert!(shown.hidden_groups.is_empty());
    }

    #[sqlx::test]
    async fn officers_lay_out_groups_within_the_zone(pool: PgPool) {
        let ids = characters(&pool, 3).await;
        let deeps = create_raid(&pool, &raid("barrow-deeps")).await.unwrap();
        // Joining puts each in the first free place: no bench.
        let joined = add_attendees(&pool, deeps.id, &ids).await.unwrap();
        let place_of = |attendees: &[Attendee], id| {
            let a = attendees.iter().find(|a| a.character_id == id).unwrap();
            (a.group_number, a.slot, a.spec.clone())
        };
        assert_eq!(place_of(&joined, ids[0]), (1, 1, None));
        assert_eq!(place_of(&joined, ids[2]), (1, 3, None));

        // The second warrior plays arms and fury, fury its main.
        let leader = member(&pool, "Leader", Rank::Leader).await;
        let spec = |slug: &str| crate::characters::SpecInput {
            spec: slug.into(),
            talents: Vec::new(),
        };
        crate::characters::set_specs(
            &pool,
            &leader,
            ids[1],
            &crate::characters::SpecsInput {
                specs: vec![spec("arms"), spec("fury")],
                main: Some("fury".into()),
            },
        )
        .await
        .unwrap();
        let at = |character_id, group: i16, slot: i16, spec: Option<&str>| Placement {
            character_id,
            group_number: group,
            slot,
            spec: spec.map(str::to_string),
        };

        // Two swap places in one layout; the second plays arms; the third, left out, stays.
        let laid = set_layout(
            &pool,
            deeps.id,
            &[at(ids[0], 1, 2, None), at(ids[1], 1, 1, Some("arms"))],
        )
        .await
        .unwrap();
        assert_eq!(place_of(&laid, ids[0]), (1, 2, None));
        assert_eq!(place_of(&laid, ids[1]), (1, 1, Some("arms".to_string())));
        assert_eq!(place_of(&laid, ids[2]), (1, 3, None));

        // A spec the character does not play is refused.
        assert!(matches!(
            set_layout(&pool, deeps.id, &[at(ids[1], 1, 1, Some("protection"))]).await,
            Err(Error::External(RaidError::UnknownSpec))
        ));
        // Dropping the spec from the character puts them back on their main for the raid.
        crate::characters::set_specs(
            &pool,
            &leader,
            ids[1],
            &crate::characters::SpecsInput {
                specs: vec![spec("fury")],
                main: Some("fury".into()),
            },
        )
        .await
        .unwrap();
        let back = raid_detail(&pool, deeps.id).await.unwrap().attendees;
        assert_eq!(place_of(&back, ids[1]), (1, 1, None));

        // The Barrow Deeps have two groups of five; one slot holds one character.
        let invalid = |result: Result<Vec<Attendee>, RaidError>| {
            matches!(result, Err(Error::External(RaidError::InvalidPlacement)))
        };
        assert!(invalid(
            set_layout(&pool, deeps.id, &[at(ids[0], 3, 1, None)]).await
        ));
        assert!(invalid(
            set_layout(&pool, deeps.id, &[at(ids[0], 1, 6, None)]).await
        ));
        assert!(invalid(
            set_layout(&pool, deeps.id, &[at(ids[0], 1, 3, None)]).await
        ));
        // A refused layout changes nothing.
        let kept = raid_detail(&pool, deeps.id).await.unwrap().attendees;
        assert_eq!(place_of(&kept, ids[0]), (1, 2, None));

        // Moving to a bigger zone keeps the groups; moving back repacks group 4 into group 1 or 2.
        let starts = deeps.starts_local;
        let in_zone = |zone: &str| RaidInput {
            zone: zone.into(),
            starts_local: starts,
        };
        update_raid(&pool, deeps.id, &in_zone("hyjal-summit"))
            .await
            .unwrap();
        set_layout(&pool, deeps.id, &[at(ids[0], 4, 5, None)])
            .await
            .unwrap();
        update_raid(&pool, deeps.id, &in_zone("barrow-deeps"))
            .await
            .unwrap();
        let after = raid_detail(&pool, deeps.id).await.unwrap().attendees;
        let (group, _, _) = place_of(&after, ids[0]);
        assert!(group <= 2, "group 4 is gone in a ten-player raid");
        assert_eq!(after.len(), 3);
    }

    #[sqlx::test]
    async fn a_player_raids_once_at_a_time_and_a_character_once_a_week(pool: PgPool) {
        use time::macros::datetime;
        let admin = crate::guild::tests::admin(&pool, "Admin").await;
        let ey = member(&pool, "Ey", Rank::Raider).await;
        let mut alt = character("Arlen", "Ashvale", "warrior", false);
        alt.user_id = Some(Some(ey.id));
        let main = crate::characters::create(&pool, &admin, &alt)
            .await
            .unwrap();
        let mut second = character("Sela", "Ashvale", "priest", false);
        second.user_id = Some(Some(ey.id));
        let alt = crate::characters::create(&pool, &admin, &second)
            .await
            .unwrap();

        let at = |zone: &str, starts_local| RaidInput {
            zone: zone.into(),
            starts_local,
        };
        // Two raids at 8 PM on release week's Thursday, one at 11:30 PM (out of the window),
        // and Onyxia again the next week.
        let ony = create_raid(&pool, &at("onyxias-lair", datetime!(2026-12-10 20:00)))
            .await
            .unwrap();
        let hyjal = create_raid(&pool, &at("hyjal-summit", datetime!(2026-12-10 20:00)))
            .await
            .unwrap();
        let late = create_raid(&pool, &at("barrow-deeps", datetime!(2026-12-10 23:30)))
            .await
            .unwrap();
        let ony_again = create_raid(&pool, &at("onyxias-lair", datetime!(2026-12-12 20:00)))
            .await
            .unwrap();
        let next_week = create_raid(&pool, &at("onyxias-lair", datetime!(2026-12-17 20:00)))
            .await
            .unwrap();

        add_attendees(&pool, ony.id, &[main.id]).await.unwrap();
        // Ey's other character cannot be in Hyjal at the same time.
        let busy = add_attendees(&pool, hyjal.id, &[alt.id]).await;
        match busy {
            Err(Error::External(RaidError::PlayerBusy(message))) => {
                assert_eq!(
                    message,
                    "Ey is already in Onyxia's Lair, which overlaps this raid."
                )
            }
            other => panic!("expected PlayerBusy, got {other:?}"),
        }
        // Three and a half hours later is another raid.
        add_attendees(&pool, late.id, &[alt.id]).await.unwrap();
        // The same character is saved to Onyxia's Lair for the week; a different one is not.
        assert!(matches!(
            add_attendees(&pool, ony_again.id, &[main.id]).await,
            Err(Error::External(RaidError::LockedOut(_)))
        ));
        add_attendees(&pool, ony_again.id, &[alt.id]).await.unwrap();
        // The next week is a new lockout.
        add_attendees(&pool, next_week.id, &[main.id])
            .await
            .unwrap();

        // Placing straight into a slot joins the raid there; a taken slot is refused.
        let placed = place_attendee(
            &pool,
            hyjal.id,
            &Placement {
                character_id: alt.id,
                group_number: 1,
                slot: 1,
                spec: None,
            },
        )
        .await;
        assert!(matches!(
            placed,
            Err(Error::External(RaidError::PlayerBusy(_)))
        ));
        delete_attendee_for_test(&pool, ony.id, main.id).await;
        let placed = place_attendee(
            &pool,
            hyjal.id,
            &Placement {
                character_id: alt.id,
                group_number: 1,
                slot: 1,
                spec: None,
            },
        )
        .await
        .unwrap();
        assert_eq!(placed[0].group_number, 1);
    }

    async fn delete_attendee_for_test(pool: &PgPool, raid_id: i64, character_id: i64) {
        remove_attendee(pool, raid_id, character_id).await.unwrap();
    }

    #[test]
    fn validates_items() {
        let item = |name: &str, quality: &str, id: Option<i32>| ItemInput {
            name: name.into(),
            quality: quality.into(),
            game_item_id: id,
        };
        assert!(validate_item(&item("Thunderfury", "legendary", Some(19019))).is_ok());
        assert!(validate_item(&item("", "epic", None)).is_err());
        assert!(validate_item(&item("Thing", "artifact", None)).is_err());
        assert!(validate_item(&item("Thing", "epic", Some(0))).is_err());
    }
}
