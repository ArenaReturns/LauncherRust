//! Local support log. Never log the full settings, Java command line or HTTP payloads.
use crate::game::checked_metadata;
use anyhow::Result;
use std::{
    fmt::Display,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

static LOGS: OnceLock<Mutex<PathBuf>> = OnceLock::new();
const LIMIT: u64 = 2 * 1024 * 1024;

pub fn folder(base: &Path) -> Result<PathBuf> {
    let work = base.join(crate::game::PROFILE_DIR);
    let logs = work.join("logs");
    checked_metadata(&work)?;
    checked_metadata(&logs)?;
    fs::create_dir_all(&logs)?;
    Ok(logs)
}

pub fn init() {
    let Ok(dir) = crate::game::base_dir().and_then(|base| folder(&base)) else {
        return;
    };
    let _ = LOGS.set(Mutex::new(dir));
    info(format!(
        "startup launcher={} os={} arch={} system={}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        sysinfo::System::long_os_version().unwrap_or_default()
    ));
}

pub fn info(message: impl Display) {
    record("INFO", message);
}

pub fn error(operation: &str, error: impl Display) {
    record("ERROR", format_args!("{operation} {error}"));
}

fn record(level: &str, message: impl Display) {
    if let Some(logs) = LOGS.get()
        && let Ok(dir) = logs.lock()
    {
        // Lack of space or a read-only log must never stop installation or play.
        let _ = append(&dir, level, &message.to_string());
    }
}

fn clean(message: &str) -> String {
    let mut text = message.to_owned();
    for dir in [crate::game::base_dir().ok(), dirs::home_dir()]
        .into_iter()
        .flatten()
    {
        if let Some(path) = dir.to_str().filter(|p| p.len() > 1) {
            text = text.replace(path, "~");
        }
    }
    text.split_whitespace()
        .map(|s| if s.contains("://") { "[url]" } else { s })
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(2048)
        .collect()
}

fn append(dir: &Path, level: &str, message: &str) -> Result<()> {
    let file = dir.join("launcher.log");
    let previous = dir.join("launcher.previous.log");
    let metadata = checked_metadata(&file)?;
    checked_metadata(&previous)?;
    let now = OffsetDateTime::now_utc().format(&Rfc3339)?;
    let line = format!("{now} [{level}] {}\n", clean(message));
    if metadata.is_some_and(|m| m.len() + line.len() as u64 > LIMIT) {
        fs::rename(&file, previous)?;
    }
    let mut output = OpenOptions::new().create(true).append(true).open(file)?;
    output.write_all(line.as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_rotating_log_with_private_paths_and_urls_removed() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let dir = folder(temp.path())?;
        let file = dir.join("launcher.log");
        fs::File::create(&file)?.set_len(LIMIT)?;
        fs::write(dir.join("launcher.previous.log"), "older")?;
        let home = dirs::home_dir().unwrap();
        append(
            &dir,
            "ERROR",
            &format!(
                "http 403 https://host/file?key=private\n{}/game/core.jar",
                home.display()
            ),
        )?;
        assert_eq!(
            fs::metadata(dir.join("launcher.previous.log"))?.len(),
            LIMIT
        );
        let text = fs::read_to_string(file)?;
        assert_eq!(text.lines().count(), 1);
        assert!(text.contains("Z [ERROR] http 403 [url] ~/game/core.jar"));
        assert!(!text.contains("private"));
        Ok(())
    }
}
