import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { flushSync, mount, tick, unmount } from "svelte";
import {
  launcher,
  type Status,
  type Progress,
  type LauncherProgress,
  type Stream
} from "./lib/launcher";
import App from "./App.svelte";

vi.mock("./lib/launcher", async (importOriginal) => {
  const original = await importOriginal<typeof import("./lib/launcher")>();
  return {
    ...original,
    desktop: true,
    launcher: {
      status: vi.fn(),
      pollVersion: vi.fn(),
      launch: vi.fn(),
      gameArguments: vi.fn(),
      update: vi.fn(),
      pause: vi.fn(),
      updateLauncher: vi.fn(),
      save: vi.fn(),
      open: vi.fn(),
      articles: vi.fn(),
      streams: vi.fn()
    }
  };
});

const fresh: Status = {
  local: null,
  remote: "2.82",
  channelVersion: "2.82",
  error: null,
  ready: false,
  canLaunchLocal: false,
  platform: "linux_x64",
  folder: "/tmp/test",
  updaterEnabled: true,
  maxRam: 6,
  settings: {
    gameRamAllocation: 2,
    concurrentDownloads: 3,
    devModeEnabled: false,
    devExtraJavaArgs: "",
    devGameArgs: "",
    devForceVersion: "",
    devCdnEnvironment: "production"
  }
};
const installed = { ...fresh, local: fresh.remote, ready: true };
const button = () => document.querySelector<HTMLButtonElement>(".launch")!;
let app: ReturnType<typeof mount>;

// jsdom does not implement the modal dialog API.
HTMLDialogElement.prototype.showModal ??= function () {
  this.open = true;
};

beforeEach(() => {
  vi.resetAllMocks();
  localStorage.clear();
  vi.mocked(launcher.articles).mockResolvedValue([]);
  vi.mocked(launcher.streams).mockResolvedValue([]);
  vi.mocked(launcher.status).mockResolvedValue(fresh);
  vi.mocked(launcher.pollVersion).mockResolvedValue(null);
  vi.mocked(launcher.gameArguments).mockResolvedValue(null);
  vi.mocked(launcher.updateLauncher).mockResolvedValue(undefined);
});

async function start() {
  app = mount(App, { target: document.body });
  flushSync();
  await vi.waitFor(() => expect(button().disabled).toBe(false));
}
afterEach(async () => {
  await unmount(app);
  vi.unstubAllEnvs();
  vi.useRealTimers();
});

async function switchTo(tab: "Jeu" | "Twitch") {
  const button = [...document.querySelectorAll<HTMLButtonElement>(".tabs button")].find((element) =>
    element.textContent.trim().startsWith(tab)
  )!;
  button.click();
  await tick();
  expect(button.getAttribute("aria-pressed")).toBe("true");
  expect(document.querySelector<HTMLElement>(".streams")?.hidden).toBe(tab !== "Twitch");
}

it("affiche la bannière bêta sur les deux vues même si le statut du jeu est indisponible", async () => {
  vi.stubEnv("MODE", "beta");
  vi.mocked(launcher.status).mockRejectedValueOnce(new Error("Indisponible"));
  await start();
  expect(document.querySelector(".beta-banner")?.textContent).toContain("BETA");
  await switchTo("Twitch");
  expect(document.querySelector(".beta-banner")?.textContent).toContain("BETA");
});

it("masque la bannière bêta en production", async () => {
  vi.stubEnv("MODE", "production");
  await start();
  expect(document.querySelector(".beta-banner")).toBeNull();
});

it("bloque le menu du navigateur dans les deux vues et les paramètres", async () => {
  await start();
  function rightClick(selector: string) {
    const event = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, button: 2 });
    document.querySelector(selector)!.dispatchEvent(event);
    expect(event.defaultPrevented).toBe(true);
  }
  rightClick(".intro img");
  rightClick(".launch");
  await switchTo("Twitch");
  rightClick(".streams");
  document.querySelector<HTMLButtonElement>(".gear")!.click();
  await tick();
  rightClick("dialog input");
  expect(launcher.update).not.toHaveBeenCalled();
});

it("conserve la version locale en cas de panne réseau", async () => {
  vi.mocked(launcher.status).mockResolvedValue({
    ...installed,
    remote: null,
    channelVersion: null,
    error: "timeout",
    ready: false
  });
  await start();
  expect(button().textContent).toContain("Réessayer");
  expect(document.querySelector(".version")?.textContent).toContain("2.82 (installée)");
  button().click();
  expect(launcher.update).not.toHaveBeenCalled();
});

it("demande un nouveau clic si le CDN tombe en panne entre l’accueil et Jouer", async () => {
  const offline = {
    ...installed,
    ready: false,
    canLaunchLocal: true,
    error: "timeout",
    remote: null,
    channelVersion: null
  };
  vi.mocked(launcher.status).mockResolvedValue(installed);
  vi.mocked(launcher.launch).mockResolvedValue(offline);
  await start();
  vi.useFakeTimers();
  button().click();
  await vi.advanceTimersByTimeAsync(4_000);
  expect(launcher.launch).toHaveBeenCalledWith(false);
  expect(button().textContent).toContain("Jouer quand même");
  expect(document.querySelector(".notice")?.textContent).toContain("version installée");
  await switchTo("Twitch");
  button().click();
  await vi.advanceTimersByTimeAsync(4_000);
  expect(launcher.launch).toHaveBeenLastCalledWith(true);
  expect(launcher.update).not.toHaveBeenCalled();
  await click(".under");
  await vi.advanceTimersByTimeAsync(0);
  expect(button().textContent).toContain("Jouer");
  expect(document.querySelector(".notice")).toBeNull();
  expect(launcher.launch).toHaveBeenCalledTimes(2);
});

it("suit la version publiée du canal et masque le badge en revenant en production", async () => {
  const production = { ...installed.settings, devModeEnabled: true };
  const staging = { ...production, devCdnEnvironment: "staging" as const };
  vi.mocked(launcher.status)
    .mockResolvedValueOnce({ ...installed, settings: production })
    .mockResolvedValueOnce({
      ...fresh,
      settings: staging,
      local: "2.82",
      remote: "2.84",
      channelVersion: "2.84"
    })
    .mockResolvedValueOnce({
      ...fresh,
      settings: production,
      local: "2.82",
      remote: "2.83",
      channelVersion: "2.83"
    });
  await start();
  const version = () => document.querySelector(".version")!.textContent;
  for (const settings of [staging, production]) {
    document.querySelector<HTMLButtonElement>(".dev-tools")!.click();
    await tick();
    const channel = document.querySelector<HTMLInputElement>(
      `dialog input[name="cdn"][value="${settings.devCdnEnvironment}"]`
    )!;
    expect(channel.checked).toBe(false);
    channel.click();
    await tick();
    expect(channel.checked).toBe(true);
    document.querySelector<HTMLButtonElement>("dialog .gold")!.click();
    await tick();
    await vi.waitFor(() => expect(document.querySelector("dialog")).toBeNull());
    await vi.waitFor(() => expect(button().disabled).toBe(false));
    expect(launcher.save).toHaveBeenLastCalledWith(settings);
    expect(version()).toContain(settings === staging ? "2.84" : "2.83");
    expect(version()).not.toContain("2.82");
    expect(version()).not.toContain("production");
    expect(version().includes("staging")).toBe(settings === staging);
    expect(button().textContent).toContain("Mettre à jour");
  }
});

it("affiche la version publiée même si le développeur force une autre version", async () => {
  vi.mocked(launcher.status).mockResolvedValue({
    ...installed,
    channelVersion: "2.85",
    settings: { ...installed.settings, devModeEnabled: true, devForceVersion: "2.82" }
  });
  await start();
  expect(document.querySelector(".version")?.textContent).toContain("2.85");
  expect(button().textContent).toContain("Jouer");
});

it("bloque Jouer quatre secondes même en changeant d’onglet puis permet un autre lancement", async () => {
  vi.mocked(launcher.status).mockResolvedValue(installed);
  vi.mocked(launcher.launch).mockResolvedValue(installed);
  await start();
  vi.useFakeTimers();
  button().click();
  button().click();
  await switchTo("Twitch");
  await vi.advanceTimersByTimeAsync(3_999);
  expect(button().textContent).toContain("Lancement");
  expect(button().disabled).toBe(true);
  button().click();
  expect(launcher.launch).toHaveBeenCalledOnce();
  await switchTo("Jeu");
  await vi.advanceTimersByTimeAsync(1);
  expect(button().textContent).toContain("Jouer");
  expect(button().disabled).toBe(false);
  window.dispatchEvent(new Event("focus"));
  await tick();
  expect(launcher.status).toHaveBeenCalledOnce();
  expect(document.querySelector(".detail")?.textContent).toContain("Jeu à jour");
  button().click();
  expect(launcher.launch).toHaveBeenCalledTimes(2);
});

it("attend la fin de la commande de lancement si elle dépasse quatre secondes", async () => {
  vi.mocked(launcher.status).mockResolvedValue(installed);
  let started!: (status: Status) => void;
  vi.mocked(launcher.launch).mockReturnValueOnce(new Promise<Status>((resolve) => (started = resolve)));
  await start();
  vi.useFakeTimers();
  button().click();
  await vi.advanceTimersByTimeAsync(5_000);
  expect(button().disabled).toBe(true);
  started(installed);
  await vi.advanceTimersByTimeAsync(0);
  expect(button().disabled).toBe(false);
});

it("revérifie la version après un échec de lancement", async () => {
  vi.mocked(launcher.status)
    .mockResolvedValueOnce(installed)
    .mockResolvedValue({ ...installed, ready: false, remote: "2.83", channelVersion: "2.83" });
  vi.mocked(launcher.launch).mockRejectedValue(new Error("Version obsolète"));
  await start();
  button().click();
  await vi.waitFor(() => expect(button().textContent).toContain("Mettre à jour"));
  expect(launcher.status).toHaveBeenCalledTimes(2);
  expect(document.querySelector(".notice")?.textContent).toContain("Impossible de lancer le jeu");
});

it("met en pause depuis Twitch et reprend la même opération depuis Jeu", async () => {
  let finish!: (ok: boolean) => void;
  vi.mocked(launcher.update)
    .mockImplementationOnce(async (_, send) => {
      send({ phase: "downloading", done: 4, total: 6, bytes: 10240, speed: 1024 });
      return new Promise<boolean>((resolve) => {
        finish = resolve;
      });
    })
    .mockResolvedValue(true);
  await start();
  button().click();
  await tick();
  await switchTo("Twitch");
  expect(document.querySelector("progress")?.value).toBe(4);
  expect(document.querySelector(".version")?.textContent).toContain("2.82");
  expect(document.querySelector(".detail")?.textContent).toContain("10 Kio reçus · 1 Kio/s");
  button().click();
  await tick();
  expect(button().disabled).toBe(true);
  expect(launcher.pause).toHaveBeenCalledOnce();
  await switchTo("Jeu");
  finish(false);
  await vi.waitFor(() => expect(button().textContent).toContain("Reprendre"));
  expect(document.querySelector(".detail")?.textContent).toContain("Téléchargement en pause");
  vi.mocked(launcher.status).mockResolvedValue(installed);
  button().click();
  await vi.waitFor(() => expect(button().textContent).toContain("Jouer"));
  expect(launcher.update).toHaveBeenCalledTimes(2);
});

it("permet de retenter un transfert en échec", async () => {
  vi.mocked(launcher.update).mockRejectedValue("diskFull");
  await start();
  button().click();
  await vi.waitFor(() => expect(document.body.textContent).toContain("Disque plein"));
  expect(button().disabled).toBe(false);
  expect(launcher.launch).not.toHaveBeenCalled();
});

it("explique un délai dépassé même si la vérification suivante aboutit", async () => {
  vi.mocked(launcher.update).mockRejectedValueOnce("timeout");
  await start();
  button().click();
  await vi.waitFor(() =>
    expect(document.querySelector(".notice")?.textContent).toContain("trop de temps à répondre")
  );
  expect(button().disabled).toBe(false);
  expect(launcher.status).toHaveBeenCalledTimes(2);
});

it("ne montre jamais les erreurs techniques du transfert ou des paramètres", async () => {
  const raw = "error sending request for url (https://host/production.json): operation timed out";
  vi.mocked(launcher.update).mockRejectedValueOnce(raw);
  vi.mocked(launcher.open).mockRejectedValueOnce(new Error(raw));
  await start();
  button().click();
  await vi.waitFor(() => expect(document.querySelector(".notice")).toBeTruthy());
  expect(document.querySelector(".notice")?.textContent).toContain("Impossible de mettre le jeu à jour");
  await click(".gear");
  await click("dialog .diagnostics button");
  await vi.waitFor(() => expect(document.querySelector("dialog [role='alert']")).toBeTruthy());
  expect(document.body.textContent).not.toMatch(/production\.json|operation timed out/);
});

it("garde la réparation en pause après modification de la mémoire et des transferts simultanés", async () => {
  vi.mocked(launcher.status).mockResolvedValue(installed);
  vi.mocked(launcher.update).mockResolvedValueOnce(false).mockResolvedValueOnce(true);
  await start();
  await click(".gear");
  await click("dialog .tools button:last-child");
  await vi.waitFor(() => expect(button().textContent).toContain("Reprendre"));
  await click(".gear");
  const range = document.querySelector<HTMLInputElement>("#ram")!;
  range.value = "3";
  range.dispatchEvent(new Event("input"));
  const downloads = document.querySelector<HTMLInputElement>("#downloads")!;
  expect(downloads.value).toBe("3");
  downloads.value = "0";
  expect(downloads.value).toBe("1");
  downloads.value = "11";
  downloads.dispatchEvent(new Event("input"));
  await tick();
  expect(document.querySelector("output[for='downloads']")?.textContent).toBe("10");
  await click("dialog .gold");
  expect(launcher.save).toHaveBeenCalledWith({
    ...fresh.settings,
    gameRamAllocation: 3,
    concurrentDownloads: 10
  });
  await vi.waitFor(() => expect(document.querySelector("dialog")).toBeNull());
  expect(button().textContent).toContain("Reprendre");
  expect(launcher.status).toHaveBeenCalledOnce();
  button().click();
  await vi.waitFor(() => expect(button().textContent).toContain("Jouer"));
  expect(vi.mocked(launcher.update).mock.calls.map(([repair]) => repair)).toEqual([true, true]);
});

it("bloque le redémarrage du launcher pendant une installation", async () => {
  vi.mocked(launcher.update).mockImplementation(async (_, send) => {
    send({ phase: "installing", done: 0, total: 0, bytes: 0, speed: 0 });
    return new Promise<boolean>(() => {});
  });
  await start();
  button().click();
  await tick();
  expect(button().disabled).toBe(true);
  expect(document.querySelector<HTMLButtonElement>(".gear")?.disabled).toBe(true);
  expect(launcher.updateLauncher).toHaveBeenCalledOnce();
});

it("remplace les actualités par un état de panne sans cache et permet de réessayer", async () => {
  localStorage.setItem("articles", "invalide");
  vi.mocked(launcher.articles)
    .mockRejectedValueOnce(new Error("offline"))
    .mockResolvedValueOnce([{ slug: "news", title: "Rétabli", publishedAt: "2026-01-01" }]);
  await start();
  expect(document.querySelector(".feed .story, .feed .archive")).toBeNull();
  expect(document.querySelector(".unavailable")?.textContent).toContain("Actualités indisponibles");
  expect(button().textContent).toContain("Installer");
  await click(".unavailable button");
  await vi.waitFor(() => expect(document.querySelector(".feed strong")?.textContent).toBe("Rétabli"));
  expect(document.querySelector(".unavailable")).toBeNull();
  expect(launcher.articles).toHaveBeenCalledTimes(2);
});

it("garde le dernier flux valide en cas de panne, sans bloquer le jeu", async () => {
  localStorage.setItem(
    "articles",
    JSON.stringify([{ slug: "cache", title: "En mémoire", publishedAt: "2026-01-01" }])
  );
  localStorage.setItem("layout", "Panorama");
  vi.mocked(launcher.articles).mockRejectedValue(new Error("offline"));
  await start();
  expect(document.querySelector(".feed strong")?.textContent).toBe("En mémoire");
  expect(button().textContent).toContain("Installer");
});

it("présente les titres sans catégorie dans Arène et ouvre les bons liens", async () => {
  vi.mocked(launcher.articles).mockResolvedValue([
    { slug: "ancien", title: "[Annonce] Archives", publishedAt: "2025-01-01" },
    { slug: "recent", title: "Dernier article", publishedAt: "2026-01-01" },
    { slug: "autre", title: "Autre article", publishedAt: "2024-01-01" }
  ]);
  await start();
  const feed = document.querySelector(".feed")!;
  expect(feed.querySelectorAll("img")).toHaveLength(1);
  expect(feed.querySelectorAll("time")).toHaveLength(3);
  const feature = feed.querySelector("button.feature")!;
  expect(feature.querySelector("strong")?.textContent).toBe("Dernier article");
  expect(feature.querySelector("img")).toBeTruthy();
  expect(feed.lastElementChild).toBe(feed.querySelector(".archive"));
  expect(document.querySelector(".dock .archive")).toBeNull();
  expect(feed.textContent).not.toContain("Annonce");
  expect(feed.textContent).not.toContain("Actualité");
  expect(document.querySelector("nav .crest[data-tauri-drag-region][draggable='false']")).toBeTruthy();
  expect(document.querySelector("nav button[data-tauri-drag-region]")).toBeNull();
  expect(document.querySelector(".intro img")?.getAttribute("alt")).toBe("Arena Returns");
  feature.querySelector("img")!.click();
  feature.querySelector("strong")!.click();
  feed.querySelectorAll("button")[1].click();
  for (const button of document.querySelectorAll<HTMLButtonElement>(".intro button, .archive"))
    button.click();
  expect(vi.mocked(launcher.open).mock.calls).toEqual([
    ["article:recent"],
    ["article:recent"],
    ["article:ancien"],
    ["discord"],
    ["site"],
    ["news"]
  ]);
});

it("garde le lien vers les actualités disponible lorsque le flux est vide", async () => {
  await start();
  await click(".feed .archive");
  expect(launcher.open).toHaveBeenCalledWith("news");
  expect(document.querySelector(".feed .story")).toBeNull();
});

it("affiche uniquement Arène même avec une ancienne préférence, sans onglet Actualités ni infobulle", async () => {
  localStorage.setItem("layout", "Duel");
  vi.mocked(launcher.articles).mockResolvedValue([
    { slug: "test", title: "Titre", publishedAt: "2026-01-01" }
  ]);
  await start();
  expect(document.querySelector("nav")?.textContent).not.toContain("Actualités");
  expect(document.querySelector(".intro")).not.toBeNull();
  expect(document.querySelector("nav select, .picker, [title], svg title")).toBeNull();
  expect(document.querySelector(".feature strong")?.textContent).toBe("Titre");
  expect(launcher.articles).toHaveBeenCalledOnce();
});

it("partage la vérification initiale et le transfert entre Jeu et Twitch", async () => {
  let checked!: (s: Status) => void;
  let finish!: (ok: boolean) => void;
  let send!: (p: Progress) => void;
  vi.mocked(launcher.status)
    .mockReturnValueOnce(new Promise<Status>((resolve) => (checked = resolve)))
    .mockResolvedValue(installed);
  vi.mocked(launcher.update).mockImplementation((_, onProgress) => {
    send = onProgress;
    return new Promise<boolean>((resolve) => (finish = resolve));
  });
  app = mount(App, { target: document.body });
  flushSync();
  await vi.waitFor(() => expect(launcher.status).toHaveBeenCalledOnce());
  const action = button();
  expect(document.querySelector(".splash")?.textContent).toContain("version du jeu");
  expect(action.disabled).toBe(true);
  checked(fresh);
  await vi.waitFor(() => expect(action.textContent).toContain("Installer"));
  await switchTo("Twitch");
  action.click();
  const progress = { done: 1, total: 6, bytes: 0, speed: 0 };
  send({ ...progress, phase: "checking" });
  await tick();
  const meter = document.querySelector("progress")!;
  expect(meter.value).toBe(1);
  await switchTo("Jeu");
  expect(document.querySelector(".detail")?.textContent).toContain("Vérification des fichiers");
  send({ ...progress, phase: "downloading", done: 3, bytes: 2048, speed: null });
  await switchTo("Twitch");
  expect(document.querySelector("progress")).toBe(meter);
  expect(meter.value).toBe(3);
  expect(document.querySelector(".detail")?.textContent?.trim()).toBe("2 Kio reçus");
  send({ ...progress, phase: "installing", done: 5 });
  await switchTo("Jeu");
  expect(action.disabled).toBe(true);
  expect(action.textContent).toContain("Installation");
  await switchTo("Twitch");
  expect(launcher.status).toHaveBeenCalledOnce();
  finish(true);
  await vi.waitFor(() => expect(action.textContent).toContain("Jouer"));
  await switchTo("Jeu");
  expect(button()).toBe(action);
  expect(document.querySelector("progress")).toBeNull();
  expect(launcher.status).toHaveBeenCalledTimes(2);
  expect(launcher.update).toHaveBeenCalledOnce();
  expect(launcher.articles).toHaveBeenCalledOnce();
});

it("actualise la pastille depuis Jeu sans charger les miniatures ni doubler les requêtes", async () => {
  const stream = {
    user_login: "un",
    user_name: "Un",
    viewer_count: 7,
    title: "Duel",
    thumbnail_url: "https://static-cdn.jtvnw.net/live-{width}x{height}.jpg"
  };
  const badge = () => document.querySelector(".tabs .live-count");
  let respond!: (streams: Stream[]) => void;
  vi.mocked(launcher.streams)
    .mockReturnValueOnce(new Promise<Stream[]>((resolve) => (respond = resolve)))
    .mockResolvedValueOnce([stream, { ...stream, user_login: "deux", user_name: "Deux" }])
    .mockResolvedValueOnce([]);
  vi.useFakeTimers();
  app = mount(App, { target: document.body });
  flushSync();
  await vi.advanceTimersByTimeAsync(0);
  expect(launcher.streams).toHaveBeenCalledOnce();
  expect(badge()).toBeNull();
  await switchTo("Twitch");
  await switchTo("Jeu");
  await vi.advanceTimersByTimeAsync(65_000);
  expect(launcher.streams).toHaveBeenCalledOnce();
  respond([stream]);
  await vi.advanceTimersByTimeAsync(0);
  expect(badge()?.textContent).toBe("1");
  expect(badge()?.parentElement?.getAttribute("aria-label")).toBe("Twitch, 1 direct");
  expect(document.querySelector(".streams img")).toBeNull();
  await vi.advanceTimersByTimeAsync(60_000);
  expect(badge()?.textContent).toBe("2");
  await switchTo("Twitch");
  expect(document.querySelectorAll(".channels button")).toHaveLength(2);
  expect(document.querySelector(".streams img")).toBeTruthy();
  await switchTo("Jeu");
  await vi.advanceTimersByTimeAsync(60_000);
  expect(badge()).toBeNull();
  expect(launcher.streams).toHaveBeenCalledTimes(3);
  expect(launcher.status).toHaveBeenCalledOnce();
});

it("conserve la chaîne choisie après navigation, reclassement et panne de Twitch", async () => {
  const first = {
    user_login: "un",
    user_name: "Un",
    viewer_count: 7,
    title: "Duel",
    thumbnail_url: "https://static-cdn.jtvnw.net/live-{width}x{height}.jpg"
  };
  const second = {
    user_login: "deux",
    user_name: "Deux",
    viewer_count: 3,
    title: "Tournoi",
    thumbnail_url: "https://invalid.test/image.jpg"
  };
  vi.mocked(launcher.streams)
    .mockResolvedValueOnce([first, second])
    .mockResolvedValueOnce([{ ...second, viewer_count: 20 }, first])
    .mockRejectedValueOnce(new Error("offline"))
    .mockResolvedValueOnce([first]);
  await start();
  await switchTo("Twitch");
  const featured = () => document.querySelector<HTMLButtonElement>(".streams .feature")!;
  await vi.waitFor(() => expect(featured()?.querySelector("img")?.src).toContain("1280x720"));
  document.querySelectorAll<HTMLButtonElement>(".channels button")[1].click();
  await switchTo("Jeu");
  await switchTo("Twitch");
  expect(launcher.streams).toHaveBeenCalledOnce();
  expect(featured().querySelector("img")).toBeNull();
  const reload = document.querySelector<HTMLButtonElement>(".reload")!;
  reload.click();
  await vi.waitFor(() => expect(featured().textContent).toContain("20"));
  reload.click();
  await vi.waitFor(() =>
    expect(document.querySelector(".summary")?.textContent).toContain("impossible")
  );
  expect(document.querySelector(".live-count")).toBeNull();
  featured().click();
  expect(launcher.open).toHaveBeenCalledWith("twitch:deux");
  reload.click();
  await vi.waitFor(() => expect(featured().textContent).toContain("Duel"));
  expect(document.querySelector(".live-count")?.textContent).toBe("1");
  expect(document.querySelector(".channels")).toBeNull();
  expect(button().disabled).toBe(false);
});

it("ouvre les deux dossiers de logs depuis les paramètres sans toucher à la configuration", async () => {
  vi.mocked(launcher.status).mockResolvedValue(installed);
  await start();
  document.querySelector<HTMLButtonElement>(".gear")!.click();
  await tick();
  const buttons = document.querySelectorAll<HTMLButtonElement>("dialog[open] .diagnostics button");
  expect(buttons[0].textContent).toContain("Logs launcher");
  expect(buttons[1].textContent).toContain("Logs client");
  buttons[0].click();
  buttons[1].click();
  expect(vi.mocked(launcher.open).mock.calls).toEqual([["launcherLogs"], ["clientLogs"]]);
  expect(launcher.save).not.toHaveBeenCalled();
  expect(document.querySelector("dialog .gold")).toBeTruthy();
});

it("sépare les logs et garde les diagnostics disponibles si la lecture des paramètres échoue", async () => {
  vi.mocked(launcher.status).mockRejectedValue(new Error("settings.json invalide"));
  await start();
  document.querySelector<HTMLButtonElement>(".gear")!.click();
  await tick();
  const buttons = document.querySelectorAll<HTMLButtonElement>("dialog .diagnostics button");
  expect(buttons).toHaveLength(3);
  buttons[0].click();
  vi.mocked(launcher.open).mockRejectedValueOnce("Le client n’a pas encore créé son dossier de logs.");
  buttons[1].click();
  await vi.waitFor(() =>
    expect(document.querySelector("dialog [role='alert']")?.textContent).toContain("client")
  );
  buttons[2].click();
  await tick();
  expect(document.querySelector("dialog [role='alert']")).toBeNull();
  expect(vi.mocked(launcher.open).mock.calls).toEqual([["launcherLogs"], ["clientLogs"], ["javaLog"]]);
  expect(document.querySelector("dialog .gold")).toBeNull();
});

async function click(selector: string) {
  document.querySelector<HTMLButtonElement>(selector)!.click();
  await tick();
}

async function unlockDeveloper() {
  await typeKeys("devmode");
  await click(".confirm .gold");
  expect(document.querySelector("dialog")).toBeNull();
  expect(document.querySelector(".dev-tools")).toBeTruthy();
  expect(launcher.save).not.toHaveBeenCalled();
}

async function typeKeys(keys: string, target: EventTarget = window) {
  for (const key of keys) target.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true }));
  await tick();
}

it("réserve le panneau développeur au raccourci et conserve les arguments inactifs à l’annulation", async () => {
  await start();
  expect(document.querySelector(".dev-tools")).toBeNull();
  document.querySelector<HTMLButtonElement>(".gear")!.click();
  await tick();
  await typeKeys("devmode", document.querySelector("#ram")!);
  expect(document.querySelector(".dev-tools")).toBeNull();
  expect(document.querySelector("dialog input[name='cdn']")).toBeNull();
  expect(launcher.gameArguments).not.toHaveBeenCalled();
  document.querySelector<HTMLButtonElement>("dialog .cancel")!.click();
  await tick();
  await typeKeys("devxmode");
  expect(document.querySelector(".dev-tools")).toBeNull();
  await switchTo("Twitch");
  await typeKeys("DeVMode");
  expect(document.querySelector(".dev-tools")).toBeNull();
  expect(document.querySelector(".confirm")?.textContent).toContain("session");
  await click(".confirm .soft");
  expect(document.querySelector(".dev-tools")).toBeNull();
  await unlockDeveloper();
  await click(".dev-tools");
  expect(launcher.gameArguments).toHaveBeenCalledOnce();
  document.querySelector<HTMLButtonElement>("dialog .cancel")!.click();
  await tick();
  expect(launcher.save).not.toHaveBeenCalled();
  expect(document.querySelector(".dev-tools")).toBeTruthy();
});

it("combine les options du client, les chemins avec espaces et les arguments libres", async () => {
  vi.mocked(launcher.gameArguments).mockResolvedValue({
    options: [
      { key: "DEV_MODE", type: "boolean", description: "Mode", value: null },
      { key: "TAB", type: "number", description: "Onglet", value: null },
      { key: "PATH", type: "string", description: "Fichier", value: null }
    ],
    custom: ""
  });
  await start();
  await unlockDeveloper();
  await click(".dev-tools");
  await vi.waitFor(() => expect(document.querySelector(".field")).toBeTruthy());
  const fill = (selector: string, value: string) => {
    const field = document.querySelector<HTMLInputElement>(selector)!;
    field.value = value;
    field.dispatchEvent(new Event("input", { bubbles: true }));
  };
  document.querySelector<HTMLInputElement>("[role='switch']")!.click();
  fill("[aria-label='TAB']", "0");
  fill("[aria-label='PATH']", "un fichier=replay");
  fill("[type='search']", "onglet");
  await tick();
  expect(document.querySelectorAll(".field")).toHaveLength(1);
  fill("textarea[placeholder='CLE=valeur']", "AUTRE=1");
  document.querySelector<HTMLButtonElement>("dialog .gold")!.click();
  await tick();
  expect(launcher.save).toHaveBeenCalledWith({
    ...fresh.settings,
    devModeEnabled: true,
    devGameArgs: 'DEV_MODE TAB=0 PATH="un fichier=replay" AUTRE=1'
  });
});

it("permet la saisie brute sans descripteur et garde le brouillon en cas d’erreur", async () => {
  vi.mocked(launcher.gameArguments).mockRejectedValue("game/args invalide");
  vi.mocked(launcher.save).mockRejectedValue("invalidArguments");
  await start();
  await unlockDeveloper();
  await click(".dev-tools");
  await vi.waitFor(() => expect(document.querySelector("textarea[rows='6']")).toBeTruthy());
  const raw = document.querySelector<HTMLTextAreaElement>("textarea[rows='6']")!;
  raw.value = 'CUSTOM="';
  raw.dispatchEvent(new Event("input"));
  document.querySelector<HTMLButtonElement>("dialog .gold")!.click();
  await vi.waitFor(() =>
    expect(document.querySelector("[role='alert']")?.textContent).toContain("invalides")
  );
  expect(launcher.save).toHaveBeenCalledWith(expect.objectContaining({ devGameArgs: raw.value }));
  expect(raw.value).toBe('CUSTOM="');
  expect(launcher.status).toHaveBeenCalledOnce();
});

it("désactive le mode développeur sans supprimer les options enregistrées", async () => {
  const settings = { ...fresh.settings, devModeEnabled: true, devGameArgs: "DEV_MODE" };
  vi.mocked(launcher.status).mockResolvedValueOnce({ ...fresh, settings });
  await start();
  document.querySelector<HTMLButtonElement>(".dev-tools")!.click();
  await tick();
  document.querySelector<HTMLButtonElement>("dialog footer .link")!.click();
  await vi.waitFor(() => expect(document.querySelector(".dev-tools")).toBeNull());
  expect(launcher.save).toHaveBeenCalledWith({ ...settings, devModeEnabled: false });
});

it("limite la mémoire et permet de revenir au brouillon ou de sauvegarder à la fermeture", async () => {
  vi.mocked(launcher.status).mockResolvedValue({ ...fresh, maxRam: 3 });
  await start();
  await click(".gear");
  const range = document.querySelector<HTMLInputElement>("#ram")!;
  expect(range.max).toBe("3");
  expect(document.querySelector(".scale")?.textContent).toContain("3 Go");
  expect(document.querySelector("dialog")?.textContent).toContain(
    "Modifier cette valeur n'est pas recommandée"
  );
  range.value = "6";
  range.dispatchEvent(new Event("input"));
  await tick();
  await click("dialog header .icon");
  expect(document.querySelector(".confirm")?.textContent).toContain("Sauvegarder");
  await click(".confirm .icon");
  expect(range.value).toBe("3");
  expect(launcher.save).not.toHaveBeenCalled();
  await click("dialog .cancel");
  await click(".confirm .gold");
  expect(launcher.save).toHaveBeenCalledWith({ ...fresh.settings, gameRamAllocation: 3 });
  expect(document.querySelector("dialog")).toBeNull();
});

it("intercepte Échap dans les paramètres développeur et permet de quitter sans sauvegarder", async () => {
  await start();
  await unlockDeveloper();
  await click(".dev-tools");
  const version = document.querySelector<HTMLInputElement>("input[maxlength='96']")!;
  version.value = "2.7";
  version.dispatchEvent(new Event("input"));
  await tick();
  const cancel = new Event("cancel", { cancelable: true });
  document.querySelector("dialog")!.dispatchEvent(cancel);
  await tick();
  expect(cancel.defaultPrevented).toBe(true);
  await click(".confirm .soft");
  expect(launcher.save).not.toHaveBeenCalled();
  expect(document.querySelector("dialog")).toBeNull();
});

it("ferme sans confirmation si la valeur a été rétablie", async () => {
  await start();
  await click(".gear");
  const range = document.querySelector<HTMLInputElement>("#ram")!;
  for (const value of ["4", "2"]) {
    range.value = value;
    range.dispatchEvent(new Event("input"));
    await tick();
  }
  await click("dialog .cancel");
  expect(document.querySelector("dialog")).toBeNull();
  expect(launcher.save).not.toHaveBeenCalled();
});

it("actualise la version toutes les dix minutes sur les deux vues sans bloquer Jouer", async () => {
  vi.useFakeTimers();
  vi.mocked(launcher.status).mockResolvedValue(installed);
  let resolve!: (value: Status) => void;
  vi.mocked(launcher.pollVersion)
    .mockRejectedValueOnce(new Error("offline"))
    .mockReturnValueOnce(new Promise<Status>((done) => (resolve = done)));
  app = mount(App, { target: document.body });
  flushSync();
  await vi.advanceTimersByTimeAsync(0);
  await vi.advanceTimersByTimeAsync(599_999);
  expect(launcher.pollVersion).not.toHaveBeenCalled();
  await vi.advanceTimersByTimeAsync(1);
  expect(launcher.pollVersion).toHaveBeenCalledWith("2.82");
  expect(button().textContent).toContain("Jouer");
  expect(document.querySelector(".notice")).toBeNull();
  await switchTo("Twitch");
  await vi.advanceTimersByTimeAsync(1_200_000);
  expect(launcher.pollVersion).toHaveBeenCalledTimes(2);
  expect(button().disabled).toBe(false);
  resolve({ ...installed, channelVersion: "2.83", remote: "2.83", ready: false });
  await vi.advanceTimersByTimeAsync(0);
  expect(button().textContent).toContain("Mettre à jour");
  await switchTo("Jeu");
  expect(document.querySelector(".version")?.textContent).toContain("2.83");
  await vi.advanceTimersByTimeAsync(600_000);
  expect(launcher.pollVersion).toHaveBeenLastCalledWith("2.83");
  expect(launcher.update).not.toHaveBeenCalled();
});

it("ignore une réponse tardive après installation et suspend le contrôle pendant les transferts", async () => {
  vi.useFakeTimers();
  let resolve!: (value: Status) => void;
  let finish!: (ok: boolean) => void;
  let progress!: (p: Progress) => void;
  vi.mocked(launcher.pollVersion).mockReturnValueOnce(new Promise<Status>((done) => (resolve = done)));
  vi.mocked(launcher.update).mockImplementation((_, send) => {
    progress = send;
    return new Promise<boolean>((done) => (finish = done));
  });
  await start();
  await vi.advanceTimersByTimeAsync(600_000);
  button().click();
  const step = { done: 2, total: 4, bytes: 0, speed: null };
  progress({ ...step, phase: "checking" });
  await vi.advanceTimersByTimeAsync(600_000);
  expect(document.querySelector("progress")?.value).toBe(2);
  button().click();
  finish(false);
  await vi.advanceTimersByTimeAsync(600_000);
  expect(button().textContent).toContain("Reprendre");
  button().click();
  progress({ ...step, phase: "installing" });
  await vi.advanceTimersByTimeAsync(600_000);
  expect(launcher.pollVersion).toHaveBeenCalledOnce();
  expect(launcher.status).toHaveBeenCalledOnce();
  vi.mocked(launcher.status).mockResolvedValue(installed);
  finish(true);
  await vi.advanceTimersByTimeAsync(0);
  resolve({ ...fresh, channelVersion: "ancienne" });
  await vi.advanceTimersByTimeAsync(0);
  expect(button().textContent).toContain("Jouer");
  expect(document.querySelector(".version")?.textContent).toContain("2.82");
  await vi.advanceTimersByTimeAsync(600_000);
  expect(launcher.pollVersion).toHaveBeenCalledTimes(2);
});

it("actualise les actualités toutes les dix minutes depuis Twitch et conserve le cache en cas de panne", async () => {
  const story = { slug: "news", title: "Initial", publishedAt: "2026-01-01" };
  vi.mocked(launcher.articles)
    .mockResolvedValueOnce([story])
    .mockResolvedValueOnce([{ ...story, title: "Nouveau" }])
    .mockRejectedValueOnce(new Error("offline"));
  vi.useFakeTimers();
  app = mount(App, { target: document.body });
  flushSync();
  await vi.advanceTimersByTimeAsync(0);
  await switchTo("Twitch");
  await vi.advanceTimersByTimeAsync(599_999);
  expect(launcher.articles).toHaveBeenCalledOnce();
  await vi.advanceTimersByTimeAsync(1);
  expect(launcher.articles).toHaveBeenCalledTimes(2);
  expect(document.querySelector(".feed strong")?.textContent).toBe("Nouveau");
  await vi.advanceTimersByTimeAsync(600_000);
  await switchTo("Jeu");
  expect(launcher.articles).toHaveBeenCalledTimes(3);
  expect(document.querySelector(".feed strong")?.textContent).toBe("Nouveau");
  expect(localStorage.getItem("articles")).toContain("Nouveau");
  expect(launcher.status).toHaveBeenCalledOnce();
});

it("rattrape un rafraîchissement suspendu sans lancer de requête en double", async () => {
  vi.useFakeTimers();
  app = mount(App, { target: document.body });
  flushSync();
  await vi.advanceTimersByTimeAsync(0);
  vi.setSystemTime(Date.now() + 1_800_000);
  document.dispatchEvent(new Event("visibilitychange"));
  document.dispatchEvent(new Event("visibilitychange"));
  expect(launcher.articles).toHaveBeenCalledTimes(2);
  expect(launcher.pollVersion).toHaveBeenCalledOnce();
  await vi.advanceTimersByTimeAsync(600_000);
  expect(launcher.articles).toHaveBeenCalledTimes(3);
});

it("met le launcher à jour avant toute opération sur le jeu et affiche la progression réelle", async () => {
  let send!: (p: LauncherProgress) => void;
  vi.mocked(launcher.updateLauncher).mockImplementation((receive) => {
    send = receive;
    return new Promise<void>(() => {});
  });
  app = mount(App, { target: document.body });
  flushSync();
  const splash = () => document.querySelector(".splash")!;
  expect(splash().textContent).toContain("Vérification des mises à jour");
  expect(button().disabled).toBe(true);
  send({ phase: "downloading", version: "4.0.1", received: 1024, total: null });
  await tick();
  expect(splash().textContent).toContain("4.0.1");
  expect(splash().textContent).toContain("1 Kio");
  expect(splash().textContent).not.toContain("%");
  send({ phase: "downloading", version: "4.0.1", received: 1024, total: 4096 });
  await tick();
  expect(splash().textContent).toContain("25 %");
  send({ phase: "verifying" });
  await tick();
  expect(splash().textContent).toContain("signature");
  send({ phase: "installing" });
  await tick();
  expect(splash().querySelector<HTMLButtonElement>(".quit")?.disabled).toBe(true);
  expect(launcher.status).not.toHaveBeenCalled();
  expect(launcher.update).not.toHaveBeenCalled();
});

it("ouvre le launcher malgré un échec et permet une nouvelle vérification manuelle", async () => {
  vi.mocked(launcher.updateLauncher).mockRejectedValueOnce("signature invalide");
  vi.mocked(launcher.status).mockResolvedValue(installed);
  await start();
  expect(document.querySelector(".splash")).toBeNull();
  expect(document.querySelector(".notice")?.textContent).toContain("prochain démarrage");
  expect(button().textContent).toContain("Jouer");
  await click(".gear");
  await click(".build button");
  await vi.waitFor(() => expect(document.querySelector(".notice")?.textContent).toContain("à jour"));
  expect(launcher.updateLauncher).toHaveBeenCalledTimes(2);
  expect(launcher.status).toHaveBeenCalledOnce();
});
