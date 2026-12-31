export type Layer = "base" | "overlay";
export type Face = { part: Part; side: string; layer: Layer; x: number; y: number; w: number; h: number };

type Part = "Head" | "Body" | "Right arm" | "Left arm" | "Right leg" | "Left leg";
const PARTS: [Part, [number, number], [number, number], [number, number, number]][] = [
  ["Head", [0, 0], [32, 0], [8, 8, 8]],
  ["Body", [16, 16], [16, 32], [8, 12, 4]],
  ["Right arm", [40, 16], [40, 32], [4, 12, 4]],
  ["Left arm", [32, 48], [48, 48], [4, 12, 4]],
  ["Right leg", [0, 16], [0, 32], [4, 12, 4]],
  ["Left leg", [16, 48], [0, 48], [4, 12, 4]],
];

export function faces(slim: boolean): Face[] {
  return PARTS.flatMap(([part, base, over, [bw, h, d]]) => {
    const w = slim && part.includes("arm") ? 3 : bw;
    return (
      [
        ["base", base],
        ["overlay", over],
      ] as const
    ).flatMap(([layer, [u, v]]) =>
      (
        [
          ["top", u + d, v, w, d],
          ["bottom", u + d + w, v, w, d],
          ["right", u, v + d, d, h],
          ["front", u + d, v + d, w, h],
          ["left", u + d + w, v + d, d, h],
          ["back", u + 2 * d + w, v + d, w, h],
        ] as const
      ).map(([side, x, y, fw, fh]) => ({ part, side, layer, x, y, w: fw, h: fh })),
    );
  });
}

export const faceAt = (list: Face[], x: number, y: number, layer: Layer) =>
  list.find((f) => f.layer === layer && x >= f.x && x < f.x + f.w && y >= f.y && y < f.y + f.h);

const swap = (s: string, a: string, b: string) =>
  s.startsWith(a) ? b + s.slice(a.length) : s.startsWith(b) ? a + s.slice(b.length) : s;

export function mirror(list: Face[], x: number, y: number, layer: Layer): [number, number] | null {
  const f = faceAt(list, x, y, layer);
  if (!f) return null;
  const part = swap(f.part, "Right", "Left");
  const side = swap(f.side, "right", "left");
  const m = list.find((o) => o.layer === layer && o.part === part && o.side === side);
  return m ? [m.x + m.w - 1 - (x - f.x), m.y + (y - f.y)] : null;
}

/** Заливка не виходить за межі однієї грані. */
export function flood(px: Uint8ClampedArray, f: Face, x: number, y: number): [number, number][] {
  const at = (cx: number, cy: number) => px.slice((cy * 64 + cx) * 4, (cy * 64 + cx) * 4 + 4).join();
  const from = at(x, y);
  const seen = new Set<number>();
  const out: [number, number][] = [];
  const queue: [number, number][] = [[x, y]];
  while (queue.length) {
    const [cx, cy] = queue.pop()!;
    const k = cy * 64 + cx;
    if (cx < f.x || cy < f.y || cx >= f.x + f.w || cy >= f.y + f.h || seen.has(k) || at(cx, cy) !== from) continue;
    seen.add(k);
    out.push([cx, cy]);
    queue.push([cx + 1, cy], [cx - 1, cy], [cx, cy + 1], [cx, cy - 1]);
  }
  return out;
}

export function loadImage(src: string): Promise<HTMLImageElement> {
  return new Promise((ok, no) => {
    const i = new Image();
    i.onload = () => ok(i);
    i.onerror = () => no(new Error("Could not read the image."));
    i.src = src;
  });
}

export function skinCanvas(): HTMLCanvasElement {
  const c = document.createElement("canvas");
  c.width = c.height = 64;
  return c;
}

export function drawFront(ctx: CanvasRenderingContext2D, img: CanvasImageSource, slim: boolean) {
  ctx.clearRect(0, 0, 16, 32);
  ctx.imageSmoothingEnabled = false;
  const a = slim ? 3 : 4;
  const spots: Record<Part, [number, number]> = {
    Head: [4, 0],
    Body: [4, 8],
    "Right arm": [4 - a, 8],
    "Left arm": [12, 8],
    "Right leg": [4, 20],
    "Left leg": [8, 20],
  };
  for (const f of faces(slim))
    if (f.side === "front") ctx.drawImage(img, f.x, f.y, f.w, f.h, ...spots[f.part], f.w, f.h);
}
