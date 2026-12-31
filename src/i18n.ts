import { de } from "./locales/de";
import { pl } from "./locales/pl";
import { ru } from "./locales/ru";
import { uk, type Key } from "./locales/uk";

export type Lang = "en" | "uk" | "ru" | "pl" | "de";
export const LANGS: [Lang, string][] = [
  ["en", "English"],
  ["uk", "Українська"],
  ["ru", "Русский"],
  ["pl", "Polski"],
  ["de", "Deutsch"],
];
const DICTS: Record<Lang, Record<Key, string> | null> = { en: null, uk, ru, pl, de };
type Params = Record<string, string | number>;

let lang: Lang = "en";
export function setLang(next: Lang) {
  lang = next in DICTS ? next : "en";
  if (typeof document !== "undefined") document.documentElement.lang = lang;
}
export const locale = () => (lang === "en" ? "en-GB" : lang);

export function t(key: Key, params: Params = {}): string {
  return (DICTS[lang]?.[key] ?? key).replace(/\{(\w+)\}/g, (all, name: string) => String(params[name] ?? all));
}

/** Повідомлення ядра з підставленими значеннями; точніші — першими. */
export const TEMPLATES: Key[] = [
  "Version {version} has no Apple Silicon build, so it runs through Rosetta 2.",
  "Could not move the profile to the trash: {reason}",
  "The skin will appear in the profile “{name}” after you start the game.",
  "The size {size} does not fit: 64×64 or 64×32 is needed.",
  "ely.by refused the sign-in: {reason}",
  "There is no build of “{name}” for {target}.",
  "Forbidden source for the file {file}.",
  "Could not prepare the network: {reason}",
  "No connection to {host}, and version {version} is not fully downloaded. Check your internet and start it again.",
  "No connection to {host}. Check your internet and try again.",
  "{host} replied with error {status}. Try again later.",
  "The file “{file}” was damaged during download (its hash does not match). Try again.",
  "Version {version} is not in Mojang's list.",
  "Unsafe path in the download data: {path}",
  "Could not read {what}: {reason}",
  "Mojang provides no Java for this system ({component}). Set the path to Java {major} in the settings.",
  "Could not start Java at “{path}”: {reason}",
  "The chosen Java is version {found}, but this game version needs Java {need}. Change the path or clear the field so the launcher picks Java itself.",
  "The chosen Java is built for {found}, but this game version needs {need}. Clear the field so the launcher picks Java itself.",
  "Could not access “{path}”: {reason}",
  "The archive “{name}” is damaged. Run the file check.",
  "Settings database error: {reason}",
  "The system password store is unavailable: {reason}",
  "Could not install the mod loader: {reason}",
  "This modpack is for Minecraft {mc}, and the profile uses {version}. Install it as a new profile.",
  "This modpack needs {need}, and the profile uses {have}. Install it as a new profile.",
  "“{name}” has no map or schematic inside.",
  "Could not unpack “{name}”. Download the file again.",
  "Could not move the world to the trash: {reason}",
  "Missing mod: {name}",
  "A mod could not hook into the game: {name}",
  "the description of version {id}",
];
const PATTERNS = TEMPLATES.map((key) => {
  const names: string[] = [];
  const source = key
    .replace(/[.*+?^$()|[\]\\]/g, "\\$&")
    .replace(/\{(\w+)\}/g, (_, name: string) => (names.push(name), "([\\s\\S]+?)"));
  return { key, names, re: new RegExp(`^${source}$`) };
});

/** Переклад тексту з ядра; незнайомий лишається як є. */
export function tx(text: string): string {
  if (Object.prototype.hasOwnProperty.call(uk, text)) return t(text as Key);
  for (const { key, names, re } of PATTERNS) {
    const m = re.exec(text);
    if (m) return t(key, Object.fromEntries(names.map((n, i) => [n, tx(m[i + 1])])));
  }
  return text;
}
