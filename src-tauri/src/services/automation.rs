// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Local automation preferences, schedules, and short-lived operational activity.

use std::{
    path::Path,
    sync::{Mutex, MutexGuard, OnceLock},
    thread::Thread,
    time::{Duration, Instant},
};

use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use specta::Type;
use uuid::Uuid;

use super::AppError;

const MIN_INTERVAL: u32 = 15;
const MAX_INTERVAL: u32 = 10_080;
const MAX_JOBS: u32 = 16;
const RETENTION_SECONDS: i64 = 7 * 24 * 60 * 60;
const PROBE_SPACING: Duration = Duration::from_secs(15);
pub(crate) const UPDATE_SPACING: Duration = Duration::from_secs(MIN_INTERVAL as u64 * 60);

#[derive(Serialize, Type)]
pub struct AutomationStatus {
    pub online: bool,
    pub connectivity: String,
    pub launched_at: String,
    pub jobs: Vec<ScheduledJob>,
}

#[derive(Serialize, Type)]
pub struct ScheduledJob {
    pub id: String,
    pub kind: String,
    pub interval_minutes: u32,
    pub enabled: bool,
    pub last_run_at: Option<String>,
    pub next_run_at: Option<String>,
}

#[derive(Deserialize, Type)]
pub struct ScheduleInput {
    pub id: Option<String>,
    pub kind: String,
    pub interval_minutes: u32,
    pub enabled: bool,
}

#[derive(Serialize, Type)]
pub struct ActivityEntry {
    pub id: String,
    pub at: String,
    pub actor: String,
    pub action: String,
    pub outcome: String,
}

pub struct Automation {
    state: Mutex<LocalState>,
    network_changed: tokio::sync::watch::Sender<u64>,
    worker: OnceLock<Thread>,
    launched_at: String,
}

struct LocalState {
    conn: Connection,
    online: bool,
    // A stale scheduler attempt must not change the state of a newer opt-in.
    generation: u64,
    immediate: bool,
    checking: bool,
    reachable: Option<bool>,
    last_probe: Option<Instant>,
}

impl Automation {
    /// Open the caller's app-data path (normally `automation.sqlite`).
    pub fn open(path: &Path) -> Result<Self, rusqlite::Error> {
        let now = Utc::now().timestamp();
        let conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(2))?;
        conn.execute_batch(
            "PRAGMA secure_delete = ON;
             BEGIN;
             CREATE TABLE IF NOT EXISTS preference (
                 id INTEGER PRIMARY KEY CHECK (id = 1),
                 online INTEGER NOT NULL CHECK (online IN (0, 1))
             );
             INSERT OR IGNORE INTO preference (id, online) VALUES (1, 0);
             CREATE TABLE IF NOT EXISTS jobs (
                 id TEXT PRIMARY KEY NOT NULL,
                 kind TEXT NOT NULL CHECK (kind IN ('check_updates', 'prune_activity')),
                 interval_minutes INTEGER NOT NULL CHECK (interval_minutes BETWEEN 15 AND 10080),
                 enabled INTEGER NOT NULL CHECK (enabled IN (0, 1)),
                 last_run_at INTEGER,
                 next_run_at INTEGER,
                 CHECK ((next_run_at IS NOT NULL) = enabled)
             );
             CREATE TABLE IF NOT EXISTS activity (
                 id TEXT PRIMARY KEY NOT NULL,
                 at INTEGER NOT NULL,
                 actor TEXT NOT NULL,
                 action TEXT NOT NULL,
                 outcome TEXT NOT NULL
             );
             CREATE INDEX IF NOT EXISTS activity_at ON activity (at);
             COMMIT;",
        )?;
        prune(&conn, now)?;
        conn.execute("INSERT OR IGNORE INTO jobs (id, kind, interval_minutes, enabled, next_run_at) VALUES ('updates', 'check_updates', 360, 1, ?1)", [now + 360 * 60])?;
        let online = conn.query_row("SELECT online FROM preference WHERE id = 1", [], |row| {
            row.get(0)
        })?;
        Ok(Self {
            network_changed: tokio::sync::watch::channel(0).0,
            state: Mutex::new(LocalState {
                conn,
                online,
                generation: 0,
                immediate: false,
                checking: false,
                reachable: None,
                last_probe: None,
            }),
            worker: OnceLock::new(),
            launched_at: timestamp(now)?,
        })
    }

    /// Call at the native request boundary, before starting network work.
    pub fn require_online(&self) -> Result<(), AppError> {
        if self.lock()?.online {
            Ok(())
        } else {
            Err(error("INTERNET_DISABLED", "Internet access is turned off."))
        }
    }

    /// Drop an in-flight async request when the user revokes connectivity.
    pub async fn online_request<T>(
        &self,
        request: impl std::future::Future<Output = T>,
    ) -> Result<T, AppError> {
        let mut changes = {
            let state = self.lock()?;
            if !state.online {
                return Err(error("INTERNET_DISABLED", "Internet access is turned off."));
            }
            self.network_changed.subscribe()
        };
        let mut revoked = std::pin::pin!(changes.changed());
        let mut request = std::pin::pin!(request);
        std::future::poll_fn(|cx| {
            if revoked.as_mut().poll(cx).is_ready() {
                std::task::Poll::Ready(Err(error(
                    "INTERNET_DISABLED",
                    "Internet access changed. Retry the request.",
                )))
            } else {
                request.as_mut().poll(cx).map(Ok)
            }
        })
        .await
    }

    pub(crate) fn claim_connectivity_probe(&self, now: Instant) -> Result<Option<u64>, AppError> {
        let mut state = self.lock()?;
        if !state.online
            || state
                .last_probe
                .is_some_and(|last| now.saturating_duration_since(last) < PROBE_SPACING)
        {
            return Ok(None);
        }
        state.last_probe = Some(now);
        Ok(Some(state.generation))
    }

    pub(crate) fn finish_connectivity_probe(&self, generation: u64, reachable: bool) {
        if let Ok(mut state) = self.state.lock()
            && state.online
            && state.generation == generation
        {
            state.reachable = Some(reachable);
        }
    }

    /// Record fixed operational labels only. Never pass business data, URLs,
    /// user input, or native error text here.
    pub fn record(&self, actor: &str, action: &str, outcome: &str) {
        if ![actor, action, outcome].into_iter().all(is_label) {
            return;
        }
        if let Ok(state) = self.state.lock() {
            insert_activity(&state.conn, actor, action, outcome);
        }
    }

    pub(crate) fn attach_worker(&self, worker: Thread) -> bool {
        self.worker.set(worker).is_ok()
    }

    pub(crate) fn status(&self) -> Result<AutomationStatus, AppError> {
        self.status_locked(&*self.lock()?)
    }

    fn status_locked(&self, state: &LocalState) -> Result<AutomationStatus, AppError> {
        let mut stmt = state
            .conn
            .prepare(
                "SELECT id, kind, interval_minutes, enabled, last_run_at, next_run_at
                 FROM jobs ORDER BY kind, id",
            )
            .map_err(storage_error)?;
        let jobs = stmt
            .query_map([], |row| {
                Ok(ScheduledJob {
                    id: row.get(0)?,
                    kind: row.get(1)?,
                    interval_minutes: row.get(2)?,
                    enabled: row.get(3)?,
                    last_run_at: optional_timestamp(row.get(4)?)?,
                    next_run_at: optional_timestamp(row.get(5)?)?,
                })
            })
            .map_err(storage_error)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(storage_error)?;
        let connectivity = match (state.online, state.reachable) {
            (false, _) => "disabled",
            (true, Some(true)) => "connected",
            (true, Some(false)) => "unreachable",
            (true, None) => "checking",
        };
        Ok(AutomationStatus {
            online: state.online,
            connectivity: connectivity.into(),
            launched_at: self.launched_at.clone(),
            jobs,
        })
    }

    pub(crate) fn set_online(&self, online: bool) -> Result<AutomationStatus, AppError> {
        let mut state = self.lock()?;
        if state.online != online {
            state
                .conn
                .execute("UPDATE preference SET online = ?1 WHERE id = 1", [online])
                .map_err(storage_error)?;
            state.online = online;
            state.generation = state.generation.wrapping_add(1);
            self.network_changed.send_replace(state.generation);
            state.immediate = online;
            state.checking = false;
            state.reachable = None;
            state.last_probe = None;
            insert_activity(
                &state.conn,
                "user",
                "set_online",
                if online { "enabled" } else { "disabled" },
            );
            if let Some(worker) = self.worker.get() {
                worker.unpark();
            }
        }
        self.status_locked(&state)
    }

    pub(crate) fn save_job(&self, input: ScheduleInput) -> Result<AutomationStatus, AppError> {
        if !matches!(input.kind.as_str(), "check_updates" | "prune_activity") {
            return Err(error("INVALID_SCHEDULE", "Unsupported job kind."));
        }
        if !(MIN_INTERVAL..=MAX_INTERVAL).contains(&input.interval_minutes) {
            return Err(error(
                "INVALID_SCHEDULE",
                "The interval must be between 15 and 10080 minutes.",
            ));
        }
        let state = self.lock()?;
        let next = input
            .enabled
            .then(|| Utc::now().timestamp() + i64::from(input.interval_minutes) * 60);
        if let Some(id) = input.id {
            let id = job_id(&id)?;
            if id == "updates" && input.kind != "check_updates" {
                return Err(error(
                    "INVALID_SCHEDULE",
                    "The default job checks for updates.",
                ));
            }
            let updated = state
                .conn
                .execute(
                    "UPDATE jobs SET next_run_at = CASE
                         WHEN kind = ?2 AND enabled = ?3 AND interval_minutes = ?4
                         THEN next_run_at ELSE ?5 END,
                         last_run_at = CASE WHEN kind = ?2 THEN last_run_at ELSE NULL END,
                         kind = ?2, enabled = ?3, interval_minutes = ?4 WHERE id = ?1",
                    params![id, input.kind, input.enabled, input.interval_minutes, next],
                )
                .map_err(storage_error)?;
            if updated == 0 {
                return Err(job_not_found());
            }
        } else {
            let inserted = state
                .conn
                .execute(
                    "INSERT INTO jobs (id, kind, interval_minutes, enabled, next_run_at)
                     SELECT ?1, ?2, ?3, ?4, ?5 WHERE (SELECT COUNT(*) FROM jobs) < ?6",
                    params![
                        Uuid::new_v4().to_string(),
                        input.kind,
                        input.interval_minutes,
                        input.enabled,
                        next,
                        MAX_JOBS
                    ],
                )
                .map_err(storage_error)?;
            if inserted == 0 {
                return Err(error("SCHEDULE_LIMIT", "At most 16 jobs may be saved."));
            }
        }
        insert_activity(&state.conn, "user", "save_job", "ok");
        self.status_locked(&state)
    }

    pub(crate) fn delete_job(&self, id: &str) -> Result<AutomationStatus, AppError> {
        let id = job_id(id)?;
        if id == "updates" {
            return Err(error(
                "INVALID_SCHEDULE",
                "Pause the default update job instead of removing it.",
            ));
        }
        let state = self.lock()?;
        let deleted = state
            .conn
            .execute("DELETE FROM jobs WHERE id = ?1", [id])
            .map_err(storage_error)?;
        if deleted == 0 {
            return Err(job_not_found());
        }
        insert_activity(&state.conn, "user", "delete_job", "ok");
        self.status_locked(&state)
    }

    pub(crate) fn activity(&self) -> Result<Vec<ActivityEntry>, AppError> {
        let state = self.lock()?;
        prune(&state.conn, Utc::now().timestamp()).map_err(storage_error)?;
        let mut stmt = state
            .conn
            .prepare(
                "SELECT id, at, actor, action, outcome FROM activity ORDER BY at DESC, rowid DESC",
            )
            .map_err(storage_error)?;
        stmt.query_map([], |row| {
            Ok(ActivityEntry {
                id: row.get(0)?,
                at: timestamp(row.get(1)?)?,
                actor: row.get(2)?,
                action: row.get(3)?,
                outcome: row.get(4)?,
            })
        })
        .map_err(storage_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(storage_error)
    }

    pub(crate) fn prune_due(&self, now: i64, periodic: bool) -> Result<(), AppError> {
        let mut state = self.lock()?;
        let tx = state.conn.transaction().map_err(storage_error)?;
        let due = advance_due(&tx, "prune_activity", now).map_err(storage_error)?;
        if periodic || due > 0 {
            prune(&tx, now).map_err(storage_error)?;
        }
        tx.commit().map_err(storage_error)?;
        if due > 0 {
            insert_activity(&state.conn, "scheduler", "prune_activity", "ok");
        }
        Ok(())
    }

    /// Claim one update attempt, merging startup/enable work and all due rows.
    pub(crate) fn claim_update(
        &self,
        now: i64,
        startup: bool,
        recurring_allowed: bool,
    ) -> Result<Option<u64>, AppError> {
        let mut state = self.lock()?;
        if !state.online || state.checking || !(startup || recurring_allowed || state.immediate) {
            return Ok(None);
        }
        let due = advance_due(&state.conn, "check_updates", now).map_err(storage_error)?;
        if due == 0 && !startup && !state.immediate {
            return Ok(None);
        }
        if startup || state.immediate {
            state.conn.execute("UPDATE jobs SET last_run_at = ?1, next_run_at = ?1 + interval_minutes * 60 WHERE id = 'updates' AND enabled = 1", [now]).map_err(storage_error)?;
        }
        state.immediate = false;
        state.checking = true;
        Ok(Some(state.generation))
    }

    pub(crate) fn update_is_current(&self, generation: u64) -> bool {
        self.state
            .lock()
            .is_ok_and(|state| state.online && state.generation == generation)
    }

    pub(crate) fn finish_update(&self, generation: u64, outcome: &str) {
        if let Ok(mut state) = self.state.lock()
            && state.generation == generation
        {
            state.checking = false;
            insert_activity(&state.conn, "scheduler", "check_updates", outcome);
        }
    }

    fn lock(&self) -> Result<MutexGuard<'_, LocalState>, AppError> {
        self.state
            .lock()
            .map_err(|_| AppError::internal("automation_lock"))
    }
}

fn advance_due(conn: &Connection, kind: &str, now: i64) -> rusqlite::Result<usize> {
    // Advance from actual run time, not each missed deadline.
    conn.execute(
        "UPDATE jobs SET last_run_at = ?2, next_run_at = ?2 + interval_minutes * 60
         WHERE kind = ?1 AND enabled = 1 AND next_run_at <= ?2",
        params![kind, now],
    )
}

fn prune(conn: &Connection, now: i64) -> rusqlite::Result<()> {
    conn.execute(
        "DELETE FROM activity WHERE at < ?1",
        [now - RETENTION_SECONDS],
    )?;
    Ok(())
}

fn insert_activity(conn: &Connection, actor: &str, action: &str, outcome: &str) {
    if conn
        .execute(
            "INSERT INTO activity (id, at, actor, action, outcome) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                Uuid::new_v4().to_string(),
                Utc::now().timestamp(),
                actor,
                action,
                outcome
            ],
        )
        .is_err()
    {
        tracing::warn!(
            operation = "automation_record",
            "Operational activity was not recorded"
        );
    }
}

fn is_label(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn timestamp(seconds: i64) -> rusqlite::Result<String> {
    DateTime::from_timestamp(seconds, 0)
        .map(|at| at.to_rfc3339_opts(SecondsFormat::Secs, true))
        .ok_or(rusqlite::Error::IntegralValueOutOfRange(0, seconds))
}

fn optional_timestamp(seconds: Option<i64>) -> rusqlite::Result<Option<String>> {
    seconds.map(timestamp).transpose()
}

fn job_id(id: &str) -> Result<String, AppError> {
    if id == "updates" {
        return Ok(id.into());
    }
    Uuid::parse_str(id)
        .map(|uuid| uuid.to_string())
        .map_err(|_| error("INVALID_SCHEDULE", "Invalid job ID."))
}

fn storage_error(_: rusqlite::Error) -> AppError {
    AppError::internal("automation_storage")
}

fn job_not_found() -> AppError {
    error("SCHEDULE_NOT_FOUND", "The scheduled job does not exist.")
}

fn error(code: &str, message: &str) -> AppError {
    AppError {
        code: code.into(),
        message: message.into(),
        fields: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add_job(automation: &Automation, kind: &str, minutes: u32, enabled: bool) {
        automation
            .save_job(ScheduleInput {
                id: None,
                kind: kind.into(),
                interval_minutes: minutes,
                enabled,
            })
            .unwrap();
    }

    fn age_activity(automation: &Automation, at: i64) {
        automation.record("test", "event", "ok");
        automation
            .lock()
            .unwrap()
            .conn
            .execute("UPDATE activity SET at = ?1", [at])
            .unwrap();
    }

    fn activity_count(automation: &Automation) -> u32 {
        automation
            .lock()
            .unwrap()
            .conn
            .query_row("SELECT COUNT(*) FROM activity", [], |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn prunes_expired_activity_on_open_read_and_periodic_tick() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("automation.sqlite");
        let now = Utc::now().timestamp();
        let automation = Automation::open(&path).unwrap();
        age_activity(&automation, now - RETENTION_SECONDS - 10);
        drop(automation);

        let automation = Automation::open(&path).unwrap();
        assert_eq!(activity_count(&automation), 0);
        age_activity(&automation, now - RETENTION_SECONDS - 10);
        assert!(automation.activity().unwrap().is_empty());
        assert_eq!(activity_count(&automation), 0);

        age_activity(&automation, now - RETENTION_SECONDS);
        automation.prune_due(now, true).unwrap();
        assert_eq!(activity_count(&automation), 1);
        automation.prune_due(now + 1, true).unwrap();
        assert_eq!(activity_count(&automation), 0);
    }

    #[test]
    fn claims_overdue_jobs_once_from_now_and_leaves_disabled_jobs_alone() {
        let automation = Automation::open(Path::new(":memory:")).unwrap();
        let now = Utc::now().timestamp() + 24 * 60 * 60;
        add_job(&automation, "check_updates", 15, true);
        add_job(&automation, "check_updates", 30, true);
        add_job(&automation, "check_updates", 15, false);
        add_job(&automation, "prune_activity", 15, true);
        assert!(automation.claim_update(now, true, true).unwrap().is_none());
        automation.prune_due(now, false).unwrap();
        assert!(
            automation
                .status()
                .unwrap()
                .jobs
                .iter()
                .any(|job| job.kind == "prune_activity" && job.last_run_at.is_some())
        );

        automation.set_online(true).unwrap();
        let attempt = automation.claim_update(now, true, true).unwrap().unwrap();
        automation.finish_update(attempt, "completed");
        assert!(automation.claim_update(now, false, true).unwrap().is_none());
        for job in automation.status().unwrap().jobs {
            if job.enabled {
                assert_eq!(job.last_run_at, Some(timestamp(now).unwrap()));
                let next = now + i64::from(job.interval_minutes) * 60;
                assert_eq!(job.next_run_at, Some(timestamp(next).unwrap()));
            } else {
                assert!(job.next_run_at.is_none() && job.last_run_at.is_none());
            }
        }
        assert!(
            automation
                .claim_update(now + 899, false, true)
                .unwrap()
                .is_none()
        );
        assert!(
            automation
                .claim_update(now + 900, false, false)
                .unwrap()
                .is_none()
        );
        assert!(
            automation
                .claim_update(now + 900, false, true)
                .unwrap()
                .is_some()
        );
    }

    #[test]
    fn going_offline_cancels_an_in_flight_request() {
        let dir = tempfile::tempdir().unwrap();
        let automation =
            std::sync::Arc::new(Automation::open(&dir.path().join("automation.sqlite")).unwrap());
        automation.set_online(true).unwrap();
        let worker_store = std::sync::Arc::clone(&automation);
        let (started, mut wait) = tauri::async_runtime::channel(1);
        let worker = tauri::async_runtime::spawn(async move {
            worker_store
                .online_request(std::future::poll_fn(|_| {
                    let _ = started.try_send(());
                    std::task::Poll::<()>::Pending
                }))
                .await
        });
        tauri::async_runtime::block_on(async {
            assert_eq!(wait.recv().await, Some(()));
            automation.set_online(false).unwrap();
            assert_eq!(worker.await.unwrap().unwrap_err().code, "INTERNET_DISABLED");
        });
    }

    #[test]
    fn probes_only_with_opt_in_and_tracks_disconnect_and_reconnect() {
        let dir = tempfile::tempdir().unwrap();
        let store = Automation::open(&dir.path().join("automation.sqlite")).unwrap();
        let now = Instant::now();
        assert_eq!(store.claim_connectivity_probe(now).unwrap(), None);
        store.set_online(true).unwrap();
        let first = store.claim_connectivity_probe(now).unwrap().unwrap();
        store.finish_connectivity_probe(first, true);
        assert_eq!(store.status().unwrap().connectivity, "connected");
        assert_eq!(store.claim_connectivity_probe(now).unwrap(), None);
        let next = store
            .claim_connectivity_probe(now + PROBE_SPACING)
            .unwrap()
            .unwrap();
        store.finish_connectivity_probe(next, false);
        assert_eq!(store.status().unwrap().connectivity, "unreachable");
        store.set_online(false).unwrap();
        store.set_online(true).unwrap();
        let current = store
            .claim_connectivity_probe(now + PROBE_SPACING)
            .unwrap()
            .unwrap();
        store.finish_connectivity_probe(next, false);
        assert_eq!(store.status().unwrap().connectivity, "checking");
        store.finish_connectivity_probe(current, true);
        assert_eq!(store.status().unwrap().connectivity, "connected");
    }

    #[test]
    fn persists_opt_in_and_schedules_one_immediate_attempt_per_enable() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("automation.sqlite");
        let now = Utc::now().timestamp();
        let automation = Automation::open(&path).unwrap();
        assert_eq!(
            automation.require_online().unwrap_err().code,
            "INTERNET_DISABLED"
        );
        automation.set_online(true).unwrap();
        let first = automation.claim_update(now, false, false).unwrap().unwrap();
        automation.set_online(false).unwrap();
        automation.finish_connectivity_probe(first, true);
        assert_eq!(automation.status().unwrap().connectivity, "disabled");
        assert!(!automation.update_is_current(first));
        automation.set_online(true).unwrap();
        let second = automation.claim_update(now, false, false).unwrap().unwrap();
        automation.finish_update(first, "completed");
        assert_eq!(automation.status().unwrap().connectivity, "checking");
        automation.finish_connectivity_probe(second, false);
        automation.finish_update(second, "error");
        assert_eq!(
            automation.set_online(true).unwrap().connectivity,
            "unreachable"
        );
        assert!(automation.claim_update(now, false, true).unwrap().is_none());
        add_job(&automation, "check_updates", 15, true);
        let next = automation
            .status()
            .unwrap()
            .jobs
            .into_iter()
            .find(|job| job.interval_minutes == 15)
            .unwrap()
            .next_run_at;
        drop(automation);

        let automation = Automation::open(&path).unwrap();
        let status = automation.status().unwrap();
        assert!(status.online);
        assert_eq!(status.connectivity, "checking");
        assert_eq!(
            status
                .jobs
                .iter()
                .find(|job| job.interval_minutes == 15)
                .unwrap()
                .next_run_at,
            next
        );
        assert!(
            automation
                .claim_update(now, false, false)
                .unwrap()
                .is_none()
        );
    }
}
