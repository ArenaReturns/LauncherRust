use super::java::{JAVA, PLATFORM};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
struct Entry {
    path: String,
    hash: String,
}

#[derive(Deserialize)]
pub struct Manifest {
    pub(super) version: String,
    base: Vec<Entry>,
    #[serde(flatten)]
    platforms: BTreeMap<String, Vec<Entry>>,
}

pub type Files = BTreeMap<String, String>;

pub fn validate_version(version: &str) -> Result<()> {
    ensure!(
        (1..=96).contains(&version.len())
            && version.starts_with(|c: char| c.is_ascii_alphanumeric())
            && version
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-+".contains(&c)),
        "Identifiant de version invalide"
    );
    Ok(())
}

pub fn managed(path: &str) -> bool {
    matches!(
        path,
        "game/core.jar" | "game/config.properties" | "game/args"
    ) || ["game/contents/", "lib/", "natives/", "jre/"]
        .iter()
        .any(|prefix| path.starts_with(prefix))
}

pub fn check_path(path: &str) -> Result<()> {
    ensure!(
        managed(path) || path == "version.dat",
        "Chemin non géré : {path}"
    );
    for part in path.split('/') {
        let name = part.split('.').next().unwrap_or("").to_ascii_uppercase();
        ensure!(
            !part.is_empty()
                && !part.ends_with(['.', ' '])
                && !part.contains(['\\', ':', '*', '?', '"', '<', '>', '|'])
                && !part.chars().any(char::is_control)
                && !matches!(name.as_str(), "AUX" | "CON" | "PRN" | "NUL")
                && !(name.len() == 4
                    && (name.starts_with("COM") || name.starts_with("LPT"))
                    && name.as_bytes()[3].is_ascii_digit()),
            "Chemin interdit : {path}"
        );
    }
    Ok(())
}

// Inspect the entry itself. On Windows a junction is a reparse point but
// isn't necessarily reported as a symbolic link.
pub(crate) fn checked_metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    let metadata = match path.symlink_metadata() {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    #[cfg(windows)]
    let redirected = {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    };
    #[cfg(not(windows))]
    let redirected = metadata.is_symlink();
    ensure!(!redirected, "Chemin redirigé : {}", path.display());
    ensure!(
        metadata.is_file() || metadata.is_dir(),
        "Fichier spécial refusé : {}",
        path.display()
    );
    Ok(Some(metadata))
}

pub fn destination(root: &Path, path: &str) -> Result<PathBuf> {
    Ok(inspect(root, path)?.0)
}

// Reuse the final metadata lookup for the fast check and download plan.
pub fn inspect(root: &Path, path: &str) -> Result<(PathBuf, Option<fs::Metadata>)> {
    check_path(path)?;
    let mut full = root.to_path_buf();
    let mut metadata = None;
    for component in path.split('/') {
        full.push(component);
        metadata = checked_metadata(&full)?;
        if metadata.is_none() {
            return Ok((root.join(path), None));
        }
    }
    Ok((full, metadata))
}

impl Manifest {
    pub fn files(self, version: &str) -> Result<Files> {
        self.for_target(version, PLATFORM, JAVA)
    }

    pub(super) fn for_target(mut self, version: &str, platform: &str, java: &str) -> Result<Files> {
        ensure!(self.version == version, "Version incohérente sur le CDN");
        self.base.extend(
            self.platforms
                .remove(platform)
                .context("Plateforme indisponible")?,
        );
        let mut files = Files::new();
        let mut paths = HashSet::new();
        for entry in self.base {
            let path = entry.path;
            check_path(&path)?;
            ensure!(
                managed(&path) && paths.insert(path.to_lowercase()),
                "Chemin réservé ou dupliqué : {path}"
            );
            ensure!(
                entry.hash.len() == 32 && entry.hash.bytes().all(|c| c.is_ascii_hexdigit()),
                "Empreinte invalide : {path}"
            );
            files.insert(path, entry.hash.to_ascii_lowercase());
        }
        // A file cannot also be a directory. Discovering this mid-commit
        // would prevent recovery from walking the nested path.
        for path in &paths {
            for (end, _) in path.match_indices('/') {
                ensure!(!paths.contains(&path[..end]), "Conflit de chemins : {path}");
            }
        }
        for required in ["game/core.jar", "game/config.properties", java] {
            ensure!(
                files.contains_key(required),
                "Manifeste incomplet : {required}"
            );
        }
        let native_dir = format!("natives/{platform}/");
        ensure!(
            files.keys().any(|p| p.starts_with(&native_dir)),
            "Bibliothèques natives manquantes"
        );
        Ok(files)
    }
}

#[derive(Serialize, Deserialize)]
pub struct Stamp {
    pub hash: String,
    pub size: u64,
    pub modified: std::time::SystemTime,
}

impl Stamp {
    pub fn read(path: &Path, hash: String) -> Result<Self> {
        let m = fs::metadata(path)?;
        ensure!(m.is_file(), "Fichier attendu : {}", path.display());
        Ok(Self {
            hash,
            size: m.len(),
            modified: m.modified()?,
        })
    }

    pub fn unchanged(&self, m: &fs::Metadata) -> bool {
        m.is_file() && m.len() == self.size && m.modified().ok() == Some(self.modified)
    }
}

#[derive(Serialize, Deserialize)]
pub struct Index {
    pub version: String,
    pub channel: String,
    pub platform: String,
    pub files: BTreeMap<String, Stamp>,
}
