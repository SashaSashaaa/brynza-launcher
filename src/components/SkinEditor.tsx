import { useCallback, useEffect, useMemo, useRef, useState, type PointerEvent } from "react";
import { api, type Skin } from "../api";
import { useApp } from "../ctx";
import { faceAt, faces, flood, loadImage, mirror, skinCanvas, type Face, type Layer } from "../skin";
import { Skin3D } from "./Skin3D";
import { Confirm } from "./ui";
import { t } from "../i18n";
import type { Key } from "../locales/uk";

type Tool = "pencil" | "eraser" | "fill" | "pick";
const TOOLS: [Tool, Key, string][] = [
  ["pencil", "Pencil", "B"],
  ["eraser", "Eraser", "E"],
  ["fill", "Fill", "G"],
  ["pick", "Eyedropper", "I"],
];
const PALETTE = [
  "#1b1a21",
  "#4a4558",
  "#a7a1b5",
  "#ffffff",
  "#5b3a29",
  "#8a5a3b",
  "#c68f65",
  "#f2c9a0",
  "#7a1f2b",
  "#d9423f",
  "#f5a742",
  "#ffe08a",
  "#2f6b3c",
  "#6fbf4b",
  "#1f6f78",
  "#4fc3c7",
  "#23408e",
  "#4f86e8",
  "#6b3fa0",
  "#c77dd8",
  "#e86fa0",
  "#8c7a4f",
  "#33243a",
  "#d8d2c0",
];
const HISTORY = 100;

export function SkinEditor({ skin, onClose }: { skin: Skin | null; onClose: (id?: string) => void }) {
  const { act } = useApp();
  const src = useMemo(skinCanvas, []);
  const ctx = useMemo(() => src.getContext("2d", { willReadFrequently: true })!, [src]);
  const view = useRef<HTMLCanvasElement>(null);
  const undo = useRef<ImageData[]>([]);
  const redo = useRef<ImageData[]>([]);
  const last = useRef<[number, number] | null>(null);
  const [tick, setTick] = useState(0);
  const [tool, setTool] = useState<Tool>("pencil");
  const [color, setColor] = useState("#d9423f");
  const [layer, setLayer] = useState<Layer>("base");
  const [both, setBoth] = useState(true);
  const [sym, setSym] = useState(false);
  const [zoom, setZoom] = useState(9);
  const [slim, setSlim] = useState(skin?.slim ?? false);
  const [name, setName] = useState(skin?.name ?? "");
  const [tags, setTags] = useState(skin?.tags ?? "");
  const [hover, setHover] = useState<Face["part"] | "">("");
  const list = useMemo(() => faces(slim), [slim]);
  const bump = () => setTick((t) => t + 1);

  const snapshot = useCallback(() => {
    undo.current = [...undo.current.slice(1 - HISTORY), ctx.getImageData(0, 0, 64, 64)];
    redo.current = [];
  }, [ctx]);
  const step = useCallback(
    (from: typeof undo, to: typeof undo) => {
      const img = from.current.pop();
      if (!img) return;
      to.current.push(ctx.getImageData(0, 0, 64, 64));
      ctx.putImageData(img, 0, 0);
      bump();
    },
    [ctx],
  );

  const load = useCallback(
    async (image: string) => {
      const img = await loadImage(image);
      snapshot();
      ctx.clearRect(0, 0, 64, 64);
      ctx.drawImage(img, 0, 0);
      bump();
    },
    [ctx, snapshot],
  );
  const blank = useCallback(() => {
    snapshot();
    ctx.clearRect(0, 0, 64, 64);
    ctx.fillStyle = "#d8d2c0";
    faces(slim)
      .filter((f) => f.layer === "base")
      .forEach((f) => ctx.fillRect(f.x, f.y, f.w, f.h));
    bump();
  }, [ctx, slim, snapshot]);
  useEffect(() => {
    if (skin) void act(() => load(skin.image)).then(() => (undo.current = []));
    else {
      blank();
      undo.current = [];
    }
  }, []);

  useEffect(() => {
    const c = view.current!;
    const v = c.getContext("2d")!;
    c.width = c.height = 64 * zoom;
    v.imageSmoothingEnabled = false;
    for (const f of list) {
      const active = f.layer === layer;
      for (let y = f.y; y < f.y + f.h; y++)
        for (let x = f.x; x < f.x + f.w; x++) {
          v.fillStyle = (x + y) % 2 ? "#34313e" : "#3d3a48";
          v.fillRect(x * zoom, y * zoom, zoom, zoom);
        }
      v.globalAlpha = active ? 1 : both ? 0.35 : 0;
      v.drawImage(src, f.x, f.y, f.w, f.h, f.x * zoom, f.y * zoom, f.w * zoom, f.h * zoom);
      v.globalAlpha = 1;
      v.strokeStyle = active ? "#f5a742" : "#4a4558";
      v.strokeRect(f.x * zoom + 0.5, f.y * zoom + 0.5, f.w * zoom - 1, f.h * zoom - 1);
    }
  }, [tick, zoom, layer, both, list, src]);

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.target instanceof HTMLInputElement) return;
      if ((e.ctrlKey || e.metaKey) && e.code === "KeyZ") {
        e.preventDefault();
        step(...((e.shiftKey ? [redo, undo] : [undo, redo]) as [typeof undo, typeof undo]));
        return;
      }
      const t = !e.ctrlKey && !e.metaKey && TOOLS.find(([, , k]) => e.code === `Key${k}`);
      if (t) setTool(t[0]);
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  }, [step]);

  const cell = (e: PointerEvent): [number, number] => {
    const r = view.current!.getBoundingClientRect();
    return [Math.floor(((e.clientX - r.left) / r.width) * 64), Math.floor(((e.clientY - r.top) / r.height) * 64)];
  };
  const dot = (x: number, y: number) => {
    const put = (px: number, py: number) => {
      ctx.clearRect(px, py, 1, 1);
      if (tool !== "eraser") {
        ctx.fillStyle = color;
        ctx.fillRect(px, py, 1, 1);
      }
    };
    if (!faceAt(list, x, y, layer)) return;
    put(x, y);
    const m = sym && mirror(list, x, y, layer);
    if (m) put(...m);
  };
  const line = ([x0, y0]: [number, number], [x1, y1]: [number, number]) => {
    const n = Math.max(Math.abs(x1 - x0), Math.abs(y1 - y0), 1);
    for (let i = 0; i <= n; i++) dot(Math.round(x0 + ((x1 - x0) * i) / n), Math.round(y0 + ((y1 - y0) * i) / n));
  };
  const down = (e: PointerEvent) => {
    if (e.button !== 0) return;
    const p = cell(e);
    const f = faceAt(list, ...p, layer);
    if (!f) return;
    if (tool === "pick") {
      const [r, g, b, a] = ctx.getImageData(...p, 1, 1).data;
      if (a) setColor("#" + [r, g, b].map((c) => c.toString(16).padStart(2, "0")).join(""));
      setTool("pencil");
      return;
    }
    snapshot();
    if (tool === "fill") flood(ctx.getImageData(0, 0, 64, 64).data, f, ...p).forEach((q) => dot(...q));
    else {
      e.currentTarget.setPointerCapture(e.pointerId);
      last.current = p;
      dot(...p);
    }
    bump();
  };
  const move = (e: PointerEvent) => {
    const p = cell(e);
    setHover(faceAt(list, ...p, layer)?.part ?? "");
    if (!last.current) return;
    line(last.current, p);
    last.current = p;
    bump();
  };
  const template = (s: boolean) =>
    void act(async () => {
      const t = await api.skinTemplate(s);
      setSlim(s);
      await load(`data:image/png;base64,${t}`);
    });
  const save = () =>
    void act(async () =>
      onClose(
        await api.saveSkin({ id: skin?.id ?? null, name, tags, slim, png: src.toDataURL("image/png").split(",")[1] }),
      ),
    );

  return (
    <>
      <header className="head">
        <h1>{t("Editor")}</h1>
        <input
          aria-label={t("Skin name")}
          placeholder={t("Name")}
          value={name}
          maxLength={60}
          onChange={(e) => setName(e.target.value)}
        />
        <input
          aria-label={t("Tags")}
          placeholder={t("Tags")}
          value={tags}
          maxLength={100}
          onChange={(e) => setTags(e.target.value)}
        />
        {undo.current.length ? (
          <Confirm ask={t("Without saving?")} onYes={() => onClose()}>
            {t("Close")}
          </Confirm>
        ) : (
          <button className="ghost" onClick={() => onClose()}>
            {t("Close")}
          </button>
        )}
        <button className="block small" onClick={save}>
          {t("Save")}
        </button>
      </header>
      <div className="row bar">
        {TOOLS.map(([id, label, k]) => (
          <button
            key={id}
            className="ghost"
            aria-pressed={tool === id}
            title={t("Key {key}", { key: k })}
            onClick={() => setTool(id)}
          >
            {t(label)}
          </button>
        ))}
        <button className="ghost" disabled={!undo.current.length} onClick={() => step(undo, redo)}>
          {t("Undo")}
        </button>
        <button className="ghost" disabled={!redo.current.length} onClick={() => step(redo, undo)}>
          {t("Redo")}
        </button>
        <label className="check">
          <input type="checkbox" checked={sym} onChange={(e) => setSym(e.target.checked)} />
          {t("Mirror")}
        </label>
        <label className="check">
          {t("Zoom")}
          <input type="range" min={5} max={24} value={zoom} onChange={(e) => setZoom(Number(e.target.value))} />
        </label>
        <span className="note">{hover && t(hover)}</span>
      </div>
      <div className="split editor">
        <div className="board">
          <canvas
            ref={view}
            onPointerDown={down}
            onPointerMove={move}
            onPointerUp={() => (last.current = null)}
            onPointerCancel={() => (last.current = null)}
            aria-label={t("Skin canvas, 64 by 64")}
          />
        </div>
        <aside>
          <Skin3D image={src} slim={slim} tick={tick} />
          <div className="palette">
            {PALETTE.map((c) => (
              <button
                key={c}
                style={{ background: c }}
                aria-label={t("Color {color}", { color: c })}
                aria-pressed={c === color}
                onClick={() => {
                  setColor(c);
                  if (tool !== "fill") setTool("pencil");
                }}
              />
            ))}
          </div>
          <label className="check">
            {t("Custom color")}
            <input type="color" value={color} onChange={(e) => setColor(e.target.value)} />
          </label>
          <select aria-label={t("Layer")} value={layer} onChange={(e) => setLayer(e.target.value as Layer)}>
            <option value="base">{t("Layer: body")}</option>
            <option value="overlay">{t("Layer: clothes and hair")}</option>
          </select>
          <label className="check">
            <input type="checkbox" checked={both} onChange={(e) => setBoth(e.target.checked)} />
            {t("Show the other layer")}
          </label>
          <select
            aria-label={t("Model")}
            value={slim ? "slim" : "classic"}
            onChange={(e) => setSlim(e.target.value === "slim")}
          >
            <option value="classic">Classic</option>
            <option value="slim">Slim</option>
          </select>
          <div className="row">
            <button className="ghost" onClick={blank}>
              {t("Blank")}
            </button>
            <button className="ghost" onClick={() => template(false)}>
              Steve
            </button>
            <button className="ghost" onClick={() => template(true)}>
              Alex
            </button>
          </div>
        </aside>
      </div>
    </>
  );
}
