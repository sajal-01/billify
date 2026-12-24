// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

use std::{
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use chrono::Utc;
use tauri::{AppHandle, Manager, State};

use super::update::{PendingUpdates, run_scheduled_check};
use crate::{
    db::Database,
    services::{
        AppError,
        automation::{ActivityEntry, Automation, AutomationStatus, ScheduleInput, UPDATE_SPACING},
        update::{UpdatePhase, UpdateRuntime},
    },
};

async fn worker<T: Send + 'static>(
    automation: &Arc<Automation>,
    operation: impl FnOnce(&Automation) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    let automation = Arc::clone(automation);
    tauri::async_runtime::spawn_blocking(move || operation(&automation))
        .await
        .map_err(|_| AppError::internal("automation_worker"))?
}

#[tauri::command]
#[specta::specta]
pub async fn automation_status(
    automation: State<'_, Arc<Automation>>,
) -> Result<AutomationStatus, AppError> {
    check_connectivity(&automation).await
}

pub(super) async fn check_connectivity(
    automation: &Arc<Automation>,
) -> Result<AutomationStatus, AppError> {
    if let Some(generation) = automation.claim_connectivity_probe(Instant::now())? {
        // A fixed HTTPS 204 endpoint distinguishes usable internet from a local
        // link or captive portal, without depending on update configuration.
        let reachable = automation
            .online_request(async {
                let client = reqwest::Client::builder()
                    .redirect(reqwest::redirect::Policy::none())
                    .timeout(Duration::from_secs(4))
                    .build()?;
                let response = client
                    .get("https://cp.cloudflare.com/generate_204")
                    .send()
                    .await?;
                Ok::<_, reqwest::Error>(response.status() == reqwest::StatusCode::NO_CONTENT)
            })
            .await;
        automation.finish_connectivity_probe(generation, matches!(reachable, Ok(Ok(true))));
    }
    worker(automation, Automation::status).await
}

#[tauri::command]
#[specta::specta]
pub async fn automation_set_online(
    automation: State<'_, Arc<Automation>>,
    downloads: State<'_, Arc<super::wally::DownloadRegistry>>,
    online: bool,
) -> Result<AutomationStatus, AppError> {
    let status = worker(&automation, move |automation| automation.set_online(online)).await?;
    if !status.online {
        downloads.cancel_all();
        return Ok(status);
    }
    check_connectivity(&automation).await
}

#[tauri::command]
#[specta::specta]
pub async fn automation_save_job(
    automation: State<'_, Arc<Automation>>,
    input: ScheduleInput,
) -> Result<AutomationStatus, AppError> {
    worker(&automation, move |automation| automation.save_job(input)).await
}

#[tauri::command]
#[specta::specta]
pub async fn automation_delete_job(
    automation: State<'_, Arc<Automation>>,
    id: String,
) -> Result<AutomationStatus, AppError> {
    worker(&automation, move |automation| automation.delete_job(&id)).await
}

#[tauri::command]
#[specta::specta]
pub async fn automation_activity(
    automation: State<'_, Arc<Automation>>,
) -> Result<Vec<ActivityEntry>, AppError> {
    worker(&automation, Automation::activity).await
}

/// Start after all four managed states are installed. This replaces, rather
/// than supplements, the legacy updater scheduler.
pub fn launch(app: AppHandle) {
    let automation = Arc::clone(&app.state::<Arc<Automation>>());
    let db = Arc::clone(&app.state::<Arc<Database>>());
    let runtime = Arc::clone(&app.state::<Arc<UpdateRuntime>>());
    let pending = Arc::clone(&app.state::<Arc<PendingUpdates>>());
    if thread::Builder::new()
        .name("billify-automation".into())
        .spawn(move || {
            if !automation.attach_worker(thread::current()) {
                return;
            }
            automation.record("app", "launch", "ok");
            let started = Instant::now();
            let startup_at = started + Duration::from_secs(30);
            let mut startup_pending = true;
            let mut next_prune = started + Duration::from_secs(60 * 60);
            let mut next_update = startup_at;

            loop {
                let tick = Instant::now();
                let now = Utc::now().timestamp();
                let periodic_prune = tick >= next_prune;
                if automation.prune_due(now, periodic_prune).is_ok() && periodic_prune {
                    next_prune = tick + Duration::from_secs(60 * 60);
                }
                let startup = startup_pending && tick >= startup_at;
                if let Ok(claim) = automation.claim_update(now, startup, tick >= next_update) {
                    if startup || claim.is_some() {
                        startup_pending = false;
                    }
                    if let Some(generation) = claim {
                        // This worker waits for the attempt to finish. Native request
                        // guards must also cover each fetch or follow-on download.
                        let outcome = tauri::async_runtime::block_on(async {
                            if !automation.update_is_current(generation) {
                                return "skipped";
                            }
                            match run_scheduled_check(
                                app.clone(),
                                Arc::clone(&db),
                                Arc::clone(&runtime),
                                Arc::clone(&pending),
                            )
                            .await
                            {
                                Ok(status) if matches!(status.state, UpdatePhase::Error { .. }) => {
                                    "error"
                                }
                                Ok(_) => "completed",
                                Err(_) => "error",
                            }
                        });
                        automation.finish_update(generation, outcome);
                        next_update = Instant::now() + UPDATE_SPACING;
                    }
                }
                thread::park_timeout(Duration::from_secs(5));
            }
        })
        .is_err()
    {
        tracing::error!(
            operation = "automation_launch",
            "Unable to start automation scheduler"
        );
    }
}
