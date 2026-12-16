use crate::{Guard, Session, diagnostics};
use serde::Serialize;
use std::{
    sync::atomic::Ordering,
    time::{Duration, Instant},
};
use tauri::{AppHandle, State, ipc::Channel};
use tauri_plugin_updater::UpdaterExt;

#[derive(Clone, Serialize)]
#[serde(tag = "phase", rename_all = "lowercase")]
pub enum Progress {
    Downloading {
        version: String,
        received: u64,
        total: Option<u64>,
    },
    Verifying,
    Installing,
}

fn failure(operation: &'static str) -> impl FnOnce(tauri_plugin_updater::Error) -> String {
    move |e| {
        diagnostics::error(operation, &e);
        e.to_string()
    }
}

// Hold the same lock as game updates from the first check until restart.
// No pending update or download URL is ever supplied by the WebView.
#[tauri::command]
pub async fn update_launcher(
    app: AppHandle,
    session: State<'_, Session>,
    progress: Channel<Progress>,
) -> Result<(), String> {
    if !configured(&app) {
        diagnostics::info("launcher.update disabled");
        return Ok(());
    }
    let _guard = session.acquire()?;
    diagnostics::info("launcher.update check");
    let updater = app
        .updater_builder()
        .timeout(Duration::from_secs(6))
        .configure_client(|client| {
            client
                .https_only(true)
                .read_timeout(Duration::from_secs(20))
        })
        .build()
        .map_err(failure("launcher.config"))?;
    let Some(mut update) = updater.check().await.map_err(failure("launcher.check"))? else {
        diagnostics::info("launcher.update current");
        return Ok(());
    };

    let version = update.version.clone();
    diagnostics::info(format!("launcher.download version={version}"));
    update.timeout = Some(Duration::from_secs(600));
    let mut received = 0;
    let mut last = Instant::now();
    let report = |received, total| {
        let _ = progress.send(Progress::Downloading {
            version: version.clone(),
            received,
            total,
        });
    };
    report(0, None);
    let bytes = update
        .download(
            |size, total| {
                received += size as u64;
                if last.elapsed() >= Duration::from_millis(100) || total == Some(received) {
                    report(received, total);
                    last = Instant::now();
                }
            },
            || {
                let _ = progress.send(Progress::Verifying);
            },
        )
        .await
        .map_err(failure("launcher.download"))?;

    // download() only returns after Tauri verifies the signature and version.
    // Ignore window close requests only while replacing the running application.
    session.installing.store(true, Ordering::Release);
    let _installing = Guard(session.installing.clone());
    let _ = progress.send(Progress::Installing);
    diagnostics::info(format!("launcher.install bytes={}", bytes.len()));
    tauri::async_runtime::spawn_blocking(move || update.install(bytes))
        .await
        .map_err(|e| e.to_string())?
        .map_err(failure("launcher.install"))?;
    // The Windows installer takes care of exiting and relaunching the app.
    diagnostics::info("launcher.restart");
    app.restart()
}

pub fn configured(app: &AppHandle) -> bool {
    app.config().plugins.0.get("updater").is_some_and(|c| {
        c["pubkey"].as_str().is_some_and(|key| !key.is_empty())
            && c["endpoints"]
                .as_array()
                .is_some_and(|urls| !urls.is_empty())
    })
}
