/*
# Availability

When each player (an account, whichever character they bring) can raid, an hour at a time, on the
guild's clock: free or maybe; an hour not listed is not free. A day's hours run from 6 AM to 6 AM
the next morning, so 1 AM Thursday is Wednesday night (`hour` 1 on Wednesday).

A weekly pattern (`availability_weekly`, ISO weekdays: 1 is Monday) holds every week; a date a
player marked (`availability_days`, with its hours in `availability_day_hours`) replaces the
pattern for that day, its unlisted hours not free.
*/

CREATE TABLE availability_weekly (
    user_id bigint NOT NULL
        CONSTRAINT availability_weekly_user_id_fkey
        REFERENCES users(id) ON DELETE CASCADE,
    weekday smallint NOT NULL
        CONSTRAINT availability_weekly_weekday_check
        CHECK (weekday BETWEEN 1 AND 7),
    hour smallint NOT NULL
        CONSTRAINT availability_weekly_hour_check
        CHECK (hour BETWEEN 0 AND 23),
    state text NOT NULL
        CONSTRAINT availability_weekly_state_check
        CHECK (state IN ('free', 'maybe')),
    PRIMARY KEY (user_id, weekday, hour)
);

CREATE TABLE availability_days (
    user_id bigint NOT NULL
        CONSTRAINT availability_days_user_id_fkey
        REFERENCES users(id) ON DELETE CASCADE,
    date date NOT NULL,
    updated_at timestamp with time zone NOT NULL DEFAULT now(),
    PRIMARY KEY (user_id, date)
);

CREATE TABLE availability_day_hours (
    user_id bigint NOT NULL,
    date date NOT NULL,
    hour smallint NOT NULL
        CONSTRAINT availability_day_hours_hour_check
        CHECK (hour BETWEEN 0 AND 23),
    state text NOT NULL
        CONSTRAINT availability_day_hours_state_check
        CHECK (state IN ('free', 'maybe')),
    PRIMARY KEY (user_id, date, hour),
    CONSTRAINT availability_day_hours_day_fkey
        FOREIGN KEY (user_id, date) REFERENCES availability_days(user_id, date) ON DELETE CASCADE
);
