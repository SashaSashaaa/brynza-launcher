import type { Progress, Version } from "./api";
import { t, tx, locale } from "./i18n";
import type { Key } from "./locales/uk";

export function nicknameError(name: string): string | null {
  const n = name.trim();
  if (n.length === 0) return t("Enter a nickname to play");
  if (!/^[A-Za-z0-9_]*$/.test(n)) return t("Only Latin letters, digits and “_”");
  if (n.length < 3) return t("At least 3 characters");
  if (n.length > 16) return t("At most 16 characters");
  return null;
}

const KINDS: Record<string, Key> = {
  release: "Release",
  snapshot: "Snapshot",
  old_beta: "Beta",
  old_alpha: "Alpha",
};
/** Mojang позначає всі найдавніші збірки як old_alpha; епоху видно з назви. */
export function kindLabel({ id, kind }: Pick<Version, "id" | "kind">): string {
  if (kind === "old_alpha") {
    if (id.startsWith("inf-")) return "Infdev";
    if (id.startsWith("rd-")) return "Pre-Classic";
    if (id.startsWith("c")) return "Classic";
  }
  return kind in KINDS ? t(KINDS[kind]) : kind;
}

export function filterVersions(
  versions: Version[],
  opts: { query: string; snapshots: boolean; old: boolean },
): Version[] {
  const q = opts.query.trim().toLowerCase();
  return versions.filter((v) => {
    if (q && !`${v.id} ${kindLabel(v)}`.toLowerCase().includes(q)) return false;
    // Завантажене показуємо завжди: інакше його не знайти без мережі.
    if (v.kind === "release" || v.installed) return true;
    return v.kind === "snapshot" ? opts.snapshots : opts.old;
  });
}

const number = (n: number, digits: number) =>
  new Intl.NumberFormat(locale(), { maximumFractionDigits: digits }).format(n);

export function megabytes(bytes: number): string {
  const mb = bytes / 1024 / 1024;
  return number(mb, mb < 10 ? 1 : 0);
}

export function percent(p: Progress): number | null {
  if (p.totalBytes === 0) return null;
  return Math.min(100, Math.floor((p.doneBytes / p.totalBytes) * 100));
}

export function gigabytes(mb: number): string {
  return t("{n} GB", { n: number(mb / 1024, 1) });
}

export const formatDate = (iso: string) =>
  new Date(iso).toLocaleDateString(locale(), { day: "numeric", month: "long", year: "numeric" });

export const errorText = (e: unknown) => tx(e instanceof Error ? e.message : String(e));

export const LOADERS = { fabric: "Fabric", quilt: "Quilt", forge: "Forge", neoforge: "NeoForge" } as const;
export const formatTime = (sec: number) =>
  new Date(sec * 1000).toLocaleString(locale(), { dateStyle: "medium", timeStyle: "short" });
/** Час у грі: хвилини, а від години — години. */
export const playTime = (sec: number) =>
  sec < 3600
    ? t("{n} min played", { n: Math.max(1, Math.floor(sec / 60)) })
    : t("{n} h played", { n: number(sec / 3600, sec < 36000 ? 1 : 0) });
export const compact = (n: number) => new Intl.NumberFormat(locale(), { notation: "compact" }).format(n);
