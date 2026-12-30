import { useCallback, useEffect, useState } from "react";
import { api, type Entry, type Hit, type Kind } from "../api";
import { useApp } from "../ctx";
import { compact, errorText } from "../lib";
import { Confirm, InstancePicker, Loading, Tabs } from "./ui";

type Tab = "installed" | Exclude<Kind, "modpack">;
const NAMES = { mod: "Мод", resourcepack: "Ресурси", shader: "Шейдер", modpack: "Модпак" };

export function Mods() {
  const { inst, phase, work, act } = useApp();
  const [tab, setTab] = useState<Tab>("installed");
  const [items, setItems] = useState<Entry[]>([]);
  const [updates, setUpdates] = useState<string[] | null>(null);
  const id = inst?.id;
  const load = useCallback(async () => {
    if (id) setItems(await api.content(id));
  }, [id]);
  useEffect(() => {
    setUpdates(null);
    void act(load);
  }, [load]);
  if (!inst || !id) return <p className="empty">Спершу створи профіль.</p>;
  const busy = phase !== "idle";
  const change = (job: () => Promise<unknown>, done?: string) =>
    void act(async () => {
      await job();
      await load();
    }, done);
  return (
    <>
      <header className="head">
        <h1>Моди</h1>
        <InstancePicker />
      </header>
      <Tabs
        label="Розділ"
        value={tab}
        onChange={setTab}
        options={[
          ["installed", "Установлені"],
          ["mod", "Знайти моди"],
          ["shader", "Шейдери"],
          ["resourcepack", "Ресурспаки"],
        ]}
      />
      {phase === "working" && (
        <div className="launch">
          <Loading />
        </div>
      )}
      {tab === "installed" ? (
        <>
          <div className="row bar">
            <button className="ghost" disabled={busy} onClick={() => change(() => api.addFiles(id))}>
              Додати файл
            </button>
            {updates?.length ? (
              <button
                className="ghost"
                disabled={busy}
                onClick={() =>
                  void work(() => api.updateAll(id), "Моди оновлено.").then(() => {
                    setUpdates(null);
                    void act(load);
                  })
                }
              >
                Оновити все ({updates.length})
              </button>
            ) : (
              <button
                className="ghost"
                disabled={busy || !items.length}
                onClick={() => void act(async () => setUpdates(await api.updates(id)))}
              >
                Перевірити оновлення
              </button>
            )}
            {updates && <span className="note">{updates.length ? updates.join(", ") : "Усе найновіше."}</span>}
          </div>
          {items.length === 0 && <p className="empty">У цьому профілі ще нічого не встановлено.</p>}
          <ul className="rows">
            {items.map((e) => (
              <li key={e.kind + e.file} className={e.enabled ? "" : "off"}>
                <div className="grow">
                  <strong>{e.title}</strong>
                  <span>
                    {NAMES[e.kind]} · {e.file}
                  </span>
                </div>
                <button className="ghost" disabled={busy} onClick={() => change(() => api.toggle(id, e))}>
                  {e.enabled ? "Вимкнути" : "Увімкнути"}
                </button>
                <Confirm ask="Точно видалити?" disabled={busy} onYes={() => change(() => api.removeContent(id, e))}>
                  Видалити
                </Confirm>
              </li>
            ))}
          </ul>
        </>
      ) : tab === "mod" && !inst.loader ? (
        <p className="empty">
          Цей профіль без завантажувача модів. Вибери інший або додай Fabric, Quilt, Forge чи NeoForge в розділі
          «Профілі».
        </p>
      ) : (
        <Hits
          key={tab + id}
          kind={tab}
          id={id}
          have={new Set(items.map((e) => e.projectId ?? ""))}
          onInstall={(h) =>
            void work(() => api.install(id, h.projectId, tab), `${h.title}: встановлено.`).then(() => act(load))
          }
        />
      )}
    </>
  );
}

export function Hits({
  kind,
  id,
  have,
  onInstall,
}: {
  kind: Kind;
  id: string | null;
  have: Set<string>;
  onInstall: (h: Hit) => void;
}) {
  const { phase } = useApp();
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<Hit[] | null>(null);
  const [total, setTotal] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const fetch = useCallback(
    async (offset: number, live: () => boolean) => {
      try {
        const r = await api.search(id, kind, query, offset);
        if (!live()) return;
        setHits((o) => (offset ? [...(o ?? []), ...r.hits] : r.hits));
        setTotal(r.total);
        setError(null);
      } catch (e) {
        if (live()) setError(errorText(e));
      }
    },
    [id, kind, query],
  );
  useEffect(() => {
    let live = true;
    const t = window.setTimeout(() => void fetch(0, () => live), 300);
    return () => {
      live = false;
      window.clearTimeout(t);
    };
  }, [fetch]);
  return (
    <>
      <div className="bar">
        <input
          type="search"
          aria-label="Пошук на Modrinth"
          placeholder="Пошук на Modrinth"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      </div>
      {error && <p className="empty">{error}</p>}
      {!hits && !error && <p className="empty">Шукаю…</p>}
      {hits?.length === 0 && <p className="empty">Для цієї версії гри нічого не знайдено.</p>}
      <ul className="rows">
        {hits?.map((h) => (
          <li key={h.projectId}>
            {h.iconUrl ? (
              <img src={h.iconUrl} width={44} height={44} alt="" loading="lazy" />
            ) : (
              <i className="noicon" />
            )}
            <div className="grow">
              <strong>{h.title}</strong>
              <span>{h.description}</span>
              <span>
                {h.author} · {compact(h.downloads)} завантажень
              </span>
            </div>
            <button className="ghost" disabled={phase !== "idle" || have.has(h.projectId)} onClick={() => onInstall(h)}>
              {have.has(h.projectId) ? "Установлено" : "Установити"}
            </button>
          </li>
        ))}
      </ul>
      {hits && hits.length < total && (
        <button className="ghost more" onClick={() => void fetch(hits.length, () => true)}>
          Показати ще
        </button>
      )}
    </>
  );
}
