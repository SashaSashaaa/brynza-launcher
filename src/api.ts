import type { Lang } from "./i18n";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type Provider = "offline" | "ely" | "microsoft";
export type Loader = "fabric" | "quilt" | "forge" | "neoforge";
export type Kind = "mod" | "resourcepack" | "shader" | "modpack";
export type Outcome = "done" | "cancelled";
export type Account = { id: string; provider: Provider; uuid: string; name: string };
export type Settings = {
  lang: Lang;
  /** Вибраний акаунт; якщо його вже немає — перший у списку. */
  account: string | null;
  instanceId: string | null;
  skinId: string | null;
  versionId: string | null;
  memoryMb: number;
  javaPath: string | null;
  fullscreen: boolean;
  showSnapshots: boolean;
  showOld: boolean;
  noticeAccepted: boolean;
};
export type Startup = {
  settings: Settings;
  accounts: Account[];
  microsoftEnabled: boolean;
  os: "macos" | "windows" | "linux";
  arch: string;
  totalMemoryMb: number;
  dataDir: string;
  launcherVersion: string;
  gameRunning: boolean;
};
export type Version = { id: string; kind: string; releaseTime: string; installed: boolean };
export type VersionList = { latest: { release: string; snapshot: string }; versions: Version[]; offline: boolean };
export type Instance = {
  id: string;
  name: string;
  versionId: string;
  loader: Loader | null;
  loaderVersion: string | null;
  memoryMb: number | null;
  lastPlayed: number | null;
  /** Час у грі, секунди. */
  played: number;
  /** Фон на головній; null — автоматично. */
  scene: string | null;
};
/** `wrong` — файли модів, `packs` — модпаки з налаштуваннями для іншої версії гри. */
export type Links = { needs: Record<string, string[]>; wrong: string[]; packs: string[] };
export type Progress = { stage: string; doneFiles: number; totalFiles: number; doneBytes: number; totalBytes: number };
export type LogLine = { level: string; source: string; text: string };
export type Exit = { code: number | null; stopped: boolean };
export type Entry = {
  projectId: string | null;
  title: string;
  kind: Kind;
  file: string;
  enabled: boolean;
  iconUrl: string | null;
};
export type Hit = {
  projectId: string;
  title: string;
  description: string;
  author: string;
  downloads: number;
  iconUrl: string | null;
};
export type Pack = { id: string; title: string; iconUrl: string | null; count: number };
export type Backup = { file: string; created: number; size: number };
export type Schematic = { file: string; size: number };
export type World = { name: string; modified: number; size: number; exists: boolean;
  /** Версія гри, у якій світ відкривали востаннє. */
  version: string | null; backups: Backup[] };
export type Advice = { title: string; advice: string };
export type Skin = {
  id: string;
  name: string;
  tags: string;
  slim: boolean;
  source: string;
  created: number;
  image: string;
};
export type DeviceCode = { user_code: string; verification_uri: string };
export type Site = "minecraft" | "ely-register" | "ely-skins" | "microsoft-code" | "releases" | "maps" | "schematics";

export const api = {
  startup: () => invoke<Startup>("startup"),
  saveSettings: (settings: Settings) => invoke<Settings>("save_settings", { settings }),
  listVersions: () => invoke<VersionList>("list_versions"),
  play: (instanceId: string) => invoke<Outcome>("play", { instanceId }),
  verify: (instanceId: string) => invoke<Outcome>("verify", { instanceId }),
  cancel: () => invoke<void>("cancel", { queue: false }),
  cancelQueue: () => invoke<void>("cancel", { queue: true }),
  stopGame: () => invoke<void>("stop_game"),
  openGameFolder: (id: string) => invoke<void>("open_game_folder", { id }),
  openSite: (site: Site) => invoke<void>("open_site", { site }),
  elyLogin: (login: string, password: string, code: string) =>
    invoke<Account | null>("ely_login", { login, password, code }),
  msStart: () => invoke<DeviceCode>("ms_start"),
  msWait: () => invoke<Account | null>("ms_wait"),
  /** `old` — акаунт, який отримає новий нік; без нього додається ще один. */
  offline: (name: string, old: string | null) => invoke<Account>("account_offline", { name, old }),
  removeAccount: (id: string) => invoke<void>("account_remove", { id }),
  checkUpdate: () => invoke<string | null>("check_update"),
  instances: () => invoke<Instance[]>("instances"),
  saveInstance: (instance: Instance) => invoke<Instance>("save_instance", { instance }),
  copyInstance: (id: string) => invoke<Instance>("copy_instance", { id }),
  deleteInstance: (id: string) => invoke<void>("delete_instance", { id }),
  loaderVersions: (loader: Loader, versionId: string) => invoke<string[]>("loader_versions", { loader, versionId }),
  content: (id: string) => invoke<Entry[]>("content_list", { id }),
  search: (id: string | null, kind: Kind, query: string, categories: string[], offset: number) =>
    invoke<{ total: number; hits: Hit[] }>("content_search", { id, kind, query, categories, offset }),
  icons: (id: string) => invoke<boolean>("content_icons", { id }),
  install: (id: string, project: string, kind: Kind) => invoke<Outcome>("content_install", { id, project, kind }),
  updates: (id: string) => invoke<string[]>("content_updates", { id }),
  updateAll: (id: string) => invoke<Outcome>("content_update_all", { id }),
  toggle: (id: string, e: Entry) =>
    invoke<void>("content_toggle", { id, kind: e.kind, file: e.file, enabled: !e.enabled }),
  removeContent: (id: string, e: Entry) => invoke<void>("content_remove", { id, kind: e.kind, file: e.file }),
  addFiles: (id: string) => invoke<void>("content_add", { id }),
  importPack: (project: string | null, into: string | null) =>
    invoke<Instance | null>("pack_import", { project, into }),
  packs: (id: string) => invoke<Pack[]>("pack_list", { id }),
  /** Повертає моди, які лишилися, бо потрібні іншим. */
  removePack: (id: string, pack: string) => invoke<string[]>("pack_remove", { id, pack }),
  /** `needs`: проєкт → моди, які без нього не працюють. */
  links: (id: string) => invoke<Links>("content_links", { id }),
  /** Назви вимкнених модів, бо збірки для версії профілю немає; null — скасовано. */
  fit: (id: string) => invoke<string[] | null>("content_fit", { id }),
  openProject: (project: string) => invoke<void>("open_project", { project }),
  exportPack: (id: string) => invoke<boolean>("pack_export", { id }),
  worlds: (id: string) => invoke<World[]>("world_list", { id }),
  backup: (id: string, world: string) => invoke<void>("world_backup", { id, world }),
  restore: (id: string, world: string, file: string) => invoke<void>("world_restore", { id, world, file }),
  forgetBackup: (id: string, world: string, file: string) => invoke<void>("world_forget", { id, world, file }),
  deleteWorld: (id: string, world: string) => invoke<void>("world_delete", { id, world }),
  /** `files` — перетягнуті шляхи; null — вікно вибору. */
  addMaps: (id: string, files: string[] | null) =>
    invoke<{ maps: string[]; schematics: string[] }>("map_add", { id, files }),
  schematics: (id: string) => invoke<Schematic[]>("schematic_list", { id }),
  removeSchematic: (id: string, file: string) => invoke<void>("schematic_remove", { id, file }),
  diagnose: (id: string, tail: string) => invoke<Advice[]>("diagnose", { id, tail }),
  skins: () => invoke<Skin[]>("skin_list"),
  saveSkin: (s: { id: string | null; name: string; tags: string; slim: boolean; png: string }) =>
    invoke<string>("skin_save", s),
  importSkins: (folder: boolean) => invoke<number>("skin_import", { folder }),
  importSkinUrl: (url: string) => invoke<void>("skin_import_url", { url }),
  deleteSkin: (id: string) => invoke<void>("skin_delete", { id }),
  exportSkin: (id: string, name: string) => invoke<boolean>("skin_export", { id, name }),
  skinTemplate: (slim: boolean) => invoke<string>("skin_template", { slim }),
  applySkin: (id: string, instance: string) => invoke<string>("skin_apply", { id, instance }),
};

export function on<T>(event: string, handler: (payload: T) => void): () => void {
  const off = listen<T>(event, (e) => handler(e.payload));
  return () => void off.then((f) => f());
}
