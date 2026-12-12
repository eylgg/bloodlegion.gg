//! Mounted at `/api`: `/raids`, `/bosses`, `/items`, `/loot`, and `/loot-priorities`. Every read
//! needs a session (the loot priorities, an officer's); every write needs an officer.

use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get};
use axum::{Json, Router};

use crate::extract::{GuildMember, Officer, SameOrigin};
use crate::{Result, State};

use super::{
    Attendee, Boss, BossDetail, BossItem, Item, ItemDetail, ItemInput, LootEntry, LootFilter,
    LootInput, LootUpdate, Placement, Raid, RaidDetail, RaidError, RaidInput, calendar, catalog,
    effects, priorities,
};

/// `GET /api/raids/zones`: the raid zones and their sizes. Public, like the class catalog.
async fn zones() -> Json<&'static [catalog::Zone]> {
    Json(catalog::ZONES.as_slice())
}

/// `GET /api/raids/effects`: what each class, spec, and talent brings a raid, for the raid
/// builder. Public, like the class catalog.
async fn effects() -> Json<&'static [effects::Effect]> {
    Json(effects::EFFECTS)
}

/// One raid week: its span, and when a raid in it starts unless said otherwise (the guild's
/// default raid time on the week's first evening, on the guild's clock).
#[derive(Debug, serde::Serialize)]
struct WeekPlan {
    week: calendar::Week,
    #[serde(with = "crate::local_time::minute")]
    default_start_local: time::PrimitiveDateTime,
}

/// `GET /api/raids/weeks/{number}`: any raid week, past or to come. Members only.
async fn week(
    state: State,
    _user: GuildMember,
    Path(number): Path<i64>,
) -> Result<Response, RaidError> {
    let settings = crate::guild::settings(&state.pool).await?;
    let plan = calendar::week(number).and_then(|week| {
        calendar::default_start(number, &settings.time_zone, settings.default_raid_time).map(
            |default_start_local| WeekPlan {
                week,
                default_start_local,
            },
        )
    });
    Ok(match plan {
        Some(plan) => Json(plan).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    })
}

/// `GET /api/raids/calendar`: when the raids open, the weekly reset, and the weeks so far. Public.
async fn calendar() -> Json<calendar::Calendar> {
    Json(calendar::calendar(time::OffsetDateTime::now_utc()))
}

/* --- raids --- */

/// `GET /api/raids`: members only. Those who are not officers do not count anyone in a hidden
/// group.
async fn list_raids(state: State, user: GuildMember) -> Result<Json<Vec<Raid>>> {
    let raids = super::raids(&state.pool).await?;
    Ok(Json(if user.is_officer() {
        raids
    } else {
        raids.into_iter().map(Raid::without_hidden).collect()
    }))
}

async fn create_raid(
    state: State,
    _: SameOrigin,
    _officer: Officer,
    Json(input): Json<RaidInput>,
) -> Result<(StatusCode, Json<Raid>), RaidError> {
    let raid = super::create_raid(&state.pool, &input).await?;
    Ok((StatusCode::CREATED, Json(raid)))
}

/// `GET /api/raids/{id}`: members only. Those who are not officers do not see who is in a hidden
/// group.
async fn raid_detail(
    state: State,
    user: GuildMember,
    Path(id): Path<i64>,
) -> Result<Json<RaidDetail>, RaidError> {
    let detail = super::raid_detail(&state.pool, id).await?;
    Ok(Json(if user.is_officer() {
        detail
    } else {
        detail.without_hidden()
    }))
}

#[derive(Debug, serde::Deserialize)]
struct HiddenGroupsInput {
    groups: Vec<i16>,
}

/// `PUT /api/raids/{id}/hidden-groups`: officers only. The groups hidden from everyone else
/// (the rest are shown); answers with the raid.
async fn set_hidden_groups(
    state: State,
    _: SameOrigin,
    _officer: Officer,
    Path(id): Path<i64>,
    Json(input): Json<HiddenGroupsInput>,
) -> Result<Json<Raid>, RaidError> {
    Ok(Json(
        super::set_hidden_groups(&state.pool, id, &input.groups).await?,
    ))
}

async fn update_raid(
    state: State,
    _: SameOrigin,
    _officer: Officer,
    Path(id): Path<i64>,
    Json(input): Json<RaidInput>,
) -> Result<Json<Raid>, RaidError> {
    Ok(Json(super::update_raid(&state.pool, id, &input).await?))
}

async fn delete_raid(
    state: State,
    _: SameOrigin,
    _officer: Officer,
    Path(id): Path<i64>,
) -> Result<StatusCode, RaidError> {
    super::delete_raid(&state.pool, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, serde::Deserialize)]
struct AttendeesInput {
    character_ids: Vec<i64>,
}

/// `POST /api/raids/{id}/attendees`: adds characters, each in the first free place (all or
/// none); answers with everyone now on the raid.
async fn add_attendees(
    state: State,
    _: SameOrigin,
    _officer: Officer,
    Path(id): Path<i64>,
    Json(input): Json<AttendeesInput>,
) -> Result<Json<Vec<Attendee>>, RaidError> {
    Ok(Json(
        super::add_attendees(&state.pool, id, &input.character_ids).await?,
    ))
}

#[derive(Debug, serde::Deserialize)]
struct LayoutInput {
    placements: Vec<Placement>,
}

/// `PUT /api/raids/{id}/layout`: moves the attendees named (others stay put; two may swap);
/// answers with everyone on the raid.
async fn set_layout(
    state: State,
    _: SameOrigin,
    _officer: Officer,
    Path(id): Path<i64>,
    Json(input): Json<LayoutInput>,
) -> Result<Json<Vec<Attendee>>, RaidError> {
    Ok(Json(
        super::set_layout(&state.pool, id, &input.placements).await?,
    ))
}

/// `PUT /api/raids/{id}/attendees/{character_id}`: puts a character on the raid at a group and
/// slot, adding them if they are not on it; answers with everyone on it.
async fn place_attendee(
    state: State,
    _: SameOrigin,
    _officer: Officer,
    Path((id, character_id)): Path<(i64, i64)>,
    Json(input): Json<PlaceInput>,
) -> Result<Json<Vec<Attendee>>, RaidError> {
    let placement = Placement {
        character_id,
        group_number: input.group_number,
        slot: input.slot,
        spec: input.spec,
    };
    Ok(Json(
        super::place_attendee(&state.pool, id, &placement).await?,
    ))
}

#[derive(Debug, serde::Deserialize)]
struct PlaceInput {
    group_number: i16,
    slot: i16,
    /// One of the character's specs, or none for their main.
    #[serde(default)]
    spec: Option<String>,
}

async fn remove_attendee(
    state: State,
    _: SameOrigin,
    _officer: Officer,
    Path((id, character_id)): Path<(i64, i64)>,
) -> Result<StatusCode, RaidError> {
    super::remove_attendee(&state.pool, id, character_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/raids/{id}/loot`.
async fn record_loot(
    state: State,
    _: SameOrigin,
    _officer: Officer,
    Path(id): Path<i64>,
    Json(input): Json<LootInput>,
) -> Result<(StatusCode, Json<LootEntry>), RaidError> {
    let entry = super::record_loot(&state.pool, id, &input).await?;
    Ok((StatusCode::CREATED, Json(entry)))
}

/* --- loot --- */

/// `GET /api/loot?zone=&boss_id=&item_id=&character_id=&class=&quality=&limit=`: the loot
/// history, latest first.
async fn list_loot(
    state: State,
    _user: GuildMember,
    Query(filter): Query<LootFilter>,
) -> Result<Json<Vec<LootEntry>>> {
    Ok(Json(super::loot(&state.pool, &filter).await?))
}

async fn update_loot(
    state: State,
    _: SameOrigin,
    _officer: Officer,
    Path(id): Path<i64>,
    Json(input): Json<LootUpdate>,
) -> Result<Json<LootEntry>, RaidError> {
    Ok(Json(super::update_loot(&state.pool, id, &input).await?))
}

async fn delete_loot(
    state: State,
    _: SameOrigin,
    _officer: Officer,
    Path(id): Path<i64>,
) -> Result<StatusCode, RaidError> {
    super::delete_loot(&state.pool, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/* --- bosses --- */

async fn list_bosses(state: State, _user: GuildMember) -> Result<Json<Vec<Boss>>> {
    Ok(Json(super::bosses(&state.pool).await?))
}

async fn boss_detail(
    state: State,
    _user: GuildMember,
    Path(id): Path<i64>,
) -> Result<Json<BossDetail>, RaidError> {
    Ok(Json(super::boss_detail(&state.pool, id).await?))
}

/// `GET /api/bosses/{id}/items`: the items a boss drops: its loot table, then any other item
/// recorded from it or planned under it.
async fn boss_items(
    state: State,
    _user: GuildMember,
    Path(id): Path<i64>,
) -> Result<Json<Vec<BossItem>>, RaidError> {
    Ok(Json(super::boss_items(&state.pool, id).await?))
}

/* --- items --- */

async fn list_items(state: State, _user: GuildMember) -> Result<Json<Vec<Item>>> {
    Ok(Json(super::items(&state.pool).await?))
}

async fn create_item(
    state: State,
    _: SameOrigin,
    _officer: Officer,
    Json(input): Json<ItemInput>,
) -> Result<(StatusCode, Json<Item>), RaidError> {
    let item = super::create_item(&state.pool, &input).await?;
    Ok((StatusCode::CREATED, Json(item)))
}

async fn item_detail(
    state: State,
    _user: GuildMember,
    Path(id): Path<i64>,
) -> Result<Json<ItemDetail>, RaidError> {
    Ok(Json(super::item_detail(&state.pool, id).await?))
}

/// `GET /api/items/game/{game_item_id}`: the guild's item for one of the game's items, by the
/// game's own id; 404 until the guild has one.
async fn item_detail_by_game_item(
    state: State,
    _user: GuildMember,
    Path(game_item_id): Path<i32>,
) -> Result<Json<ItemDetail>, RaidError> {
    Ok(Json(
        super::item_detail_by_game_item(&state.pool, game_item_id).await?,
    ))
}

async fn update_item(
    state: State,
    _: SameOrigin,
    _officer: Officer,
    Path(id): Path<i64>,
    Json(input): Json<ItemInput>,
) -> Result<Json<Item>, RaidError> {
    Ok(Json(super::update_item(&state.pool, id, &input).await?))
}

async fn delete_item(
    state: State,
    _: SameOrigin,
    _officer: Officer,
    Path(id): Path<i64>,
) -> Result<StatusCode, RaidError> {
    super::delete_item(&state.pool, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/* --- loot priorities (officers only, reads too) --- */

async fn list_priorities(
    state: State,
    _officer: Officer,
) -> Result<Json<Vec<priorities::Priority>>> {
    Ok(Json(priorities::priorities(&state.pool).await?))
}

async fn create_priority(
    state: State,
    _: SameOrigin,
    _officer: Officer,
    Json(input): Json<priorities::PriorityInput>,
) -> Result<(StatusCode, Json<priorities::Priority>), RaidError> {
    let priority = priorities::create(&state.pool, &input).await?;
    Ok((StatusCode::CREATED, Json(priority)))
}

async fn update_priority(
    state: State,
    _: SameOrigin,
    _officer: Officer,
    Path(id): Path<i64>,
    Json(input): Json<priorities::PriorityUpdate>,
) -> Result<Json<priorities::Priority>, RaidError> {
    Ok(Json(priorities::update(&state.pool, id, &input).await?))
}

async fn delete_priority(
    state: State,
    _: SameOrigin,
    _officer: Officer,
    Path(id): Path<i64>,
) -> Result<StatusCode, RaidError> {
    priorities::delete(&state.pool, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, serde::Deserialize)]
struct LineBody {
    characters: Vec<priorities::LineInput>,
}

/// `PUT /api/loot-priorities/{id}/characters`: who is in line, first to last.
async fn set_priority_line(
    state: State,
    _: SameOrigin,
    _officer: Officer,
    Path(id): Path<i64>,
    Json(input): Json<LineBody>,
) -> Result<Json<priorities::Priority>, RaidError> {
    Ok(Json(
        priorities::set_line(&state.pool, id, &input.characters).await?,
    ))
}

pub fn router() -> Router<State> {
    Router::new()
        .route("/raids", get(list_raids).post(create_raid))
        .route("/raids/zones", get(zones))
        .route("/raids/calendar", get(calendar))
        .route("/raids/weeks/{number}", get(week))
        .route("/raids/effects", get(effects))
        .route("/raids/{id}/layout", axum::routing::put(set_layout))
        .route(
            "/raids/{id}/hidden-groups",
            axum::routing::put(set_hidden_groups),
        )
        .route(
            "/raids/{id}",
            get(raid_detail).put(update_raid).delete(delete_raid),
        )
        .route("/raids/{id}/attendees", axum::routing::post(add_attendees))
        .route(
            "/raids/{id}/attendees/{character_id}",
            delete(remove_attendee).put(place_attendee),
        )
        .route("/raids/{id}/loot", axum::routing::post(record_loot))
        .route("/loot", get(list_loot))
        .route(
            "/loot/{id}",
            axum::routing::put(update_loot).delete(delete_loot),
        )
        .route("/bosses", get(list_bosses))
        .route("/bosses/{id}", get(boss_detail))
        .route("/bosses/{id}/items", get(boss_items))
        .route(
            "/loot-priorities",
            get(list_priorities).post(create_priority),
        )
        .route(
            "/loot-priorities/{id}",
            axum::routing::put(update_priority).delete(delete_priority),
        )
        .route(
            "/loot-priorities/{id}/characters",
            axum::routing::put(set_priority_line),
        )
        .route("/items", get(list_items).post(create_item))
        .route(
            "/items/{id}",
            get(item_detail).put(update_item).delete(delete_item),
        )
        .route("/items/game/{game_item_id}", get(item_detail_by_game_item))
}
