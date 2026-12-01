use std::collections::HashMap;

use sqlx::PgPool;
use time::Date;

use super::{Availability, Day, DayHour, PlayerSchedule, Schedule, WeeklyHour};
use crate::guild::Rank;
use crate::users::UserId;

/// Today on the guild's clock.
pub async fn today(pool: &PgPool) -> sqlx::Result<Date> {
    sqlx::query_scalar!(
        r#"SELECT (now() AT TIME ZONE time_zone)::date AS "today!" FROM guild_settings"#
    )
    .fetch_one(pool)
    .await
}

async fn weekly(pool: &PgPool, users: &[i64]) -> sqlx::Result<Vec<(i64, WeeklyHour)>> {
    let rows = sqlx::query!(
        r#"SELECT user_id, weekday, hour, state AS "state: Availability"
           FROM availability_weekly
           WHERE user_id = ANY($1)
           ORDER BY user_id, weekday, hour"#,
        users,
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            (
                r.user_id,
                WeeklyHour {
                    weekday: r.weekday,
                    hour: r.hour,
                    state: r.state,
                },
            )
        })
        .collect())
}

/// The days `users` marked from `from` through `to`, by user and date.
async fn days(
    pool: &PgPool,
    users: &[i64],
    from: Date,
    to: Option<Date>,
) -> sqlx::Result<Vec<(i64, Day)>> {
    let rows = sqlx::query!(
        r#"SELECT d.user_id, d.date, h.hour AS "hour?", h.state AS "state?: Availability"
           FROM availability_days d
           LEFT JOIN availability_day_hours h ON h.user_id = d.user_id AND h.date = d.date
           WHERE d.user_id = ANY($1) AND d.date >= $2 AND ($3::date IS NULL OR d.date <= $3)
           ORDER BY d.user_id, d.date, h.hour"#,
        users,
        from,
        to,
    )
    .fetch_all(pool)
    .await?;
    let mut days: Vec<(i64, Day)> = Vec::new();
    for row in rows {
        let same = days
            .last()
            .is_some_and(|(user, day)| *user == row.user_id && day.date == row.date);
        if !same {
            days.push((
                row.user_id,
                Day {
                    date: row.date,
                    hours: Vec::new(),
                },
            ));
        }
        if let (Some(hour), Some(state), Some((_, day))) = (row.hour, row.state, days.last_mut()) {
            day.hours.push(DayHour { hour, state });
        }
    }
    Ok(days)
}

/// A player's pattern, and the days they marked from `from` on.
pub async fn schedule(pool: &PgPool, user: UserId, from: Date) -> sqlx::Result<Schedule> {
    let users = [user.0];
    Ok(Schedule {
        weekly: weekly(pool, &users)
            .await?
            .into_iter()
            .map(|(_, h)| h)
            .collect(),
        days: days(pool, &users, from, None)
            .await?
            .into_iter()
            .map(|(_, d)| d)
            .collect(),
    })
}

pub async fn set_weekly(pool: &PgPool, user: UserId, hours: &[WeeklyHour]) -> sqlx::Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::query!("DELETE FROM availability_weekly WHERE user_id = $1", user.0)
        .execute(&mut *tx)
        .await?;
    let weekdays: Vec<i16> = hours.iter().map(|h| h.weekday).collect();
    let hours_of: Vec<i16> = hours.iter().map(|h| h.hour).collect();
    let states: Vec<Availability> = hours.iter().map(|h| h.state).collect();
    sqlx::query!(
        r#"INSERT INTO availability_weekly (user_id, weekday, hour, state)
           SELECT $1, * FROM unnest($2::smallint[], $3::smallint[], $4::text[])"#,
        user.0,
        &weekdays,
        &hours_of,
        &states as &[Availability],
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

pub async fn set_day(
    pool: &PgPool,
    user: UserId,
    date: Date,
    hours: &[DayHour],
) -> sqlx::Result<()> {
    let mut tx = pool.begin().await?;
    sqlx::query!(
        r#"INSERT INTO availability_days (user_id, date) VALUES ($1, $2)
           ON CONFLICT (user_id, date) DO UPDATE SET updated_at = now()"#,
        user.0,
        date,
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "DELETE FROM availability_day_hours WHERE user_id = $1 AND date = $2",
        user.0,
        date,
    )
    .execute(&mut *tx)
    .await?;
    let hours_of: Vec<i16> = hours.iter().map(|h| h.hour).collect();
    let states: Vec<Availability> = hours.iter().map(|h| h.state).collect();
    sqlx::query!(
        r#"INSERT INTO availability_day_hours (user_id, date, hour, state)
           SELECT $1, $2, * FROM unnest($3::smallint[], $4::text[])"#,
        user.0,
        date,
        &hours_of,
        &states as &[Availability],
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

pub async fn clear_day(pool: &PgPool, user: UserId, date: Date) -> sqlx::Result<()> {
    sqlx::query!(
        "DELETE FROM availability_days WHERE user_id = $1 AND date = $2",
        user.0,
        date,
    )
    .execute(pool)
    .await?;
    Ok(())
}

/// Every enabled member and above, by rank then name, with their pattern and the days they
/// marked from `from` through `to`.
pub async fn everyone(pool: &PgPool, from: Date, to: Date) -> sqlx::Result<Vec<PlayerSchedule>> {
    let players = sqlx::query!(
        r#"SELECT id, username, guild_rank AS "guild_rank: Rank"
           FROM users
           WHERE disabled_at IS NULL
             AND guild_rank IN ('leader', 'officer', 'raider', 'trial', 'member')"#
    )
    .fetch_all(pool)
    .await?;
    let mut players: Vec<PlayerSchedule> = players
        .into_iter()
        .map(|p| PlayerSchedule {
            user_id: UserId(p.id),
            username: p.username,
            guild_rank: p.guild_rank,
            schedule: Schedule::default(),
        })
        .collect();
    players.sort_by(|a, b| {
        a.guild_rank
            .cmp(&b.guild_rank)
            .then_with(|| a.username.to_lowercase().cmp(&b.username.to_lowercase()))
    });
    let ids: Vec<i64> = players.iter().map(|p| p.user_id.0).collect();
    let index: HashMap<i64, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    for (user, hour) in weekly(pool, &ids).await? {
        players[index[&user]].schedule.weekly.push(hour);
    }
    for (user, day) in days(pool, &ids, from, Some(to)).await? {
        players[index[&user]].schedule.days.push(day);
    }
    Ok(players)
}
