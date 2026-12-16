<script lang="ts">
  import { onMount } from "svelte";
  import {
    Swords,
    Twitch,
    Settings,
    CodeXml,
    Minus,
    X,
    ExternalLink,
    Play,
    Download,
    RotateCw,
    LoaderCircle,
    Pause,
    ArrowUpRight,
    CircleAlert,
    Check,
    Maximize,
    Wrench
  } from "./lib/icons";
  import {
    desktop,
    launcher,
    windowControls,
    primary,
    bytes,
    type Status,
    type SplashState,
    type Progress,
    type Link,
    type Settings as Preferences
  } from "./lib/launcher";
  import Confirm from "./lib/Confirm.svelte";
  import SettingsPanel from "./lib/Settings.svelte";
  import WindowEdges from "./lib/WindowEdges.svelte";
  import News from "./lib/News.svelte";
  import Streams from "./lib/Streams.svelte";
  import Splash from "./lib/Splash.svelte";
  import BetaBanner from "./lib/BetaBanner.svelte";
  import { everyTenMinutes } from "./lib/refresh";
  import { playerMessage } from "./lib/errors";
  import { version as packageVersion } from "../package.json";

  const beta = import.meta.env.MODE === "beta";
  const MIN_LAUNCH_MS = 4_000;

  type Job = "loading" | "saving" | "launching" | "transfer" | "updating" | "stopping";
  let job = $state<Job | null>(null);
  let status = $state.raw<Status | null>(null);
  let progress = $state.raw<Progress | null>(null);
  let suspended = $state<"repair" | "update" | null>(null);
  let view = $state<"game" | "twitch">("game");
  let liveCount = $state(0);
  let panel = $state<"general" | "developer" | "activate" | null>(null);
  let developerUnlocked = $state(false);
  let shortcutIndex = 0;
  let splash = $state.raw<SplashState | null>(desktop ? { phase: "checking" } : null);
  let notice = $state<{ text: string; error: boolean } | null>(null);

  const version = $derived(status?.launcherVersion ?? packageVersion);
  const transferring = $derived(job === "transfer" || job === "stopping");
  const canPause = $derived(job === "transfer" && !!progress && progress.phase !== "installing");
  const label = $derived.by(() => {
    if (canPause) return "Pause";
    if (job === "transfer") return progress ? "Installation" : "Préparation";
    if (job === "stopping") return "Arrêt…";
    if (job === "launching") return "Lancement";
    if (job === "updating") return "Mise à jour";
    if (job) return "Vérification";
    return suspended ? "Reprendre" : primary(status);
  });
  const detail = $derived.by(() => {
    if (job === "updating") return "Mise à jour du launcher…";
    if (job === "launching")
      return status?.canLaunchLocal ? "Contrôle des fichiers…" : "Ouverture du jeu…";
    if (job === "stopping") return "Interruption du transfert…";
    if (transferring) {
      if (!progress) return "Préparation des fichiers…";
      if (progress.phase === "installing") return "Installation des fichiers vérifiés…";
      if (progress.phase === "checking") return "Vérification des fichiers";
      if (!progress.bytes) return "Téléchargement…";
      const received = bytes(progress.bytes) + " reçus";
      return progress.speed === null ? received : received + " · " + bytes(progress.speed) + "/s";
    }
    if (job) return "Vérification de la version…";
    if (suspended) return "Téléchargement en pause";
    if (status?.canLaunchLocal) return "Version non vérifiée";
    if (!status || status.error) return "Vérification indisponible";
    if (status.ready) return "Jeu à jour";
    if (!status.local) return "Jeu non installé";
    return status.local === status.remote ? "Installation à vérifier" : "Mise à jour disponible";
  });

  function message(text: string, error = false) {
    notice = { text, error };
  }
  async function open(target: Link) {
    try {
      await launcher.open(target);
    } catch (e) {
      message(playerMessage(e, "Impossible d’ouvrir ce lien dans ton navigateur."), true);
    }
  }
  async function updateLauncher(startup: boolean) {
    if (job || suspended) return;
    job = "updating";
    splash = { phase: "checking" };
    notice = null;
    let failed = false;
    try {
      await launcher.updateLauncher((p) => (splash = p));
    } catch {
      failed = true;
    } finally {
      job = null;
    }
    if (startup) {
      splash = { phase: "game" };
      await run("loading");
    }
    splash = null;
    if (failed && !notice && !status?.error)
      message("Mise à jour du launcher indisponible. Nouvel essai au prochain démarrage.", true);
    if (!failed && !startup) message("Le launcher est à jour.");
  }

  async function run(action: "loading" | "launching" | "transfer", task?: () => Promise<void>) {
    if (job) return;
    job = action;
    notice = null;
    suspended = null;
    let refreshStatus = action !== "launching";
    try {
      if (task) await task();
    } catch (e) {
      const fallback =
        action === "launching"
          ? "Impossible de lancer le jeu. Vérifie les fichiers depuis les paramètres."
          : "Impossible de mettre le jeu à jour. Réessaie dans un instant.";
      notice = { text: playerMessage(e, fallback), error: true };
      refreshStatus = true;
    }
    try {
      if (refreshStatus && !suspended) {
        job = "loading";
        status = await launcher.status();
      }
    } catch (e) {
      status = null;
      if (!notice?.error)
        message(playerMessage(e, "Impossible de vérifier l’installation du jeu. Réessaie."), true);
    } finally {
      progress = null;
      job = null;
    }
  }

  function transfer(repair: boolean) {
    panel = null;
    return run("transfer", async () => {
      const completed = await launcher.update(repair, (p) => {
        progress = p;
      });
      if (!completed) suspended = repair ? "repair" : "update";
      else if (repair) message("Vérification terminée. Les fichiers du jeu sont intacts.");
    });
  }

  async function act() {
    if (canPause) {
      job = "stopping";
      try {
        await launcher.pause();
      } catch {
        if (job === "stopping") job = "transfer";
        message("Impossible de mettre le téléchargement en pause.", true);
      }
      return;
    }
    if (job) return;
    if (!desktop) return message("Ouvre l’application de bureau pour installer le jeu.");
    if (suspended) return transfer(suspended === "repair");
    if (!status || (status.error && !status.canLaunchLocal)) return run("loading");
    if (status.ready || status.canLaunchLocal) {
      const allowLocal = status.canLaunchLocal;
      return run("launching", async () => {
        const [current] = await Promise.all([
          launcher.launch(allowLocal),
          new Promise<void>((resolve) => setTimeout(resolve, MIN_LAUNCH_MS))
        ]);
        status = current;
      });
    }
    return transfer(false);
  }

  async function save(draft: Preferences) {
    job = "saving";
    try {
      await launcher.save(draft);
    } finally {
      job = null;
    }
    if (panel === "developer") developerUnlocked = draft.devModeEnabled;
    panel = null;
    if (suspended && status && sameGameTarget(status.settings, draft)) {
      status = { ...status, settings: draft };
      return;
    }
    status = null;
    await run("loading");
  }

  function sameGameTarget(previous: Preferences, next: Preferences) {
    return (
      previous.devModeEnabled === next.devModeEnabled &&
      previous.devCdnEnvironment === next.devCdnEnvironment &&
      previous.devForceVersion === next.devForceVersion
    );
  }

  function shortcut(event: KeyboardEvent) {
    const code = "devmode";
    if (event.repeat || event.key === "Shift") return;
    if (
      panel ||
      job ||
      !status ||
      event.isComposing ||
      event.altKey ||
      event.ctrlKey ||
      event.metaKey ||
      (event.target instanceof Element &&
        event.target.closest("input, textarea, select, [contenteditable]"))
    ) {
      shortcutIndex = 0;
      return;
    }
    const key = event.key.toLowerCase();
    shortcutIndex = key === code[shortcutIndex] ? shortcutIndex + 1 : key === code[0] ? 1 : 0;
    if (shortcutIndex === code.length) {
      shortcutIndex = 0;
      if (!developerUnlocked && !status.settings.devModeEnabled) panel = "activate";
    }
  }

  // One timer for both tabs. Starting a foreground operation invalidates even
  // a pending response that arrives after that operation has finished.
  $effect(() => {
    if (!desktop || job || suspended || splash || panel || !status) return;
    const known = status.channelVersion;
    let active = true;
    let pending = false;
    const stop = everyTenMinutes(async () => {
      if (pending) return;
      pending = true;
      try {
        const changed = await launcher.pollVersion(known);
        if (active && changed) status = changed;
      } catch {
        // Keep the last known state. Rust logs the error and rechecks on Play.
      } finally {
        pending = false;
      }
    });
    return () => {
      active = false;
      stop();
    };
  });

  onMount(() => {
    if (desktop) void updateLauncher(true);
    else void run("loading");
  });
</script>

<svelte:window
  onkeydown={shortcut}
  onblur={() => (shortcutIndex = 0)}
  oncontextmenu={(event) => event.preventDefault()}
/>

{#if beta}
  <BetaBanner />
{/if}

{#if splash}
  <Splash state={splash} {version} />
{/if}

<div class="launcher" inert={!!splash}>
  {#if windowControls && import.meta.env.TAURI_ENV_PLATFORM !== "darwin"}
    <!-- AppKit handles native border resizing. Tauri drag-resize is unsupported on macOS. -->
    <WindowEdges
      controls={windowControls}
      onerror={() => message("Impossible de redimensionner la fenêtre.", true)}
    />
  {/if}
  <div class="art" hidden={view !== "game"}></div>
  <nav data-tauri-drag-region aria-label="Navigation principale">
    <img class="crest" src="/crest.png" alt="" draggable="false" data-tauri-drag-region />
    <div class="tabs">
      <button aria-pressed={view === "game"} onclick={() => (view = "game")}><Swords /> Jeu</button>
      <button
        aria-pressed={view === "twitch"}
        onclick={() => (view = "twitch")}
        aria-label={liveCount
          ? `Twitch, ${liveCount} ${liveCount === 1 ? "direct" : "directs"}`
          : "Twitch"}
      >
        <Twitch /> Twitch
        {#if liveCount > 0}
          <span class="live-count" aria-hidden="true">{liveCount}</span>
        {/if}
      </button>
    </div>
    <div class="drag" data-tauri-drag-region></div>
    {#if developerUnlocked || status?.settings.devModeEnabled}
      <button
        class="icon dev-tools"
        aria-label="Paramètres développeur"
        disabled={!!job || !status}
        onclick={() => (panel = "developer")}
      >
        <CodeXml size={22} />
      </button>
    {/if}
    <button
      class="icon gear"
      aria-label="Paramètres"
      disabled={!!job}
      onclick={() => (panel = "general")}
    >
      <Settings />
    </button>
    <div class="controls">
      <button class="icon" aria-label="Réduire" onclick={() => windowControls?.minimize()}>
        <Minus />
      </button>
      <button
        class="icon"
        aria-label="Agrandir ou restaurer"
        onclick={() => windowControls?.toggleMaximize()}
      >
        <Maximize size={15} />
      </button>
      <button class="icon quit" aria-label="Fermer" onclick={() => windowControls?.close()}>
        <X />
      </button>
    </div>
  </nav>

  <main class:watching={view === "twitch"}>
    <div hidden={view !== "game"}>
      <section class="intro" aria-label="Arena Returns">
        <img src="/logo.webp" alt="Arena Returns" draggable="false" />
        <div class="divider" aria-hidden="true">
          <svg width="66" height="18" viewBox="0 0 66 18" fill="currentColor">
            <path d="M0 9 14 6 22 9 14 12ZM44 9 52 6 66 9 52 12Z" />
            <path fill-rule="evenodd" d="M33 0 42 9 33 18 24 9ZM33 3 27 9 33 15 39 9Z" />
            <path d="M33 6 36 9 33 12 30 9Z" />
          </svg>
        </div>
        <p>Compose ton équipe et défie les autres tacticiens de l’Hormonde.</p>
        <section class="community">
          <button class="discord" aria-label="Discord" onclick={() => open("discord")}>
            <svg viewBox="0 0 24 20" fill="currentColor" width="21" aria-hidden="true">
              <path
                d="M20 2C18 1 16.8.6 15.1.3l-.7 1.5a17 17 0 0 0-5 0L8.7.3C7 .6 5.3 1.2 4 2 .8 6.7.1 11.5.4 15.3A20 20 0 0 0 6.5 18.5L8 16.3l-2.2-1 .6-.5a14.5 14.5 0 0 0 11.2 0l.6.5-2.2 1 1.5 2.2c2.3-.7 4.3-1.8 6.1-3.2.3-4-.7-9-3.6-13.3ZM8.1 12.8c-2.7 0-2.7-5 0-5s2.7 5 0 5Zm7.8 0c-2.7 0-2.7-5 0-5s2.7 5 0 5Z"
              />
            </svg>
            <span>Discord</span>
          </button>
          <button aria-label="Site officiel" onclick={() => open("site")}>
            Site officiel <ExternalLink size={16} />
          </button>
        </section>
      </section>
      <News {open} />
    </div>
    <Streams active={view === "twitch"} {open} onCount={(count) => (liveCount = count)} />
    <section class="alerts" aria-live="polite">
      {#if notice || (status?.error && !job)}
        <div class="notice" class:error={notice?.error ?? true}>
          {#if notice && !notice.error}<Check size={18} />{:else}<CircleAlert size={18} />{/if}
          <span>
            {notice?.text ??
              (status?.canLaunchLocal
                ? "Mise à jour indisponible. Le serveur peut refuser la version installée."
                : playerMessage(status?.error, "Impossible de vérifier la version du jeu. Réessaie."))}
          </span>
          {#if notice}<button class="icon" aria-label="Masquer" onclick={() => (notice = null)}>
              <X size={15} />
            </button>{/if}
        </div>
      {/if}
    </section>
  </main>

  <footer class="dock">
    <section class="info">
      <div class="detail" role="status">
        <i class:ok={!job && status?.ready} class:offline={!!status?.error}></i>
        {detail}
      </div>
      {#if transferring && progress && progress.total > 0}
        <div class="line">
          <progress aria-label="Fichiers terminés" max={progress.total} value={progress.done}></progress>
          {progress.done} / {progress.total}
        </div>
      {/if}
      <div class="version">
        {#if status?.settings.devModeEnabled && status.settings.devCdnEnvironment === "staging"}
          <b>staging</b>
        {/if}
        {status?.channelVersion ?? (status?.local ? `${status.local} (installée)` : "—")}
        <span>·</span>
        {beta ? "Launcher Beta" : "Launcher"}
        {version}
      </div>
    </section>
    <section class="actions">
      <div class="ornament">
        <button
          aria-label={label}
          class="launch"
          class:local={!job && status?.canLaunchLocal}
          onclick={act}
          disabled={!!job && !canPause}
        >
          <span>
            {#if canPause}<Pause fill="currentColor" />
            {:else if job}<LoaderCircle class="spin" />
            {:else if label === "Jouer" || label === "Reprendre" || status?.canLaunchLocal}<Play
                fill="currentColor"
              />
            {:else if label === "Vérifier"}<Wrench />
            {:else if label === "Réessayer"}<RotateCw />
            {:else}<Download />{/if}
            {label}
          </span>
        </button>
      </div>
      {#if suspended}
        <button class="under" onclick={() => run("loading")}>Quitter la pause</button>
      {:else if status?.canLaunchLocal}
        <button class="under" disabled={!!job} onclick={() => run("loading")}>
          <RotateCw size={14} /> Réessayer la vérification
        </button>
      {:else}
        <button class="under" onclick={() => open("account")}>
          Créer un compte <ArrowUpRight size={14} />
        </button>
      {/if}
    </section>
  </footer>
</div>

{#if panel === "activate"}
  <Confirm
    activation
    accept={() => {
      developerUnlocked = true;
      panel = null;
    }}
    decline={() => (panel = null)}
    dismiss={() => (panel = null)}
  />
{:else if panel}
  <SettingsPanel
    developer={panel === "developer"}
    {status}
    {version}
    paused={!!suspended}
    {save}
    close={() => (panel = null)}
    repair={() => transfer(true)}
    check={() => {
      panel = null;
      void updateLauncher(false);
    }}
  />
{/if}
