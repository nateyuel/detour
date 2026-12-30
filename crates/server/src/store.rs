//! Days and their events in Postgres. Events are only ever added.

use anyhow::{Context, Result};
use sqlx::{PgPool, Row, types::Json};
use uuid::Uuid;

use crate::state::Command;

/// How long a day is kept after it was made.
const KEPT_HOURS: i32 = 24;

/// Safe to run at every start, and by several processes at once.
const SCHEMA: &str = "
    SELECT pg_advisory_xact_lock(720265);
    CREATE TABLE IF NOT EXISTS days (
        id uuid PRIMARY KEY,
        created_at timestamptz NOT NULL DEFAULT now()
    );
    CREATE TABLE IF NOT EXISTS events (
        day_id uuid NOT NULL REFERENCES days ON DELETE CASCADE,
        seq bigint NOT NULL,
        at timestamptz NOT NULL DEFAULT now(),
        command jsonb NOT NULL,
        PRIMARY KEY (day_id, seq)
    );
    CREATE TABLE IF NOT EXISTS messages_read (
        on_day date PRIMARY KEY,
        count integer NOT NULL
    );
";

/// # Errors
///
/// If the database cannot be reached.
pub async fn prepare(pool: &PgPool) -> Result<()> {
    sqlx::raw_sql(SCHEMA).execute(pool).await?;
    Ok(())
}

/// # Errors
///
/// If the database cannot be written.
pub async fn create_day(pool: &PgPool) -> Result<Uuid> {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO days (id) VALUES ($1)")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(id)
}

/// The commands of a day in order, or `None` if there is no such day.
///
/// # Errors
///
/// If the database cannot be read or holds a command this version does not know.
pub async fn events(pool: &PgPool, day: Uuid) -> Result<Option<Vec<Command>>> {
    let exists = sqlx::query("SELECT 1 FROM days WHERE id = $1")
        .bind(day)
        .fetch_optional(pool)
        .await?;
    if exists.is_none() {
        return Ok(None);
    }
    let rows = sqlx::query("SELECT command FROM events WHERE day_id = $1 ORDER BY seq")
        .bind(day)
        .fetch_all(pool)
        .await?;
    rows.iter()
        .map(|row| {
            let command: Json<Command> = row.try_get("command").context("an unknown command")?;
            Ok(command.0)
        })
        .collect::<Result<_>>()
        .map(Some)
}

/// Add the next event. Fails if another writer already used `seq`.
///
/// # Errors
///
/// If the database cannot be written.
pub async fn append(pool: &PgPool, day: Uuid, seq: u64, command: Command) -> Result<()> {
    sqlx::query("INSERT INTO events (day_id, seq, command) VALUES ($1, $2, $3)")
        .bind(day)
        .bind(i64::try_from(seq)?)
        .bind(Json(command))
        .execute(pool)
        .await?;
    Ok(())
}

/// Delete days past their time, events and all.
///
/// # Errors
///
/// If the database cannot be written.
pub async fn purge(pool: &PgPool) -> Result<u64> {
    let done =
        sqlx::query("DELETE FROM days WHERE created_at < now() - make_interval(hours => $1)")
            .bind(KEPT_HOURS)
            .execute(pool)
            .await?;
    Ok(done.rows_affected())
}

/// Count one more message for a model today, in UTC. False once there have been
/// `most`. Kept here so that a restart does not start the count again.
///
/// # Errors
///
/// If the database cannot be written.
pub async fn count_message(pool: &PgPool, most: i32) -> Result<bool> {
    let counted = sqlx::query(
        "INSERT INTO messages_read AS today
         SELECT (now() AT TIME ZONE 'utc')::date, 1 WHERE $1 > 0
         ON CONFLICT (on_day) DO UPDATE SET count = today.count + 1 WHERE today.count < $1
         RETURNING count",
    )
    .bind(most)
    .fetch_optional(pool)
    .await?;
    Ok(counted.is_some())
}
