use super::download::Progress;
use super::*;
use md5::{Digest, Md5};
use serde_json::json;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

fn hash(data: &[u8]) -> String {
    hex::encode(Md5::digest(data))
}

#[test]
fn rejects_unsafe_sources() {
    for name in [
        "game/contents/../../outside",
        "game/saves/x",
        "/lib/b",
        "jre/bin/aux.txt",
        "natives/C:x",
        "game/contents/a\\b",
        "game/contents/a.",
    ] {
        assert!(manifest::check_path(name).is_err(), "{name}");
    }
    for version in ["/tmp", "..", "a?b", "foo/bar", ""] {
        assert!(validate_version(version).is_err());
    }
    assert!(validate_version("2.82.47-live").is_ok());
}

#[test]
fn a_second_launch_keeps_java_output_separate() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut first = java::new_log(dir.path())?;
    first.write_all(b"first")?;
    let mut second = java::new_log(dir.path())?;
    second.write_all(b"second")?;
    first.write_all(b"still running")?;
    assert_eq!(fs::read(dir.path().join("java.log"))?, b"second");
    Ok(())
}

#[test]
fn java_arguments_preserve_spaces() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Arène test");
    let settings = Settings {
        game_ram_allocation: 4,
        dev_mode_enabled: true,
        dev_game_args: r#"PROFILE="Nom Prénom""#.into(),
        ..Default::default()
    };
    let command = java::command(&root, &settings).unwrap();
    assert_eq!(command.get_current_dir(), Some(root.join("game").as_path()));
    let args: Vec<_> = command.get_args().map(|s| s.to_string_lossy()).collect();
    assert!(args.iter().any(|a| a == "-Xmx4096m"));
    assert_eq!(args.last().unwrap(), "-PROFILE=Nom Prénom");
    assert_eq!(
        args.iter().any(|a| a == "-XstartOnFirstThread"),
        cfg!(target_os = "macos")
    );
}

#[cfg(target_os = "linux")]
#[test]
fn detached_java_keeps_its_arguments_and_logs() -> Result<()> {
    use std::path::Path;

    let launcher_session = std::env::var_os("XDG_SESSION_TYPE");
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("Arène de test");
    fs::create_dir_all(root.join("game"))?;
    fs::create_dir_all(root.join("jre/bin"))?;
    fs::write(
        root.join(java::JAVA),
        r#"#!/bin/sh
cat /proc/$$/stat
printf 'session=%s\n' "$XDG_SESSION_TYPE"
printf '%s\n' "$@"
echo stderr >&2
sleep 1
"#,
    )?;
    let settings = Settings {
        dev_mode_enabled: true,
        dev_game_args: "CONFIGURATION_FILE=alt PROFILE='Nom $USER'".into(),
        ..Default::default()
    };
    java::launch(&root, dir.path(), &settings)?;
    assert_eq!(std::env::var_os("XDG_SESSION_TYPE"), launcher_session);
    let log = fs::read_to_string(dir.path().join("java.log"))?;
    assert_eq!(log.lines().nth(1), Some("session=x11"));
    let stat: Vec<_> = log.lines().next().unwrap().split_whitespace().collect();
    assert_ne!(stat[3], std::process::id().to_string());
    if Path::new("/usr/bin/setsid").is_file() || Path::new("/bin/setsid").is_file() {
        assert_eq!(stat[0], stat[4], "Java process group");
        assert_eq!(stat[0], stat[5], "Java session");
    }
    assert!(log.ends_with("-PROFILE=Nom $USER\nstderr\n"));
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn detached_java_reports_startup_failure() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::create_dir(root.join("game"))?;
    fs::create_dir_all(root.join("jre/bin"))?;
    fs::write(
        root.join(java::JAVA),
        "#!/bin/sh\necho failed >&2\nexit 17\n",
    )?;
    let error = java::launch(root, root, &Settings::default()).unwrap_err();
    assert!(error.to_string().contains("code 17"), "{error}");
    assert_eq!(fs::read_to_string(root.join("java.log"))?, "failed\n");
    Ok(())
}

#[test]
fn interrupted_transaction_recovers_existing_and_new_files() {
    let dir = tempfile::tempdir().unwrap();
    let g = Game::new(dir.path().into(), String::new()).unwrap();
    fs::create_dir_all(g.root.join("game")).unwrap();
    fs::create_dir(g.work.join("backup")).unwrap();
    fs::write(g.work.join("backup/0"), "v1").unwrap();
    fs::write(g.root.join("game/core.jar"), "v2").unwrap();
    fs::write(g.root.join("game/args"), "new").unwrap();
    fs::write(g.root.join("version.dat"), "1").unwrap();
    install::save(&g.work.join("transaction.json"),&json!([
        {"path":"game/core.jar","existed":true},{"path":"game/args","existed":false},{"path":"version.dat","existed":true}
    ])).unwrap();
    g.recover().unwrap();
    g.recover().unwrap();
    assert_eq!(fs::read(g.root.join("game/core.jar")).unwrap(), b"v1");
    assert!(!g.root.join("game/args").exists());
    assert_eq!(g.local().unwrap(), "1");
}

#[cfg(unix)]
#[test]
fn reject_symlink_in_managed_path() {
    let tmp = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(tmp.path(), tmp.path().join("jre")).unwrap();
    assert!(destination(tmp.path(), java::JAVA).is_err());
}

#[cfg(unix)]
#[test]
fn rejects_redirected_work_directories_and_java_libraries() -> Result<()> {
    use std::os::unix::fs::symlink;
    let base = tempfile::tempdir()?;
    let other = tempfile::tempdir()?;
    let game = Game::new(base.path().into(), String::new())?;
    for link in [
        game.work.join("downloads"),
        game.work.join("backup"),
        game.work.join("transaction.json"),
        game.profile.join("settings.json"),
    ] {
        symlink(other.path(), &link)?;
        assert!(Game::new(base.path().into(), String::new()).is_err());
        fs::remove_file(link)?;
    }
    fs::create_dir(&game.root)?;
    symlink(other.path(), game.root.join("lib"))?;
    assert!(java::command(&game.root, &Settings::default()).is_err());
    Ok(())
}

#[test]
fn missing_backup_does_not_discard_recovery_information() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let game = Game::new(temp.path().into(), String::new())?;
    let journal = game.work.join("transaction.json");
    install::save(&journal, &json!([{"path":"game/core.jar","existed":false}]))?;
    fs::create_dir_all(game.root.join("game"))?;
    let file = game.root.join("game/core.jar");
    fs::write(&file, "untouched")?;
    assert!(game.recover().is_err());
    assert!(journal.exists());
    assert_eq!(fs::read(file)?, b"untouched");
    Ok(())
}

#[test]
fn public_manifest_contract_if_provided() {
    if let Some(path) = std::env::var_os("ARENA_TEST_MANIFEST") {
        let data = fs::read(path).unwrap();
        for (platform, java) in [
            ("windows_x64", "jre/bin/java.exe"),
            ("linux_x64", "jre/bin/java"),
            ("macos_x64", "jre/Contents/Home/bin/java"),
            ("macos_arm64", "jre/Contents/Home/bin/java"),
        ] {
            let m: Manifest = serde_json::from_slice(&data).unwrap();
            let version = m.version.clone();
            let files = m.for_target(&version, platform, java).unwrap();
            assert!(files.len() > 100);
        }
    }
}

// A loopback CDN with one shared artifact and a mutable channel.
#[derive(Default)]
struct Cdn {
    responses: HashMap<String, Vec<u8>>,
    downloads: usize,
}

impl Cdn {
    fn publish(&mut self, version: &str, core: &str) {
        let mut entry = |path: &str, data: &str| {
            let hash = hash(data.as_bytes());
            self.responses.insert(
                format!("/artifacts/{}/{}", &hash[..2], hash),
                data.as_bytes().to_vec(),
            );
            json!({"path":path,"hash":hash})
        };
        let manifest = json!({
            "version":version,
            "base":[entry("game/config.properties","config"),entry("game/core.jar",core),entry("game/contents/shared","shared")],
            (java::PLATFORM):[entry(java::JAVA,"#!/bin/sh\necho 'test client'\nsleep 1\n"),entry(&format!("natives/{}/lib.jar",java::PLATFORM),"shared")]
        });
        self.responses.insert(
            format!("/versions/{version}.json"),
            manifest.to_string().into_bytes(),
        );
        self.responses.insert(
            "/production.json".into(),
            json!({"gameVersion":version}).to_string().into_bytes(),
        );
    }
}

fn serve_cdn(server: TcpListener, data: Arc<Mutex<Cdn>>) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        for incoming in server.incoming() {
            let mut socket = incoming.unwrap();
            let mut buf = [0; 4096];
            let size = socket.read(&mut buf).unwrap();
            if size == 0 {
                break;
            }
            let path = std::str::from_utf8(&buf[..size])
                .unwrap()
                .split_whitespace()
                .nth(1)
                .unwrap();
            let mut state = data.lock().unwrap();
            if path.starts_with("/artifacts/") {
                state.downloads += 1;
            }
            let body = &state.responses[path];
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                body.len()
            )
            .unwrap();
            socket.write_all(body).unwrap();
        }
    })
}

#[test]
fn rejects_conflicting_files_before_installation() -> Result<()> {
    let mut cdn = Cdn::default();
    cdn.publish("1", "game");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&cdn.responses["/versions/1.json"])?;
    manifest["base"].as_array_mut().unwrap().push(json!({
        "path": "game/contents/SHARED/child",
        "hash": hash(b"child")
    }));
    let error = serde_json::from_value::<Manifest>(manifest)?
        .files("1")
        .unwrap_err();
    assert!(error.to_string().contains("Conflit de chemins"));
    Ok(())
}

#[test]
fn published_version_follows_channel_even_with_an_override() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let server = TcpListener::bind("127.0.0.1:0")?;
    let address = server.local_addr()?;
    let game = Game::new(dir.path().into(), format!("http://{address}"))?;
    let mut cdn = Cdn::default();
    cdn.publish("2", "current");
    cdn.responses
        .insert("/staging.json".into(), br#"{"gameVersion":"3"}"#.to_vec());
    let thread = serve_cdn(server, Arc::new(Mutex::new(cdn)));
    game.save_settings(Settings {
        dev_mode_enabled: true,
        dev_cdn_environment: "staging".into(),
        dev_force_version: "1".into(),
        ..Default::default()
    })?;
    let staging = game.status()?;
    assert_eq!(staging.channel_version.as_deref(), Some("3"));
    assert_eq!(staging.remote.as_deref(), Some("1"));
    assert!(game.poll_version(Some("3"))?.is_none());
    let refreshed = game.poll_version(Some("2"))?.unwrap();
    assert_eq!(refreshed.channel_version.as_deref(), Some("3"));
    assert_eq!(refreshed.remote.as_deref(), Some("1"));
    game.save_settings(Settings::default())?;
    let production = game.status()?;
    assert_eq!(production.channel_version.as_deref(), Some("2"));
    assert_eq!(production.remote.as_deref(), Some("2"));
    let journal = game.work.join("transaction.json");
    fs::write(&journal, "[]")?;
    assert!(game.poll_version(None)?.is_none());
    assert!(journal.exists());
    drop(std::net::TcpStream::connect(address)?);
    thread.join().unwrap();
    Ok(())
}

#[test]
fn editions_share_client_state_but_not_settings_or_concurrent_writes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let open = |profile| Game::with_profile(dir.path().into(), String::new(), profile);
    let production = open(SHARED_DIR)?;
    let beta = open("ArenaReturnsLauncher2Beta")?;
    assert_eq!(production.root, beta.root);
    assert_eq!(production.work, beta.work);
    assert_ne!(production.profile, beta.profile);
    beta.save_settings(Settings {
        concurrent_downloads: 9,
        ..Default::default()
    })?;
    assert_eq!(production.settings()?.concurrent_downloads, 3);
    assert_eq!(beta.settings()?.concurrent_downloads, 9);

    let held = production.lock_client()?;
    let journal = beta.work.join("transaction.json");
    fs::write(&journal, b"still installing")?;
    let stop = AtomicBool::new(false);
    let transfer = Transfer::new(&stop, &|_| {});
    for error in [
        beta.update(true, &transfer).unwrap_err(),
        beta.launch(false).err().unwrap(),
        beta.status().err().unwrap(),
    ] {
        assert!(error.to_string().contains("autre instance"), "{error}");
    }
    assert_eq!(fs::read(journal)?, b"still installing");
    drop(held);
    let _next = beta.lock_client()?;
    assert!(production.lock_client().is_err());
    Ok(())
}

#[test]
fn install_adopt_patch_repair_and_reject_corruption() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let server = TcpListener::bind("127.0.0.1:0")?;
    let address = server.local_addr()?;
    let game = Game::new(dir.path().into(), format!("http://{address}"))?;
    let cdn = Arc::new(Mutex::new(Cdn::default()));
    cdn.lock().unwrap().publish("1", "old");
    let thread = serve_cdn(server, cdn.clone());
    let stop = AtomicBool::new(false);
    let transfer = Transfer::new(&stop, &|_| {});
    game.update(false, &transfer)?;
    assert_eq!(cdn.lock().unwrap().downloads, 4);
    assert!(game.status()?.ready);
    fs::write(game.root.join("game/userPreferences.properties"), "keep")?;
    fs::remove_file(game.work.join("index.json"))?;
    game.update(false, &transfer)?;
    assert_eq!(cdn.lock().unwrap().downloads, 4);
    cdn.lock().unwrap().publish("2", "new");
    let pause = |progress: Progress| {
        if progress.phase == "downloading" && progress.done == 1 {
            stop.store(true, Ordering::Release);
        }
    };
    let paused = game
        .update(false, &Transfer::new(&stop, &pause))
        .unwrap_err();
    assert!(paused.is::<download::Paused>());
    assert_eq!(game.local().unwrap(), "1");
    stop.store(false, Ordering::Release);
    game.update(false, &transfer)?;
    assert_eq!(cdn.lock().unwrap().downloads, 5);
    assert_eq!(fs::read(game.root.join("game/core.jar"))?, b"new");
    let core = game.root.join("game/core.jar");
    fs::write(&core, "truncated")?;
    assert!(!game.status()?.ready);
    game.update(false, &transfer)?;
    assert!(game.status()?.ready);
    assert_eq!(fs::read(&core)?, b"new");
    // Explicit repair must still hash a file with matching size and timestamp.
    let modified = core.metadata()?.modified()?;
    fs::write(&core, "bad")?;
    fs::File::options()
        .write(true)
        .open(&core)?
        .set_modified(modified)?;
    game.update(true, &transfer)?;
    assert_eq!(cdn.lock().unwrap().downloads, 7);
    {
        let mut state = cdn.lock().unwrap();
        state.publish("3", "next");
        let bad = hash(b"next");
        state.responses.insert(
            format!("/artifacts/{}/{}", &bad[..2], bad),
            b"broken".to_vec(),
        );
    }
    assert!(game.update(false, &transfer).is_err());
    assert_eq!(game.local().unwrap(), "2");
    assert_eq!(fs::read(game.root.join("game/core.jar"))?, b"new");
    assert_eq!(
        fs::read(game.root.join("game/userPreferences.properties"))?,
        b"keep"
    );
    drop(std::net::TcpStream::connect(address)?);
    thread.join().unwrap();
    assert_eq!(game.status()?.local.as_deref(), Some("2"));
    Ok(())
}

#[test]
fn local_play_requires_an_outage_consent_and_an_intact_installation() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let server = TcpListener::bind("127.0.0.1:0")?;
    let address = server.local_addr()?;
    let game = Game::new(dir.path().into(), format!("http://{address}"))?;
    let cdn = Arc::new(Mutex::new(Cdn::default()));
    cdn.lock().unwrap().publish("1", "game");
    let thread = serve_cdn(server, cdn.clone());
    game.update(false, &Transfer::new(&AtomicBool::new(false), &|_| {}))?;

    // Even explicit consent cannot override an available update or bad JSON.
    cdn.lock().unwrap().publish("2", "next");
    let online = game.launch(true)?;
    assert_eq!(online.remote.as_deref(), Some("2"));
    assert!(!online.can_launch_local && !online.ready);
    cdn.lock()
        .unwrap()
        .responses
        .insert("/production.json".into(), b"broken".to_vec());
    assert!(!game.launch(true)?.can_launch_local);
    drop(std::net::TcpStream::connect(address)?);
    thread.join().unwrap();

    let offline = game.launch(false)?;
    assert!(offline.can_launch_local && !offline.ready);
    assert!(!game.profile.join("java.log").exists());
    game.verify_local_files()?;
    #[cfg(target_os = "linux")]
    {
        game.launch(true)?;
        assert_eq!(
            fs::read_to_string(game.profile.join("java.log"))?,
            "test client\n"
        );
    }
    let core = game.root.join("game/core.jar");
    let modified = core.metadata()?.modified()?;
    fs::write(&core, "oops")?;
    fs::File::options()
        .write(true)
        .open(&core)?
        .set_modified(modified)?;
    let error = game
        .launch(true)
        .err()
        .expect("corrupted file must block launch");
    assert!(error.to_string().contains("endommagé"));
    fs::remove_file(core)?;
    assert!(!game.status()?.can_launch_local);
    fs::remove_file(game.work.join("index.json"))?;
    assert!(!game.status()?.can_launch_local);
    Ok(())
}

#[test]
fn a_late_pause_does_not_mask_a_commit_failure() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let server = TcpListener::bind("127.0.0.1:0")?;
    let address = server.local_addr()?;
    let game = Game::new(dir.path().into(), format!("http://{address}"))?;
    let mut cdn = Cdn::default();
    cdn.publish("1", "core");
    let thread = serve_cdn(server, Arc::new(Mutex::new(cdn)));
    let stop = AtomicBool::new(false);
    let interrupt = |p: Progress| {
        if p.phase == "installing" {
            stop.store(true, Ordering::Release);
            fs::remove_file(game.blob(&hash(b"core"))).unwrap();
        }
    };
    let error = game
        .update(false, &Transfer::new(&stop, &interrupt))
        .unwrap_err();
    assert!(stop.load(Ordering::Acquire));
    assert!(!error.is::<download::Paused>());
    assert!(!game.work.join("transaction.json").exists());
    assert!(game.local().is_none());
    drop(std::net::TcpStream::connect(address)?);
    thread.join().unwrap();
    Ok(())
}

// Explicitly opt in: this downloads a full client into an empty temporary directory.
// Never execute downloaded files or use the player's installation here.
#[test]
#[ignore = "downloads the complete production client"]
fn live_install_and_repair() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let game = Game::new(
        dir.path().into(),
        "https://launcher.cdn.arenareturns.com".into(),
    )?;
    let stop = AtomicBool::new(false);
    let report = |p: Progress| {
        if p.phase == "downloading" {
            eprintln!("{} / {}", p.done, p.total);
        }
    };
    game.update(false, &Transfer::new(&stop, &report))?;
    assert!(game.status()?.ready);
    assert!(game.root.join(java::JAVA).is_file());
    let initial = game.local();
    fs::write(game.root.join("game/args"), "broken")?;
    game.update(true, &Transfer::new(&stop, &report))?;
    assert_eq!(initial, game.local());
    assert_ne!(fs::read(game.root.join("game/args"))?, b"broken");
    Ok(())
}

#[test]
fn concurrent_downloads_are_bounded_and_persisted() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let game = Game::new(dir.path().into(), String::new())?;
    let file = game.profile.join("settings.json");
    fs::write(&file, "{}")?;
    assert_eq!(game.settings()?.concurrent_downloads, 3);
    for (count, expected) in [(-1, 1), (0, 1), (1, 1), (6, 6), (10, 10), (300, 10)] {
        fs::write(&file, json!({"concurrentDownloads":count}).to_string())?;
        assert_eq!(game.settings()?.concurrent_downloads, expected);
        let next = Settings {
            concurrent_downloads: count,
            ..Default::default()
        };
        assert_eq!(game.save_settings(next).is_ok(), count == expected);
    }
    game.save_settings(Settings {
        concurrent_downloads: 7,
        ..Default::default()
    })?;
    assert_eq!(game.settings()?.concurrent_downloads, 7);
    Ok(())
}

#[test]
fn legacy_settings_are_read_without_modifying_the_original() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let old = dir.path().join("Arena Returns Launcher");
    fs::create_dir(&old)?;
    let legacy = old.join("settings_v2.json");
    let stored = br#"{"gameRamAllocation":4,"devModeEnabled":true,"devCdnEnvironment":"staging"}"#;
    fs::write(&legacy, stored)?;
    let game = Game::new(dir.path().into(), String::new())?;
    let mut settings = game.settings()?;
    assert_eq!(settings.game_ram_allocation, 4.min(*MAX_RAM));
    assert_eq!(settings.channel(), "production");
    settings.game_ram_allocation = *MAX_RAM;
    game.save_settings(settings)?;
    assert_eq!(game.settings()?.game_ram_allocation, *MAX_RAM);
    assert_eq!(fs::read(legacy)?, stored);
    Ok(())
}

#[test]
fn failed_commit_rolls_back_before_returning() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let game = Game::new(dir.path().into(), String::new())?;
    fs::create_dir_all(game.root.join("game"))?;
    fs::write(game.root.join("game/core.jar"), "original")?;
    fs::write(game.root.join("version.dat"), "1")?;
    let index = game.work.join("index.json");
    fs::write(&index, "previous index")?;
    let files = manifest::Files::from([("game/core.jar".into(), hash(b"no blob"))]);
    assert!(
        game.commit(
            "2",
            "production",
            &files,
            vec!["game/core.jar".into()],
            vec![]
        )
        .is_err()
    );
    assert_eq!(game.local().unwrap(), "1");
    assert_eq!(fs::read(game.root.join("game/core.jar"))?, b"original");
    assert_eq!(fs::read(index)?, b"previous index");
    assert!(!game.work.join("transaction.json").exists());
    Ok(())
}

#[test]
fn memory_limit_uses_physical_ram_and_caps_at_six() {
    let gb = 1024 * 1024 * 1024;
    assert_eq!(ram_limit(0), 1);
    assert_eq!(ram_limit(4 * gb), 3);
    assert_eq!(ram_limit(6 * gb), 5);
    assert_eq!(ram_limit(8 * gb), 6);
    assert_eq!(ram_limit(64 * gb), 6);
}

#[test]
fn developer_activation_is_session_only_and_old_heap_values_are_clamped() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let new_session = || Game::new(temp.path().into(), String::new());
    let game = new_session()?;
    let file = game.profile.join("settings.json");
    fs::write(&file, br#"{"gameRamAllocation":16,"devModeEnabled":true,"devCdnEnvironment":"staging","devGameArgs":"DEV_MODE","devForceVersion":"test"}"#)?;
    let mut settings = game.settings()?;
    assert_eq!(settings.game_ram_allocation, *MAX_RAM);
    assert_eq!(settings.channel(), "production");
    assert_eq!(settings.forced_version(), None);
    settings.dev_mode_enabled = true;
    game.save_settings(settings.clone())?;
    assert_eq!(game.settings()?.channel(), "staging");
    assert_eq!(game.settings()?.forced_version().as_deref(), Some("test"));
    let stored: Settings = serde_json::from_slice(&fs::read(&file)?)?;
    assert!(!stored.dev_mode_enabled);
    settings.dev_mode_enabled = false;
    settings.game_ram_allocation = *MAX_RAM + 1;
    assert!(game.save_settings(settings).is_err());
    assert!(game.settings()?.dev_mode_enabled);
    let restored = new_session()?.settings()?;
    assert_eq!(restored.channel(), "production");
    assert!(!restored.dev_mode_enabled);
    assert_eq!(restored.dev_game_args, "DEV_MODE");
    let cmd = java::command(&game.root, &restored)?;
    assert!(!cmd.get_args().any(|arg| arg == "-DEV_MODE"));
    Ok(())
}
