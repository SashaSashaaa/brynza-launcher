import { useCallback, useEffect, useRef, useState } from "react";
import { api, type Entry, type Hit, type Kind } from "../api";
import { CATEGORIES } from "../categories";
import { useApp } from "../ctx";
import { compact, errorText, percent } from "../lib";
import { useQueue } from "../queue";
import { Downloads } from "./Downloads";
import { Confirm, GetButton, Icon, InstancePicker, Tabs } from "./ui";

type Installed = Exclude<Kind, "modpack">;
type Tab = "installed" | Installed;
const GROUPS: [Installed, string][] = [
  ["mod", "Моди"],
  ["resourcepack", "Ресурспаки"],
  ["shader", "Шейдери"],
];
const FEW = 7;

export function Mods() {
  const { inst, phase, act, queue } = useApp();
  const { jobs } = useQueue(queue);
  const [tab, setTab] = useState<Tab>("installed");
  const [items, setItems] = useState<Entry[]>([]);
  const [updates, setUpdates] = useState<string[] | null>(null);
  const [only, setOnly] = useState<Installed | "all">("all");
  const [scrolled, setScrolled] = useState(false);
  const head = useRef<HTMLElement>(null);
  const id = inst?.id;
  const current = useRef(id);
  current.current = id;
  const load = useCallback(async () => {
    if (!id) return;
    const list = await api.content(id);
    if (current.current === id) setItems(list);
  }, [id]);
  useEffect(() => {
    setUpdates(null);
    setItems([]);
    void act(load);
    if (id)
      void api.icons(id).then(
        (fresh) => (fresh ? load() : undefined),
        () => {},
      );
  }, [id, load, act]);
  const finished = jobs.filter((j) => j.instance === id && j.state === "done").length;
  useEffect(() => {
    if (finished) void load().catch(() => {});
  }, [finished, load]);
  useEffect(() => {
    if (!head.current) return;
    const o = new IntersectionObserver(([e]) => setScrolled(!e.isIntersecting));
    o.observe(head.current);
    return () => o.disconnect();
  }, [id]);
  if (!inst || !id) return <p className="empty">Спершу створи профіль.</p>;
  const busy = phase !== "idle";
  const change = (job: () => Promise<unknown>, done?: string) =>
    void act(async () => {
      await job();
      await load();
    }, done);
  const groups = GROUPS.map(([kind, name]) => ({ kind, name, list: items.filter((e) => e.kind === kind) })).filter(
    (g) => g.list.length,
  );
  const shown = groups.some((g) => g.kind === only) ? only : "all";
  return (
    <>
      {scrolled && (
        <div className="dl-dock">
          <Downloads slim />
        </div>
      )}
      <header className="head fixed" ref={head}>
        <h1>Моди</h1>
        <Downloads />
        <InstancePicker />
      </header>
      <Tabs
        label="Розділ"
        value={tab}
        onChange={setTab}
        options={[
          ["installed", "Установлені"],
          ["mod", "Знайти моди"],
          ["resourcepack", "Ресурспаки"],
          ["shader", "Шейдери"],
        ]}
      />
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
                onClick={() => {
                  queue.add({
                    key: `${id}/updates`,
                    instance: id,
                    title: `Оновлення: ${updates.length}`,
                    iconUrl: null,
                    run: () => api.updateAll(id),
                  });
                  setUpdates(null);
                }}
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
          {groups.length > 1 && (
            <div className="chips" role="group" aria-label="Показати">
              {[{ kind: "all" as const, name: "Усе", list: items }, ...groups].map((g) => (
                <button key={g.kind} type="button" aria-pressed={shown === g.kind} onClick={() => setOnly(g.kind)}>
                  {g.name} <b>{g.list.length}</b>
                </button>
              ))}
            </div>
          )}
          {items.length === 0 && <p className="empty">У цьому профілі ще нічого не встановлено.</p>}
          {groups
            .filter((g) => shown === "all" || shown === g.kind)
            .map((g) => (
              <section key={g.kind} className="group" aria-label={g.name}>
                <h2>
                  {g.name} <span>{g.list.length}</span>
                </h2>
                <ul className="rows">
                  {g.list.map((e) => (
                    <li key={e.file} className={e.enabled ? "" : "off"}>
                      <Icon url={e.iconUrl} />
                      <div className="grow">
                        <strong>{e.title}</strong>
                        <span>{e.file}</span>
                      </div>
                      <button className="ghost" disabled={busy} onClick={() => change(() => api.toggle(id, e))}>
                        {e.enabled ? "Вимкнути" : "Увімкнути"}
                      </button>
                      <Confirm
                        ask="Точно видалити?"
                        disabled={busy}
                        onYes={() => change(() => api.removeContent(id, e))}
                      >
                        Видалити
                      </Confirm>
                    </li>
                  ))}
                </ul>
              </section>
            ))}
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
            queue.add({
              key: `${id}/${h.projectId}`,
              instance: id,
              title: h.title,
              iconUrl: h.iconUrl,
              run: () => api.install(id, h.projectId, tab),
            })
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
  const { phase, queue } = useApp();
  const { jobs, progress } = useQueue(queue);
  const [query, setQuery] = useState("");
  const [picked, setPicked] = useState<string[]>([]);
  const [all, setAll] = useState(false);
  const [hits, setHits] = useState<Hit[] | null>(null);
  const [total, setTotal] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const turn = useRef(0);
  const fetch = useCallback(
    async (offset: number) => {
      const mine = ++turn.current;
      try {
        const r = await api.search(id, kind, query, picked, offset);
        if (mine !== turn.current) return;
        setHits((o) => (offset ? [...(o ?? []), ...r.hits] : r.hits));
        setTotal(r.total);
        setError(null);
      } catch (e) {
        if (mine === turn.current) setError(errorText(e));
      }
    },
    [id, kind, query, picked],
  );
  useEffect(() => {
    const t = window.setTimeout(() => void fetch(0), 300);
    return () => {
      turn.current++;
      window.clearTimeout(t);
    };
  }, [fetch]);
  const categories = CATEGORIES[kind];
  const visible = categories.filter(([c], i) => all || i < FEW || picked.includes(c));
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
      <div className="chips" role="group" aria-label="Категорії">
        <button type="button" aria-pressed={!picked.length} onClick={() => setPicked([])}>
          Усі
        </button>
        {visible.map(([c, name]) => (
          <button
            key={c}
            type="button"
            aria-pressed={picked.includes(c)}
            onClick={() => setPicked((p) => (p.includes(c) ? p.filter((x) => x !== c) : [...p, c]))}
          >
            {name}
          </button>
        ))}
        {categories.length > FEW && (
          <button type="button" className="chips-more" aria-expanded={all} onClick={() => setAll(!all)}>
            {all ? "Згорнути" : "Більше категорій"}
          </button>
        )}
      </div>
      {error && <p className="empty">{error}</p>}
      {!hits && !error && <p className="empty">Шукаю…</p>}
      {hits?.length === 0 && <p className="empty">Нічого не знайдено. Спробуй іншу назву або менше категорій.</p>}
      <ul className="rows">
        {hits?.map((h) => {
          const key = `${id}/${h.projectId}`;
          const job = jobs.find((j) => j.key === key);
          const state =
            job?.state === "run" || job?.state === "wait"
              ? job.state
              : have.has(h.projectId) || job?.state === "done"
                ? "ok"
                : job
                  ? "retry"
                  : "get";
          return (
            <li key={h.projectId}>
              <Icon url={h.iconUrl} />
              <div className="grow">
                <strong>{h.title}</strong>
                <span>{h.description}</span>
                <span>
                  {h.author} · {compact(h.downloads)} завантажень
                </span>
              </div>
              <GetButton
                state={state}
                title={h.title}
                pct={state === "run" && progress ? percent(progress) : null}
                disabled={kind === "modpack" && phase !== "idle"}
                onGet={() => onInstall(h)}
                onCancel={() => queue.cancel(key)}
              />
            </li>
          );
        })}
      </ul>
      {hits && hits.length < total && (
        <button className="ghost more" onClick={() => void fetch(hits.length)}>
          Показати ще
        </button>
      )}
    </>
  );
}
