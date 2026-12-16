use crate::{Guard, Session, diagnostics, http};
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
        diagnostics::error(operation, format_args!("{:#}", anyhow::Error::from(e)));
        "launcherUpdate".to_owned()
    }
}

// Only network operations can be retried. Installation always happens once.
async fn fetch(
    app: &AppHandle,
    progress: &Channel<Progress>,
    route: http::Route,
) -> tauri_plugin_updater::Result<Option<(tauri_plugin_updater::Update, Vec<u8>)>> {
    diagnostics::info(format!("launcher.update check route={route:?}"));
    let updater = app
        .updater_builder()
        .timeout(Duration::from_secs(3))
        .configure_client(move |client| {
            client
                .https_only(true)
                .local_address(route.bind())
                .connect_timeout(Duration::from_secs(8))
                .read_timeout(Duration::from_secs(20))
        })
        .build()?;
    let Some(mut update) = updater.check().await? else {
        return Ok(None);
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
        .await?;
    Ok(Some((update, bytes)))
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
    let first = http::CDN.preferred();
    let result = match fetch(&app, &progress, first).await {
        Err(tauri_plugin_updater::Error::Reqwest(e)) if http::connection_failed(&e) => {
            diagnostics::error(
                "launcher.update",
                format_args!("route={first:?} retrying {:#}", anyhow::Error::from(e)),
            );
            let retry = first.other();
            let result = fetch(&app, &progress, retry).await;
            if result.is_ok() {
                http::CDN.remember(first, retry);
            }
            result
        }
        result => result,
    };
    let Some((update, bytes)) = result.map_err(failure("launcher.update"))? else {
        diagnostics::info("launcher.update current");
        return Ok(());
    };

    // download() only returns after Tauri verifies the signature and version.
    // Ignore window close requests only while replacing the running application.
    session.installing.store(true, Ordering::Release);
    let _installing = Guard(session.installing.clone());
    let _ = progress.send(Progress::Installing);
    diagnostics::info(format!("launcher.install bytes={}", bytes.len()));
    tauri::async_runtime::spawn_blocking(move || update.install(bytes))
        .await
        .map_err(|e| {
            diagnostics::error("launcher.install", e);
            "launcherUpdate".to_owned()
        })?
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
