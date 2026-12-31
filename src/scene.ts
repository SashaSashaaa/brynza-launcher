/** Піксельний краєвид, унікальний для кожної версії: зерно — її назва. */
export const SCENE_W = 192;
export const SCENE_H = 64;

type Theme = {
  sky: string[];
  stars: [string, string];
  /** Диск і плями; null — без місяця. */
  moon: [string, string] | null;
  /** Верх, тіло, темні блоки. */
  far: [string, string, string];
  near: [string, string, string];
  plant: "tree" | "spruce" | "cactus" | "fungus" | "chorus";
  /** Стовбур, крона, верх крони, тінь. */
  leaf: [string, string, string, string];
};
const DUSK: Omit<Theme, "sky"> = {
  stars: ["#f3e6c8", "#8d86a6"],
  moon: ["#f0dfb8", "#d3bf98"],
  far: ["#5b4d6c", "#463b58", "#3f354f"],
  near: ["#4f6a52", "#2b2a36", "#24232e"],
  plant: "tree",
  leaf: ["#3a2c2e", "#2f4a3f", "#3c5c4b", "#263d35"],
};
const dusk = (...sky: string[]): Theme => ({ ...DUSK, sky });

export const SCENES = {
  sunset: dusk("#1d1b2c", "#33294a", "#5a3a5e", "#96505c", "#d9805a"),
  lagoon: dusk("#17202e", "#22344a", "#34566a", "#5f8583", "#b9b58a"),
  lilac: dusk("#1b1926", "#2c2540", "#473464", "#74507f", "#b7809a"),
  dawn: dusk("#191d29", "#273046", "#46496a", "#80657c", "#cf9a80"),
  snow: {
    sky: ["#16202f", "#20344a", "#2c5560", "#4a8a80", "#9fc4c0"],
    stars: ["#ffffff", "#9db4cc"],
    moon: ["#eef4f8", "#c4d2de"],
    far: ["#c3d3e2", "#5f7590", "#546982"],
    near: ["#e6eef5", "#3a4860", "#323f55"],
    plant: "spruce",
    leaf: ["#33292c", "#274842", "#dfe9f1", "#1f3b37"],
  },
  desert: {
    sky: ["#262035", "#4b2f4c", "#8a4650", "#c9704f", "#eda963"],
    stars: ["#ffe9c4", "#a58aa0"],
    moon: ["#ffe2a0", "#eebf78"],
    far: ["#c07a50", "#8f5444", "#814a3e"],
    near: ["#dcb377", "#6d4c40", "#614338"],
    plant: "cactus",
    leaf: ["#3f6b45", "#3f6b45", "#5a8a57", "#2f5437"],
  },
  nether: {
    sky: ["#1c0b10", "#351018", "#571a1c", "#8a2e20", "#cf5a24"],
    stars: ["#ffb347", "#c2461f"],
    moon: null,
    far: ["#6b2429", "#4a171e", "#3e1219"],
    near: ["#8e2b2b", "#2c1116", "#230c11"],
    plant: "fungus",
    leaf: ["#4a2030", "#8c1f24", "#b2332c", "#6b161c"],
  },
  end: {
    sky: ["#0d0a14", "#130f1e", "#1b1529", "#241b36", "#2f2345"],
    stars: ["#e9d8ff", "#6d5a8c"],
    moon: null,
    far: ["#8d8a6b", "#5d5a4c", "#524f43"],
    near: ["#dedfa6", "#77755a", "#6a684f"],
    plant: "chorus",
    leaf: ["#6d4c74", "#8a628f", "#c9a3cc", "#5a3d61"],
  },
} satisfies Record<string, Theme>;
export type Scene = keyof typeof SCENES;
const AUTO: Scene[] = ["sunset", "lagoon", "lilac", "dawn"];

/** Прямокутники рослини від верху блока: x, y, ширина, висота, колір із `leaf`. */
const PLANTS: Record<Theme["plant"], [number, number, number, number, 0 | 1 | 2 | 3][]> = {
  tree: [
    [1, -7, 2, 7, 0],
    [-4, -14, 12, 8, 1],
    [-2, -17, 8, 3, 2],
    [-4, -8, 4, 2, 3],
  ],
  spruce: [
    [1, -4, 2, 4, 0],
    [-4, -8, 12, 4, 1],
    [-4, -9, 12, 1, 2],
    [-2, -13, 8, 4, 1],
    [-2, -14, 8, 1, 2],
    [0, -18, 4, 4, 1],
    [0, -19, 4, 1, 2],
    [-4, -5, 4, 1, 3],
  ],
  cactus: [
    [0, -12, 4, 12, 1],
    [0, -12, 4, 1, 2],
    [-4, -8, 4, 2, 1],
    [-4, -10, 2, 2, 2],
    [4, -6, 4, 2, 1],
    [6, -9, 2, 3, 2],
    [0, -11, 1, 11, 3],
  ],
  fungus: [
    [1, -9, 2, 9, 0],
    [-4, -14, 12, 5, 1],
    [-2, -16, 8, 2, 2],
    [-4, -10, 3, 3, 3],
    [5, -10, 3, 2, 3],
  ],
  chorus: [
    [1, -11, 2, 11, 0],
    [-3, -8, 4, 2, 0],
    [3, -6, 4, 2, 0],
    [-4, -12, 3, 4, 1],
    [5, -10, 3, 4, 1],
    [0, -14, 4, 3, 2],
  ],
};

function random(seed: string): () => number {
  let h = 2166136261;
  for (const c of seed) h = Math.imul(h ^ c.charCodeAt(0), 16777619);
  return () => {
    h = Math.imul(h ^ (h >>> 15), 2246822507);
    h = Math.imul(h ^ (h >>> 13), 3266489909);
    return ((h ^= h >>> 16) >>> 0) / 4294967296;
  };
}

export function drawScene(ctx: CanvasRenderingContext2D, seed: string, scene?: string | null) {
  const rnd = random(seed);
  const auto = AUTO[Math.floor(rnd() * AUTO.length)];
  const theme: Theme = SCENES[scene && scene in SCENES ? (scene as Scene) : auto];
  const { sky, moon, plant, leaf } = theme;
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
    rect(Math.floor(rnd() * SCENE_W), Math.floor(rnd() * 24), 1, 1, theme.stars[rnd() > 0.7 ? 0 : 1]);
  }
  const mx = 118 + Math.floor(rnd() * 50);
  const my = 6 + Math.floor(rnd() * 8);
  if (moon) {
    rect(mx, my, 10, 10, moon[0]);
    rect(mx + 2, my + 2, 2, 2, moon[1]);
    rect(mx + 6, my + 5, 2, 3, moon[1]);
  }

  // Рельєф із кубів 4×4: дальній хребет і ближній берег.
  const ridge = (base: number, rise: number, [top, body, dark]: Theme["far"]) => {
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
  ridge(40, 8, theme.far);
  const near = ridge(52, 4, theme.near);

  // Кілька рослин і один ліхтар.
  for (let i = 2; i < near.length - 2; i += 5 + Math.floor(rnd() * 6)) {
    const [x, y] = [i * 4, near[i]];
    PLANTS[plant].forEach(([dx, dy, w, h, c]) => rect(x + dx, y + dy, w, h, leaf[c]));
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
