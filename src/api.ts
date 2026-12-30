import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Provider = "offline" | "ely";

export interface Profile {
  uuid: string;
  name: string;
}

export interface Settings {
  provider: Provider;
  nickname: string;
  versionId: string | null;
  memoryMb: number;
  javaPath: string | null;
  showSnapshots: boolean;
  showOld: boolean;
  noticeAccepted: boolean;
}

export interface Startup {
  settings: Settings;
  ely: Profile | null;
  os: "macos" | "windows" | "linux";
  arch: string;
  totalMemoryMb: number;
  dataDir: string;
  launcherVersion: string;
  gameRunning: boolean;
}

export interface Version {
  id: string;
  kind: string;
  releaseTime: string;
  installed: boolean;
}

export interface VersionList {
  latest: { release: string; snapshot: string };
  versions: Version[];
  offline: boolean;
}

export interface Progress {
  stage: string;
  doneFiles: number;
  totalFiles: number;
  doneBytes: number;
  totalBytes: number;
}

export interface LogLine {
  level: string;
  source: string;
  text: string;
}

export interface Exit {
  code: number | null;
  stopped: boolean;
}

export type Outcome = "done" | "cancelled";

export const api = {
  startup: () => invoke<Startup>("startup"),
  saveSettings: (settings: Settings) => invoke<Settings>("save_settings", { settings }),
  listVersions: () => invoke<VersionList>("list_versions"),
  play: (versionId: string) => invoke<Outcome>("play", { versionId }),
  verify: (versionId: string) => invoke<Outcome>("verify", { versionId }),
  cancel: () => invoke<void>("cancel"),
  stopGame: () => invoke<void>("stop_game"),
  openGameFolder: () => invoke<void>("open_game_folder"),
  openSite: (site: "minecraft" | "ely-register" | "ely-skins") => invoke<void>("open_site", { site }),
  elyLogin: (login: string, password: string, code: string) =>
    invoke<Profile | null>("ely_login", { login, password, code }),
  elyLogout: () => invoke<void>("ely_logout"),
};

/** Підписка на подію; повертає функцію відписки для useEffect. */
export function on<T>(event: string, handler: (payload: T) => void): () => void {
  const off = listen<T>(event, (e) => handler(e.payload));
  return () => void off.then((f) => f());
}
