use super::{Settings, checked_metadata, manifest::destination};
use crate::diagnostics;
use anyhow::{Context, Result};
use std::{
    env, fs,
    path::Path,
    process::{Command, Stdio},
};

#[cfg(target_os = "windows")]
pub const JAVA: &str = "jre/bin/java.exe";
#[cfg(target_os = "macos")]
pub const JAVA: &str = "jre/Contents/Home/bin/java";
#[cfg(target_os = "linux")]
pub const JAVA: &str = "jre/bin/java";

pub const PLATFORM: &str = match (
    cfg!(target_os = "windows"),
    cfg!(target_os = "macos"),
    cfg!(target_arch = "aarch64"),
) {
    (true, _, false) => "windows_x64",
    (true, _, true) => "windows_arm64",
    (_, true, false) => "macos_x64",
    (_, true, true) => "macos_arm64",
    (_, _, true) => "linux_arm64",
    _ => "linux_x64",
};

pub fn permissions(root: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let java = destination(root, JAVA)?;
        for entry in fs::read_dir(java.parent().unwrap())? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                let mut perms = entry.metadata()?.permissions();
                if perms.mode() & 0o100 == 0 {
                    perms.set_mode(perms.mode() | 0o100);
                    fs::set_permissions(entry.path(), perms)?;
                }
            }
        }
    }
    #[cfg(windows)]
    let _ = root;
    Ok(())
}

pub fn command(root: &Path, settings: &Settings) -> Result<Command> {
    let mut jars = vec![];
    if checked_metadata(&root.join("lib"))?.is_some() {
        for entry in fs::read_dir(root.join("lib"))? {
            let path = entry?.path();
            if path.extension().is_some_and(|ext| ext == "jar") {
                checked_metadata(&path)?;
                jars.push(path);
            }
        }
        jars.sort();
    }
    let natives = root.join("natives");
    checked_metadata(&natives)?;
    checked_metadata(&natives.join(PLATFORM))?;
    jars.push(natives.join("*"));
    jars.push(natives.join(PLATFORM).join("*"));
    jars.push(destination(root, "game/core.jar")?);

    let executable = destination(root, JAVA)?;
    #[cfg(target_os = "linux")]
    let mut cmd = detached_command(&executable);
    #[cfg(not(target_os = "linux"))]
    let mut cmd = Command::new(executable);
    cmd.env_remove("ARENA_STRAPI_TOKEN")
        .current_dir(root.join("game"))
        .args(["-noverify", "-Xms512m"])
        .args([
            "-XX:+UnlockExperimentalVMOptions",
            "-XX:+UseG1GC",
            "-XX:G1NewSizePercent=20",
            "-XX:G1ReservePercent=20",
            "-XX:ReservedCodeCacheSize=256m",
            "--add-exports",
            "java.desktop/sun.awt=ALL-UNNAMED",
            "--enable-native-access=ALL-UNNAMED",
            "-Djava.net.preferIPv4Stack=true",
            "-Dsun.java2d.dpiaware=false",
            "-Dsun.java2d.uiScale=1.0",
            "-Djogl.disable.openglarbcontext=1",
            "--sun-misc-unsafe-memory-access=allow",
        ]);
    #[cfg(target_os = "macos")]
    cmd.args(["-XstartOnFirstThread", "-Djava.awt.headless=true"]);
    if settings.dev_mode_enabled {
        cmd.args(
            shell_words::split(&settings.dev_extra_java_args)
                .context("Arguments Java invalides")?,
        );
    }
    // Keep the launcher heap limit authoritative after extra JVM options.
    cmd.arg(format!(
        "-Xmx{}m",
        u32::from(settings.game_ram_allocation) * 1024
    ))
    .arg("-cp")
    .arg(env::join_paths(jars)?)
    .arg("com.ankamagames.dofusarena.client.DofusArenaClient");
    if settings.dev_mode_enabled {
        for arg in
            shell_words::split(&settings.dev_game_args).context("Arguments du jeu invalides")?
        {
            cmd.arg(format!("-{}", arg.trim_start_matches('-')));
        }
    }
    Ok(cmd)
}

pub(super) fn new_log(work: &Path) -> Result<fs::File> {
    let path = work.join("java.log");
    if checked_metadata(&path)?.is_some() {
        // Windows cannot replace a file still open by a previous client.
        // Move it aside first so each JVM keeps its own output handle.
        let previous = tempfile::NamedTempFile::new_in(work)?.into_temp_path();
        fs::rename(&path, &previous)?;
    }
    Ok(fs::File::create_new(path)?)
}

pub fn launch(root: &Path, work: &Path, settings: &Settings) -> Result<()> {
    diagnostics::info(format!(
        "java.start runtime={JAVA} ram_gb={} dev={}",
        settings.game_ram_allocation, settings.dev_mode_enabled
    ));
    permissions(root)?;
    let log = new_log(work)?;
    let mut cmd = command(root, settings)?;
    // Keep the published config pristine, even when using the developer proxies.
    if settings.dev_mode_enabled
        && !settings
            .dev_game_args
            .to_ascii_uppercase()
            .contains("CONFIGURATION_FILE=")
    {
        let mut config = fs::read(destination(root, "game/config.properties")?)?;
        if !config.windows(9).any(|s| s == b"localhost") {
            config.extend_from_slice(b"\nproxyGroup_2=Localhost\nproxyAddresses_2=localhost:5555\nproxyGroup_3=Staging\nproxyAddresses_3=minuit-staging.arenareturns.com:6666\n");
            let path = work.join("config.dev.properties");
            // Replace the directory entry without following a pre-existing link.
            let mut tmp = tempfile::NamedTempFile::new_in(work)?;
            std::io::Write::write_all(&mut tmp, &config)?;
            tmp.persist(&path)?;
            cmd.arg(format!("-CONFIGURATION_FILE={}", path.display()));
        }
    }
    #[cfg(target_os = "linux")]
    if env::var_os("APPIMAGE").is_some() {
        crate::use_host_environment(&mut cmd)?;
    }
    spawn(cmd, log)
}

const STARTUP: std::time::Duration = std::time::Duration::from_millis(650);

#[cfg(target_os = "linux")]
fn detached_command(executable: &Path) -> Command {
    use std::os::unix::process::CommandExt;

    // Plasma also attributes a stream to its immediate parent. Orphan the
    // supervisor before returning, and start Java in its own session. The
    // fixed script receives argv verbatim; no Java option is shell source.
    const SUPERVISE: &str = r#"
        (
            "$@" >&2 &
            pid=$!
            echo "$pid"
            wait "$pid"
            echo "$?"
        ) &
    "#;
    let mut launch = Command::new("/bin/sh");
    launch
        .env("XDG_SESSION_TYPE", "x11")
        .process_group(0)
        .args(["-c", SUPERVISE, "arena-returns"]);
    // Without util-linux the orphan still has a separate process group.
    if let Some(setsid) = ["/usr/bin/setsid", "/bin/setsid"]
        .into_iter()
        .find(|path| Path::new(path).is_file())
    {
        launch.arg(setsid);
    }
    launch.arg(executable);
    launch
}

#[cfg(target_os = "linux")]
fn spawn(mut cmd: Command, log: fs::File) -> Result<()> {
    use std::io::{BufRead, BufReader};
    use std::sync::mpsc;

    // Only the supervisor writes to this pipe. Both JVM streams go directly
    // to java.log so closing the launcher cannot break the game's output.
    let mut starter = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(log)
        .spawn()
        .context("Démarrage de Java impossible")?;
    let mut lines = BufReader::new(starter.stdout.take().unwrap()).lines();
    let status = starter.wait()?;
    anyhow::ensure!(status.success(), "Démarrage de Java impossible ({status})");
    let pid = lines
        .next()
        .context("Démarrage de Java impossible")??
        .parse::<u32>()?;

    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || match lines.next() {
        Some(Ok(code)) => {
            diagnostics::info(format!("java.exit pid={pid} code={code}"));
            let _ = tx.send(code);
        }
        _ => diagnostics::error("java.wait", "Code de sortie indisponible"),
    });
    match rx.recv_timeout(STARTUP) {
        Ok(code) => anyhow::bail!(
            "Le jeu s’est arrêté au lancement (code {code}). Consulte Paramètres → Sortie Java."
        ),
        Err(mpsc::RecvTimeoutError::Disconnected) => anyhow::bail!(
            "Impossible de confirmer le démarrage du jeu. Consulte Paramètres → Sortie Java."
        ),
        Err(mpsc::RecvTimeoutError::Timeout) => {}
    }
    diagnostics::info(format!("java.started pid={pid}"));
    Ok(())
}

#[cfg(not(target_os = "linux"))]
fn spawn(mut cmd: Command, log: fs::File) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        .spawn()
        .context("Démarrage de Java impossible")?;
    std::thread::sleep(STARTUP);
    if let Some(status) = child.try_wait()? {
        anyhow::bail!(
            "Le jeu s’est arrêté au lancement ({status}). Consulte Paramètres → Sortie Java."
        );
    }
    diagnostics::info(format!("java.started pid={}", child.id()));
    std::thread::spawn(move || match child.wait() {
        Ok(status) => diagnostics::info(format!("java.exit pid={} {status}", child.id())),
        Err(e) => diagnostics::error("java.wait", e),
    });
    Ok(())
}
