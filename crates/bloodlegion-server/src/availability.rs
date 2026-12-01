//! When each player can raid: an hour at a time on the guild's clock, free or maybe (an hour not
//! listed is not free), as a weekly pattern and as dates that replace it. A day's hours run from
//! 6 AM to 6 AM, so 1 AM Thursday is Wednesday night. Members and above keep their own; officers
//! see everyone's, to pick raid nights.

mod db;

use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::routing::{get, put};
use axum::{Json, Router};
use time::Date;

use crate::extract::{GuildMember, Officer, SameOrigin};
use crate::guild::Rank;
use crate::users::UserId;
use crate::{Error, Problem, Result, State};

/// How far ahead a date may be marked, and how many days an officer's listing spans at most.
const MAX_DAYS: i64 = 92;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    Free,
    Maybe,
}

/// An hour of the weekly pattern: ISO weekday (1 is Monday) and hour (0 to 23; below 6 is the
/// night after the weekday).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WeeklyHour {
    pub weekday: i16,
    pub hour: i16,
    pub state: Availability,
}

/// An hour of a day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DayHour {
    pub hour: i16,
    pub state: Availability,
}

/// A date a player marked, which replaces the weekly pattern that day.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Day {
    #[serde(with = "crate::local_time::date")]
    pub date: Date,
    pub hours: Vec<DayHour>,
}

/// A player's availability.
#[derive(Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Schedule {
    pub weekly: Vec<WeeklyHour>,
    pub days: Vec<Day>,
}

/// A player's availability, for officers.
#[derive(Debug, serde::Serialize)]
pub struct PlayerSchedule {
    pub user_id: UserId,
    pub username: String,
    pub guild_rank: Rank,
    #[serde(flatten)]
    pub schedule: Schedule,
}

#[derive(Debug, thiserror::Error, Problem)]
pub enum AvailabilityError {
    #[error("not a member")]
    #[problem(
        status = FORBIDDEN,
        title = "Forbidden",
        detail = "Only the guild's members and above keep an availability."
    )]
    NotMember,
    #[error("invalid hours")]
    #[problem(
        status = UNPROCESSABLE_ENTITY,
        title = "Invalid Hours",
        detail = "Each hour is 0 to 23 (and each weekday 1 to 7), listed once."
    )]
    InvalidHours,
    #[error("invalid date")]
    #[problem(
        status = UNPROCESSABLE_ENTITY,
        title = "Invalid Date",
        detail = "A date is written 2026-12-09, from yesterday to three months ahead."
    )]
    InvalidDate,
}

fn may_keep(user: &GuildMember) -> Result<(), AvailabilityError> {
    if user.is_superuser || user.guild_rank.is_member() {
        Ok(())
    } else {
        Err(Error::External(AvailabilityError::NotMember))
    }
}

fn distinct<T: PartialEq>(keys: &[T]) -> bool {
    keys.iter()
        .enumerate()
        .all(|(i, key)| !keys[..i].contains(key))
}

fn check_weekly(hours: &[WeeklyHour]) -> Result<(), AvailabilityError> {
    let valid = hours
        .iter()
        .all(|h| (1..=7).contains(&h.weekday) && (0..=23).contains(&h.hour))
        && distinct(
            &hours
                .iter()
                .map(|h| (h.weekday, h.hour))
                .collect::<Vec<_>>(),
        );
    valid
        .then_some(())
        .ok_or(Error::External(AvailabilityError::InvalidHours))
}

fn check_day(hours: &[DayHour]) -> Result<(), AvailabilityError> {
    let valid = hours.iter().all(|h| (0..=23).contains(&h.hour))
        && distinct(&hours.iter().map(|h| h.hour).collect::<Vec<_>>());
    valid
        .then_some(())
        .ok_or(Error::External(AvailabilityError::InvalidHours))
}

/// Today on the guild's clock.
async fn today(state: &State) -> Result<Date, AvailabilityError> {
    Ok(db::today(&state.pool).await?)
}

/// A date one may mark: from yesterday (the night may still be on) to `MAX_DAYS` ahead.
async fn markable(state: &State, text: &str) -> Result<Date, AvailabilityError> {
    let date = crate::local_time::parse_date(text)
        .ok_or(Error::External(AvailabilityError::InvalidDate))?;
    let today = today(state).await?;
    let days = (date - today).whole_days();
    if (-1..=MAX_DAYS).contains(&days) {
        Ok(date)
    } else {
        Err(Error::External(AvailabilityError::InvalidDate))
    }
}

/// `GET /api/availability/self`: the caller's weekly pattern and the dates they marked, from
/// yesterday on.
async fn own(state: State, user: GuildMember) -> Result<Json<Schedule>, AvailabilityError> {
    may_keep(&user)?;
    let from = today(&state).await? - time::Duration::days(1);
    Ok(Json(db::schedule(&state.pool, user.id, from).await?))
}

#[derive(Debug, serde::Deserialize)]
struct WeeklyInput {
    hours: Vec<WeeklyHour>,
}

/// `PUT /api/availability/self/weekly`: replaces the caller's weekly pattern.
async fn set_weekly(
    state: State,
    _: SameOrigin,
    user: GuildMember,
    Json(input): Json<WeeklyInput>,
) -> Result<StatusCode, AvailabilityError> {
    may_keep(&user)?;
    check_weekly(&input.hours)?;
    db::set_weekly(&state.pool, user.id, &input.hours).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, serde::Deserialize)]
struct DayInput {
    hours: Vec<DayHour>,
}

/// `PUT /api/availability/self/days/{date}`: marks a date, replacing the weekly pattern that day
/// with these hours (none: not free at all).
async fn set_day(
    state: State,
    _: SameOrigin,
    user: GuildMember,
    Path(date): Path<String>,
    Json(input): Json<DayInput>,
) -> Result<StatusCode, AvailabilityError> {
    may_keep(&user)?;
    let date = markable(&state, &date).await?;
    check_day(&input.hours)?;
    db::set_day(&state.pool, user.id, date, &input.hours).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/availability/self/days/{date}`: the weekly pattern holds that day again.
async fn clear_day(
    state: State,
    _: SameOrigin,
    user: GuildMember,
    Path(date): Path<String>,
) -> Result<StatusCode, AvailabilityError> {
    may_keep(&user)?;
    let date = crate::local_time::parse_date(&date)
        .ok_or(Error::External(AvailabilityError::InvalidDate))?;
    db::clear_day(&state.pool, user.id, date).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/availability/users/{id}`: officers only. A player's weekly pattern and the dates
/// they marked, from yesterday on (an account that keeps none has an empty one).
async fn player(
    state: State,
    _officer: Officer,
    Path(id): Path<UserId>,
) -> Result<Json<Schedule>, AvailabilityError> {
    let from = today(&state).await? - time::Duration::days(1);
    Ok(Json(db::schedule(&state.pool, id, from).await?))
}

#[derive(Debug, serde::Deserialize)]
struct Span {
    from: String,
    to: String,
}

/// `GET /api/availability?from=2026-12-08&to=2026-12-14`: officers only. Every member and
/// above, by rank then name, with their weekly pattern and the dates they marked in the span.
async fn everyone(
    state: State,
    _officer: Officer,
    Query(span): Query<Span>,
) -> Result<Json<Vec<PlayerSchedule>>, AvailabilityError> {
    let parse = |text: &str| {
        crate::local_time::parse_date(text).ok_or(Error::External(AvailabilityError::InvalidDate))
    };
    let (from, to) = (parse(&span.from)?, parse(&span.to)?);
    if !(0..=MAX_DAYS).contains(&(to - from).whole_days()) {
        return Err(Error::External(AvailabilityError::InvalidDate));
    }
    Ok(Json(db::everyone(&state.pool, from, to).await?))
}

pub fn router() -> Router<State> {
    Router::new()
        .route("/", get(everyone))
        .route("/users/{id}", get(player))
        .route("/self", get(own))
        .route("/self/weekly", put(set_weekly))
        .route("/self/days/{date}", put(set_day).delete(clear_day))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::guild::tests::member;
    use sqlx::PgPool;
    use time::macros::date;

    const FREE: Availability = Availability::Free;
    const MAYBE: Availability = Availability::Maybe;

    #[test]
    fn hours_are_checked() {
        let at = |weekday, hour| WeeklyHour {
            weekday,
            hour,
            state: FREE,
        };
        assert!(check_weekly(&[at(3, 18), at(3, 1), at(2, 18)]).is_ok());
        assert!(check_weekly(&[at(3, 18), at(3, 18)]).is_err(), "twice");
        assert!(check_weekly(&[at(0, 18)]).is_err());
        assert!(check_weekly(&[at(3, 24)]).is_err());
        assert!(
            check_day(&[DayHour {
                hour: -1,
                state: FREE
            }])
            .is_err()
        );
    }

    #[sqlx::test]
    async fn keeps_a_pattern_and_the_days_that_replace_it(pool: PgPool) {
        let ey = member(&pool, "Ey", Rank::Raider).await;
        let weekly = vec![
            WeeklyHour {
                weekday: 3,
                hour: 18,
                state: FREE,
            },
            WeeklyHour {
                weekday: 3,
                hour: 1,
                state: MAYBE,
            },
        ];
        db::set_weekly(&pool, ey.id, &weekly).await.unwrap();
        let launch = date!(2026 - 12 - 09);
        let hours = vec![
            DayHour {
                hour: 18,
                state: FREE,
            },
            DayHour {
                hour: 19,
                state: FREE,
            },
        ];
        db::set_day(&pool, ey.id, launch, &hours).await.unwrap();
        // A day marked with no hours: not free at all.
        db::set_day(&pool, ey.id, date!(2026 - 12 - 16), &[])
            .await
            .unwrap();

        let schedule = db::schedule(&pool, ey.id, launch).await.unwrap();
        assert_eq!(schedule.weekly.len(), 2);
        assert_eq!(
            schedule.days,
            vec![
                Day {
                    date: launch,
                    hours: hours.clone()
                },
                Day {
                    date: date!(2026 - 12 - 16),
                    hours: vec![]
                }
            ]
        );
        // Earlier dates are left out.
        let later = db::schedule(&pool, ey.id, date!(2026 - 12 - 10))
            .await
            .unwrap();
        assert_eq!(later.days.len(), 1);

        // Marking it again replaces its hours; clearing it brings the pattern back.
        db::set_day(&pool, ey.id, launch, &hours[..1])
            .await
            .unwrap();
        let schedule = db::schedule(&pool, ey.id, launch).await.unwrap();
        assert_eq!(schedule.days[0].hours, hours[..1]);
        db::clear_day(&pool, ey.id, launch).await.unwrap();
        let schedule = db::schedule(&pool, ey.id, launch).await.unwrap();
        assert_eq!(schedule.days.len(), 1);

        // A new pattern replaces the old.
        db::set_weekly(&pool, ey.id, &weekly[..1]).await.unwrap();
        assert_eq!(
            db::schedule(&pool, ey.id, launch).await.unwrap().weekly,
            weekly[..1]
        );
    }

    #[sqlx::test]
    async fn officers_see_the_members_and_above(pool: PgPool) {
        let raider = member(&pool, "Raider", Rank::Raider).await;
        let _blank = member(&pool, "Blank", Rank::Member).await;
        let friend = member(&pool, "Friend", Rank::Friend).await;
        db::set_weekly(
            &pool,
            friend.id,
            &[WeeklyHour {
                weekday: 1,
                hour: 20,
                state: FREE,
            }],
        )
        .await
        .unwrap();
        db::set_day(
            &pool,
            raider.id,
            date!(2026 - 12 - 09),
            &[DayHour {
                hour: 20,
                state: MAYBE,
            }],
        )
        .await
        .unwrap();
        db::set_day(&pool, raider.id, date!(2026 - 12 - 20), &[])
            .await
            .unwrap();

        let all = db::everyone(&pool, date!(2026 - 12 - 08), date!(2026 - 12 - 14))
            .await
            .unwrap();
        let names: Vec<_> = all.iter().map(|p| p.username.as_str()).collect();
        assert_eq!(names, vec!["Raider", "Blank"], "by rank; no friends");
        assert_eq!(all[0].schedule.days.len(), 1, "only the span's dates");
    }
}
