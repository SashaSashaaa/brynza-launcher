"""Малює логотип: піксельний брусок бринзи 32×32. Запуск: python3 tools/logo.py"""
from pathlib import Path

N = 32
g = {}
def put(x, y, c): g[x, y] = c

# Плитка зі зрізаними кутами
for y in range(2, 30):
    for x in range(2, 30):
        cut = min(x - 2, 29 - x) + min(y - 2, 29 - y)
        if cut >= 3:
            put(x, y, "#3b2f57" if y < 21 else "#2e2545")
for x, y in [(6, 7), (25, 6), (23, 9), (8, 12), (27, 13), (5, 16)]:
    put(x, y, "#f5a742" if x % 2 else "#8a78b5")

# Ізометричний брусок: верх, ліва й права грані
CX, TOP, HALF, H = 16, 7, 10, 11
for x in range(CX - HALF, CX + HALF):
    d = (CX - 1 - x) if x < CX else (x - CX)      # відстань від центру
    up, low = TOP + d // 2, TOP + HALF - 1 - d // 2
    for y in range(up, low + 1):
        put(x, y, "#fff9e6")
    for y in range(low + 1, low + 1 + H):
        put(x, y, "#f3e2b8" if x < CX else "#d3b27a")
    put(x, low + 1, "#fffdf5" if x < CX else "#e6cb95")
    put(x, low + H, "#d9bf8c" if x < CX else "#b08d58")

def hole(cells, dark, rim):
    for x, y in cells: put(x, y, dark)
    x, y = cells[-1]
    put(x, y + 1, rim)

# Дірки на верхній і правій гранях
hole([(12, 12), (13, 12), (13, 13), (12, 13)], "#e2c88f", "#fffdf5")
hole([(21, 11), (22, 11)], "#e2c88f", "#fffdf5")
hole([(23, 17), (24, 17), (23, 18), (24, 18)], "#9a7443", "#e6cb95")
hole([(18, 24), (19, 24), (18, 25)], "#9a7443", "#e6cb95")
hole([(20, 19)], "#9a7443", "#e6cb95")

# Мордочка на лівій грані
for x, y in [(8, 18), (8, 19), (13, 20), (13, 21)]: put(x, y, "#33243a")
for x, y in [(9, 22), (10, 23), (11, 24), (12, 24), (13, 23)]: put(x, y, "#33243a")
for x, y in [(7, 21), (15, 23)]: put(x, y, "#f0a08a")

# Гілочка кропу зверху
for x, y in [(17, 10), (17, 9), (17, 8), (18, 7), (18, 6), (18, 5)]: put(x, y, "#4f8f52")
for x, y in [(16, 8), (15, 7), (19, 8), (20, 7), (17, 5), (16, 4), (19, 5), (20, 4), (18, 4), (18, 3)]: put(x, y, "#86c66f")

rects = "".join(f'<rect x="{x}" y="{y}" width="1" height="1" fill="{c}"/>' for (x, y), c in sorted(g.items()))
svg = f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {N} {N}" shape-rendering="crispEdges">{rects}</svg>\n'
root = Path(__file__).resolve().parent.parent
for out in ("src-tauri/app-icon.svg", "src/assets/logo.svg"):
    (root / out).write_text(svg)
