pub mod arguments;
pub mod download;
mod install;
mod java;
mod manifest;

use crate::{diagnostics, http};
use anyhow::{Context, Result, ensure};
use download::Transfer;
pub(crate) use manifest::checked_metadata;
use manifest::{Manifest, destination, validate_version};
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::PathBuf,
    sync::{
        Arc, LazyLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

// Both editions manage the same client, index, rollback journal and download cache.
const SHARED_DIR: &str = "ArenaReturnsLauncher2";
pub const PROFILE_DIR: &str = if cfg!(feature = "beta") {
    "ArenaReturnsLauncher2Beta"
} else {
    SHARED_DIR
};

fn ram_limit(total_bytes: u64) -> u8 {
    let gib = total_bytes as f64 / (1024 * 1024 * 1024) as f64;
    (gib * 0.8).round().clamp(1.0, 6.0) as u8
}

static MAX_RAM: LazyLock<u8> = LazyLock::new(|| {
    let mut system = match sysinfo::System::new() {
        Ok(system) => system,
        Err(error) => {
            diagnostics::error("system.memory", error);
            return 2;
        }
    };
    system.refresh_memory_specifics(sysinfo::MemoryRefreshKind::nothing().with_ram());
    ram_limit(system.total_memory())
});

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    game_ram_allocation: u8,
    concurrent_downloads: i64,
    dev_mode_enabled: bool,
    dev_cdn_environment: String,
    dev_force_version: String,
    dev_game_args: String,
    dev_extra_java_args: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            game_ram_allocation: 2.min(*MAX_RAM),
            concurrent_downloads: 3,
            dev_mode_enabled: false,
            dev_cdn_environment: "production".into(),
            dev_force_version: String::new(),
            dev_game_args: String::new(),
            dev_extra_java_args: String::new(),
        }
    }
}

impl Settings {
    fn channel(&self) -> &str {
        if self.dev_mode_enabled {
            &self.dev_cdn_environment
        } else {
            "production"
        }
    }
    fn forced_version(&self) -> Option<String> {
        (self.dev_mode_enabled && !self.dev_force_version.is_empty())
            .then(|| self.dev_force_version.clone())
    }

    fn validate(&self) -> Result<()> {
        ensure!(
            (1..=*MAX_RAM).contains(&self.game_ram_allocation),
            "Mémoire invalide"
        );
        ensure!(
            (1..=10).contains(&self.concurrent_downloads),
            "Choisis entre 1 et 10 téléchargements concurrents."
        );
        ensure!(
            matches!(self.dev_cdn_environment.as_str(), "production" | "staging"),
            "Canal inconnu"
        );
        if !self.dev_force_version.is_empty() {
            validate_version(&self.dev_force_version)?;
        }
        if self.dev_mode_enabled {
            shell_words::split(&self.dev_extra_java_args).context("Arguments Java invalides")?;
            shell_words::split(&self.dev_game_args).context("Arguments du jeu invalides")?;
        }
        Ok(())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    local: Option<String>,
    remote: Option<String>,
    channel_version: Option<String>,
    error: Option<String>,
    ready: bool,
    can_launch_local: bool,
    settings: Settings,
    max_ram: u8,
    folder: String,
    pub updater_enabled: bool,
    pub launcher_version: String,
    platform: &'static str,
}

pub struct Game {
    pub root: PathBuf,
    pub work: PathBuf,
    profile: PathBuf,
    http: Client,
    cdn: String,
    developer: Arc<AtomicBool>,
}

pub fn base_dir() -> Result<PathBuf> {
    #[cfg(target_os = "linux")]
    let base = dirs::config_dir();
    #[cfg(not(target_os = "linux"))]
    let base = dirs::data_dir();
    base.context("Dossier utilisateur introuvable")
}

impl Game {
    pub fn open(developer: Arc<AtomicBool>) -> Result<Self> {
        let mut game = Self::new(
            base_dir()?,
            "https://launcher.cdn.arenareturns.com".to_owned(),
        )?;
        game.developer = developer;
        Ok(game)
    }

    fn new(base: PathBuf, cdn: String) -> Result<Self> {
        Self::with_profile(base, cdn, PROFILE_DIR)
    }

    fn with_profile(base: PathBuf, cdn: String, directory: &str) -> Result<Self> {
        let root = base.join("ArenaReturnsClient");
        let work = base.join(SHARED_DIR);
        let profile = base.join(directory);
        checked_metadata(&root)?;
        for dir in [&work, &profile] {
            checked_metadata(dir)?;
            fs::create_dir_all(dir)?;
        }
        checked_metadata(&profile.join("settings.json"))?;
        for name in ["index.json", "transaction.json", "backup", "downloads"] {
            checked_metadata(&work.join(name))?;
        }
        Ok(Self {
            root,
            work,
            profile,
            http: http::client().build()?,
            cdn,
            developer: Arc::default(),
        })
    }

    // A process-local Session guard cannot protect the client from the other edition.
    // The OS releases this lock when the file is dropped, including after a crash.
    fn lock_client(&self) -> Result<fs::File> {
        let path = self.work.join("client.lock");
        checked_metadata(&path)?;
        let file = fs::File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)?;
        match file.try_lock() {
            Ok(()) => Ok(file),
            Err(fs::TryLockError::WouldBlock) => anyhow::bail!(
                "Une autre instance du launcher utilise le jeu. Réessaie dans un instant."
            ),
            Err(fs::TryLockError::Error(error)) => Err(error.into()),
        }
    }

    fn blob(&self, hash: &str) -> PathBuf {
        self.work.join("downloads").join(hash)
    }

    fn settings(&self) -> Result<Settings> {
        let mut settings = self.read_settings()?;
        // Never trust a persisted flag, including files from older launchers.
        settings.dev_mode_enabled = self.developer.load(Ordering::Acquire);
        settings.game_ram_allocation = settings.game_ram_allocation.clamp(1, *MAX_RAM);
        settings.concurrent_downloads = settings.concurrent_downloads.clamp(1, 10);
        settings.validate()?;
        Ok(settings)
    }

    fn read_settings(&self) -> Result<Settings> {
        let path = self.profile.join("settings.json");
        if path.try_exists()? {
            let settings: Settings =
                serde_json::from_slice(&fs::read(path).context("Lecture de settings.json")?)
                    .map_err(|e| {
                        anyhow::anyhow!(
                            "settings.json invalide (ligne {}, colonne {})",
                            e.line(),
                            e.column()
                        )
                    })?;
            return Ok(settings);
        }
        for folder in ["Arena Returns Launcher", "arena-returns-launcher"] {
            let legacy = self
                .work
                .parent()
                .unwrap()
                .join(folder)
                .join("settings_v2.json");
            if let Ok(data) = fs::read(legacy)
                && let Ok(mut settings) = serde_json::from_slice::<Settings>(&data)
            {
                settings.dev_mode_enabled = false;
                settings.game_ram_allocation = settings.game_ram_allocation.clamp(1, *MAX_RAM);
                if settings.validate().is_ok() {
                    return Ok(settings);
                }
            }
        }
        Ok(Settings::default())
    }

    pub fn save_settings(&self, mut settings: Settings) -> Result<()> {
        settings.validate()?;
        let enabled = std::mem::take(&mut settings.dev_mode_enabled);
        install::save(&self.profile.join("settings.json"), &settings)?;
        self.developer.store(enabled, Ordering::Release);
        Ok(())
    }

    fn local(&self) -> Option<String> {
        let version = fs::read_to_string(destination(&self.root, "version.dat").ok()?).ok()?;
        validate_version(version.trim()).ok()?;
        Some(version.trim().into())
    }

    fn remote(&self, settings: &Settings) -> Result<String> {
        settings
            .forced_version()
            .map_or_else(|| self.channel_version(settings), Ok)
    }

    fn channel_version(&self, settings: &Settings) -> Result<String> {
        self.fetch_channel(settings, Duration::from_secs(10))
    }

    fn fetch_channel(&self, settings: &Settings, timeout: Duration) -> Result<String> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Channel {
            game_version: String,
        }
        let request = self
            .http
            .get(format!("{}/{}.json", self.cdn, settings.channel()))
            .timeout(timeout);
        let info: Channel = http::json(request, 64 * 1024)?;
        validate_version(&info.game_version)?;
        Ok(info.game_version)
    }

    fn playable(&self, settings: &Settings, version: &str) -> Result<bool> {
        if self.local().as_deref() != Some(version) {
            return Ok(false);
        }
        let Some(index) = self.index() else {
            diagnostics::info("game.check index missing or incompatible");
            return Ok(false);
        };
        if index.channel != settings.channel() {
            diagnostics::info("game.check channel changed");
            return Ok(false);
        }
        for name in [java::JAVA, "game/core.jar", "game/config.properties"] {
            if !index.files.contains_key(name) {
                diagnostics::info(format!("game.check missing or unindexed file={name}"));
                return Ok(false);
            }
        }
        for (path, stamp) in &index.files {
            let (_, metadata) = manifest::inspect(&self.root, path)?;
            if !metadata.is_some_and(|m| stamp.unchanged(&m)) {
                diagnostics::info(format!("game.check missing or modified file={path}"));
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub fn status(&self) -> Result<Status> {
        let settings = self.settings()?;
        let published = self.channel_version(&settings);
        let _lock = self.lock_client()?;
        self.recover()?;
        self.describe(settings, published)
    }

    // A background check must never recover a transaction or hold the foreground
    // lock during a network request. Only inspect the local index on a change.
    pub fn poll_version(&self, known: Option<&str>) -> Result<Option<Status>> {
        let settings = self.settings()?;
        let published = self.channel_version(&settings)?;
        if known == Some(&published) || self.work.join("transaction.json").try_exists()? {
            return Ok(None);
        }
        let _lock = self.lock_client()?;
        self.describe(settings, Ok(published)).map(Some)
    }

    fn describe(&self, settings: Settings, published: Result<String>) -> Result<Status> {
        // A developer override changes the install target, not the published version.
        let channel_version = published.as_ref().ok().cloned();
        let remote = settings.forced_version().map(Ok).unwrap_or(published);
        let local = self.local();
        let (ready, can_launch_local) = match (&remote, &local) {
            (Ok(v), _) => (self.playable(&settings, v)?, false),
            (Err(e), Some(v)) if http::unavailable(e) => (false, self.playable(&settings, v)?),
            _ => (false, false),
        };
        diagnostics::info(format!(
            "status platform={} channel={} local={} remote={} ready={ready} ram_gb={} dev={}",
            java::PLATFORM,
            settings.channel(),
            local.as_deref().unwrap_or("-"),
            remote.as_deref().unwrap_or("-"),
            settings.game_ram_allocation,
            settings.dev_mode_enabled
        ));
        if let Err(e) = &remote {
            diagnostics::error("game.channel", format_args!("{e:#}"));
        }
        Ok(Status {
            local,
            channel_version,
            ready,
            can_launch_local,
            settings,
            max_ram: *MAX_RAM,
            platform: java::PLATFORM,
            updater_enabled: false,
            launcher_version: env!("CARGO_PKG_VERSION").to_owned(),
            folder: self.root.to_string_lossy().into_owned(),
            error: remote.as_ref().err().map(|e| format!("{e:#}")),
            remote: remote.ok(),
        })
    }

    fn verify_local_files(&self) -> Result<()> {
        let index = self.index().context("Index du jeu indisponible.")?;
        let stop = AtomicBool::new(false);
        let verifier = Transfer::new(&stop, &|_| {});
        for (path, stamp) in index.files {
            ensure!(
                verifier.matches(&destination(&self.root, &path)?, &stamp.hash)?,
                "Fichier endommagé : {path}. Répare le jeu dès que le service est disponible."
            );
        }
        Ok(())
    }

    pub fn launch(&self, allow_local: bool) -> Result<Status> {
        let _lock = self.lock_client()?;
        self.recover()?;
        let settings = self.settings()?;
        // A newly available update always takes precedence over local consent.
        let published = if allow_local {
            self.fetch_channel(&settings, Duration::from_secs(3))
        } else {
            self.channel_version(&settings)
        };
        let status = self.describe(settings, published)?;
        if !status.ready {
            if !allow_local || !status.can_launch_local {
                return Ok(status);
            }
            self.verify_local_files()?;
            diagnostics::info("game.launch local version verified, CDN unavailable");
        }
        java::launch(&self.root, &self.profile, &status.settings)?;
        Ok(status)
    }

    pub fn update(&self, repair: bool, transfer: &Transfer) -> Result<()> {
        let _lock = self.lock_client()?;
        self.recover()?;
        let settings = self.settings()?;
        let version = self.remote(&settings)?;
        diagnostics::info(format!(
            "game.manifest channel={} version={version} repair={repair}",
            settings.channel()
        ));
        let request = self
            .http
            .get(format!("{}/versions/{version}.json", self.cdn))
            .timeout(Duration::from_secs(30));
        let manifest: Manifest = http::json(request, 8 * 1024 * 1024)?;
        let files = manifest.files(&version)?;
        let previous = self.index();
        diagnostics::info(format!(
            "game.check files={} indexed={}",
            files.len(),
            !repair && previous.is_some()
        ));
        let changed = transfer.plan(
            &self.root,
            &files,
            if repair { None } else { previous.as_ref() },
        )?;
        let mut obsolete = vec![];
        if let Some(old) = previous {
            for path in old.files.into_keys() {
                if !files.contains_key(&path)
                    && manifest::managed(&path)
                    && !files.keys().any(|k| k.eq_ignore_ascii_case(&path))
                {
                    obsolete.push(path);
                }
            }
        }
        diagnostics::info(format!(
            "game.plan changed={} obsolete={}",
            changed.len(),
            obsolete.len()
        ));
        transfer.download(
            self,
            &files,
            &changed,
            settings.concurrent_downloads as usize,
        )?;
        transfer.check()?;
        transfer.installing();
        diagnostics::info(format!("game.install version={version}"));
        self.commit(&version, settings.channel(), &files, changed, obsolete)
    }
}

#[cfg(test)]
mod tests;
