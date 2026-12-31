import type { Page } from "../ctx";

const COLORS: Record<string, string> = {
  O: "#f5a742", o: "#a8641c", Y: "#ffd98a", B: "#9c6a3c", A: "#c48c52", b: "#5e3b22",
  G: "#7fb27a", L: "#b4dcaa", g: "#4f7a50", C: "#f0d9ac", c: "#c9a873", K: "#edeaf2",
  P: "#4a3a78", R: "#d9695a", r: "#93392f", S: "#5f9fd0", T: "#b5dcf2", s: "#38658f",
  k: "#a7a1b5", d: "#5d586b",
};
const SPRITES: Partial<Record<Page, string>> = {
  play: `
............
..OO........
..OOOO......
..OOOOOO....
..OOOOOOOO..
..OYYOOOOOOo
..OYYOOOOOoo
..OOOOOOoo..
..OOOOoo....
..OOoo......
..oo........
............`,
  instances: `
............
.BBBBBBBBBB.
BAAAAAAAAAAb
BABBBBBBBBbb
BABBBBBBBBbb
bbbbbYYbbbbb
BAAAAOOAAAAb
BABBBooBBBbb
BABBBBBBBBbb
BABBBBBBBBbb
.bbbbbbbbbb.
............`,
  mods: `
....GG......
...GLLG.....
...GLGG.....
GGGGGGGGG...
GLLLGGGGG...
GLGGGGGGGGG.
GGGGGGGGGGLG
GGGGGGGGGGGg
GGGGGGGGGgg.
GGGGGGGGg...
GGGggGGGg...
ggg..gggg...`,
  skins: `
.bbbbbbbbbb.
.bBBBBBBBBb.
.bBBBBBBBBb.
.bBCCCCCCBb.
.bCCCCCCCCb.
.CKPCCCCKPC.
.CKPCCCCKPC.
.CCCCccCCCC.
.CCRCCCCRCC.
.CCCPPPPCCC.
.cCCCCCCCCc.
..cccccccc..`,
  worlds: `
....GGGG....
..GGLLGGSS..
.SGLGGGSSSS.
.SGGGGSSSGS.
SSSGGSSSGGGs
STSSGSSSGLGs
STSSSSSSGGGs
SSSSGGSSSGSs
.SSGLGGSSSs.
.sSGGGGSSss.
..ssGGSsss..
....ssss....`,
  journal: `
............
.RRRRRRRRRr.
.RrRRRRRRRr.
.RrRYYYYYRr.
.RrRYRRRYRr.
.RrRYYYYYRr.
.RrRRRRRRRr.
.RrRRRRRRRr.
.RrRRRRRRRr.
.RrKKKKKKKr.
.rrkkkkkkkr.
..rrrrrrrrr.`,
  settings: `
.....kk.....
.kk.KKKk.kk.
.kKKKKKKKKk.
..KKKKKKKK..
..KKKddKKKk.
kKKKd..dKKKk
kKKKd..dKKKk
..KKKddKKKk.
..KKKKKKKK..
.kKKKKKKKKk.
.kk.kKKk.kk.
.....kk.....`,
};

export function NavIcon({ id }: { id: Page }) {
  const paths: Record<string, string> = {};
  (SPRITES[id] ?? "")
    .trim()
    .split("\n")
    .forEach((row, y) => [...row].forEach((c, x) => c !== "." && (paths[c] = `${paths[c] ?? ""}M${x} ${y}h1v1h-1z`)));
  return (
    <svg className="nav-icon" viewBox="0 0 12 12" width={24} height={24} shapeRendering="crispEdges" aria-hidden="true">
      {Object.entries(paths).map(([c, d]) => (
        <path key={c} d={d} fill={COLORS[c]} />
      ))}
    </svg>
  );
}
