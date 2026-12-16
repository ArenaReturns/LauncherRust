import { Channel, invoke, isTauri } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';

export type Settings = {
  gameRamAllocation: number;
  concurrentDownloads: number;
  devModeEnabled: boolean;
  devCdnEnvironment: 'production' | 'staging';
  devForceVersion: string;
  devGameArgs: string;
  devExtraJavaArgs: string;
};

export type GameArguments = {
  options: {
    key: string;
    description: string;
    type: 'boolean' | 'number' | 'string';
    value: string | null;
  }[];
  custom: string;
};

export type Status = {
  local: string | null;
  remote: string | null;
  channelVersion: string | null;
  error: string | null;
  ready: boolean;
  canLaunchLocal: boolean;
  updaterEnabled: boolean;
  launcherVersion?: string;
  settings: Settings;
  maxRam: number;
  folder: string;
  platform: string;
};

export type Progress = {
  phase: 'checking' | 'downloading' | 'installing';
  done: number;
  total: number;
  bytes: number;
  speed: number | null;
};

export type LauncherProgress =
  | { phase: 'downloading'; version: string; received: number; total: number | null }
  | { phase: 'verifying' | 'installing' };

export type SplashState = LauncherProgress | { phase: 'checking' | 'game' };

export type Stream = {
  user_login: string;
  user_name: string;
  title: string;
  viewer_count: number;
  thumbnail_url?: string;
  language?: string;
};
export type Link =
  | 'site'
  | 'news'
  | 'discord'
  | 'account'
  | 'folder'
  | 'launcherLogs'
  | 'clientLogs'
  | 'javaLog'
  | `article:${string}`
  | `twitch:${string}`;

const external = {
  site: 'https://www.arenareturns.com/fr',
  news: 'https://www.arenareturns.com/fr/news',
  discord: 'https://discord.gg/SBjdAyNaVM',
  account: 'https://www.arenareturns.com/fr/register'
};

// Vite can render the view for designers without exposing a native or simulated installer.
export const desktop = isTauri();
export const windowControls = desktop ? getCurrentWindow() : null;
const preview: Status = {
  local: null,
  remote: null,
  channelVersion: null,
  ready: false,
  canLaunchLocal: false,
  updaterEnabled: false,
  error: null,
  maxRam: 6,
  settings: {
    gameRamAllocation: 2,
    concurrentDownloads: 3,
    devModeEnabled: false,
    devCdnEnvironment: 'production',
    devForceVersion: '',
    devGameArgs: '',
    devExtraJavaArgs: ''
  },
  folder: 'Disponible dans l’application',
  platform: 'Aperçu'
};

export const launcher = {
  status: () => (desktop ? invoke<Status>('status') : Promise.resolve(preview)),
  pollVersion: (known: string | null) => invoke<Status | null>('poll_version', { known }),
  save: (settings: Settings) => invoke<void>('save_settings', { settings }),
  gameArguments: (args: string) => invoke<GameArguments | null>('game_arguments', { args }),
  launch: (allowLocal: boolean) => invoke<Status>('launch_game', { allowLocal }),
  pause: () => invoke<void>('pause_game'),
  async updateLauncher(receive: (p: LauncherProgress) => void) {
    const progress = new Channel<LauncherProgress>();
    progress.onmessage = receive;
    try {
      await invoke<void>('update_launcher', { progress });
    } finally {
      progress.onmessage = () => {};
    }
  },
  async update(repair: boolean, receive: (p: Progress) => void) {
    const progress = new Channel<Progress>();
    progress.onmessage = receive;
    try {
      return await invoke<boolean>('update_game', { repair, progress });
    } finally {
      progress.onmessage = () => {};
    }
  },
  async open(target: Link) {
    if (desktop) return invoke<void>('open_link', { target });
    if (/^article:[a-z0-9_-]{1,255}$/i.test(target))
      window.open(external.news + '/' + target.slice(8), '_blank', 'noopener');
    if (/^twitch:[a-z0-9_]{1,32}$/i.test(target))
      window.open('https://www.twitch.tv/' + target.slice(7), '_blank', 'noopener');
    if (Object.hasOwn(external, target))
      window.open(external[target as keyof typeof external], '_blank', 'noopener');
  },
  articles: () => invoke<unknown>('articles'),
  async streams(): Promise<Stream[]> {
    if (!desktop) return [];
    const result = await invoke<{ streams: unknown }>('streams');
    return parseStreams(result.streams);
  }
};

export function parseStreams(data: unknown): Stream[] {
  // The Go API serializes a nil slice as null when nobody is streaming.
  if (data === null) return [];
  if (!Array.isArray(data)) throw new Error('Flux Twitch invalide');
  const channels = new Map<string, Stream>();
  for (const stream of data) {
    if (
      typeof stream?.user_login !== 'string' ||
      !/^[a-z0-9_]{1,32}$/i.test(stream.user_login) ||
      typeof stream.user_name !== 'string' ||
      typeof stream.title !== 'string' ||
      !Number.isSafeInteger(stream.viewer_count) ||
      stream.viewer_count < 0
    )
      continue;
    const login = stream.user_login.toLowerCase();
    channels.set(login, {
      user_login: login,
      user_name: stream.user_name,
      title: stream.title,
      viewer_count: stream.viewer_count,
      language: typeof stream.language === 'string' ? stream.language : undefined,
      thumbnail_url: typeof stream.thumbnail_url === 'string' ? stream.thumbnail_url : undefined
    });
  }
  if (data.length && !channels.size) throw new Error('Chaînes Twitch invalides');
  return [...channels.values()].sort((a, b) => b.viewer_count - a.viewer_count);
}

export function primary(s: Status | null) {
  if (s?.canLaunchLocal) return 'Jouer quand même';
  if (!s || s.error) return 'Réessayer';
  if (s.ready) return 'Jouer';
  if (!s.local) return 'Installer';
  return s.local === s.remote ? 'Vérifier' : 'Mettre à jour';
}

export function bytes(size: number) {
  const unit = size >= 1048576 ? 1048576 : 1024;
  return (
    (size / unit).toLocaleString('fr-FR', { maximumFractionDigits: 1 }) +
    (unit === 1024 ? ' Kio' : ' Mio')
  );
}
