//! Batched writes (SPEC §6): the tracker queues records and launches here and
//! flushes every 30 s, on request, and on shutdown, in one transaction.
//!
//! Open records are saved too, so a crash loses at most 30 s. The writer
//! remembers which row each open record went to and updates that row as the
//! record grows, instead of inserting duplicates.

use std::collections::HashMap;

use rusqlite::Connection;

use super::session::Record;
use crate::db::queries;
use crate::launches::Launch;

pub struct Writer {
    app_ids: HashMap<String, i64>,
    /// Record id → database row id, for records saved while still open.
    open_rows: HashMap<u64, i64>,
    finished: Vec<Record>,
    launches: Vec<Launch>,
    /// Apps created by flushes since the last `take_created_apps`.
    created: Vec<i64>,
}

impl Writer {
    pub fn new(conn: &Connection) -> Self {
        let app_ids = queries::load_app_ids(conn).unwrap_or_else(|e| {
            log::error!("could not load apps: {e}");
            HashMap::new()
        });
        Self {
            app_ids,
            open_rows: HashMap::new(),
            finished: Vec::new(),
            launches: Vec::new(),
            created: Vec::new(),
        }
    }

    pub fn knows_app(&self, exe: &str) -> bool {
        self.app_ids.contains_key(exe)
    }

    pub fn queue_records(&mut self, records: Vec<Record>) {
        self.finished.extend(records);
    }

    pub fn queue_launches(&mut self, launches: Vec<Launch>) {
        self.launches.extend(launches);
    }

    /// Ids of apps first seen since the last call, for the identity thread.
    pub fn take_created_apps(&mut self) -> Vec<i64> {
        std::mem::take(&mut self.created)
    }

    /// After the tracker restarts, record ids start over; forget the old mapping.
    pub fn forget_open_rows(&mut self) {
        self.open_rows.clear();
    }

    /// Writes everything queued plus the current open records. On failure
    /// nothing is lost: the queue is kept and retried on the next flush.
    pub fn flush(
        &mut self,
        conn: &mut Connection,
        open: &[Record],
        now: i64,
    ) -> rusqlite::Result<()> {
        if self.finished.is_empty() && open.is_empty() && self.launches.is_empty() {
            return Ok(());
        }
        let tx = conn.transaction()?;
        let mut open_rows = self.open_rows.clone();
        let mut new_apps = HashMap::new();

        for record in &self.finished {
            self.write(&tx, record, &mut open_rows, &mut new_apps, now)?;
            open_rows.remove(&record.id);
        }
        for record in open {
            self.write(&tx, record, &mut open_rows, &mut new_apps, now)?;
        }
        for launch in &self.launches {
            let app_id = self.app_id(&tx, &launch.exe, &mut new_apps, now)?;
            queries::insert_launch(&tx, app_id, launch.ts)?;
        }
        tx.commit()?;

        self.open_rows = open_rows;
        self.created.extend(new_apps.values());
        self.app_ids.extend(new_apps);
        self.finished.clear();
        self.launches.clear();
        Ok(())
    }

    fn write(
        &self,
        conn: &Connection,
        record: &Record,
        open_rows: &mut HashMap<u64, i64>,
        new_apps: &mut HashMap<String, i64>,
        now: i64,
    ) -> rusqlite::Result<()> {
        let has_time = record.end > record.start;
        match (open_rows.get(&record.id).copied(), has_time) {
            (Some(row), true) => queries::update_record_end(conn, record.kind, row, record.end)?,
            (Some(row), false) => {
                queries::delete_record(conn, record.kind, row)?;
                open_rows.remove(&record.id);
            }
            (None, true) => {
                let app_id = self.app_id(conn, &record.app, new_apps, now)?;
                let row =
                    queries::insert_record(conn, record.kind, app_id, record.start, record.end)?;
                open_rows.insert(record.id, row);
            }
            (None, false) => {}
        }
        Ok(())
    }

    fn app_id(
        &self,
        conn: &Connection,
        exe: &str,
        new_apps: &mut HashMap<String, i64>,
        now: i64,
    ) -> rusqlite::Result<i64> {
        if let Some(id) = self.app_ids.get(exe).or_else(|| new_apps.get(exe)) {
            return Ok(*id);
        }
        let id = queries::get_or_create_app(conn, exe, now)?;
        new_apps.insert(exe.to_owned(), id);
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use crate::tracker::session::RecordKind;

    fn record(id: u64, kind: RecordKind, start: i64, end: i64) -> Record {
        Record {
            id,
            kind,
            app: r"C:\a\Code.exe".into(),
            start,
            end,
        }
    }

    fn rows(conn: &Connection, table: &str) -> Vec<(i64, i64)> {
        let mut stmt = conn
            .prepare(&format!("SELECT start_ts, end_ts FROM {table} ORDER BY id"))
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    #[test]
    fn open_record_is_inserted_once_then_updated_until_closed() {
        let mut conn = open_in_memory().unwrap();
        let mut writer = Writer::new(&conn);
        writer
            .flush(&mut conn, &[record(1, RecordKind::Active, 0, 30)], 30)
            .unwrap();
        writer
            .flush(&mut conn, &[record(1, RecordKind::Active, 0, 60)], 60)
            .unwrap();
        writer.queue_records(vec![record(1, RecordKind::Active, 0, 75)]);
        writer.flush(&mut conn, &[], 90).unwrap();
        assert_eq!(rows(&conn, "sessions"), vec![(0, 75)]);
        assert!(writer.open_rows.is_empty());
    }

    #[test]
    fn record_that_shrinks_to_nothing_is_deleted() {
        let mut conn = open_in_memory().unwrap();
        let mut writer = Writer::new(&conn);
        writer
            .flush(&mut conn, &[record(1, RecordKind::Active, 100, 130)], 130)
            .unwrap();
        // Idle detection later trimmed it back to its start.
        writer.queue_records(vec![record(1, RecordKind::Active, 100, 100)]);
        writer
            .flush(&mut conn, &[record(2, RecordKind::Idle, 100, 400)], 400)
            .unwrap();
        assert!(rows(&conn, "sessions").is_empty());
        assert_eq!(rows(&conn, "idle_periods"), vec![(100, 400)]);
    }

    #[test]
    fn launches_create_the_app_once() {
        let mut conn = open_in_memory().unwrap();
        let mut writer = Writer::new(&conn);
        let exe = r"C:\a\Game.exe".to_owned();
        writer.queue_launches(vec![
            Launch {
                exe: exe.clone(),
                ts: 5,
            },
            Launch {
                exe: exe.clone(),
                ts: 9,
            },
        ]);
        writer.flush(&mut conn, &[], 10).unwrap();
        assert!(writer.knows_app(&exe));
        assert_eq!(writer.take_created_apps().len(), 1);
        assert!(writer.take_created_apps().is_empty());
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM apps", [], |r| r.get(0))
            .unwrap();
        let launches: i64 = conn
            .query_row("SELECT COUNT(*) FROM launches", [], |r| r.get(0))
            .unwrap();
        assert_eq!((count, launches), (1, 2));
    }
}
