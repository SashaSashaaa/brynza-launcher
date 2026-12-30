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
