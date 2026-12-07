//! Launch counting (SPEC §4.3). Pure logic over process snapshots taken every
//! few seconds; the snapshots themselves come from the platform layer.

use std::collections::{HashMap, HashSet};

use crate::platform::ProcInfo;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    pub exe: String,
    pub ts: i64,
}

pub struct LaunchDetector {
    /// How long a new process may take to show a window before we give up on it.
    window_grace: i64,
    /// pid → exe from the previous snapshot.
    running: HashMap<u32, String>,
    /// New processes without a window yet: pid → (exe, first seen).
    pending: HashMap<u32, (String, i64)>,
    initialized: bool,
}

impl LaunchDetector {
    pub fn new(window_grace: i64) -> Self {
        Self {
            window_grace,
            running: HashMap::new(),
            pending: HashMap::new(),
            initialized: false,
        }
    }

    /// Compares a new snapshot with the previous one and returns launches.
    ///
    /// - The first snapshot is the baseline: apps already running don't count.
    /// - A new process counts only if no other process of the same exe was
    ///   already running (Chrome/Discord/Electron helpers are one launch).
    /// - It must have a visible window, or be an app we already track.
    ///   Otherwise it waits up to `window_grace` seconds for a window.
    pub fn poll(
        &mut self,
        now: i64,
        procs: &[ProcInfo],
        windowed_exes: &HashSet<String>,
        is_known: impl Fn(&str) -> bool,
    ) -> Vec<Launch> {
        if !self.initialized {
            self.initialized = true;
            self.running = procs.iter().map(|p| (p.pid, p.exe.clone())).collect();
            return Vec::new();
        }

        // Exes with an instance that existed last time and is still alive.
        let mut busy: HashSet<&str> = procs
            .iter()
            .filter(|p| self.running.contains_key(&p.pid))
            .map(|p| p.exe.as_str())
            .collect();

        let mut launches = Vec::new();
        for p in procs {
            // `insert` returns false when the exe was already in the set.
            if self.running.contains_key(&p.pid) || !busy.insert(p.exe.as_str()) {
                continue;
            }
            if windowed_exes.contains(&p.exe) || is_known(&p.exe) {
                launches.push(Launch {
                    exe: p.exe.clone(),
                    ts: now,
                });
            } else {
                self.pending.insert(p.pid, (p.exe.clone(), now));
            }
        }

        let alive: HashSet<u32> = procs.iter().map(|p| p.pid).collect();
        let grace = self.window_grace;
        self.pending.retain(|pid, (exe, first_seen)| {
            if !alive.contains(pid) {
                return false;
            }
            if windowed_exes.contains(exe.as_str()) {
                launches.push(Launch {
                    exe: exe.clone(),
                    ts: *first_seen,
                });
                return false;
            }
            now - *first_seen <= grace
        });

        self.running = procs.iter().map(|p| (p.pid, p.exe.clone())).collect();
        launches
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn procs(list: &[(u32, &str)]) -> Vec<ProcInfo> {
        list.iter()
            .map(|&(pid, exe)| ProcInfo {
                pid,
                exe: exe.to_owned(),
            })
            .collect()
    }

    fn windows(exes: &[&str]) -> HashSet<String> {
        exes.iter().map(|s| (*s).to_owned()).collect()
    }

    fn unknown(_: &str) -> bool {
        false
    }

    fn exes(launches: &[Launch]) -> Vec<&str> {
        launches.iter().map(|l| l.exe.as_str()).collect()
    }

    fn detector_with_baseline(baseline: &[(u32, &str)]) -> LaunchDetector {
        let mut d = LaunchDetector::new(30);
        assert!(
            d.poll(0, &procs(baseline), &windows(&[]), unknown)
                .is_empty()
        );
        d
    }

    #[test]
    fn apps_running_at_startup_are_not_launches() {
        let mut d = LaunchDetector::new(30);
        let found = d.poll(
            0,
            &procs(&[(1, "code.exe")]),
            &windows(&["code.exe"]),
            unknown,
        );
        assert!(found.is_empty());
    }

    #[test]
    fn new_process_with_a_window_is_a_launch() {
        let mut d = detector_with_baseline(&[(1, "explorer.exe")]);
        let found = d.poll(
            3,
            &procs(&[(1, "explorer.exe"), (2, "code.exe")]),
            &windows(&["code.exe"]),
            unknown,
        );
        assert_eq!(
            found,
            vec![Launch {
                exe: "code.exe".into(),
                ts: 3
            }]
        );
    }

    #[test]
    fn extra_processes_of_a_running_app_are_not_launches() {
        let mut d = detector_with_baseline(&[(1, "chrome.exe")]);
        let found = d.poll(
            3,
            &procs(&[(1, "chrome.exe"), (2, "chrome.exe"), (3, "chrome.exe")]),
            &windows(&["chrome.exe"]),
            unknown,
        );
        assert!(found.is_empty());
    }

    #[test]
    fn several_new_processes_of_one_app_count_once() {
        let mut d = detector_with_baseline(&[]);
        let found = d.poll(
            3,
            &procs(&[(5, "discord.exe"), (6, "discord.exe"), (7, "discord.exe")]),
            &windows(&["discord.exe"]),
            unknown,
        );
        assert_eq!(exes(&found), vec!["discord.exe"]);
    }

    #[test]
    fn restarting_an_app_counts_as_a_new_launch() {
        let mut d = detector_with_baseline(&[(1, "code.exe")]);
        // Old pid 1 is gone, new pid 2 appeared within one poll.
        let found = d.poll(
            3,
            &procs(&[(2, "code.exe")]),
            &windows(&["code.exe"]),
            unknown,
        );
        assert_eq!(exes(&found), vec!["code.exe"]);
    }

    #[test]
    fn background_processes_without_windows_are_ignored() {
        let mut d = detector_with_baseline(&[]);
        let list = procs(&[(9, "updater.exe")]);
        for now in (3..=60).step_by(3) {
            assert!(d.poll(now, &list, &windows(&[]), unknown).is_empty());
        }
        // Past the grace period it is forgotten, even if a window shows up later.
        assert!(
            d.poll(63, &list, &windows(&["updater.exe"]), unknown)
                .is_empty()
        );
    }

    #[test]
    fn window_appearing_late_still_counts_with_the_original_time() {
        let mut d = detector_with_baseline(&[]);
        let list = procs(&[(4, "game.exe")]);
        assert!(d.poll(3, &list, &windows(&[]), unknown).is_empty());
        let found = d.poll(6, &list, &windows(&["game.exe"]), unknown);
        assert_eq!(
            found,
            vec![Launch {
                exe: "game.exe".into(),
                ts: 3
            }]
        );
    }

    #[test]
    fn known_apps_count_even_without_a_window_yet() {
        let mut d = detector_with_baseline(&[]);
        let found = d.poll(3, &procs(&[(4, "spotify.exe")]), &windows(&[]), |exe| {
            exe == "spotify.exe"
        });
        assert_eq!(exes(&found), vec!["spotify.exe"]);
    }
}
