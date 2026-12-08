//! Batched writes (SPEC §6): the tracker queues records and launches here and
//! flushes every 30 s, on request, and on shutdown, in one transaction.
//!
//! Open records are saved too, so a crash loses at most 30 s. The writer
//! remembers which row each open record went to and updates that row as the
//! record grows, instead of inserting duplicates.

use std::collections::HashMap;

use rusqlite::Connection;

use super::pc_on::OnSpan;
use super::session::{Record, RecordKind};
use crate::db::queries;
use crate::launches::Launch;

/// Where an open record was saved, and how long it was then.
#[derive(Clone, Copy, Debug)]
struct SavedRow {
    row: i64,
    len: i64,
}

/// Seconds not yet in the database, per exe (see [`Writer::unsaved`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Unsaved {
    pub active_sec: i64,
    pub idle_sec: i64,
    pub launches: i64,
}

pub struct Writer {
    app_ids: HashMap<String, i64>,
    /// Record id → its database row, for records saved while still open.
    open_rows: HashMap<u64, SavedRow>,
    finished: Vec<Record>,
    launches: Vec<Launch>,
    /// "PC on" spans: closed ones waiting to be saved, and the rows of
    /// spans saved while still open (span ids are their own series).
    pc_finished: Vec<OnSpan>,
    pc_rows: HashMap<u64, SavedRow>,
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
            pc_finished: Vec::new(),
            pc_rows: HashMap::new(),
            created: Vec::new(),
        }
    }

    pub fn knows_app(&self, exe: &str) -> bool {
        self.app_ids.contains_key(exe)
    }

    pub fn app_id(&self, exe: &str) -> Option<i64> {
        self.app_ids.get(exe).copied()
    }

    /// Time and launches in `[start, end)` that the database doesn't have
    /// yet: queued records and launches, plus how far each open record has
    /// grown (or shrunk) since it was last saved. Database totals plus this
    /// give live numbers without writing every second.
    pub fn unsaved(&self, open: &[Record], start: i64, end: i64) -> HashMap<String, Unsaved> {
        let mut out: HashMap<String, Unsaved> = HashMap::new();
        for record in self.finished.iter().chain(open) {
            // Records never cross a day boundary, so the start decides the day.
            if record.start < start || record.start >= end {
                continue;
            }
            let saved = self.open_rows.get(&record.id).map_or(0, |s| s.len);
            let delta = (record.end - record.start) - saved;
            let entry = out.entry(record.app.clone()).or_default();
            match record.kind {
                RecordKind::Active => entry.active_sec += delta,
                RecordKind::Idle => entry.idle_sec += delta,
            }
        }
        for launch in &self.launches {
            if (start..end).contains(&launch.ts) {
                out.entry(launch.exe.clone()).or_default().launches += 1;
            }
        }
        out
    }

    pub fn queue_records(&mut self, records: Vec<Record>) {
        self.finished.extend(records);
    }

    pub fn queue_launches(&mut self, launches: Vec<Launch>) {
        self.launches.extend(launches);
    }

    pub fn queue_pc_on(&mut self, spans: Vec<OnSpan>) {
        self.pc_finished.extend(spans);
    }

    /// "PC on" seconds in `[start, end)` that the database doesn't have yet.
    pub fn unsaved_pc_on(&self, open: Option<OnSpan>, start: i64, end: i64) -> i64 {
        self.pc_finished
            .iter()
            .chain(open.as_ref())
            .filter(|span| (start..end).contains(&span.start))
            .map(|span| {
                let saved = self.pc_rows.get(&span.id).map_or(0, |s| s.len);
                (span.end - span.start) - saved
            })
            .sum()
    }

    /// Ids of apps first seen since the last call, for the identity thread.
    pub fn take_created_apps(&mut self) -> Vec<i64> {
        std::mem::take(&mut self.created)
    }

    /// After the tracker restarts, record ids start over; forget the old mapping.
    pub fn forget_open_rows(&mut self) {
        self.open_rows.clear();
        self.pc_rows.clear();
    }

    /// Writes everything queued plus the current open records. On failure
    /// nothing is lost: the queue is kept and retried on the next flush.
    pub fn flush(
        &mut self,
        conn: &mut Connection,
        open: &[Record],
        pc_open: Option<OnSpan>,
        now: i64,
    ) -> rusqlite::Result<()> {
        if self.finished.is_empty()
            && open.is_empty()
            && self.launches.is_empty()
            && self.pc_finished.is_empty()
            && pc_open.is_none()
        {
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
            let app_id = self.get_or_create_app(&tx, &launch.exe, &mut new_apps, now)?;
            queries::insert_launch(&tx, app_id, launch.ts)?;
        }
        let mut pc_rows = self.pc_rows.clone();
        for span in &self.pc_finished {
            write_pc_on(&tx, span, &mut pc_rows)?;
            pc_rows.remove(&span.id);
        }
        if let Some(span) = &pc_open {
            write_pc_on(&tx, span, &mut pc_rows)?;
        }
        tx.commit()?;

        self.pc_rows = pc_rows;
        self.pc_finished.clear();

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
        open_rows: &mut HashMap<u64, SavedRow>,
        new_apps: &mut HashMap<String, i64>,
        now: i64,
    ) -> rusqlite::Result<()> {
        let len = record.end - record.start;
        match (open_rows.get(&record.id).copied(), len > 0) {
            (Some(saved), true) => {
                queries::update_record_end(conn, record.kind, saved.row, record.end)?;
                open_rows.insert(record.id, SavedRow { len, ..saved });
            }
            (Some(saved), false) => {
                queries::delete_record(conn, record.kind, saved.row)?;
                open_rows.remove(&record.id);
            }
            (None, true) => {
                let app_id = self.get_or_create_app(conn, &record.app, new_apps, now)?;
                let row =
                    queries::insert_record(conn, record.kind, app_id, record.start, record.end)?;
                open_rows.insert(record.id, SavedRow { row, len });
            }
            (None, false) => {}
        }
        Ok(())
    }

    fn get_or_create_app(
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

/// Saves a "PC on" span: inserted the first time, then updated as it grows.
fn write_pc_on(
    conn: &Connection,
    span: &OnSpan,
    rows: &mut HashMap<u64, SavedRow>,
) -> rusqlite::Result<()> {
    let len = span.end - span.start;
    match (rows.get(&span.id).copied(), len > 0) {
        (Some(saved), true) => {
            queries::update_pc_on_end(conn, saved.row, span.end)?;
            rows.insert(span.id, SavedRow { len, ..saved });
        }
        (Some(saved), false) => {
            queries::delete_pc_on(conn, saved.row)?;
            rows.remove(&span.id);
        }
        (None, true) => {
            let row = queries::insert_pc_on(conn, span.start, span.end)?;
            rows.insert(span.id, SavedRow { row, len });
        }
        (None, false) => {}
    }
    Ok(())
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
            .flush(&mut conn, &[record(1, RecordKind::Active, 0, 30)], None, 30)
            .unwrap();
        writer
            .flush(&mut conn, &[record(1, RecordKind::Active, 0, 60)], None, 60)
            .unwrap();
        writer.queue_records(vec![record(1, RecordKind::Active, 0, 75)]);
        writer.flush(&mut conn, &[], None, 90).unwrap();
        assert_eq!(rows(&conn, "sessions"), vec![(0, 75)]);
        assert!(writer.open_rows.is_empty());
    }

    #[test]
    fn record_that_shrinks_to_nothing_is_deleted() {
        let mut conn = open_in_memory().unwrap();
        let mut writer = Writer::new(&conn);
        writer
            .flush(
                &mut conn,
                &[record(1, RecordKind::Active, 100, 130)],
                None,
                130,
            )
            .unwrap();
        // Idle detection later trimmed it back to its start.
        writer.queue_records(vec![record(1, RecordKind::Active, 100, 100)]);
        writer
            .flush(
                &mut conn,
                &[record(2, RecordKind::Idle, 100, 400)],
                None,
                400,
            )
            .unwrap();
        assert!(rows(&conn, "sessions").is_empty());
        assert_eq!(rows(&conn, "idle_periods"), vec![(100, 400)]);
    }

    #[test]
    fn unsaved_counts_only_what_the_database_lacks() {
        let mut conn = open_in_memory().unwrap();
        let mut writer = Writer::new(&conn);
        writer
            .flush(&mut conn, &[record(1, RecordKind::Active, 0, 30)], None, 30)
            .unwrap();
        // The open record grew by 12 s and an idle period started since the flush.
        let open = [
            record(1, RecordKind::Active, 0, 42),
            record(2, RecordKind::Idle, 42, 50),
        ];
        writer.queue_launches(vec![Launch {
            exe: r"C:\a\Code.exe".into(),
            ts: 45,
        }]);
        let unsaved = writer.unsaved(&open, 0, 100);
        assert_eq!(
            unsaved[r"C:\a\Code.exe"],
            Unsaved {
                active_sec: 12,
                idle_sec: 8,
                launches: 1
            }
        );
        // Outside the day window: nothing.
        assert!(writer.unsaved(&open, 100, 200).is_empty());
    }

    #[test]
    fn pc_on_spans_are_saved_and_counted_once() {
        let mut conn = open_in_memory().unwrap();
        let mut writer = Writer::new(&conn);
        let open = |end| {
            Some(OnSpan {
                id: 1,
                start: 0,
                end,
            })
        };
        writer.flush(&mut conn, &[], open(30), 30).unwrap();
        // 12 s more since the save, not yet in the database.
        assert_eq!(writer.unsaved_pc_on(open(42), 0, 100), 12);
        writer.flush(&mut conn, &[], open(60), 60).unwrap();
        writer.queue_pc_on(vec![OnSpan {
            id: 1,
            start: 0,
            end: 75,
        }]);
        writer.flush(&mut conn, &[], None, 90).unwrap();
        assert_eq!(rows(&conn, "pc_on"), vec![(0, 75)]);
        assert_eq!(queries::pc_on_sec(&conn, 0, 100).unwrap(), 75);
        assert_eq!(writer.unsaved_pc_on(None, 0, 100), 0);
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
        writer.flush(&mut conn, &[], None, 10).unwrap();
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
