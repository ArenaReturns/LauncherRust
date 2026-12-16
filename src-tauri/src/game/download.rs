use super::{
    Game, checked_metadata,
    manifest::{Files, Index, inspect},
};
use crate::{diagnostics, http};
use anyhow::{Context, Result, bail, ensure};
use md5::{Digest, Md5};
use serde::Serialize;
use std::{
    collections::VecDeque,
    fs,
    io::{Read, Write},
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Serialize, Clone, Default, Debug)]
pub struct Progress {
    pub(super) phase: &'static str,
    pub(super) done: usize,
    pub(super) total: usize,
    bytes: u64,
    speed: Option<u64>,
}

fn retryable(error: &anyhow::Error) -> bool {
    if let Some(status) = error
        .downcast_ref::<reqwest::Error>()
        .and_then(|e| e.status())
    {
        return status.is_server_error() || matches!(status.as_u16(), 408 | 429);
    }
    !error.downcast_ref::<std::io::Error>().is_some_and(|e| {
        matches!(
            e.kind(),
            std::io::ErrorKind::StorageFull | std::io::ErrorKind::PermissionDenied
        )
    })
}

struct TransferState {
    progress: Progress,
    last_report: Instant,
    samples: VecDeque<(Instant, u64)>,
}

impl TransferState {
    fn new(phase: &'static str, total: usize) -> Self {
        Self {
            progress: Progress {
                phase,
                total,
                ..Default::default()
            },
            last_report: Instant::now(),
            samples: VecDeque::new(),
        }
    }

    fn advance(&mut self, now: Instant, bytes: usize, done: bool) -> bool {
        let p = &mut self.progress;
        p.bytes += bytes as u64;
        p.done += usize::from(done);

        // Start at the first network read, after connection setup and cache checks.
        // All workers share the same cumulative counter across file boundaries.
        if bytes > 0 && self.samples.is_empty() {
            self.samples.push_back((now, p.bytes));
        }
        if now.duration_since(self.last_report) < Duration::from_millis(180) && p.done != p.total {
            return false;
        }
        self.last_report = now;

        if let Some(&(last, _)) = self.samples.back()
            && now.duration_since(last) >= Duration::from_millis(500)
        {
            self.samples.push_back((now, p.bytes));
            // Keep the sample immediately before the window for irregular reads.
            while self.samples.len() > 1
                && now.duration_since(self.samples[1].0) >= Duration::from_secs(5)
            {
                self.samples.pop_front();
            }
            let (start, previous) = self.samples[0];
            let elapsed = now.duration_since(start);
            if elapsed >= Duration::from_secs(1) {
                p.speed = Some(((p.bytes - previous) as f64 / elapsed.as_secs_f64()) as u64);
            }
        }
        true
    }
}

pub struct Transfer<'a> {
    stop: &'a AtomicBool,
    report: &'a (dyn Fn(Progress) + Sync),
    state: Mutex<TransferState>,
}

#[derive(Debug)]
pub struct Paused;

impl std::fmt::Display for Paused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Téléchargement en pause")
    }
}

impl std::error::Error for Paused {}

impl<'a> Transfer<'a> {
    pub fn new(stop: &'a AtomicBool, report: &'a (dyn Fn(Progress) + Sync)) -> Self {
        Self {
            stop,
            report,
            state: Mutex::new(TransferState::new("checking", 0)),
        }
    }

    fn phase(&self, phase: &'static str, total: usize) {
        let mut state = self.state.lock().unwrap();
        *state = TransferState::new(phase, total);
        (self.report)(state.progress.clone());
    }

    fn tick(&self, bytes: usize, done: bool) {
        let mut state = self.state.lock().unwrap();
        if state.advance(Instant::now(), bytes, done) {
            (self.report)(state.progress.clone());
        }
    }

    pub fn check(&self) -> Result<()> {
        ensure!(!self.stop.load(Ordering::Acquire), Paused);
        Ok(())
    }

    fn hash(&self, mut source: impl Read, mut target: impl Write, network: bool) -> Result<String> {
        let mut md5 = Md5::new();
        let mut buffer = vec![0; 128 * 1024];
        loop {
            self.check()?;
            let n = source.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            md5.update(&buffer[..n]);
            target.write_all(&buffer[..n])?;
            if network {
                self.tick(n, false);
            }
        }
        Ok(hex::encode(md5.finalize()))
    }

    pub(super) fn matches(&self, path: &Path, hash: &str) -> Result<bool> {
        Ok(self.hash(fs::File::open(path)?, std::io::sink(), false)? == hash)
    }

    pub fn plan(&self, root: &Path, files: &Files, index: Option<&Index>) -> Result<Vec<String>> {
        let mut changed = vec![];
        self.phase("checking", files.len());
        for (name, hash) in files {
            self.check()?;
            let (path, metadata) = inspect(root, name)?;
            let valid = if let Some(meta) = metadata {
                ensure!(meta.is_file(), "Un répertoire occupe {name}");
                match index
                    .and_then(|i| i.files.get(name))
                    .filter(|s| s.unchanged(&meta))
                {
                    Some(stamp) => stamp.hash == *hash,
                    None => self
                        .matches(&path, hash)
                        .with_context(|| format!("Lecture de {name}"))?,
                }
            } else {
                false
            };
            if !valid {
                changed.push(name.clone());
            }
            self.tick(0, true);
        }
        Ok(changed)
    }

    fn fetch(&self, game: &Game, hash: &str) -> Result<()> {
        let blob = game.blob(hash);
        if checked_metadata(&blob)?.is_some() && self.matches(&blob, hash)? {
            return Ok(());
        }
        let url = format!("{}/artifacts/{}/{}", game.cdn, &hash[..2], hash);
        let first = http::CDN.preferred();
        let mut route = first;
        for attempt in 0..3 {
            self.check()?;
            let mut temp = tempfile::NamedTempFile::new_in(blob.parent().unwrap())?;
            let result = (|| -> Result<()> {
                let response = http::CDN.get(route, &url)?.send()?.error_for_status()?;
                ensure!(
                    self.hash(response, &mut temp, true)? == hash,
                    "Empreinte MD5 incorrecte"
                );
                Ok(())
            })();
            match result {
                Ok(()) => {
                    http::CDN.remember(first, route);
                    temp.as_file().sync_all()?;
                    temp.persist(&blob)?;
                    return Ok(());
                }
                Err(error) => {
                    if error.is::<Paused>() {
                        return Err(error);
                    }
                    diagnostics::error(
                        "game.fetch",
                        format_args!(
                            "hash={hash} route={route:?} attempt={}/3 {error:#}",
                            attempt + 1
                        ),
                    );
                    if attempt == 2 || !retryable(&error) {
                        return Err(error);
                    }
                    if error
                        .downcast_ref::<reqwest::Error>()
                        .is_some_and(http::connection_failed)
                    {
                        route = route.other();
                    }
                    self.check()?;
                    std::thread::sleep(Duration::from_millis(350 << attempt));
                }
            }
        }
        bail!("Transfert impossible")
    }

    pub fn download(
        &self,
        game: &Game,
        files: &Files,
        changed: &[String],
        limit: usize,
    ) -> Result<()> {
        use std::collections::BTreeMap;
        let unique: BTreeMap<_, _> = changed.iter().map(|name| (&files[name], name)).collect();
        if unique.is_empty() {
            return self.check();
        }
        let workers = unique.len().min(limit);
        fs::create_dir_all(game.work.join("downloads"))?;
        diagnostics::info(format!(
            "game.download objects={} workers={workers}",
            unique.len()
        ));
        self.phase("downloading", unique.len());
        let queue = Mutex::new(unique.into_iter());
        let failure = Mutex::new(None);
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        if self.stop.load(Ordering::Acquire) || failure.lock().unwrap().is_some() {
                            break;
                        }
                        let Some((hash, name)) = queue.lock().unwrap().next() else {
                            break;
                        };
                        if let Err(e) = self.fetch(game, hash) {
                            failure.lock().unwrap().get_or_insert_with(|| {
                                e.context(format!("Téléchargement de {name}"))
                            });
                            break;
                        }
                        self.tick(0, true);
                    }
                });
            }
        });
        let state = self.state.lock().unwrap();
        diagnostics::info(format!(
            "game.download completed={}/{} bytes={}",
            state.progress.done, state.progress.total, state.progress.bytes
        ));
        match failure.into_inner().unwrap() {
            Some(e) => Err(e),
            None => self.check(),
        }
    }

    pub fn installing(&self) {
        self.phase("installing", 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_matches_cdn_format_including_leading_zeroes() {
        let stop = AtomicBool::new(false);
        let transfer = Transfer::new(&stop, &|_| {});
        let hash = transfer.hash(&b"a"[..], std::io::sink(), false).unwrap();
        assert_eq!(hash, "0cc175b9c0f1b6a831c399e269772661");
    }

    #[test]
    fn estimate_starts_after_connection_and_ignores_cached_files() {
        let mut state = TransferState::new("downloading", 6);
        let start = state.last_report;
        state.advance(start + Duration::from_secs(3), 0, true);
        let first = start + Duration::from_secs(12);
        state.advance(first, 65_536, false);
        state.advance(first + Duration::from_millis(500), 512, false);
        assert_eq!(state.progress.speed, None);
        state.advance(first + Duration::from_secs(1), 512, false);
        assert_eq!(state.progress.speed, Some(1024));
        assert_eq!(state.progress.bytes, 65_536 + 1024);
    }

    #[test]
    fn rate_spans_files_and_adapts_to_sustained_slowdowns() {
        let mut state = TransferState::new("downloading", 12);
        let start = state.last_report;
        state.advance(start, 100, false);
        for i in 1..=5 {
            state.advance(start + Duration::from_secs(i), 1000, true);
        }
        // A slow half second at a file boundary must not erase the previous rate.
        state.advance(start + Duration::from_millis(5500), 50, false);
        assert_eq!(state.progress.speed, Some(918));
        state.advance(start + Duration::from_secs(6), 950, true);
        assert_eq!(state.progress.speed, Some(1000));
        for i in 7..=11 {
            state.advance(start + Duration::from_secs(i), 200, true);
        }
        assert_eq!(state.progress.speed, Some(200));
        assert_eq!(state.progress.done, 11);
        assert_eq!(state.progress.bytes, 7100);
    }

    #[test]
    fn fresh_phase_does_not_inherit_rate_or_paused_time() {
        let stop = AtomicBool::new(false);
        let transfer = Transfer::new(&stop, &|_| {});
        transfer.phase("downloading", 5);
        {
            let mut state = transfer.state.lock().unwrap();
            let start = state.last_report;
            state.advance(start, 500, false);
            state.advance(start + Duration::from_secs(1), 500, true);
            assert_eq!(state.progress.speed, Some(500));
        }
        transfer.phase("checking", 5);
        transfer.tick(0, true);
        transfer.phase("downloading", 2);
        transfer.tick(100, false);
        let state = transfer.state.lock().unwrap();
        assert_eq!(state.progress.speed, None);
        assert_eq!(state.progress.bytes, 100);
    }
}
