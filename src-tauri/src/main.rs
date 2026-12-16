#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod diagnostics;
mod game;
mod http;
mod news;
mod updater;

use game::{
    Game, Settings, Status,
    download::{Progress, Transfer},
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tauri::{AppHandle, Manager, State, ipc::Channel};
use tauri_plugin_opener::OpenerExt;

#[derive(Default)]
struct Session {
    busy: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    developer: Arc<AtomicBool>,
    installing: Arc<AtomicBool>,
}

struct Guard(Arc<AtomicBool>);
impl Drop for Guard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}
impl Session {
    fn acquire(&self) -> Result<Guard, String> {
        self.busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| "busy")?;
        Ok(Guard(self.busy.clone()))
    }
}

// Only send stable codes across IPC. The full error chain belongs in launcher.log.
fn error_code(error: &anyhow::Error) -> String {
    use std::io::ErrorKind;
    let code = if let Some(e) = error.downcast_ref::<reqwest::Error>() {
        if e.is_timeout() {
            "timeout"
        } else if e.is_connect() {
            "connection"
        } else {
            "service"
        }
    } else if let Some(e) = error.downcast_ref::<std::io::Error>() {
        match e.kind() {
            ErrorKind::StorageFull => "diskFull",
            ErrorKind::PermissionDenied => "permission",
            ErrorKind::WouldBlock => "busy",
            ErrorKind::TimedOut => "timeout",
            _ => "unknown",
        }
    } else if error.is::<shell_words::ParseError>() {
        "invalidArguments"
    } else {
        "unknown"
    };
    code.to_owned()
}

async fn blocking<T: Send + 'static>(
    operation: &'static str,
    task: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> Result<T, String> {
    let start = std::time::Instant::now();
    let result = tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(anyhow::Error::from)
        .and_then(|r| r);
    match &result {
        Err(e) => diagnostics::error(operation, format_args!("{e:#}")),
        Ok(_) if !matches!(operation, "streams" | "articles" | "open_link") => {
            diagnostics::info(format!(
                "{operation} finished elapsed_ms={}",
                start.elapsed().as_millis()
            ));
        }
        Ok(_) => {}
    }
    result.map_err(|e| error_code(&e))
}

fn with_launcher(app: &AppHandle, mut status: Status) -> Status {
    status.updater_enabled = updater::configured(app);
    status.launcher_version = app.package_info().version.to_string();
    status
}

#[tauri::command]
async fn status(app: AppHandle, session: State<'_, Session>) -> Result<Status, String> {
    let guard = session.acquire()?;
    let developer = session.developer.clone();
    blocking("status", move || {
        let _guard = guard;
        Game::open(developer)?
            .status()
            .map(|s| with_launcher(&app, s))
    })
    .await
}

#[tauri::command]
async fn poll_version(
    app: AppHandle,
    session: State<'_, Session>,
    known: Option<String>,
) -> Result<Option<Status>, String> {
    let developer = session.developer.clone();
    blocking("poll_version", move || {
        let changed = Game::open(developer)?.poll_version(known.as_deref())?;
        Ok(changed.map(|s| with_launcher(&app, s)))
    })
    .await
}

#[tauri::command]
async fn game_arguments(args: String) -> Result<Option<game::arguments::Arguments>, String> {
    blocking("game_arguments", move || {
        let root = game::base_dir()?.join("ArenaReturnsClient");
        game::checked_metadata(&root)?;
        game::arguments::read(&root, &args)
    })
    .await
}

#[tauri::command]
async fn save_settings(session: State<'_, Session>, settings: Settings) -> Result<(), String> {
    let guard = session.acquire()?;
    let developer = session.developer.clone();
    blocking("save_settings", move || {
        let _guard = guard;
        Game::open(developer)?.save_settings(settings)
    })
    .await
}

#[tauri::command]
async fn update_game(
    session: State<'_, Session>,
    repair: bool,
    progress: Channel<Progress>,
) -> Result<bool, String> {
    let guard = session.acquire()?;
    let developer = session.developer.clone();
    let stop = session.stop.clone();
    stop.store(false, Ordering::Release);
    blocking("update_game", move || {
        let _guard = guard;
        diagnostics::info(format!("game.update start repair={repair}"));
        let send = |p| {
            let _ = progress.send(p);
        };
        let result = Game::open(developer)?.update(repair, &Transfer::new(&stop, &send));
        // A late pause must not hide an error during installation or rollback.
        if result
            .as_ref()
            .is_err_and(|e| e.is::<game::download::Paused>())
        {
            diagnostics::info("game.update paused");
            return Ok(false);
        }
        result?;
        Ok(true)
    })
    .await
}

#[tauri::command]
fn pause_game(session: State<'_, Session>) {
    session.stop.store(true, Ordering::Release);
}

#[tauri::command]
async fn launch_game(
    app: AppHandle,
    session: State<'_, Session>,
    allow_local: bool,
) -> Result<Status, String> {
    let guard = session.acquire()?;
    let developer = session.developer.clone();
    blocking("launch_game", move || {
        let _guard = guard;
        Game::open(developer)?
            .launch(allow_local)
            .map(|s| with_launcher(&app, s))
    })
    .await
}

fn local_path(base: &std::path::Path, target: &str) -> anyhow::Result<std::path::PathBuf> {
    let root = base.join("ArenaReturnsClient");
    let path = match target {
        "folder" => {
            anyhow::ensure!(root.is_dir(), "Le jeu n’est pas encore installé.");
            root
        }
        "clientLogs" => {
            let path = root.join("game/logs");
            anyhow::ensure!(
                path.is_dir(),
                "Le client n’a pas encore créé son dossier de logs."
            );
            path
        }
        "launcherLogs" => diagnostics::folder(base)?,
        "javaLog" => {
            let path = base.join(game::PROFILE_DIR).join("java.log");
            anyhow::ensure!(
                path.is_file(),
                "Aucune sortie Java disponible. Lance le jeu une première fois."
            );
            path
        }
        _ => anyhow::bail!("Chemin inconnu"),
    };
    for part in path.ancestors().take_while(|part| *part != base) {
        game::checked_metadata(part)?;
    }
    Ok(path)
}

// Keep the child independent of the AppImage mount and bundled libraries.
#[cfg(target_os = "linux")]
fn use_host_environment(cmd: &mut std::process::Command) -> anyhow::Result<()> {
    use std::env;
    for key in [
        "APPIMAGE",
        "APPDIR",
        "LD_LIBRARY_PATH",
        "GTK_DATA_PREFIX",
        "GTK_THEME",
        "GTK_EXE_PREFIX",
        "GTK_PATH",
        "GTK_IM_MODULE_FILE",
        "GDK_PIXBUF_MODULE_FILE",
        "GIO_MODULE_DIR",
        "GSETTINGS_SCHEMA_DIR",
        "GI_TYPELIB_PATH",
    ] {
        cmd.env_remove(key);
    }
    if let Some(dir) = env::var_os("APPDIR") {
        for name in ["PATH", "XDG_DATA_DIRS"] {
            if let Some(value) = env::var_os(name) {
                let host = env::split_paths(&value).filter(|path| !path.starts_with(&dir));
                cmd.env(name, env::join_paths(host)?);
            }
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn open_on_host(target: &std::ffi::OsStr) -> anyhow::Result<()> {
    use std::process::Command;
    for (program, args) in [("xdg-open", &[][..]), ("gio", &["open"][..])] {
        let mut cmd = Command::new(program);
        cmd.env_remove("ARENA_STRAPI_TOKEN").args(args).arg(target);
        use_host_environment(&mut cmd)?;
        match cmd.status() {
            Ok(status) if status.success() => return Ok(()),
            Ok(status) => diagnostics::error(program, status),
            Err(error) => diagnostics::error(program, error),
        }
    }
    anyhow::bail!(
        "Impossible d’ouvrir cet élément. Vérifie les applications par défaut du système."
    )
}

#[tauri::command]
async fn open_link(app: AppHandle, target: String) -> Result<(), String> {
    blocking("open_link", move || {
        let opener = app.opener();
        let url = match target.as_str() {
            "discord" => "https://discord.gg/SBjdAyNaVM".to_owned(),
            "news" => "https://www.arenareturns.com/fr/news".to_owned(),
            path if path.starts_with("article:") => news::article_url(&path["article:".len()..])?,
            "site" => "https://www.arenareturns.com/fr".to_owned(),
            "account" => "https://www.arenareturns.com/fr/register".to_owned(),
            "folder" | "clientLogs" | "launcherLogs" | "javaLog" => {
                let path = local_path(&game::base_dir()?, &target)?;
                if target == "javaLog" {
                    opener.reveal_item_in_dir(path)?;
                } else {
                    #[cfg(target_os = "linux")]
                    if std::env::var_os("APPIMAGE").is_some() {
                        return open_on_host(path.as_os_str());
                    }
                    opener.open_path(path.to_string_lossy(), None::<&str>)?;
                }
                return Ok(());
            }
            _ => {
                let name = target.strip_prefix("twitch:").unwrap_or("");
                anyhow::ensure!(
                    !name.is_empty()
                        && name.len() <= 32
                        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'),
                    "Lien refusé"
                );
                format!("https://www.twitch.tv/{name}")
            }
        };
        #[cfg(target_os = "linux")]
        if std::env::var_os("APPIMAGE").is_some() {
            return open_on_host(url.as_ref());
        }
        opener.open_url(url, None::<&str>)?;
        Ok(())
    })
    .await
}

#[tauri::command]
async fn articles() -> Result<serde_json::Value, String> {
    blocking("articles", news::fetch).await
}

#[tauri::command]
async fn streams() -> Result<serde_json::Value, String> {
    blocking("streams", || {
        let request = http::client()
            .build()?
            .get("https://launcher.api.arenareturns.com/twitch/streams")
            .timeout(std::time::Duration::from_secs(12));
        http::json(request, 512 * 1024)
    })
    .await
}

fn main() {
    diagnostics::init();
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(Session::default())
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && window.state::<Session>().installing.load(Ordering::Acquire)
            {
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            status,
            poll_version,
            save_settings,
            game_arguments,
            update_game,
            pause_game,
            launch_game,
            open_link,
            streams,
            articles,
            updater::update_launcher
        ])
        .run(tauri::generate_context!())
        .expect("Impossible de démarrer Arena Returns Launcher");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_never_forwards_error_details() {
        use std::io::{Error, ErrorKind};
        for (kind, expected) in [
            (ErrorKind::StorageFull, "diskFull"),
            (ErrorKind::PermissionDenied, "permission"),
            (ErrorKind::TimedOut, "timeout"),
            (ErrorKind::Other, "unknown"),
        ] {
            let error =
                anyhow::Error::from(Error::new(kind, "private path")).context("internal details");
            assert_eq!(error_code(&error), expected);
        }
    }

    #[test]
    fn log_shortcuts_are_separate_and_never_create_client_files() -> anyhow::Result<()> {
        let temp = tempfile::tempdir()?;
        let base = temp.path();
        let logs = local_path(base, "launcherLogs")?;
        assert_eq!(logs, base.join(game::PROFILE_DIR).join("logs"));
        assert!(logs.is_dir());
        assert!(local_path(base, "clientLogs").is_err());
        assert!(local_path(base, "javaLog").is_err());
        assert!(!base.join("ArenaReturnsClient").exists());
        let client = base.join("ArenaReturnsClient/game/logs");
        std::fs::create_dir_all(&client)?;
        let java = base.join(game::PROFILE_DIR).join("java.log");
        std::fs::write(&java, "test")?;
        assert_eq!(local_path(base, "clientLogs")?, client);
        assert_eq!(local_path(base, "javaLog")?, java);
        assert!(local_path(base, "../").is_err());
        Ok(())
    }
}
