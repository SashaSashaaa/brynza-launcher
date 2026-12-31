import { useEffect, useState, type ReactNode } from "react";
import { api } from "../api";
import { useApp } from "../ctx";
import { megabytes, percent } from "../lib";

const CELLS = 32;

export function Loading() {
  const { progress: p } = useApp();
  const pct = p && percent(p);
  const lit = pct == null ? 0 : Math.round((pct / 100) * CELLS);
  return (
    <div className="loading">
      <div className="loading-head">
        <span>{p?.stage ?? "Готуюся"}</span>
        {p && pct != null && (
          <span className="num">
            {megabytes(p.doneBytes)} з {megabytes(p.totalBytes)} МБ
          </span>
        )}
      </div>
      <div
        className={pct == null ? "cells wait" : "cells"}
        role="progressbar"
        aria-label={p?.stage ?? "Підготовка"}
        aria-valuenow={pct ?? undefined}
      >
        {Array.from({ length: CELLS }, (_, i) => (
          <i key={i} className={i < lit ? "on" : ""} />
        ))}
      </div>
      <button type="button" className="link" onClick={() => void api.cancel()}>
        Скасувати
      </button>
    </div>
  );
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
  const [sure, setSure] = useState(false);
  useEffect(() => {
    if (!sure) return;
    const t = window.setTimeout(() => setSure(false), 4000);
    return () => window.clearTimeout(t);
  }, [sure]);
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
}: {
  value: T;
  options: [T, string][];
  onChange: (v: T) => void;
  label: string;
}) {
  return (
    <div className="tabs" role="group" aria-label={label}>
      {options.map(([id, name]) => (
        <button key={id} type="button" aria-pressed={value === id} onClick={() => onChange(id)}>
          {name}
        </button>
      ))}
    </div>
  );
}

export function InstancePicker() {
  const { instances, inst, change } = useApp();
  return (
    <select aria-label="Профіль" value={inst?.id ?? ""} onChange={(e) => change({ instanceId: e.target.value })}>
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
  get: "M4 0h2v4h2v1H7v1H6v1H4V6H3V5H2V4h2zM1 8h8v2H1z",
  ok: "M8 1h2v2H9v1H8v1H7v1H6v1H5v1H3V7H2V6H1V4h2v1h1v1h1V5h1V4h1V3h1z",
  retry: "M3 1h4v1H3zM7 2h1V0h2v5H5V3h2zM2 2h1v1H2zM1 3h1v4H1zM2 7h1v1H2zM3 8h4v1H3zM7 7h1v1H7z",
  wait: "M2 0h6v2H7v2H6v2h1v2h1v2H2V8h1V6h1V4H3V2H2z",
};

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
  const text = { get: "Установити", ok: "Установлено", retry: "Повторити", wait: "У черзі", run: `${pct ?? 0}%` }[
    state
  ];
  return (
    <button
      type="button"
      className={`get ${state}`}
      disabled={disabled || state === "ok"}
      aria-label={`${title}: ${active ? `${text}, скасувати` : text}`}
      title={active ? "Скасувати" : undefined}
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
