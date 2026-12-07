//! Storing limits, the alerts they've fired and time added to them.
//! Days are "YYYY-MM-DD" strings of the tracker's (day-reset aware) day.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::limits::{DONE, DayLog, Limit, Scope};

const SELECT: &str = "SELECT id, scope, target, minutes, days_mask, mode, enabled FROM limits";

/// A row as a [`Limit`]; `None` for a row with a scope this version
/// doesn't understand, which is skipped rather than failing everything.
fn limit_row(row: &Row) -> rusqlite::Result<Option<Limit>> {
    let kind: String = row.get(1)?;
    let target: Option<String> = row.get(2)?;
    let Some(scope) = Scope::from_parts(&kind, target.as_deref()) else {
        return Ok(None);
    };
    Ok(Some(Limit {
        id: row.get(0)?,
        scope,
        minutes: row.get(3)?,
        days_mask: row.get(4)?,
        strict: row.get::<_, String>(5)? == "strict",
        enabled: row.get(6)?,
    }))
}

pub fn list(conn: &Connection) -> rusqlite::Result<Vec<Limit>> {
    let mut stmt = conn.prepare_cached(&format!("{SELECT} ORDER BY id"))?;
    let rows = stmt.query_map([], limit_row)?;
    let mut limits = Vec::new();
    for row in rows {
        limits.extend(row?);
    }
    Ok(limits)
}

#[cfg(test)]
pub fn get(conn: &Connection, id: i64) -> rusqlite::Result<Option<Limit>> {
    conn.query_row(&format!("{SELECT} WHERE id = ?1"), [id], limit_row)
        .optional()
        .map(Option::flatten)
}

/// Saves a limit (a new one when `limit.id` is 0) and returns its id.
/// Editing a limit forgets today's alerts for it, so they fire again against
/// the new length. Fails with a constraint error if the app, category or
/// whole PC already has a limit.
pub fn save(conn: &mut Connection, limit: &Limit, day: &str) -> rusqlite::Result<i64> {
    let tx = conn.transaction()?;
    let mode = if limit.strict { "strict" } else { "gentle" };
    let target = limit.scope.target();
    let id = if limit.id == 0 {
        tx.execute(
            "INSERT INTO limits (scope, target, minutes, days_mask, mode, enabled)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                limit.scope.kind(),
                target,
                limit.minutes,
                limit.days_mask,
                mode,
                limit.enabled
            ],
        )?;
        tx.last_insert_rowid()
    } else {
        let changed = tx.execute(
            "UPDATE limits SET scope = ?1, target = ?2, minutes = ?3, days_mask = ?4,
                    mode = ?5, enabled = ?6
             WHERE id = ?7",
            params![
                limit.scope.kind(),
                target,
                limit.minutes,
                limit.days_mask,
                mode,
                limit.enabled,
                limit.id
            ],
        )?;
        if changed == 0 {
            return Err(rusqlite::Error::QueryReturnedNoRows);
        }
        tx.execute(
            "DELETE FROM limit_events WHERE limit_id = ?1 AND day = ?2",
            params![limit.id, day],
        )?;
        limit.id
    };
    tx.commit()?;
    Ok(id)
}

/// Deletes a limit with its alerts and added time. Returns false if it didn't exist.
pub fn delete(conn: &Connection, id: i64) -> rusqlite::Result<bool> {
    Ok(conn.execute("DELETE FROM limits WHERE id = ?1", [id])? > 0)
}

pub fn day_log(conn: &Connection, day: &str) -> rusqlite::Result<DayLog> {
    let mut log = DayLog::default();
    let mut stmt =
        conn.prepare_cached("SELECT limit_id, threshold FROM limit_events WHERE day = ?1")?;
    for row in stmt.query_map([day], |row| Ok((row.get(0)?, row.get(1)?)))? {
        log.fired.insert(row?);
    }
    log.extra_minutes = extra_minutes(conn, day)?;
    Ok(log)
}

/// Limit id → minutes added on `day`.
pub fn extra_minutes(conn: &Connection, day: &str) -> rusqlite::Result<HashMap<i64, i64>> {
    let mut stmt =
        conn.prepare_cached("SELECT limit_id, minutes FROM limit_extensions WHERE day = ?1")?;
    let rows = stmt.query_map([day], |row| Ok((row.get(0)?, row.get(1)?)))?;
    rows.collect()
}

/// Records alerts as shown. Already recorded ones are ignored.
pub fn record_alerts(
    conn: &Connection,
    limit_id: i64,
    day: &str,
    thresholds: &[i64],
    ts: i64,
) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare_cached(
        "INSERT OR IGNORE INTO limit_events (limit_id, day, threshold, ts) VALUES (?1, ?2, ?3, ?4)",
    )?;
    for threshold in thresholds {
        stmt.execute(params![limit_id, day, threshold, ts])?;
    }
    Ok(())
}

/// Adds minutes to a limit for one day ("5 more minutes"), and forgets its
/// 100% alert so the popup can come back when the extra time is up.
/// Returns false if the limit doesn't exist.
pub fn add_time(
    conn: &mut Connection,
    limit_id: i64,
    day: &str,
    minutes: i64,
) -> rusqlite::Result<bool> {
    let tx = conn.transaction()?;
    let exists: Option<i64> = tx
        .query_row("SELECT id FROM limits WHERE id = ?1", [limit_id], |r| {
            r.get(0)
        })
        .optional()?;
    if exists.is_none() {
        return Ok(false);
    }
    tx.execute(
        "INSERT INTO limit_extensions (limit_id, day, minutes) VALUES (?1, ?2, ?3)
         ON CONFLICT (limit_id, day) DO UPDATE SET minutes = minutes + excluded.minutes",
        params![limit_id, day, minutes],
    )?;
    tx.execute(
        "DELETE FROM limit_events WHERE limit_id = ?1 AND day = ?2 AND threshold = ?3",
        params![limit_id, day, DONE],
    )?;
    tx.commit()?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use crate::limits::{EVERY_DAY, WARN};

    const DAY: &str = "2026-12-07";

    fn new_limit(scope: Scope, minutes: i64) -> Limit {
        Limit {
            id: 0,
            scope,
            minutes,
            days_mask: EVERY_DAY,
            strict: false,
            enabled: true,
        }
    }

    #[test]
    fn saves_lists_and_updates_limits() {
        let mut conn = open_in_memory().unwrap();
        let id = save(&mut conn, &new_limit(Scope::App(3), 60), DAY).unwrap();
        let total = save(&mut conn, &new_limit(Scope::Total, 240), DAY).unwrap();

        let mut edited = get(&conn, id).unwrap().unwrap();
        edited.minutes = 90;
        edited.strict = true;
        edited.days_mask = 0b11111;
        save(&mut conn, &edited, DAY).unwrap();

        let limits = list(&conn).unwrap();
        assert_eq!(limits.len(), 2);
        assert_eq!(limits[0], edited);
        assert_eq!(limits[1].id, total);
        assert_eq!(limits[1].scope, Scope::Total);
    }

    #[test]
    fn one_limit_per_target() {
        let mut conn = open_in_memory().unwrap();
        save(&mut conn, &new_limit(Scope::Total, 60), DAY).unwrap();
        save(
            &mut conn,
            &new_limit(Scope::Category("Games".into()), 60),
            DAY,
        )
        .unwrap();
        assert!(save(&mut conn, &new_limit(Scope::Total, 30), DAY).is_err());
        assert!(
            save(
                &mut conn,
                &new_limit(Scope::Category("Games".into()), 30),
                DAY
            )
            .is_err()
        );
        save(
            &mut conn,
            &new_limit(Scope::Category("Social".into()), 30),
            DAY,
        )
        .unwrap();
    }

    #[test]
    fn added_time_accumulates_and_reopens_the_popup() {
        let mut conn = open_in_memory().unwrap();
        let id = save(&mut conn, &new_limit(Scope::App(3), 60), DAY).unwrap();
        record_alerts(&conn, id, DAY, &[WARN, DONE], 100).unwrap();
        record_alerts(&conn, id, DAY, &[DONE], 200).unwrap(); // duplicate ignored

        assert!(add_time(&mut conn, id, DAY, 5).unwrap());
        assert!(add_time(&mut conn, id, DAY, 30).unwrap());
        assert!(!add_time(&mut conn, 999, DAY, 5).unwrap());

        let log = day_log(&conn, DAY).unwrap();
        assert_eq!(log.extra_minutes.get(&id), Some(&35));
        assert!(log.fired.contains(&(id, WARN)));
        assert!(!log.fired.contains(&(id, DONE)));
        assert!(
            day_log(&conn, "2026-12-08")
                .unwrap()
                .extra_minutes
                .is_empty()
        );
    }

    #[test]
    fn editing_forgets_todays_alerts_and_deleting_removes_everything() {
        let mut conn = open_in_memory().unwrap();
        let id = save(&mut conn, &new_limit(Scope::App(3), 60), DAY).unwrap();
        record_alerts(&conn, id, DAY, &[WARN], 100).unwrap();
        record_alerts(&conn, id, "2026-12-06", &[WARN], 50).unwrap();
        let limit = get(&conn, id).unwrap().unwrap();
        save(&mut conn, &limit, DAY).unwrap();
        assert!(day_log(&conn, DAY).unwrap().fired.is_empty());
        assert!(!day_log(&conn, "2026-12-06").unwrap().fired.is_empty());

        add_time(&mut conn, id, DAY, 5).unwrap();
        assert!(delete(&conn, id).unwrap());
        assert!(!delete(&conn, id).unwrap());
        let leftovers: i64 = conn
            .query_row(
                "SELECT (SELECT COUNT(*) FROM limit_events) + (SELECT COUNT(*) FROM limit_extensions)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(leftovers, 0);
    }
}
