import { afterEach, describe, expect, it } from "vitest";
import { CATEGORIES } from "./categories";
import { LANGS, setLang, t, TEMPLATES, tx } from "./i18n";
import { de } from "./locales/de";
import { pl } from "./locales/pl";
import { ru } from "./locales/ru";
import { uk, type Key } from "./locales/uk";

const RUST = import.meta.glob<string>(["../crates/core/src/*.rs", "../src-tauri/src/*.rs"], {
  query: "?raw",
  import: "default",
  eager: true,
});
const holes = (s: string) => (s.match(/\{\w+\}/g) ?? []).sort().join();
const keys = Object.keys(uk) as Key[];
afterEach(() => setLang("en"));

it("переклади мають ті самі підстановки", () => {
  for (const dict of [uk, ru, pl, de]) for (const k of keys) expect(holes(dict[k]), k).toBe(holes(k));
});

describe("ядро", () => {
  it("кожне повідомлення має переклад", () => {
    const call =
      /(?:Error::(?:Other|Auth|Archive)\(\s*(?:format!\(\s*)?|parse\(\s*&?(?:format!\()?|bad\(&?(?:format!\()?|broken\(|#\[error\(\s*|Err\((?:format!\()?|ok_or\(|Ok\((?:format!\()?|ensure\(|say\(|stage: |what: |=> |note\([^"]*"WARN",\s*|text: format!\()"([^"]+)"/g;
    const found = Object.entries(RUST).flatMap(([file, s]) =>
      [...s.split("#[cfg(test)]")[0].matchAll(call)].map((m) => [file, m[1]] as const),
    );
    expect(found.length).toBeGreaterThan(90);
    setLang("uk");
    const missing = found.filter(
      ([, m]) => /[A-Za-z]{3,} [a-z]/.test(m) && !/[а-яі]/.test(tx(m.replace(/\{\w*\}/g, "0"))),
    );
    expect(missing).toEqual([]);
  });
  it("поради мають переклад", () => {
    const rules = Object.entries(RUST).find(([f]) => f.endsWith("diagnostics.rs"))![1];
    const list = [...rules.matchAll(/^ {8}"([^"]+)",$/gm)].map((m) => m[1].replace("$1", "sodium"));
    expect(list.length).toBe(32);
    setLang("uk");
    for (const s of list) expect(tx(s), s).toMatch(/[а-яі]/);
  });
  it("підставляє й перекладає вкладене", () => {
    setLang("uk");
    expect(tx("Could not read the Modrinth response: EOF\nline 1")).toBe(
      "Не вдалося прочитати відповідь Modrinth: EOF\nline 1",
    );
    expect(tx("There is no build of “sodium” for fabric 1.21.1.")).toBe("Немає збірки «sodium» для fabric 1.21.1.");
    expect(tx("panic: x")).toBe("panic: x");
    for (const k of TEMPLATES) expect(tx(k.replace(/\{\w+\}/g, "7")), k).toMatch(/[а-яі]/);
  });
});

it("категорії мають переклад", () => {
  for (const [, name] of Object.values(CATEGORIES).flat())
    if (!/^\d+x\+?$|^PBR$/.test(name)) expect(keys, name).toContain(name);
});

it("мова за замовчуванням і запасна — англійська", () => {
  expect(t("Settings")).toBe("Settings");
  for (const [id] of LANGS) {
    setLang(id);
    expect(t("{n} more", { n: 3 })).toContain("3");
  }
  setLang("xx" as "en");
  expect(t("Settings")).toBe("Settings");
});
