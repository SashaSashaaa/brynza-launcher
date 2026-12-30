import { expect, it } from "vitest";
import { faceAt, faces, flood, mirror } from "./skin";

it("розгортка не має накладань, а дзеркало оборотне", () => {
  for (const slim of [false, true]) {
    const list = faces(slim);
    const used = new Set<number>();
    for (const f of list)
      for (let y = f.y; y < f.y + f.h; y++)
        for (let x = f.x; x < f.x + f.w; x++) {
          expect(used.has(y * 64 + x)).toBe(false);
          used.add(y * 64 + x);
          expect(x < 64 && y < 64).toBe(true);
          const m = mirror(list, x, y, f.layer)!;
          expect(mirror(list, ...m, f.layer)).toEqual([x, y]);
        }
    expect(used.size).toBe(slim ? 3136 : 3264);
  }
  const list = faces(false);
  expect(mirror(list, 44, 20, "base")).toEqual([39, 52]);
  expect(faceAt(list, 63, 63, "base")).toBeUndefined();
});

it("заливка лишається в межах грані", () => {
  const f = faceAt(faces(false), 8, 8, "base")!;
  const px = new Uint8ClampedArray(64 * 64 * 4);
  expect(flood(px, f, 8, 8).length).toBe(64);
  px[(10 * 64 + 10) * 4] = 5;
  expect(flood(px, f, 8, 8).length).toBe(63);
});
