// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use super::AppError;
use crate::db::DbResult;
use rusqlite::{Connection, TransactionBehavior};
use serde::Serialize;
use specta::Type;
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::Duration,
};
use uuid::Uuid;

const LIMIT: u8 = 3;
static ACTIVE_SLOT: OnceLock<u8> = OnceLock::new();

pub(crate) fn active_slot() -> u8 {
    ACTIVE_SLOT.get().copied().unwrap_or(1)
}

#[derive(Serialize, Type)]
pub struct WorkspaceList {
    pub active: u8,
    pub slots: Vec<u8>,
    pub can_create: bool,
}

pub(crate) struct Workspaces {
    catalog: Mutex<Connection>,
    pub active: u8,
    pub data_dir: PathBuf,
    pub require_login: bool,
}

impl Workspaces {
    pub(crate) fn open(root: &Path) -> DbResult<Self> {
        std::fs::create_dir_all(root)?;
        let catalog = Connection::open(root.join("workspaces.sqlite"))?;
        catalog.busy_timeout(Duration::from_secs(5))?;
        catalog.execute_batch(
            "BEGIN IMMEDIATE;
          CREATE TABLE IF NOT EXISTS workspace_slots (
            id INTEGER PRIMARY KEY CHECK(id BETWEEN 1 AND 3),
            directory TEXT UNIQUE
          ) STRICT;
          CREATE TABLE IF NOT EXISTS workspace_selection (
            singleton INTEGER PRIMARY KEY CHECK(singleton = 1),
            slot INTEGER NOT NULL CHECK(slot BETWEEN 1 AND 3),
            require_login INTEGER NOT NULL CHECK(require_login IN (0, 1))
          ) STRICT;
          INSERT OR IGNORE INTO workspace_slots VALUES (1, NULL);
          INSERT OR IGNORE INTO workspace_selection VALUES (1, 1, 0);
          COMMIT;",
        )?;
        let (active, directory, require_login): (u8, Option<String>, bool) = catalog.query_row(
            "SELECT s.slot, w.directory, s.require_login FROM workspace_selection s
             JOIN workspace_slots w ON w.id = s.slot WHERE s.singleton = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
        let data_dir = match (active, directory) {
            (1, None) => root.to_path_buf(),
            (2..=LIMIT, Some(directory)) => root
                .join("workspaces")
                .join(Uuid::parse_str(&directory)?.to_string()),
            _ => return Err(std::io::Error::other("Invalid workspace record").into()),
        };
        std::fs::create_dir_all(&data_dir)?;
        Ok(Self {
            catalog: Mutex::new(catalog),
            active,
            data_dir,
            require_login,
        })
    }

    pub(crate) fn confirm_started(&self) -> DbResult<()> {
        if self.require_login {
            self.catalog.lock().map_err(|_| std::io::Error::other("Workspace lock"))?.execute(
                "UPDATE workspace_selection SET require_login = 0 WHERE singleton = 1 AND slot = ?1",
                [self.active],
            )?;
        }
        let _ = ACTIVE_SLOT.set(self.active);
        Ok(())
    }

    pub(crate) fn list(&self, free: bool) -> Result<WorkspaceList, AppError> {
        let catalog = self.catalog.lock().map_err(|_| failure())?;
        let mut stmt = catalog
            .prepare("SELECT id FROM workspace_slots ORDER BY id")
            .map_err(|_| failure())?;
        let slots: Vec<u8> = stmt
            .query_map([], |row| row.get(0))
            .map_err(|_| failure())?
            .collect::<rusqlite::Result<_>>()
            .map_err(|_| failure())?;
        Ok(WorkspaceList {
            active: self.active,
            can_create: free && slots.len() < usize::from(LIMIT),
            slots,
        })
    }

    pub(crate) fn stage(&self, slot: Option<u8>, free: bool) -> Result<(), AppError> {
        let mut catalog = self.catalog.lock().map_err(|_| failure())?;
        let tx = catalog
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| failure())?;
        let next = match slot {
            Some(slot) => {
                let exists: bool = tx
                    .query_row(
                        "SELECT EXISTS(SELECT 1 FROM workspace_slots WHERE id = ?1)",
                        [slot],
                        |row| row.get(0),
                    )
                    .map_err(|_| failure())?;
                if !exists || slot == self.active {
                    return Err(error(
                        "WORKSPACE_UNAVAILABLE",
                        "Choose another existing workspace.",
                    ));
                }
                slot
            }
            None => {
                if !free {
                    return Err(error(
                        "WORKSPACE_FREE_ONLY",
                        "New local workspaces can only be created in the Free edition.",
                    ));
                }
                let next: u8 = tx
                    .query_row("SELECT MAX(id) + 1 FROM workspace_slots", [], |row| {
                        row.get(0)
                    })
                    .map_err(|_| failure())?;
                if next > LIMIT {
                    return Err(error(
                        "WORKSPACE_LIMIT",
                        "The Free edition allows up to three local workspaces.",
                    ));
                }
                tx.execute(
                    "INSERT INTO workspace_slots VALUES (?1, ?2)",
                    (next, Uuid::now_v7().to_string()),
                )
                .map_err(|_| failure())?;
                next
            }
        };
        tx.execute(
            "UPDATE workspace_selection SET slot = ?1, require_login = 1 WHERE singleton = 1",
            [next],
        )
        .map_err(|_| failure())?;
        tx.commit().map_err(|_| failure())
    }
}

pub(crate) fn data_dir(app: &tauri::AppHandle) -> Result<PathBuf, AppError> {
    use tauri::Manager;
    if let Some(workspaces) = app.try_state::<Workspaces>() {
        return Ok(workspaces.data_dir.clone());
    }
    #[cfg(test)]
    return app.path().app_data_dir().map_err(|_| failure());
    #[cfg(not(test))]
    Err(failure())
}

fn failure() -> AppError {
    AppError::internal("workspace_catalog")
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

    #[test]
    fn independent_databases_and_three_workspace_limit() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let first = Workspaces::open(root).unwrap();
        assert_eq!(first.data_dir, root);
        assert_eq!(
            first.stage(None, false).unwrap_err().code,
            "WORKSPACE_FREE_ONLY"
        );
        let first_db = crate::db::open(&first.data_dir.join("billing.sqlite")).unwrap();
        first_db.0.lock().unwrap().execute_batch("CREATE TABLE workspace_marker (value INTEGER); INSERT INTO workspace_marker VALUES (1);").unwrap();
        first.stage(None, true).unwrap();
        let second = Workspaces::open(root).unwrap();
        assert_eq!(second.active, 2);
        assert!(second.require_login);
        let second_db = crate::db::open(&second.data_dir.join("billing.sqlite")).unwrap();
        assert!(
            second_db
                .0
                .lock()
                .unwrap()
                .query_row("SELECT value FROM workspace_marker", [], |r| r
                    .get::<_, i64>(0))
                .is_err()
        );
        assert!(!second.data_dir.join("auth.sqlite").exists());
        second.stage(None, true).unwrap();
        let third = Workspaces::open(root).unwrap();
        assert_eq!(third.active, 3);
        assert_eq!(third.list(true).unwrap().slots, vec![1, 2, 3]);
        assert_eq!(third.stage(None, true).unwrap_err().code, "WORKSPACE_LIMIT");
        third.stage(Some(1), true).unwrap();
        assert_eq!(Workspaces::open(root).unwrap().data_dir, root);
        assert_eq!(
            first_db
                .0
                .lock()
                .unwrap()
                .query_row("SELECT value FROM workspace_marker", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
    }
}
