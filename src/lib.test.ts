import { describe, expect, it } from "vitest";
import { filterVersions, gigabytes, kindLabel, megabytes, nicknameError, percent } from "./lib";

const v = (id: string, kind: string, installed = false) => ({ id, kind, installed, releaseTime: "" });

describe("нік", () => {
  it("приймає ті самі ніки, що й ядро", () => {
    for (const ok of ["abc", "Taras_2026", "a234567890123456", " Taras "]) expect(nicknameError(ok)).toBeNull();
    for (const bad of ["", "ab", "a2345678901234567", "Тарас", "a b c"]) expect(nicknameError(bad)).not.toBeNull();
  });
});

describe("список версій", () => {
  const all = [v("1.21", "release"), v("24w14a", "snapshot"), v("23w01a", "snapshot", true), v("b1.7.3", "old_beta")];
  const ids = (o: object) =>
    filterVersions(all, { query: "", snapshots: false, old: false, ...o }).map((x) => x.id);
  it("ховає снапшоти, але лишає завантажені", () => expect(ids({})).toEqual(["1.21", "23w01a"]));
  it("вмикає типи окремо", () => {
    expect(ids({ snapshots: true })).toEqual(["1.21", "24w14a", "23w01a"]);
    expect(ids({ old: true })).toEqual(["1.21", "23w01a", "b1.7.3"]);
  });
  it("шукає", () => expect(ids({ query: "1.2" })).toEqual(["1.21"]));
});

it("розрізняє найдавніші епохи", () => {
  const label = (id: string) => kindLabel({ id, kind: "old_alpha" });
  expect(["a1.2.6", "inf-20100618", "c0.30_01c", "rd-132211"].map(label)).toEqual([
    "Альфа",
    "Infdev",
    "Classic",
    "Pre-Classic",
  ]);
});

it("форматує числа", () => {
  expect(megabytes(1.5 * 1024 * 1024)).toBe("1,5");
  expect(gigabytes(2048)).toBe("2 ГБ");
  expect(gigabytes(2560)).toBe("2,5 ГБ");
  const p = { stage: "", doneFiles: 0, totalFiles: 0, doneBytes: 0, totalBytes: 0 };
  expect(percent(p)).toBeNull();
  expect(percent({ ...p, doneBytes: 1, totalBytes: 3 })).toBe(33);
});
