/** Піксельний краєвид, унікальний для кожної версії: зерно — її назва. */
export const SCENE_W = 192;
export const SCENE_H = 64;

const DUSKS = [
  ["#1d1b2c", "#33294a", "#5a3a5e", "#96505c", "#d9805a"],
  ["#17202e", "#22344a", "#34566a", "#5f8583", "#b9b58a"],
  ["#1b1926", "#2c2540", "#473464", "#74507f", "#b7809a"],
  ["#191d29", "#273046", "#46496a", "#80657c", "#cf9a80"],
];

function random(seed: string): () => number {
  let h = 2166136261;
  for (const c of seed) h = Math.imul(h ^ c.charCodeAt(0), 16777619);
  return () => {
    h = Math.imul(h ^ (h >>> 15), 2246822507);
    h = Math.imul(h ^ (h >>> 13), 3266489909);
    return ((h ^= h >>> 16) >>> 0) / 4294967296;
  };
}

export function drawScene(ctx: CanvasRenderingContext2D, seed: string) {
  const rnd = random(seed);
  const sky = DUSKS[Math.floor(rnd() * DUSKS.length)];
  const rect = (x: number, y: number, w: number, h: number, c: string) => {
    ctx.fillStyle = c;
    ctx.fillRect(x, y, w, h);
  };

  // Небо смугами, з «дизерингом» на межах.
  const band = 11;
  sky.forEach((c, i) => {
    rect(0, i * band, SCENE_W, SCENE_H, c);
    if (i > 0) for (let x = i % 2; x < SCENE_W; x += 2) rect(x, i * band - 1, 1, 1, c);
  });
  for (let i = 0; i < 46; i++) {
    rect(Math.floor(rnd() * SCENE_W), Math.floor(rnd() * 24), 1, 1, rnd() > 0.7 ? "#f3e6c8" : "#8d86a6");
  }
  const mx = 118 + Math.floor(rnd() * 50);
  const my = 6 + Math.floor(rnd() * 8);
  rect(mx, my, 10, 10, "#f0dfb8");
  rect(mx + 2, my + 2, 2, 2, "#d3bf98");
  rect(mx + 6, my + 5, 2, 3, "#d3bf98");

  // Рельєф із кубів 4×4: дальній хребет і ближній берег.
  const ridge = (base: number, rise: number, top: string, body: string, dark: string) => {
    let h = base;
    const heights: number[] = [];
    for (let x = 0; x < SCENE_W; x += 4) {
      const r = rnd();
      if (r < 0.3) h -= 4;
      else if (r > 0.7) h += 4;
      h = Math.max(base - rise, Math.min(base + rise, h));
      heights.push(h);
      rect(x, h, 4, SCENE_H - h, body);
      rect(x, h, 4, 1, top);
      for (let y = h + 4; y < SCENE_H; y += 4) if (rnd() > 0.72) rect(x, y, 4, 4, dark);
    }
    return heights;
  };
  ridge(40, 8, "#5b4d6c", "#463b58", "#3f354f");
  const near = ridge(52, 4, "#4f6a52", "#2b2a36", "#24232e");

  // Кілька дерев і один ліхтар.
  for (let i = 2; i < near.length - 2; i += 5 + Math.floor(rnd() * 6)) {
    const [x, y] = [i * 4, near[i]];
    rect(x + 1, y - 7, 2, 7, "#3a2c2e");
    rect(x - 4, y - 14, 12, 8, "#2f4a3f");
    rect(x - 2, y - 17, 8, 3, "#3c5c4b");
    rect(x - 4, y - 8, 4, 2, "#263d35");
  }
  const li = 26 + Math.floor(rnd() * 6);
  const [lx, ly] = [li * 4, near[li]];
  ctx.globalAlpha = 0.16;
  rect(lx - 6, ly - 14, 16, 14, "#f5a742");
  rect(lx - 3, ly - 11, 10, 11, "#f5a742");
  ctx.globalAlpha = 1;
  rect(lx + 1, ly - 5, 2, 5, "#2a2028");
  rect(lx, ly - 9, 4, 4, "#f5a742");
  rect(lx + 1, ly - 8, 2, 2, "#fff0c4");
}
