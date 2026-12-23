use anyhow::Context;
use axum::extract::Path;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use serenity::all::{Http, HttpError};
use time::{OffsetDateTime, serde::iso8601};

use super::check::{self, Overview};
use super::db;
use super::fix::{self, FixError};
use super::layout::Access;
use super::link::{self, LinkError};
use super::markdown::{self, Mentions};
use super::placeholder;
use crate::extract::{Admin, Officer, SameOrigin};
use crate::guild::Rank;
use crate::users::User;
use crate::users::UserId;
use crate::{Error, Problem, Result, State};

/// How many announcements the site shows.
const LATEST: i64 = 10;

/// A post from #public-announcements, rendered for the site.
#[derive(Debug, serde::Serialize)]
pub struct Announcement {
    /// The Discord message id, as a string: it does not fit a JavaScript number.
    pub id: String,
    /// The username of the member who posted it.
    pub author: String,
    /// The post as HTML (see `markdown`): escaped, so safe to put on the page as is.
    pub html: String,
    #[serde(with = "iso8601")]
    pub posted_at: OffsetDateTime,
    #[serde(with = "iso8601::option")]
    pub edited_at: Option<OffsetDateTime>,
    /// Hidden from the site by a superuser; only superusers are sent these.
    pub hidden: bool,
}

/// `GET /api/announcements`: the latest posts in #public-announcements, newest first. Public, as
/// the channel is, without those a superuser hid; superusers get those too, to show them again.
async fn latest(state: State, user: Option<User>) -> Result<Json<Vec<Announcement>>> {
    let with_hidden = user.is_some_and(|u| u.is_superuser);
    let posts = db::latest_announcements(&state.pool, LATEST, with_hidden)
        .await
        .context("reading the announcements")?;
    Ok(Json(
        posts
            .into_iter()
            .map(|post| {
                let db::Announcement {
                    post,
                    author,
                    hidden,
                } = post;
                let mentions: Mentions = serde_json::from_value(post.mentions).unwrap_or_default();
                Announcement {
                    id: post.message_id.to_string(),
                    author,
                    html: markdown::render(&post.content, &mentions),
                    posted_at: post.posted_at,
                    edited_at: post.edited_at,
                    hidden,
                }
            })
            .collect(),
    ))
}

#[derive(Debug, thiserror::Error, Problem)]
pub enum HideError {
    #[error("no such announcement")]
    #[problem(status = NOT_FOUND, title = "Not Found", detail = "No such announcement.")]
    NotFound,
}

#[derive(Debug, serde::Deserialize)]
pub struct Hidden {
    pub hidden: bool,
}

/// `PUT /api/admin/announcements/{id}/hidden` with `{"hidden": bool}`: superusers only. Hides a
/// post from the site, or shows it again; Discord keeps it either way.
async fn set_hidden(
    state: State,
    _: SameOrigin,
    _admin: Admin,
    Path(id): Path<String>,
    Json(body): Json<Hidden>,
) -> Result<StatusCode, HideError> {
    let id: u64 = id
        .parse()
        .map_err(|_| Error::External(HideError::NotFound))?;
    if db::set_announcement_hidden(&state.pool, id, body.hidden)
        .await
        .context("hiding an announcement")?
    {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(Error::External(HideError::NotFound))
    }
}

#[derive(Debug, thiserror::Error, Problem)]
pub enum SettingsError {
    #[error("invalid server id")]
    #[problem(
        status = UNPROCESSABLE_ENTITY,
        title = "Invalid Server ID",
        detail = "A Discord server's id is a number, such as 123456789012345678."
    )]
    InvalidGuildId,
    #[error("token refused")]
    #[problem(
        status = UNPROCESSABLE_ENTITY,
        title = "Token Refused",
        detail = "Discord did not accept that bot token. Copy it again from the Bot page of the application."
    )]
    TokenRefused,
    #[error("discord unavailable: {0}")]
    #[problem(
        status = BAD_GATEWAY,
        title = "Discord Unavailable",
        detail = "Discord could not be reached to check the token. Please try again."
    )]
    Unavailable(String),
}

/// The bot's settings as a superuser sees them: never the token itself, only whether there is one.
#[derive(Debug, serde::Serialize)]
pub struct SettingsView {
    /// As a string: it does not fit a JavaScript number.
    pub guild_id: Option<String>,
    pub has_bot_token: bool,
}

async fn view<E>(state: &State) -> Result<SettingsView, E> {
    let settings = db::settings(&state.pool)
        .await
        .context("reading the bot's settings")?;
    Ok(SettingsView {
        guild_id: settings.guild_id.map(|id| id.to_string()),
        has_bot_token: settings.bot_token.is_some(),
    })
}

/// `GET /api/admin/discord`: superusers only.
async fn settings(state: State, _admin: Admin) -> Result<Json<SettingsView>> {
    Ok(Json(view(&state).await?))
}

/// A change to the settings: an absent field stays as it is, `null` unsets it.
#[derive(Debug, serde::Deserialize)]
pub struct SettingsInput {
    #[serde(default, deserialize_with = "crate::api::double_option")]
    guild_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "crate::api::double_option")]
    bot_token: Option<Option<String>>,
}

/// A server id as typed: digits, not zero.
fn parse_guild_id(input: &str) -> Option<u64> {
    input.trim().parse().ok().filter(|&id| id != 0)
}

/// `PUT /api/admin/discord`: superusers only. A new token is checked with Discord before it is
/// kept, then stored encrypted; the bot restarts with whatever changed.
async fn set_settings(
    state: State,
    _: SameOrigin,
    _admin: Admin,
    Json(input): Json<SettingsInput>,
) -> Result<Json<SettingsView>, SettingsError> {
    let guild_id = match input.guild_id {
        Some(Some(id)) => Some(Some(
            parse_guild_id(&id).ok_or(Error::External(SettingsError::InvalidGuildId))?,
        )),
        Some(None) => Some(None),
        None => None,
    };
    let bot_token = match input.bot_token {
        Some(Some(token)) => {
            let token = token.trim().to_string();
            if token.is_empty() {
                return Err(Error::External(SettingsError::TokenRefused));
            }
            check_token(&token).await?;
            Some(Some(
                state.encrypt(&token).context("encrypting the bot token")?,
            ))
        }
        Some(None) => Some(None),
        None => None,
    };
    if let Some(guild_id) = guild_id {
        db::set_guild_id(&state.pool, guild_id)
            .await
            .context("saving the server id")?;
    }
    if let Some(bot_token) = bot_token {
        db::set_bot_token(&state.pool, bot_token.as_ref())
            .await
            .context("saving the bot token")?;
    }
    Ok(Json(view(&state).await?))
}

/// Whether Discord takes `token` as a bot's: it answers who the bot is, or 401.
async fn check_token(token: &str) -> Result<(), SettingsError> {
    match Http::new(token).get_current_user().await {
        Ok(_) => Ok(()),
        Err(serenity::Error::Http(HttpError::UnsuccessfulRequest(response)))
            if response.status_code.as_u16() == 401 =>
        {
            Err(Error::External(SettingsError::TokenRefused))
        }
        Err(error) => Err(Error::External(SettingsError::Unavailable(
            error.to_string(),
        ))),
    }
}

/// `GET /api/admin/discord/check`: officers only. How the bot and the server stand, and where
/// the server's roles differ from the site's ranks (see `check`), read from Discord now.
async fn role_check(state: State, _officer: Officer) -> Result<Json<Overview>> {
    Ok(Json(check::overview(&state).await?))
}

/// `POST /api/admin/discord/fix/categories`: officers only. Puts the bot's categories in order
/// (see `order`); nothing else moves.
async fn fix_categories(
    state: State,
    _: SameOrigin,
    _officer: Officer,
) -> Result<StatusCode, FixError> {
    fix::fix_categories(&state).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/admin/discord/fix/roles`: officers only. Puts the bot's roles in order (see
/// `order`); nothing else moves.
async fn fix_roles(state: State, _: SameOrigin, _officer: Officer) -> Result<StatusCode, FixError> {
    fix::fix_roles(&state).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/admin/discord/fix/create`: officers only. Makes the bot's roles, categories, and
/// announcements channels the server lacks (see `fix`).
async fn create_channels(
    state: State,
    _: SameOrigin,
    _officer: Officer,
) -> Result<StatusCode, FixError> {
    fix::create_channels(&state).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/admin/discord/fix/announcements`: officers only. Moves the announcements channels
/// to the top of the list under their own names (see `fix`).
async fn fix_announcements(
    state: State,
    _: SameOrigin,
    _officer: Officer,
) -> Result<StatusCode, FixError> {
    fix::fix_announcements(&state).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/admin/discord/fix/permissions`: officers only. Sets the bot's permission entries on
/// its categories and announcements channels where they differ (see `fix`).
async fn fix_permissions(
    state: State,
    _: SameOrigin,
    _officer: Officer,
) -> Result<StatusCode, FixError> {
    fix::fix_permissions(&state).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/admin/discord/fix/sync/{channel}`: officers only. Syncs a channel in one of the
/// bot's categories with it again (see `fix`).
async fn sync_channel(
    state: State,
    _: SameOrigin,
    _officer: Officer,
    Path(channel): Path<String>,
) -> Result<StatusCode, FixError> {
    let channel = channel
        .parse()
        .map_err(|_| Error::External(FixError::NotInOurCategory))?;
    fix::sync_channel(&state, channel).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Which role to give to whom: the bot's role for `to` (its key, such as `role:member`) to
/// everyone holding the server's role `from` (a Discord id, as a string).
#[derive(Debug, serde::Deserialize)]
pub struct GiveInput {
    from: String,
    to: String,
}

#[derive(Debug, serde::Serialize)]
pub struct Given {
    /// How many people it was given to.
    pub given: usize,
}

/// `POST /api/admin/discord/fix/give`: officers only. Gives one of the bot's roles to everyone
/// holding another of the server's roles (see `fix`); takes none away. The leader's and officers'
/// roles, which run the Discord server, only a superuser gives.
async fn give_role(
    state: State,
    _: SameOrigin,
    officer: Officer,
    Json(input): Json<GiveInput>,
) -> Result<Json<Given>, FixError> {
    let from = input
        .from
        .parse()
        .map_err(|_| Error::External(FixError::NoSuchRole))?;
    let to = Access::ALL
        .into_iter()
        .find(|access| access.key() == input.to)
        .ok_or(Error::External(FixError::RoleMissing))?;
    if to.is_administrator() && !officer.is_superuser {
        return Err(Error::External(FixError::SuperusersOnly));
    }
    let given = fix::give_role(&state, from, to).await?;
    Ok(Json(Given { given }))
}

/// `POST /api/admin/discord/fix/administrators`: officers only. Gives the leader's and officers'
/// roles Administrator where they lack it (see `fix`).
async fn fix_administrators(
    state: State,
    _: SameOrigin,
    _officer: Officer,
) -> Result<StatusCode, FixError> {
    fix::fix_administrators(&state).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// How many roles a fix gave or took.
#[derive(Debug, serde::Serialize)]
pub struct Changed {
    pub changed: usize,
}

/// `POST /api/admin/discord/fix/members/give`: officers only. Gives linked members in the server
/// their rank's role where they lack it (see `fix`).
async fn give_member_roles(
    state: State,
    _: SameOrigin,
    _officer: Officer,
) -> Result<Json<Changed>, FixError> {
    let changed = fix::fix_member_roles(&state, fix::MemberFix::Give).await?;
    Ok(Json(Changed { changed }))
}

/// `POST /api/admin/discord/fix/members/take`: officers only. Takes from linked members the bot's
/// roles their ranks do not call for (see `fix`).
async fn take_member_roles(
    state: State,
    _: SameOrigin,
    _officer: Officer,
) -> Result<Json<Changed>, FixError> {
    let changed = fix::fix_member_roles(&state, fix::MemberFix::Take).await?;
    Ok(Json(Changed { changed }))
}

/// `POST /api/admin/discord/fix/colors`: officers only. Gives the bot's roles their levels'
/// colors where they differ (see `fix`).
async fn fix_colors(
    state: State,
    _: SameOrigin,
    _officer: Officer,
) -> Result<StatusCode, FixError> {
    fix::fix_colors(&state).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/admin/discord/fix/rename/{key}`: officers only. Renames the bot's role for that
/// level (`role:officer`) to the bot's own name for it (see `fix`).
async fn rename_role(
    state: State,
    _: SameOrigin,
    _officer: Officer,
    Path(key): Path<String>,
) -> Result<StatusCode, FixError> {
    let access = Access::ALL
        .into_iter()
        .find(|access| access.key() == key)
        .ok_or(Error::External(FixError::RoleMissing))?;
    fix::rename_role(&state, access).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The server's role to use, a Discord id as a string (it does not fit a JavaScript number).
#[derive(Debug, serde::Deserialize)]
pub struct RoleInput {
    id: String,
}

/// `PUT /api/admin/discord/roles/{key}`: superusers only. Makes another of the server's roles the
/// bot's role for that level (`role:officer`), renaming nothing (see `fix`).
async fn set_role(
    state: State,
    _: SameOrigin,
    _admin: Admin,
    Path(key): Path<String>,
    Json(input): Json<RoleInput>,
) -> Result<StatusCode, FixError> {
    let access = Access::ALL
        .into_iter()
        .find(|access| access.key() == key)
        .ok_or(Error::External(FixError::RoleMissing))?;
    let id = input
        .id
        .trim()
        .parse()
        .map_err(|_| Error::External(FixError::NotAUsableRole))?;
    fix::set_role(&state, access, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Whose Discord account to link: a Discord user id (a string, as it does not fit a JavaScript
/// number) and the member's id on the site.
#[derive(Debug, serde::Deserialize)]
pub struct LinkInput {
    discord_id: String,
    user_id: UserId,
}

/// `POST /api/admin/discord/links`: superusers only. Links a Discord account to a member who has
/// not linked it themselves (see `link`). Not officers: whoever holds the Discord account can then
/// sign in as the member, a superuser included.
async fn link_account(
    state: State,
    _: SameOrigin,
    _admin: Admin,
    Json(input): Json<LinkInput>,
) -> Result<StatusCode, LinkError> {
    link::link(&state, &input.discord_id, input.user_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/admin/discord/links/{discord_id}`: superusers only. Takes a Discord account off
/// the member it is linked to, leaving it free to link again (see `link`).
async fn unlink_account(
    state: State,
    _: SameOrigin,
    _admin: Admin,
    Path(discord_id): Path<String>,
) -> Result<StatusCode, LinkError> {
    link::unlink(&state, &discord_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/admin/discord/fix/purge`: officers only. Takes the bot's roles (but the leader's
/// and officers') from everyone in the server with neither a linked account nor a placeholder rank
/// (see `fix`).
async fn purge(state: State, _: SameOrigin, _officer: Officer) -> Result<Json<Changed>, FixError> {
    let changed = fix::purge(&state).await?;
    Ok(Json(Changed { changed }))
}

/// The rank to hold for a Discord account until it is linked.
#[derive(Debug, serde::Deserialize)]
pub struct PlaceholderInput {
    rank: Rank,
}

/// `PUT /api/admin/discord/placeholders/{discord_id}`: officers only. Sets the placeholder rank
/// of a Discord account linked to no one (see `placeholder`).
async fn set_placeholder(
    state: State,
    _: SameOrigin,
    officer: Officer,
    Path(discord_id): Path<String>,
    Json(input): Json<PlaceholderInput>,
) -> Result<StatusCode, LinkError> {
    placeholder::set(&state, &discord_id, input.rank, officer.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/admin/discord/placeholders/{discord_id}`: officers only. Removes it.
async fn remove_placeholder(
    state: State,
    _: SameOrigin,
    _officer: Officer,
    Path(discord_id): Path<String>,
) -> Result<StatusCode, LinkError> {
    placeholder::remove(&state, &discord_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> Router<State> {
    Router::new().route("/announcements", get(latest))
}

/// The Administration pages' routes, under `/api/admin`.
pub fn admin_router() -> Router<State> {
    Router::new()
        .route("/announcements/{id}/hidden", axum::routing::put(set_hidden))
        .route("/discord", get(settings).put(set_settings))
        .route("/discord/check", get(role_check))
        .route("/discord/fix/categories", post(fix_categories))
        .route("/discord/fix/roles", post(fix_roles))
        .route("/discord/fix/create", post(create_channels))
        .route("/discord/fix/announcements", post(fix_announcements))
        .route("/discord/fix/sync/{channel}", post(sync_channel))
        .route("/discord/fix/give", post(give_role))
        .route("/discord/roles/{key}", axum::routing::put(set_role))
        .route("/discord/fix/permissions", post(fix_permissions))
        .route("/discord/fix/administrators", post(fix_administrators))
        .route("/discord/fix/rename/{key}", post(rename_role))
        .route("/discord/fix/colors", post(fix_colors))
        .route("/discord/fix/members/give", post(give_member_roles))
        .route("/discord/fix/members/take", post(take_member_roles))
        .route("/discord/fix/purge", post(purge))
        .route(
            "/discord/placeholders/{discord_id}",
            axum::routing::put(set_placeholder).delete(remove_placeholder),
        )
        .route("/discord/links", post(link_account))
        .route(
            "/discord/links/{discord_id}",
            axum::routing::delete(unlink_account),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_id_is_a_positive_number() {
        assert_eq!(
            parse_guild_id(" 123456789012345678 "),
            Some(123456789012345678)
        );
        assert_eq!(parse_guild_id("0"), None);
        assert_eq!(parse_guild_id("-5"), None);
        assert_eq!(parse_guild_id("guild"), None);
    }

    #[test]
    fn a_change_tells_absent_from_null() {
        let input: SettingsInput = serde_json::from_str(r#"{"bot_token": null}"#).unwrap();
        assert_eq!(input.guild_id, None);
        assert_eq!(input.bot_token, Some(None));
    }
}
