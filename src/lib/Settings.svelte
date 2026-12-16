<script lang="ts">
  import {
    ArrowUpRight,
    Check,
    CodeXml,
    Download,
    FileText,
    FolderOpen,
    HardDrive,
    MemoryStick,
    Power,
    RefreshCw,
    ScrollText,
    Settings2,
    Terminal,
    Wrench,
    X
  } from "./icons";
  import { onMount, untrack } from "svelte";
  import { desktop, launcher, type Settings, type Status, type Link } from "./launcher";
  import { playerMessage } from "./errors";
  import Confirm from "./Confirm.svelte";
  import DeveloperSettings from "./DeveloperSettings.svelte";

  let {
    developer,
    status,
    close,
    save,
    repair,
    paused,
    version,
    check
  }: {
    developer: boolean;
    status: Status | null;
    close: () => void;
    save: (settings: Settings) => Promise<void>;
    repair: () => void;
    paused: boolean;
    version: string;
    check: () => void;
  } = $props();

  let draft = $state(untrack(() => (status ? { ...status.settings } : null)));
  let error = $state("");
  let saving = $state(false);
  type Action = "close" | "check" | "repair" | "disable";
  let pending = $state<Action | null>(null);
  const changed = $derived(draft && status && JSON.stringify(draft) !== JSON.stringify(status.settings));
  let dialog: HTMLDialogElement;
  onMount(() => dialog.showModal());

  const unavailable = {
    folder: "Impossible d’ouvrir le dossier du jeu.",
    launcherLogs: "Impossible d’ouvrir les journaux du launcher.",
    clientLogs: "Journaux du client indisponibles. As-tu déjà lancé le jeu ?",
    javaLog: "Journal Java indisponible. As-tu déjà lancé le jeu ?"
  } satisfies Partial<Record<Link, string>>;

  async function open(target: keyof typeof unavailable) {
    error = "";
    try {
      await launcher.open(target);
    } catch (e) {
      error = playerMessage(e, unavailable[target]);
    }
  }

  function requestClose(action: Action = "close") {
    if (saving || pending) return;
    if (changed) pending = action;
    else void finish(action, false);
  }

  async function finish(action: Action, persist: boolean) {
    pending = null;
    if (persist || action === "disable") {
      if (!(await submit(action === "disable", persist))) return;
    }
    if (action === "check") check();
    else if (action === "repair") repair();
    else if (!persist && action === "close") close();
  }

  async function submit(disable = false, persist = true) {
    if (!draft || !status || saving) return;
    saving = true;
    error = "";
    try {
      const next = persist ? $state.snapshot(draft) : { ...status.settings };
      if (developer) next.devModeEnabled = !disable;
      await save(next);
      return true;
    } catch (e) {
      error = playerMessage(e, "Impossible d’enregistrer les paramètres. Vérifie les valeurs saisies.");
    } finally {
      saving = false;
    }
  }
</script>

<dialog
  bind:this={dialog}
  class:developer
  oncancel={(event) => {
    event.preventDefault();
    requestClose();
  }}
  aria-labelledby="settings-title"
>
  <header>
    <h2 id="settings-title">
      <span class="emblem">
        {#if developer}<CodeXml />{:else}<Settings2 />{/if}
      </span>
      {developer ? "Mode développeur" : "Paramètres"}
    </h2>
    <button
      class="icon"
      aria-label="Fermer les paramètres"
      disabled={saving}
      onclick={() => requestClose()}
    >
      <X size={21} />
    </button>
  </header>

  <div class="content" inert={saving}>
    {#if developer && draft}
      <DeveloperSettings bind:draft />
    {:else}
      <div class="general" class:diagnostics-only={!status}>
        {#if status && draft}
          <section>
            <h3>
              <MemoryStick /> <label for="ram">Mémoire du jeu</label>
              <output for="ram">{draft.gameRamAllocation} Go</output>
            </h3>
            <p>Modifier cette valeur n'est pas recommandée</p>
            <input
              id="ram"
              type="range"
              min="1"
              max={status.maxRam}
              disabled={status.maxRam === 1}
              step="1"
              style:--fill={((draft.gameRamAllocation - 1) / Math.max(1, status.maxRam - 1)) * 100 + "%"}
              aria-valuetext={draft.gameRamAllocation + " Go"}
              bind:value={draft.gameRamAllocation}
            />
            <div class="scale"><span>1 Go</span><span>{status.maxRam} Go</span></div>
            <hr />
            <h3><HardDrive />Installation</h3>
            <p class="path">{status.folder}</p>
            <div class="tools">
              <button disabled={!desktop || !status.local} onclick={() => open("folder")}>
                <FolderOpen /> Dossier du jeu
              </button>
              <button
                disabled={!desktop || !status.local || !!status.error}
                onclick={() => requestClose("repair")}
              >
                <Wrench /> Réparer
              </button>
            </div>
          </section>
        {/if}
        <section>
          {#if draft}
            <h3>
              <Download /> Téléchargement
              <output for="downloads">{draft.concurrentDownloads}</output>
            </h3>
            <p><label for="downloads">Téléchargements concurrents</label></p>
            <input
              id="downloads"
              type="range"
              min="1"
              max="10"
              step="1"
              style:--fill={((draft.concurrentDownloads - 1) / 9) * 100 + "%"}
              bind:value={draft.concurrentDownloads}
            />
            <div class="scale"><span>1</span><span>10</span></div>
            <hr />
          {/if}
          <h3><ScrollText />Diagnostics</h3>
          <p>Journaux utiles en cas de problème.</p>
          <div class="diagnostics">
            <button disabled={!desktop} onclick={() => open("launcherLogs")}>
              <FileText /> Logs launcher <ArrowUpRight />
            </button>
            <button disabled={!desktop} onclick={() => open("clientLogs")}>
              <FileText /> Logs client <ArrowUpRight />
            </button>
            <button disabled={!desktop} onclick={() => open("javaLog")}>
              <Terminal /> Sortie Java <ArrowUpRight />
            </button>
          </div>
        </section>
      </div>
    {/if}
  </div>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
  <footer>
    {#if developer}
      {#if status?.settings.devModeEnabled}
        <button class="link" disabled={saving} onclick={() => requestClose("disable")}>
          <Power size={16} /> Désactiver le mode développeur
        </button>
      {:else}
        <small>Enregistre pour activer ces réglages.</small>
      {/if}
    {:else}
      <div class="build">
        <strong>Launcher {version}</strong>
        {#if status?.updaterEnabled}
          <button class="link" disabled={saving || paused} onclick={() => requestClose("check")}>
            <RefreshCw size={13} /> Vérifier et installer les mises à jour
          </button>
        {:else if status}
          <small>Version locale · Mises à jour désactivées</small>
        {/if}
      </div>
    {/if}
    <button class="cancel" disabled={saving} onclick={() => requestClose()}>Fermer</button>
    {#if draft}
      <button class="gold" disabled={!desktop || saving} onclick={() => submit()}>
        <Check size={17} strokeWidth={3} />{saving ? "Enregistrement…" : "Enregistrer"}
      </button>
    {/if}
  </footer>
</dialog>

{#if pending}
  <Confirm
    accept={() => pending && finish(pending, true)}
    decline={() => pending && finish(pending, false)}
    dismiss={() => (pending = null)}
  />
{/if}

<style>
  dialog {
    --edge: clamp(22px, 2.6vw, 34px);
    --muted: #c8b3a5;
    width: min(760px, 93vw);
    padding: 0;
    overflow: hidden;
    background: linear-gradient(115deg, #30201f, #201719 72%);
    color: var(--cream);
    border: 1px solid #ac7745;
    border-radius: 15px;
    box-shadow:
      0 20px 85px #090405db,
      inset 0 0 0 3px #160e103d;
  }
  dialog.developer {
    width: min(920px, 94vw);
    height: min(630px, 92vh);
  }
  dialog[open] {
    display: flex;
    flex-direction: column;
    max-height: 92vh;
  }
  dialog::backdrop {
    background: #10080ada;
    backdrop-filter: blur(5px);
  }
  header,
  footer,
  h2,
  .tools,
  .scale {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  header,
  footer {
    padding: 0 var(--edge);
    flex: none;
  }
  header {
    position: relative;
    min-height: clamp(70px, 11vh, 90px);
    background:
      linear-gradient(95deg, #251717 22%, #311913e8 44%, #351b1366 76%, #1b1014c4 100%),
      url("/background.jpg") center 53% / cover;
  }
  header::after {
    content: "";
    position: absolute;
    inset: auto 0 0;
    height: 1px;
    background: linear-gradient(90deg, #a56e35, #ffe098 10%, #a96426 32%, #8c563447);
  }
  header .icon {
    margin-right: -10px;
    color: #fff1d2;
  }
  h2 {
    margin: 0;
    gap: 18px;
    font:
      700 25px Arena,
      serif;
    text-shadow: 0 2px 6px #100707;
  }
  .emblem {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    margin-inline: 5px;
    transform: rotate(45deg);
    color: #ffcf74;
    background: linear-gradient(135deg, #604022, #2a1711);
    border-radius: 7px;
    border: 1px solid #d59a4a;
    box-shadow:
      inset 0 0 0 3px #24100a7a,
      0 0 16px #f29b163b;
  }
  .emblem :global(svg) {
    transform: rotate(-45deg);
    width: 21px;
  }
  .content {
    overflow: auto;
    padding: var(--edge);
    scrollbar-color: #966638 transparent;
    scrollbar-width: thin;
  }
  .developer .content {
    flex: 1;
    display: grid;
    min-height: 0;
  }
  .general {
    display: grid;
    grid-template-columns: minmax(0, 1.18fr) minmax(0, 1fr);
    gap: var(--edge);
  }
  .diagnostics-only {
    grid-template-columns: 1fr;
  }
  section + section {
    border-left: 1px solid var(--line);
    padding-left: var(--edge);
  }
  dialog :global(h3) {
    display: flex;
    align-items: center;
    gap: 10px;
    font-weight: 850;
    font-size: 18px;
    margin: 0;
  }
  dialog :global(h3 svg) {
    width: 20px;
    color: #f9bf66;
  }
  dialog :global(p) {
    color: var(--muted);
    font-size: 14px;
    margin: 6px 0 0;
    line-height: 1.45;
  }
  output {
    margin-left: auto;
    font-weight: 900;
    color: var(--gold);
    font-size: 16px;
  }
  input[type="range"] {
    display: block;
    appearance: none;
    width: 100%;
    margin: 13px 0 3px;
    height: 20px;
    background: linear-gradient(to right, #dc872d, #ffce71 var(--fill), #594341 var(--fill)) center /
      100% 5px no-repeat;
    cursor: pointer;
  }
  input[type="range"]::-webkit-slider-thumb {
    appearance: none;
    width: 16px;
    height: 16px;
    background: #ffbf56;
    border-radius: 4px;
    border: 2px solid #ffe6aa;
    box-shadow: 0 0 10px #ff9a336f;
    transform: rotate(45deg);
  }
  .scale,
  small {
    color: var(--muted);
    font-size: 12px;
  }
  hr {
    border: 0;
    border-top: 1px solid var(--line);
    margin: clamp(15px, 3vh, 24px) 0;
  }
  .path {
    word-break: break-word;
    overflow-wrap: anywhere;
    user-select: text;
  }
  .tools,
  .diagnostics {
    gap: 10px;
    margin-top: 16px;
  }
  .tools button,
  .diagnostics button {
    background: linear-gradient(#ffe1ae0c, #ffe1ae05);
    border: 1px solid #dda26054;
    border-radius: 8px;
    padding: 0 14px;
    min-height: 41px;
    font-size: 14px;
    flex: 1;
  }
  .tools button:first-child {
    flex: 1.35;
  }
  .tools button:hover:enabled,
  .diagnostics button:hover:enabled {
    background: #ffbf5012;
    border-color: #edac59aa;
  }
  .diagnostics {
    display: grid;
  }
  .diagnostics button {
    justify-content: start;
    min-height: 41px;
  }
  @media (max-height: 630px) {
    .general hr {
      margin: 12px 0;
    }
    .tools,
    .diagnostics {
      margin-top: 10px;
      gap: 6px;
    }
    .diagnostics button {
      min-height: 35px;
    }
  }
  .tools :global(svg),
  .diagnostics :global(svg) {
    color: var(--gold);
    width: 17px;
  }
  .diagnostics :global(svg:last-child) {
    margin-left: auto;
    color: #c9ab91;
  }
  dialog .error {
    margin: 0;
    padding: 10px var(--edge);
    background: #b533262b;
    color: #ffcfbe;
    max-height: 72px;
    overflow: auto;
    overflow-wrap: anywhere;
    user-select: text;
  }
  footer {
    min-height: clamp(68px, 10.5vh, 80px);
    background: #130c0e78;
    border-top: 1px solid var(--line);
    gap: 20px;
  }
  .build {
    display: grid;
    justify-items: start;
    gap: 2px;
    font-size: 14px;
  }
  .link {
    color: #e2bc8e;
    gap: 6px;
    font-size: 13px;
  }
  .cancel {
    font-size: 14px;
    color: #e1cfc3;
    margin-left: auto;
    padding: 10px 4px;
  }
  .gold {
    padding: 12px 24px;
    border: 1px solid #ffdd90;
    background: linear-gradient(#ffce6e, #f8a535);
    box-shadow:
      inset 0 -2px 0 #b3631b,
      0 2px 12px #10050688;
    font-size: 15px;
  }
</style>
