import { useEffect, useRef, useState, type ReactNode } from "react";
import { api } from "../api";
import { useApp } from "../ctx";
import { megabytes, percent } from "../lib";
import { drawScene, SCENE_H, SCENE_W } from "../scene";
import { t, tx } from "../i18n";

const CELLS = 32;

export function Loading() {
  const { progress: p } = useApp();
  const pct = p && percent(p);
  const lit = pct == null ? 0 : Math.round((pct / 100) * CELLS);
  return (
    <div className="loading">
      <div className="loading-head">
        <span>{p ? tx(p.stage) : t("Getting ready")}</span>
        {p && pct != null && (
          <span className="num">
            {t("{done} of {total} MB", { done: megabytes(p.doneBytes), total: megabytes(p.totalBytes) })}
          </span>
        )}
      </div>
      <div
        className={pct == null ? "cells wait" : "cells"}
        role="progressbar"
        aria-label={p ? tx(p.stage) : t("Getting ready")}
        aria-valuenow={pct ?? undefined}
      >
        {Array.from({ length: CELLS }, (_, i) => (
          <i key={i} className={i < lit ? "on" : ""} />
        ))}
      </div>
      <button type="button" className="link" onClick={() => void api.cancel()}>
        {t("Cancel")}
      </button>
    </div>
  );
}

function useSure() {
  const [sure, setSure] = useState(false);
  useEffect(() => {
    if (!sure) return;
    const timer = window.setTimeout(() => setSure(false), 4000);
    return () => window.clearTimeout(timer);
  }, [sure]);
  return [sure, setSure] as const;
}

export function Confirm({
  children,
  ask,
  onYes,
  disabled,
}: {
  children: ReactNode;
  ask: string;
  onYes: () => void;
  disabled?: boolean;
}) {
  const [sure, setSure] = useSure();
  return (
    <button
      type="button"
      className={sure ? "ghost danger" : "ghost"}
      disabled={disabled}
      onClick={() => {
        setSure(!sure);
        if (sure) onYes();
      }}
    >
      {sure ? ask : children}
    </button>
  );
}

export function Tabs<T extends string>({
  value,
  options,
  onChange,
  label,
  off,
}: {
  value: T;
  options: [T, string][];
  /** Чому варіант недоступний; порожній рядок — недоступний без пояснення. */
  off?: (v: T) => string | null;
  onChange: (v: T) => void;
  label: string;
}) {
  return (
    <div className="tabs" role="group" aria-label={label}>
      {options.map(([id, name]) => (
        <button
          key={id}
          type="button"
          aria-pressed={value === id}
          disabled={(off?.(id) ?? null) !== null}
          title={off?.(id) || undefined}
          onClick={() => onChange(id)}
        >
          {name}
        </button>
      ))}
    </div>
  );
}

export function InstancePicker() {
  const { instances, inst, change } = useApp();
  return (
    <select aria-label={t("Profile")} value={inst?.id ?? ""} onChange={(e) => change({ instanceId: e.target.value })}>
      {instances.map((i) => (
        <option key={i.id} value={i.id}>
          {i.name}
        </option>
      ))}
    </select>
  );
}

export function Icon({ url, size = 44 }: { url: string | null; size?: number }) {
  const [broken, setBroken] = useState<string | null>(null);
  return url && broken !== url ? (
    <img className="icon" src={url} width={size} height={size} alt="" loading="lazy" onError={() => setBroken(url)} />
  ) : (
    <svg className="icon" width={size} height={size} viewBox="0 0 12 12" shapeRendering="crispEdges" aria-hidden>
      <path d="M3 3h6v1H3zM3 4h1v5H3zM8 4h1v5H8zM4 8h4v1H4zM5 5h2v2H5z" />
    </svg>
  );
}

const GLYPHS = {
  edit: "M7 0h2v1h1v2H9v1H8V3H7V2H6V1h1zM5 2h1v1h1v1h1v1H7v1H6v1H5v1H4v1H3v1H0V7h1V6h1V5h1V4h1V3h1z",
  copy: "M0 0h7v2H6V1H1v5h1v1H0zM3 3h7v7H3zM4 4v5h5V4z",
  export: "M4 0h2v1h1v1h1v1H6v4H4V3H2V2h1V1h1zM0 6h1v3h8V6h1v4H0z",
  trash: "M3 0h4v1h3v2H0V1h3zM1 4h8v6H1zM3 5v4h1V5zM6 5v4h1V5z",
  power: "M4 0h2v5H4zM1 2h2v1H2v4h1v1h4V7h1V3H7V2h2v1h1v4H9v1H8v1H7v1H3V9H2V8H1V7H0V3h1z",
  save: "M0 0h8v1h1v1h1v8H0zM2 1v3h5V1zM2 6v3h6V6z",
  get: "M4 0h2v4h2v1H7v1H6v1H4V6H3V5H2V4h2zM1 8h8v2H1z",
  ok: "M8 1h2v2H9v1H8v1H7v1H6v1H5v1H3V7H2V6H1V4h2v1h1v1h1V5h1V4h1V3h1z",
  retry: "M3 1h4v1H3zM7 2h1V0h2v5H5V3h2zM2 2h1v1H2zM1 3h1v4H1zM2 7h1v1H2zM3 8h4v1H3zM7 7h1v1H7z",
  wait: "M2 0h6v2H7v2H6v2h1v2h1v2H2V8h1V6h1V4H3V2H2z",
};

/** Дія-іконка з підписом при наведенні; `ask` — перше натискання лише перепитує. */
export function Act({
  icon,
  label,
  ask,
  on,
  disabled,
  onClick,
}: {
  icon: keyof typeof GLYPHS;
  label: string;
  ask?: string;
  on?: boolean;
  disabled?: boolean;
  onClick: () => void;
}) {
  const [sure, setSure] = useSure();
  const tip = sure ? ask : label;
  return (
    <button
      type="button"
      className={`act${sure ? " danger" : ""}${on ? " on" : ""}`}
      disabled={disabled}
      aria-label={tip}
      onClick={() => {
        if (ask) setSure(!sure);
        if (!ask || sure) onClick();
      }}
    >
      <svg width="20" height="20" viewBox="0 0 10 10" shapeRendering="crispEdges" fillRule="evenodd" aria-hidden>
        <path d={GLYPHS[icon]} />
      </svg>
      <span className="tip" aria-hidden>
        {tip}
      </span>
    </button>
  );
}

/** Кнопка встановлення; ширина стала, тож рядок не стрибає між станами. */
export function GetButton({
  state,
  pct,
  title,
  disabled,
  onGet,
  onCancel,
}: {
  state: "get" | "ok" | "retry" | "wait" | "run";
  pct?: number | null;
  title: string;
  disabled?: boolean;
  onGet: () => void;
  onCancel?: () => void;
}) {
  const active = state === "wait" || state === "run";
  const text = { get: t("Install"), ok: t("Installed"), retry: t("Retry"), wait: t("Queued"), run: `${pct ?? 0}%` }[
    state
  ];
  return (
    <button
      type="button"
      className={`get ${state}`}
      disabled={disabled || state === "ok"}
      aria-label={active ? t("{title}: {state}, cancel", { title, state: text }) : `${title}: ${text}`}
      title={active ? t("Cancel") : undefined}
      onClick={active ? onCancel : onGet}
    >
      {state === "run" && <i style={{ width: `${pct ?? 0}%` }} />}
      {state !== "run" && (
        <svg width="14" height="14" viewBox="0 0 10 10" shapeRendering="crispEdges" aria-hidden>
          <path d={GLYPHS[state]} />
        </svg>
      )}
      <span>{text}</span>
    </button>
  );
}

export function SceneView({ seed, scene }: { seed: string; scene?: string | null }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    const ctx = canvas.current?.getContext("2d");
    if (ctx) drawScene(ctx, seed, scene);
  }, [seed, scene]);
  return <canvas ref={canvas} width={SCENE_W} height={SCENE_H} aria-hidden />;
}
