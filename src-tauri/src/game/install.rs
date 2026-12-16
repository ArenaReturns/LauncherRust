use super::{
    Game, checked_metadata, java,
    manifest::{Files, Index, Stamp, check_path, destination, inspect, managed},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::Path;

pub fn save(path: &Path, data: &impl Serialize) -> Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    serde_json::to_writer(&mut tmp, data)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct Change {
    path: String,
    existed: bool,
}

impl Game {
    pub fn index(&self) -> Option<Index> {
        let data = fs::read(self.work.join("index.json")).ok()?;
        let index: Index = serde_json::from_slice(&data).ok()?;
        if self.local().as_ref() != Some(&index.version) || index.platform != java::PLATFORM {
            return None;
        }
        // Never use a malformed index as the list of files to remove.
        index
            .files
            .keys()
            .all(|p| managed(p) && check_path(p).is_ok())
            .then_some(index)
    }

    pub fn recover(&self) -> Result<()> {
        let journal = self.work.join("transaction.json");
        if !journal.try_exists()? {
            return Ok(());
        }
        crate::diagnostics::info("game.recovery start");
        let changes: Vec<Change> = serde_json::from_slice(&fs::read(&journal)?)?;
        let backup_dir = self.work.join("backup");
        ensure!(
            checked_metadata(&backup_dir)?.is_some_and(|m| m.is_dir()),
            "Sauvegarde de l’installation introuvable"
        );
        // A missing backup means either "not started" or "already restored".
        for (i, change) in changes.iter().enumerate().rev() {
            let path = destination(&self.root, &change.path)?;
            let backup = backup_dir.join(i.to_string());
            let saved = checked_metadata(&backup)?.is_some();
            if (saved || !change.existed) && path.try_exists()? {
                fs::remove_file(&path)?;
            }
            if saved {
                fs::rename(backup, &path)
                    .with_context(|| format!("Restauration de {}", change.path))?;
            }
        }
        // Keep the old file list for obsolete-file cleanup on the next attempt.
        // Old transactions have no saved index and need a full verification.
        let previous = backup_dir.join("index.json");
        let index = self.work.join("index.json");
        let has_previous = checked_metadata(&previous)?.is_some();
        if index.try_exists()? {
            fs::remove_file(&index)?;
        }
        if has_previous {
            fs::copy(previous, index)?;
        }
        fs::remove_file(journal)?;
        crate::diagnostics::info("game.recovery restored");
        Ok(())
    }

    pub fn commit(
        &self,
        version: &str,
        channel: &str,
        files: &Files,
        changed: Vec<String>,
        obsolete: Vec<String>,
    ) -> Result<()> {
        fs::create_dir_all(&self.root)?;
        let backup = self.work.join("backup");
        if backup.try_exists()? {
            fs::remove_dir_all(&backup)?;
        }
        fs::create_dir(&backup)?;
        let index_path = self.work.join("index.json");
        if index_path.try_exists()? {
            fs::copy(&index_path, backup.join("index.json"))?;
        }
        let mut changes = vec![];
        for path in changed
            .into_iter()
            .chain(obsolete)
            .chain(std::iter::once("version.dat".into()))
        {
            let (_, metadata) = inspect(&self.root, &path)?;
            let existed = metadata.is_some();
            ensure!(
                metadata.is_none_or(|m| m.is_file()),
                "Un répertoire occupe {path}"
            );
            changes.push(Change { path, existed });
        }

        let journal = self.work.join("transaction.json");
        save(&journal, &changes)?;
        let result = self
            .apply_changes(version, files, &changes)
            .and_then(|()| self.write_index(version, channel, files))
            .and_then(|()| fs::remove_file(&journal).context("Finalisation de l’installation"));
        if let Err(error) = result {
            self.recover()
                .context("Restauration interrompue, relance le launcher")?;
            return Err(error);
        }
        let _ = fs::remove_dir_all(backup);
        let _ = fs::remove_dir_all(self.work.join("downloads"));
        Ok(())
    }

    fn apply_changes(&self, version: &str, files: &Files, changes: &[Change]) -> Result<()> {
        let backup = self.work.join("backup");
        for (i, change) in changes.iter().enumerate() {
            let name = &change.path;
            let path = destination(&self.root, name)?;
            fs::create_dir_all(path.parent().unwrap())?;
            if change.existed {
                fs::rename(&path, backup.join(i.to_string()))
                    .with_context(|| format!("Fichier verrouillé : {name}"))?;
            }
            if name == "version.dat" {
                java::permissions(&self.root)?;
                let mut file = fs::File::create_new(path)?;
                file.write_all(version.as_bytes())?;
                file.sync_all()?;
            } else if let Some(hash) = files.get(name) {
                let mut source = fs::File::open(self.blob(hash))?;
                let mut dest = fs::File::create_new(path)?;
                std::io::copy(&mut source, &mut dest)
                    .with_context(|| format!("Écriture de {name}"))?;
                dest.sync_all()?;
            }
        }
        Ok(())
    }

    fn write_index(&self, version: &str, channel: &str, files: &Files) -> Result<()> {
        let mut index = Index {
            version: version.into(),
            platform: java::PLATFORM.into(),
            channel: channel.into(),
            files: Default::default(),
        };
        for (path, hash) in files {
            index.files.insert(
                path.clone(),
                Stamp::read(&self.root.join(path), hash.clone())?,
            );
        }
        save(&self.work.join("index.json"), &index)
    }
}
