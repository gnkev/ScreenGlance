//! The tracker thread. It owns the session state machine, the launch detector
//! and a database connection, and runs a 1-second tick. Everything else talks
//! to it by sending [`TrackerMsg`]s over a channel (a thread-safe queue), so
//! the tracking state itself needs no locks.

pub mod day;
pub mod ignore;
pub mod pc_on;
pub mod session;
pub mod writer;

use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use chrono::NaiveDate;
use rusqlite::Connection;
use serde::Serialize;

use crate::db::limits as limit_db;
use crate::db::queries::{self, Usage};
use crate::identity::names;
use crate::launches::LaunchDetector;
use crate::limits::{self, Categories, DONE, DayLog, Limit, LimitAlert, Scope};
use crate::platform::{Platform, SystemEvent, exe_file_name};
use crate::{lock, unix_now};
use day::{DayBoundaries, DayClock, SystemZone};
use ignore::IgnoreRules;
use pc_on::PcOnTracker;
use session::{Block, Observation, SessionTracker};
use writer::Writer;

const TICK: Duration = Duration::from_secs(1);
const LAUNCH_POLL_EVERY_TICKS: u64 = 3;
const FLUSH_EVERY_TICKS: u64 = 30;
const MAX_GAP_SEC: i64 = 60;
const LAUNCH_WINDOW_GRACE_SEC: i64 = 30;
/// A strict limit minimizes its app at most this often, so an app that
/// won't minimize can't make the popup flicker every second.
const BLOCK_EVERY_SEC: i64 = 3;

pub struct TrackerConfig {
    pub idle_threshold_sec: i64,
    pub clock: DayClock<SystemZone>,
    pub ignore: IgnoreRules,
    /// Called with the ids of apps seen for the first time.
    pub on_new_apps: NewAppsListener,
    /// Called every second while live updates are on (dashboard open).
    pub on_usage: UsageListener,
    /// Called when a limit reaches 90% or 100%, or a strict limit minimizes an app.
    pub on_limit: LimitListener,
}

#[derive(Clone, Copy, Debug)]
pub enum PauseRequest {
    ForSeconds(i64),
    UntilTomorrow,
    /// Until [`PauseRequest::Resume`]: before the disclaimer is accepted.
    UntilResumed,
    Resume,
}

/// `paused_until` while paused until resumed: the last second of year 9999.
pub const UNTIL_RESUMED: i64 = 253_402_300_799;

pub enum TrackerMsg {
    System(SystemEvent),
    Pause(PauseRequest),
    /// Save everything now, then reply on the given channel.
    Flush(Sender<()>),
    /// Turns the 1-second [`UsageTick`]s on (dashboard open) or off.
    Live(bool),
    /// Limits, time added to them or app categories changed: reload them.
    LimitsChanged,
    /// New idle timeout and ignore list from the Settings screen.
    Configure {
        idle_threshold_sec: i64,
        ignore: IgnoreRules,
    },
    Shutdown,
}

/// What the tray and dashboard show about the tracker.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackerStatus {
    /// Display name of the app being tracked right now.
    pub foreground: Option<String>,
    pub idle: bool,
    pub locked: bool,
    pub paused_until: Option<i64>,
}

/// Live usage for the dashboard (SPEC §8 `usage:tick`). Totals are today's,
/// to the second; `apps` lists only apps whose numbers changed since the
/// previous tick (all of them on the first tick after going live).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageTick {
    pub day: String,
    pub total_active_sec: i64,
    pub total_idle_sec: i64,
    /// How long the PC has been on today (idle and locked time included).
    pub pc_on_sec: i64,
    pub foreground: Option<ForegroundApp>,
    pub apps: Vec<AppUsage>,
    pub status: TrackerStatus,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForegroundApp {
    pub app_id: i64,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUsage {
    pub app_id: i64,
    #[serde(flatten)]
    pub usage: Usage,
}

pub type StatusListener = Box<dyn Fn(&TrackerStatus) + Send>;
pub type UsageListener = Box<dyn Fn(&UsageTick) + Send>;
pub type NewAppsListener = Box<dyn Fn(Vec<i64>) + Send>;
pub type LimitListener = Box<dyn Fn(LimitAlert) + Send>;

/// Cheap handle to the tracker thread, kept in Tauri's managed state.
pub struct TrackerHandle {
    tx: Sender<TrackerMsg>,
    thread: Mutex<Option<JoinHandle<()>>>,
    status: Arc<Mutex<TrackerStatus>>,
    /// Open windows that want live `usage:tick` events ("dashboard", "widget").
    live: Mutex<HashSet<&'static str>>,
}

impl TrackerHandle {
    pub fn sender(&self) -> Sender<TrackerMsg> {
        self.tx.clone()
    }

    pub fn pause(&self, request: PauseRequest) {
        let _ = self.tx.send(TrackerMsg::Pause(request));
    }

    /// Live ticks run while at least one window (`source`) wants them.
    pub fn set_live(&self, source: &'static str, on: bool) {
        let mut live = lock(&self.live);
        if on {
            live.insert(source);
        } else {
            live.remove(source);
        }
        let _ = self.tx.send(TrackerMsg::Live(!live.is_empty()));
    }

    pub fn limits_changed(&self) {
        let _ = self.tx.send(TrackerMsg::LimitsChanged);
    }

    pub fn configure(&self, idle_threshold_sec: i64, ignore: IgnoreRules) {
        let _ = self.tx.send(TrackerMsg::Configure {
            idle_threshold_sec,
            ignore,
        });
    }

    /// Asks the tracker to save, and waits up to `timeout` for it to finish.
    pub fn flush(&self, timeout: Duration) -> bool {
        flush_via(&self.tx, timeout)
    }

    pub fn status(&self) -> TrackerStatus {
        lock(&self.status).clone()
    }

    /// Saves everything and stops the thread. Safe to call more than once.
    pub fn shutdown(&self) {
        let _ = self.tx.send(TrackerMsg::Shutdown);
        if let Some(thread) = lock(&self.thread).take() {
            let _ = thread.join();
        }
    }
}

pub fn flush_via(tx: &Sender<TrackerMsg>, timeout: Duration) -> bool {
    let (done_tx, done_rx) = mpsc::channel();
    tx.send(TrackerMsg::Flush(done_tx)).is_ok() && done_rx.recv_timeout(timeout).is_ok()
}

/// Starts the tracker thread.
///
/// `P: Platform + Send + 'static` means "any type implementing the Platform
/// trait that can move to another thread and borrows nothing short-lived".
pub fn spawn<P: Platform + Send + 'static>(
    platform: P,
    conn: Connection,
    config: TrackerConfig,
    on_status: StatusListener,
) -> std::io::Result<TrackerHandle> {
    let (tx, rx) = mpsc::channel();
    let status = Arc::new(Mutex::new(TrackerStatus::default()));
    let shared = Arc::clone(&status);
    let thread = thread::Builder::new()
        .name("tracker".into())
        .spawn(move || supervise(Worker::new(platform, conn, config, shared, on_status), &rx))?;
    Ok(TrackerHandle {
        tx,
        thread: Mutex::new(Some(thread)),
        status,
        live: Mutex::default(),
    })
}

/// Runs the worker; if a bug makes it panic, logs it, resets the tracking
/// state and keeps going, so one bad moment can't silently stop tracking.
fn supervise<P: Platform>(mut worker: Worker<P>, rx: &Receiver<TrackerMsg>) {
    loop {
        match catch_unwind(AssertUnwindSafe(|| worker.run(rx))) {
            Ok(()) => return,
            Err(_) => {
                log::error!("tracker crashed; restarting in 5 s");
                thread::sleep(Duration::from_secs(5));
                worker.reset();
            }
        }
    }
}

struct SavedUsage {
    day: NaiveDate,
    usage: HashMap<i64, Usage>,
    pc_on_sec: i64,
    hidden: HashSet<i64>,
    categories: Categories,
}

/// Today's limits and what has happened to them, read once per day or change.
struct LimitState {
    day: NaiveDate,
    /// `day` as stored in the database.
    key: String,
    limits: Vec<Limit>,
    log: DayLog,
}

/// An alert to send once the limit checks are done.
struct Due {
    limit_id: i64,
    threshold: i64,
    used_sec: i64,
    limit_sec: i64,
    blocked: bool,
}

struct Worker<P> {
    platform: P,
    conn: Connection,
    clock: DayClock<SystemZone>,
    idle_threshold: i64,
    ignore: IgnoreRules,
    sessions: SessionTracker<DayClock<SystemZone>>,
    pc_on: PcOnTracker<DayClock<SystemZone>>,
    launches: LaunchDetector,
    writer: Writer,
    ticks: u64,
    paused_until: Option<i64>,
    locked: bool,
    status: Arc<Mutex<TrackerStatus>>,
    last_status: Option<TrackerStatus>,
    on_status: StatusListener,
    on_new_apps: NewAppsListener,
    on_usage: UsageListener,
    on_limit: LimitListener,
    live: bool,
    /// Today's saved usage, read once per save rather than every second.
    saved_usage: Option<SavedUsage>,
    /// What the previous tick reported, to send only changes.
    last_usage: Option<(NaiveDate, HashMap<i64, Usage>)>,
    /// (exe, display name) of the foreground app, so the name isn't read
    /// from the database every tick. Cleared on flush to pick up renames.
    foreground_name: Option<(String, String)>,
    /// `None` until first needed, and after limits change.
    limits: Option<LimitState>,
    /// Limit id → when its strict mode last minimized the app.
    last_block: HashMap<i64, i64>,
}

impl<P: Platform> Worker<P> {
    fn new(
        platform: P,
        conn: Connection,
        config: TrackerConfig,
        status: Arc<Mutex<TrackerStatus>>,
        on_status: StatusListener,
    ) -> Self {
        let writer = Writer::new(&conn);
        Self {
            platform,
            sessions: SessionTracker::new(config.clock, config.idle_threshold_sec, MAX_GAP_SEC),
            pc_on: PcOnTracker::new(config.clock, MAX_GAP_SEC),
            launches: LaunchDetector::new(LAUNCH_WINDOW_GRACE_SEC),
            conn,
            clock: config.clock,
            idle_threshold: config.idle_threshold_sec,
            ignore: config.ignore,
            writer,
            ticks: 0,
            paused_until: None,
            locked: false,
            status,
            last_status: None,
            on_status,
            on_new_apps: config.on_new_apps,
            on_usage: config.on_usage,
            on_limit: config.on_limit,
            live: false,
            saved_usage: None,
            last_usage: None,
            foreground_name: None,
            limits: None,
            last_block: HashMap::new(),
        }
    }

    fn reset(&mut self) {
        let mut sessions = SessionTracker::new(self.clock, self.idle_threshold, MAX_GAP_SEC);
        let now = unix_now();
        if self.paused_until.is_some() {
            sessions.set_blocked(now, Block::Paused, true);
        }
        if self.locked {
            sessions.set_blocked(now, Block::Locked, true);
        }
        self.sessions = sessions;
        let mut pc_on = PcOnTracker::new(self.clock, MAX_GAP_SEC);
        pc_on.set_paused(now, self.paused_until.is_some());
        self.pc_on = pc_on;
        self.launches = LaunchDetector::new(LAUNCH_WINDOW_GRACE_SEC);
        self.writer.forget_open_rows();
    }

    fn run(&mut self, rx: &Receiver<TrackerMsg>) {
        log::info!("tracker started");
        let mut next_tick = Instant::now();
        loop {
            let wait = next_tick.saturating_duration_since(Instant::now());
            match rx.recv_timeout(wait) {
                Ok(TrackerMsg::Shutdown) | Err(RecvTimeoutError::Disconnected) => {
                    self.shutdown();
                    return;
                }
                Ok(msg) => self.handle(msg),
                Err(RecvTimeoutError::Timeout) => {}
            }
            // Checked after every message too, so a burst of events can't starve the tick.
            let now = Instant::now();
            if now >= next_tick {
                self.tick();
                next_tick += TICK;
                if next_tick <= now {
                    next_tick = now + TICK;
                }
            }
            self.publish_status();
        }
    }

    fn handle(&mut self, msg: TrackerMsg) {
        let now = unix_now();
        match msg {
            TrackerMsg::System(event) => {
                log::debug!("system event: {event:?}");
                match event {
                    SystemEvent::ForegroundChanged => {
                        let app = self.observe_foreground();
                        self.sessions.foreground_changed(now, app.as_deref());
                    }
                    SystemEvent::Locked => {
                        self.locked = true;
                        self.sessions.set_blocked(now, Block::Locked, true);
                    }
                    SystemEvent::Unlocked => {
                        self.locked = false;
                        self.sessions.set_blocked(now, Block::Locked, false);
                    }
                    SystemEvent::Suspending => {
                        self.sessions.set_blocked(now, Block::Suspended, true);
                        self.pc_on.set_suspended(now, true);
                        self.flush(now);
                    }
                    SystemEvent::Resumed => {
                        self.sessions.set_blocked(now, Block::Suspended, false);
                        self.pc_on.set_suspended(now, false);
                    }
                    SystemEvent::EndingSession => {
                        self.sessions.end_all(now);
                        self.pc_on.end_all(now);
                        self.flush(now);
                    }
                }
            }
            TrackerMsg::Pause(request) => {
                self.paused_until = match request {
                    PauseRequest::ForSeconds(secs) => Some(now + secs),
                    PauseRequest::UntilTomorrow => Some(self.clock.next_boundary(now)),
                    PauseRequest::UntilResumed => Some(UNTIL_RESUMED),
                    PauseRequest::Resume => None,
                };
                log::info!("pause: {request:?}");
                let paused = self.paused_until.is_some();
                self.sessions.set_blocked(now, Block::Paused, paused);
                self.pc_on.set_paused(now, paused);
            }
            TrackerMsg::Flush(done) => {
                self.flush(now);
                let _ = done.send(());
            }
            TrackerMsg::Live(on) => {
                self.live = on;
                self.last_usage = None;
                if on {
                    self.update_usage(now);
                }
            }
            TrackerMsg::LimitsChanged => {
                self.limits = None;
                self.saved_usage = None; // also re-reads categories
            }
            TrackerMsg::Configure {
                idle_threshold_sec,
                ignore,
            } => {
                log::info!("settings changed: idle timeout {idle_threshold_sec} s");
                self.idle_threshold = idle_threshold_sec;
                self.sessions.set_idle_threshold(idle_threshold_sec);
                self.ignore = ignore;
                // The app in front may be ignored now (or no longer).
                let app = self.observe_foreground();
                self.sessions.foreground_changed(now, app.as_deref());
            }
            TrackerMsg::Shutdown => {}
        }
    }

    fn tick(&mut self) {
        let now = unix_now();
        self.ticks += 1;

        if self.paused_until.is_some_and(|until| now >= until) {
            self.paused_until = None;
            self.sessions.set_blocked(now, Block::Paused, false);
            self.pc_on.set_paused(now, false);
            log::info!("pause ended");
        }
        self.pc_on.tick(now);

        let app = self.observe_foreground();
        let fullscreen = app.is_some() && self.platform.foreground_is_fullscreen();
        let obs = Observation {
            app: app.as_deref(),
            last_input: self.platform.last_input_ts(now),
            fullscreen,
        };
        self.sessions.tick(now, obs);

        if self.ticks.is_multiple_of(LAUNCH_POLL_EVERY_TICKS) {
            self.poll_launches(now);
        }
        if self.ticks.is_multiple_of(FLUSH_EVERY_TICKS) {
            self.flush(now);
        }
        self.update_usage(now);
    }

    /// The foreground exe, or `None` if nothing countable is in front.
    fn observe_foreground(&mut self) -> Option<String> {
        let window = self.platform.foreground()?;
        if self.ignore.ignores_window(&window.exe, &window.class) {
            return None;
        }
        Some(window.exe)
    }

    fn poll_launches(&mut self, now: i64) {
        let procs = self.platform.processes();
        let windowed = self.platform.windowed_exes();
        let writer = &self.writer;
        let found: Vec<_> = self
            .launches
            .poll(now, &procs, &windowed, |exe| writer.knows_app(exe))
            .into_iter()
            .filter(|launch| !self.ignore.ignores_exe(&launch.exe))
            .collect();
        for launch in &found {
            log::debug!("launch: {}", exe_file_name(&launch.exe));
        }
        self.writer.queue_launches(found);
    }

    fn flush(&mut self, now: i64) {
        self.writer.queue_records(self.sessions.take_finished());
        self.writer.queue_pc_on(self.pc_on.take_finished());
        let open = self.sessions.open_records(now);
        let pc_open = self.pc_on.open_span(now);
        if let Err(e) = self.writer.flush(&mut self.conn, &open, pc_open, now) {
            log::error!("could not save usage data (will retry): {e}");
        }
        let created = self.writer.take_created_apps();
        if !created.is_empty() {
            (self.on_new_apps)(created);
        }
        self.foreground_name = None;
        self.saved_usage = None;
    }

    fn shutdown(&mut self) {
        let now = unix_now();
        self.sessions.end_all(now);
        self.pc_on.end_all(now);
        self.flush(now);
        log::info!("tracker stopped; data saved");
    }

    fn publish_status(&mut self) {
        let foreground = self.sessions.foreground().map(str::to_owned);
        let status = TrackerStatus {
            foreground: foreground.map(|exe| self.display_name(exe)),
            idle: self.sessions.is_idle(),
            locked: self.locked,
            paused_until: self.paused_until,
        };
        if self.last_status.as_ref() == Some(&status) {
            return;
        }
        *lock(&self.status) = status.clone();
        (self.on_status)(&status);
        self.last_status = Some(status);
    }

    /// Works out today's usage when something needs it (the dashboard is
    /// open, or a limit applies today), then checks limits and publishes it.
    fn update_usage(&mut self, now: i64) {
        let day = self.clock.day_of(now);
        let check_limits = self.limits_apply(day);
        if !self.live && !check_limits {
            return;
        }
        let Some(usage) = self.today_usage(now, day) else {
            return;
        };
        if check_limits {
            self.check_limits(now, day, &usage);
        }
        if self.live {
            let pc_on_sec = self.today_pc_on(now, day);
            self.publish_usage(day, usage, pc_on_sec);
        }
    }

    /// Today's usage per app, to the second: saved totals plus what's not
    /// saved yet. Hidden apps are left out.
    fn today_usage(&mut self, now: i64, day: NaiveDate) -> Option<HashMap<i64, Usage>> {
        let (start, end) = self.clock.day_range(day);
        let mut unsaved = self
            .writer
            .unsaved(&self.sessions.open_records(now), start, end);
        if unsaved.keys().any(|exe| !self.writer.knows_app(exe)) {
            // A new app: save now so it gets an id (and its name) right away.
            self.flush(now);
            unsaved = self
                .writer
                .unsaved(&self.sessions.open_records(now), start, end);
        }

        if self.saved_usage.as_ref().is_none_or(|s| s.day != day) {
            let conn = &self.conn;
            let saved = queries::usage_by_app(conn, start, end).and_then(|usage| {
                Ok(SavedUsage {
                    day,
                    usage,
                    pc_on_sec: queries::pc_on_sec(conn, start, end)?,
                    hidden: queries::hidden_app_ids(conn)?,
                    categories: queries::app_categories(conn)?,
                })
            });
            match saved {
                Ok(saved) => self.saved_usage = Some(saved),
                Err(e) => {
                    log::warn!("could not read today's usage: {e}");
                    return None;
                }
            }
        }
        let saved = self.saved_usage.as_ref()?;
        let mut usage = saved.usage.clone();
        for (exe, extra) in unsaved {
            if let Some(app_id) = self.writer.app_id(&exe) {
                let entry = usage.entry(app_id).or_default();
                entry.active_sec += extra.active_sec;
                entry.idle_sec += extra.idle_sec;
                entry.launches += extra.launches;
            }
        }
        usage.retain(|id, _| !saved.hidden.contains(id));
        Some(usage)
    }

    /// Whether any limit applies on `day`, loading limits if needed.
    fn limits_apply(&mut self, day: NaiveDate) -> bool {
        if self.limits.as_ref().is_none_or(|s| s.day != day) {
            let key = day.format("%Y-%m-%d").to_string();
            let loaded = limit_db::list(&self.conn)
                .and_then(|limits| Ok((limits, limit_db::day_log(&self.conn, &key)?)));
            // On error carry on without limits; they're re-read when changed.
            let (limits, log) = loaded.unwrap_or_else(|e| {
                log::warn!("could not read limits: {e}");
                Default::default()
            });
            self.limits = Some(LimitState {
                day,
                key,
                limits,
                log,
            });
        }
        self.limits
            .as_ref()
            .is_some_and(|s| s.limits.iter().any(|l| l.applies_on(day)))
    }

    /// Sends alerts for limits that just reached 90% or 100%, and minimizes
    /// the app in front if a strict limit on it is used up.
    fn check_limits(&mut self, now: i64, day: NaiveDate, usage: &HashMap<i64, Usage>) {
        let Some(mut state) = self.limits.take() else {
            return;
        };
        let Some(saved) = &self.saved_usage else {
            self.limits = Some(state);
            return;
        };
        let categories = &saved.categories;
        let mut due = Vec::new();
        for crossing in limits::check(&state.limits, day, usage, categories, &mut state.log) {
            let saved = limit_db::record_alerts(
                &self.conn,
                crossing.limit_id,
                &state.key,
                &crossing.reached,
                now,
            );
            if let Err(e) = saved {
                log::warn!("could not record a limit alert: {e}");
            }
            log::info!(
                "limit {} reached {}%",
                crossing.limit_id,
                crossing.threshold
            );
            due.push(Due {
                limit_id: crossing.limit_id,
                threshold: crossing.threshold,
                used_sec: crossing.used_sec,
                limit_sec: crossing.limit_sec,
                blocked: false,
            });
        }

        // Pausing tracking (or locking the PC) also pauses strict mode.
        let enforcing = self.paused_until.is_none() && !self.locked;
        let block = self
            .sessions
            .foreground()
            .filter(|_| enforcing)
            .and_then(|exe| {
                let app_id = self.writer.app_id(exe)?;
                let block =
                    limits::blocking(&state.limits, day, app_id, usage, categories, &state.log)?;
                Some((
                    exe.to_owned(),
                    block.limit.id,
                    block.used_sec,
                    block.limit_sec,
                ))
            });
        if let Some((exe, limit_id, used_sec, limit_sec)) = block {
            let recent = self
                .last_block
                .get(&limit_id)
                .is_some_and(|last| now - last < BLOCK_EVERY_SEC);
            if !recent && self.platform.minimize_foreground(&exe) {
                self.last_block.insert(limit_id, now);
                log::info!("limit {limit_id}: minimized {}", exe_file_name(&exe));
                due.retain(|d| d.limit_id != limit_id);
                due.push(Due {
                    limit_id,
                    threshold: DONE,
                    used_sec,
                    limit_sec,
                    blocked: true,
                });
            }
        }

        for due in due {
            if let Some(alert) = self.alert(&state.limits, due) {
                (self.on_limit)(alert);
            }
        }
        self.limits = Some(state);
    }

    fn alert(&self, limits: &[Limit], due: Due) -> Option<LimitAlert> {
        let limit = limits.iter().find(|l| l.id == due.limit_id)?;
        let (name, app) = match &limit.scope {
            Scope::App(id) => {
                let app = queries::app_info(&self.conn, *id).ok().flatten();
                (app.as_ref().map(|a| a.name.clone()), app)
            }
            Scope::Category(category) => (Some(category.clone()), None),
            Scope::Total => (None, None),
        };
        Some(LimitAlert {
            limit_id: limit.id,
            scope: limit.scope.kind(),
            target: limit.scope.target(),
            name,
            app,
            threshold: due.threshold,
            used_sec: due.used_sec,
            limit_sec: due.limit_sec,
            strict: limit.strict,
            blocked: due.blocked,
        })
    }

    /// Sends a [`UsageTick`] with the apps that changed since the last one.
    /// How long the PC has been on today, to the second (after
    /// [`Self::today_usage`] has read today's saved numbers).
    fn today_pc_on(&self, now: i64, day: NaiveDate) -> i64 {
        let (start, end) = self.clock.day_range(day);
        let saved = self
            .saved_usage
            .as_ref()
            .filter(|s| s.day == day)
            .map_or(0, |s| s.pc_on_sec);
        saved
            + self
                .writer
                .unsaved_pc_on(self.pc_on.open_span(now), start, end)
    }

    fn publish_usage(&mut self, day: NaiveDate, usage: HashMap<i64, Usage>, pc_on_sec: i64) {
        self.publish_status();
        let foreground = self
            .sessions
            .foreground()
            .map(str::to_owned)
            .and_then(|exe| {
                let app_id = self.writer.app_id(&exe)?;
                Some(ForegroundApp {
                    app_id,
                    name: self.display_name(exe),
                })
            });

        let previous = self
            .last_usage
            .take()
            .filter(|(last_day, _)| *last_day == day)
            .map(|(_, map)| map);
        let mut apps: Vec<AppUsage> = usage
            .iter()
            .filter(|(id, u)| previous.as_ref().and_then(|p| p.get(id)) != Some(u))
            .map(|(id, u)| AppUsage {
                app_id: *id,
                usage: *u,
            })
            .collect();
        apps.sort_by_key(|a| a.app_id);
        let tick = UsageTick {
            day: day.format("%Y-%m-%d").to_string(),
            total_active_sec: usage.values().map(|u| u.active_sec).sum(),
            total_idle_sec: usage.values().map(|u| u.idle_sec).sum(),
            pc_on_sec,
            foreground,
            apps,
            status: lock(&self.status).clone(),
        };
        (self.on_usage)(&tick);
        self.last_usage = Some((day, usage));
    }

    fn display_name(&mut self, exe: String) -> String {
        if let Some((cached_exe, name)) = &self.foreground_name
            && *cached_exe == exe
        {
            return name.clone();
        }
        let name = queries::app_name_for_exe(&self.conn, &exe)
            .ok()
            .flatten()
            .unwrap_or_else(|| names::from_exe(&exe));
        self.foreground_name = Some((exe, name.clone()));
        name
    }
}
