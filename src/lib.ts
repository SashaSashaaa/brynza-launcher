import type { Progress, Version } from "./api";

export function nicknameError(name: string): string | null {
  const n = name.trim();
  if (n.length === 0) return "Введи нік, щоб почати гру";
  if (!/^[A-Za-z0-9_]*$/.test(n)) return "Лише латинські літери, цифри та «_»";
  if (n.length < 3) return "Щонайменше 3 символи";
  if (n.length > 16) return "Щонайбільше 16 символів";
  return null;
}

const KINDS: Record<string, string> = {
  release: "Реліз",
  snapshot: "Снапшот",
  old_beta: "Бета",
  old_alpha: "Альфа",
};
/** Mojang позначає всі найдавніші збірки як old_alpha; епоху видно з назви. */
export function kindLabel({ id, kind }: Pick<Version, "id" | "kind">): string {
  if (kind === "old_alpha") {
    if (id.startsWith("inf-")) return "Infdev";
    if (id.startsWith("rd-")) return "Pre-Classic";
    if (id.startsWith("c")) return "Classic";
  }
  return KINDS[kind] ?? kind;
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

export function megabytes(bytes: number): string {
  const mb = bytes / 1024 / 1024;
  return mb < 10 ? mb.toFixed(1).replace(".", ",") : String(Math.round(mb));
}

export function percent(p: Progress): number | null {
  if (p.totalBytes === 0) return null;
  return Math.min(100, Math.floor((p.doneBytes / p.totalBytes) * 100));
}

export function gigabytes(mb: number): string {
  return `${(mb / 1024).toFixed(1).replace(".0", "").replace(".", ",")} ГБ`;
}

export const formatDate = (iso: string) =>
  new Date(iso).toLocaleDateString("uk-UA", { day: "numeric", month: "long", year: "numeric" });

export const errorText = (e: unknown) => (typeof e === "string" ? e : String(e));

export const LOADERS = { fabric: "Fabric", quilt: "Quilt", forge: "Forge", neoforge: "NeoForge" } as const;
export const formatTime = (sec: number) =>
  new Date(sec * 1000).toLocaleString("uk-UA", { dateStyle: "medium", timeStyle: "short" });
export const compact = (n: number) => new Intl.NumberFormat("uk-UA", { notation: "compact" }).format(n);
