import { useState } from "react";
import type { Settings, VersionList } from "../api";
import { filterVersions, formatDate, kindLabel } from "../lib";

interface Props {
  list: VersionList | null;
  error: string | null;
  retry: () => void;
  settings: Settings;
  change: (patch: Partial<Settings>) => void;
  selected: string | null;
  onSelect: (id: string) => void;
}

export function Versions({ list, error, retry, settings, change, selected, onSelect }: Props) {
  const [query, setQuery] = useState("");
  const found = list
    ? filterVersions(list.versions, { query, snapshots: settings.showSnapshots, old: settings.showOld })
    : [];
  return (
    <>
      <header className="head">
        <h1>Версії</h1>
        <input
          type="search"
          aria-label="Пошук версії"
          placeholder="Наприклад, 1.12.2"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <label className="check">
          <input
            type="checkbox"
            checked={settings.showSnapshots}
            onChange={(e) => change({ showSnapshots: e.target.checked })}
          />
          Снапшоти
        </label>
        <label className="check">
          <input type="checkbox" checked={settings.showOld} onChange={(e) => change({ showOld: e.target.checked })} />
          Бета, альфа й давніші
        </label>
      </header>
      {error && (
        <p className="empty">
          {error}{" "}
          <button className="link" onClick={retry}>
            Спробувати ще раз
          </button>
        </p>
      )}
      {!list && !error && <p className="empty">Завантажую список версій…</p>}
      {list && found.length === 0 && (
        <p className="empty">Нічого не знайдено. Спробуй інший номер або ввімкни інші типи.</p>
      )}
      <ul className="versions">
        {found.map((v) => (
          <li key={v.id}>
            <button aria-pressed={v.id === selected} onClick={() => onSelect(v.id)}>
              <strong>{v.id}</strong>
              <span>{kindLabel(v)}</span>
              <span>{formatDate(v.releaseTime)}</span>
              <span className="state">
                {v.installed ? "Завантажено" : v.id === list?.latest.release ? "Найновіша" : ""}
              </span>
            </button>
          </li>
        ))}
      </ul>
    </>
  );
}
