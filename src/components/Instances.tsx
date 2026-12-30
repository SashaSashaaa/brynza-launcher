import { useEffect, useState } from "react";
import { api, type Hit, type Instance, type Loader } from "../api";
import { useApp } from "../ctx";
import { errorText, filterVersions, formatTime, gigabytes, kindLabel, LOADERS } from "../lib";
import { Hits } from "./Mods";
import { Confirm, Loading } from "./ui";

const EMPTY: Instance = {
  id: "",
  name: "",
  versionId: "",
  loader: null,
  loaderVersion: null,
  memoryMb: null,
  lastPlayed: null,
};

export function Instances() {
  const { instances, inst, change, reload, phase, work, act, list, go } = useApp();
  const [edit, setEdit] = useState<Instance | null>(null);
  const [packs, setPacks] = useState(false);
  const imported = async (project: string | null) => {
    const i = await work(() => api.importPack(project), "Модпак установлено.");
    if (i) {
      await reload();
      change({ instanceId: i.id });
      setPacks(false);
    }
  };
  if (phase === "working")
    return (
      <div className="launch">
        <Loading />
      </div>
    );
  if (edit) return <Editor start={edit} onClose={() => setEdit(null)} />;
  if (packs)
    return (
      <>
        <header className="head">
          <h1>Модпаки</h1>
          <button className="ghost" onClick={() => void imported(null)}>
            З файлу .mrpack
          </button>
          <button className="ghost" onClick={() => setPacks(false)}>
            Назад
          </button>
        </header>
        <Hits kind="modpack" id={null} have={new Set()} onInstall={(h: Hit) => void imported(h.projectId)} />
      </>
    );
  return (
    <>
      <header className="head">
        <h1>Профілі</h1>
        <button className="ghost" onClick={() => setPacks(true)}>
          Модпаки
        </button>
        <button className="block small" onClick={() => setEdit({ ...EMPTY, versionId: list?.latest.release ?? "" })}>
          Новий профіль
        </button>
      </header>
      <ul className="rows">
        {instances.map((i) => (
          <li key={i.id} className={i.id === inst?.id ? "picked" : ""}>
            <button
              className="grow"
              onClick={() => {
                change({ instanceId: i.id });
                go("play");
              }}
            >
              <strong>{i.name}</strong>
              <span>
                {i.versionId}
                {i.loader && ` · ${LOADERS[i.loader]} ${i.loaderVersion}`}
                {i.lastPlayed ? ` · ${formatTime(i.lastPlayed)}` : ""}
              </span>
            </button>
            <button className="ghost" onClick={() => setEdit(i)}>
              Змінити
            </button>
            <button
              className="ghost"
              onClick={() =>
                void act(async () => {
                  await api.copyInstance(i.id);
                  await reload();
                }, "Копію створено.")
              }
            >
              Копіювати
            </button>
            <button className="ghost" onClick={() => void act(() => api.exportPack(i.id))}>
              Експорт
            </button>
            <Confirm
              ask="Разом зі світами?"
              disabled={phase !== "idle"}
              onYes={() =>
                void act(async () => {
                  await api.deleteInstance(i.id);
                  await reload();
                }, "Профіль переміщено в кошик.")
              }
            >
              Видалити
            </Confirm>
          </li>
        ))}
      </ul>
    </>
  );
}

function Editor({ start, onClose }: { start: Instance; onClose: () => void }) {
  const { settings, change, list, listError, reload, act, info } = useApp();
  const [i, setI] = useState(start);
  const [query, setQuery] = useState("");
  const [builds, setBuilds] = useState<string[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const set = (p: Partial<Instance>) => setI((o) => ({ ...o, ...p }));

  useEffect(() => {
    setBuilds(null);
    setError(null);
    if (!i.loader || !i.versionId) return;
    let live = true;
    api.loaderVersions(i.loader, i.versionId).then(
      (b) => {
        if (!live) return;
        setBuilds(b);
        setI((o) => ({
          ...o,
          loaderVersion: o.loaderVersion && b.includes(o.loaderVersion) ? o.loaderVersion : (b[0] ?? null),
        }));
      },
      (e) => live && setError(errorText(e)),
    );
    return () => void (live = false);
  }, [i.loader, i.versionId]);

  const versions = list
    ? filterVersions(list.versions, { query, snapshots: settings.showSnapshots, old: settings.showOld })
    : [];
  const ready = i.versionId && (!i.loader || i.loaderVersion);
  return (
    <>
      <header className="head">
        <h1>{start.id ? "Змінити профіль" : "Новий профіль"}</h1>
        <button className="ghost" onClick={onClose}>
          Скасувати
        </button>
        <button
          className="block small"
          disabled={!ready}
          onClick={() =>
            void act(async () => {
              const s = await api.saveInstance({
                ...i,
                name: i.name.trim() || [i.versionId, i.loader && LOADERS[i.loader]].filter(Boolean).join(" "),
              });
              await reload();
              change({ instanceId: s.id });
              onClose();
            })
          }
        >
          Зберегти
        </button>
      </header>
      <div className="split">
        <div className="settings">
          <div className="field">
            <label htmlFor="i-name">Назва</label>
            <input
              id="i-name"
              value={i.name}
              maxLength={60}
              placeholder="Наприклад, Виживання"
              onChange={(e) => set({ name: e.target.value })}
            />
          </div>
          <div className="field">
            <label htmlFor="i-loader">Завантажувач модів</label>
            <select
              id="i-loader"
              value={i.loader ?? ""}
              onChange={(e) => set({ loader: (e.target.value || null) as Loader | null, loaderVersion: null })}
            >
              <option value="">Без модів</option>
              {Object.entries(LOADERS).map(([id, name]) => (
                <option key={id} value={id}>
                  {name}
                </option>
              ))}
            </select>
            {i.loader &&
              (builds?.length ? (
                <select
                  aria-label="Версія завантажувача"
                  value={i.loaderVersion ?? ""}
                  onChange={(e) => set({ loaderVersion: e.target.value })}
                >
                  {builds.map((b) => (
                    <option key={b}>{b}</option>
                  ))}
                </select>
              ) : (
                <span className={error || builds ? "note bad" : "note"}>
                  {error ?? (builds ? `${LOADERS[i.loader]} не підтримує ${i.versionId}.` : "Шукаю версії…")}
                </span>
              ))}
          </div>
          <div className="field">
            <label className="check">
              <input
                type="checkbox"
                checked={i.memoryMb !== null}
                onChange={(e) => set({ memoryMb: e.target.checked ? settings.memoryMb : null })}
              />
              Окрема пам'ять{i.memoryMb ? `: ${gigabytes(i.memoryMb)}` : ""}
            </label>
            {i.memoryMb !== null && (
              <input
                type="range"
                aria-label="Пам'ять"
                min={1024}
                max={Math.max(2048, Math.min(32768, Math.floor(info.totalMemoryMb / 512) * 512))}
                step={512}
                value={i.memoryMb}
                onChange={(e) => set({ memoryMb: Number(e.target.value) })}
              />
            )}
          </div>
          {start.id && i.versionId !== start.versionId && (
            <p className="note bad">
              Світи оновляться до нової версії й можуть не відкритися в старій. Спершу зроби копію в розділі «Світи».
            </p>
          )}
        </div>
        <div className="pick">
          <input
            type="search"
            aria-label="Пошук версії"
            placeholder="Версія, наприклад 1.12.2"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
          />
          <div className="row">
            <label className="check">
              <input
                type="checkbox"
                checked={settings.showSnapshots}
                onChange={(e) => change({ showSnapshots: e.target.checked })}
              />
              Снапшоти
            </label>
            <label className="check">
              <input
                type="checkbox"
                checked={settings.showOld}
                onChange={(e) => change({ showOld: e.target.checked })}
              />
              Бета, альфа й давніші
            </label>
          </div>
          {listError && <p className="note bad">{listError}</p>}
          <ul className="versions">
            {versions.map((v) => (
              <li key={v.id}>
                <button aria-pressed={v.id === i.versionId} onClick={() => set({ versionId: v.id })}>
                  <strong>{v.id}</strong>
                  <span>{kindLabel(v)}</span>
                  <span className="state">{v.installed ? "Завантажено" : ""}</span>
                </button>
              </li>
            ))}
          </ul>
        </div>
      </div>
    </>
  );
}
