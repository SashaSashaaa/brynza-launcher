import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, type Entry, type Hit, type Instance, type Kind, type Links, type Pack } from "../api";
import { CATEGORIES } from "../categories";
import { useApp, type Ctx } from "../ctx";
import { compact, errorText, percent } from "../lib";
import { useQueue } from "../queue";
import { Downloads } from "./Downloads";
import { Act, GetButton, Icon, InstancePicker, Tabs } from "./ui";
import { t, tx } from "../i18n";
import type { Key } from "../locales/uk";

type Installed = Exclude<Kind, "modpack">;
type Tab = "installed" | Kind;
const GROUPS: [Installed, Key][] = [
  ["mod", "Mods"],
  ["resourcepack", "Resource packs"],
  ["shader", "Shaders"],
];
const FEW = 7;
const NO_LINKS: Links = { needs: {}, wrong: [], packs: [] };

/** Модпак у наявний профіль: моди додаються до тих, що вже є. */
export const packJob = (id: string, h: Hit, reload: () => Promise<void>) => ({
  key: `${id}/${h.projectId}`,
  instance: id,
  title: h.title,
  iconUrl: h.iconUrl,
  run: async () => {
    if (!(await api.importPack(h.projectId, id))) return "cancelled" as const;
    await reload();
    return "done" as const;
  },
});

/** Замінює моди, зроблені для іншої версії гри. */
export const fitJob = (i: Instance, act: Ctx["act"]) => ({
  key: `${i.id}/fit`,
  instance: i.id,
  title: t("Matching mods to {version}", { version: i.versionId }),
  iconUrl: null,
  run: async () => {
    const off = await api.fit(i.id);
    if (!off) return "cancelled" as const;
    void act(
      async () => {},
      off.length
        ? t("Mods now match {version}. Turned off, no build for this version: {list}.", {
            version: i.versionId,
            list: off.join(", "),
          })
        : t("Mods now match {version}.", { version: i.versionId }),
    );
    return "done" as const;
  },
});

type Removable = { ask: string; remove: () => void };

/** Модпаки профілю та їх видалення; `after` — оновити те, що показано поруч. */
export function usePacks(id: string | null, after?: () => Promise<void>) {
  const { act, queue } = useApp();
  const { jobs } = useQueue(queue);
  const [packs, setPacks] = useState<Pack[]>([]);
  const current = useRef(id);
  current.current = id;
  const mine = jobs.filter((j) => j.instance === id);
  const finished = mine.filter((j) => j.state === "done").length;
  /** Поки щось установлюється, невідомо, які моди ще знадобляться. */
  const locked = mine.some((j) => j.state === "wait" || j.state === "run");
  const load = useCallback(async () => {
    const list = id ? await api.packs(id) : [];
    if (current.current === id) setPacks(list);
  }, [id]);
  useEffect(() => setPacks([]), [id]);
  useEffect(() => void load().catch(() => {}), [load, finished]);
  const remove = (p: Pack) => {
    let kept: string[] = [];
    void act(
      async () => {
        if (!id) return;
        try {
          kept = await api.removePack(id, p.id);
          queue.cancel(`${id}/${p.id}`);
        } finally {
          await load();
          await after?.();
        }
      },
      () =>
        kept.length
          ? t("Modpack deleted. Other mods need these, so they stayed: {list}.", { list: kept.join(", ") })
          : t("Modpack deleted. Your own mods stayed."),
    );
  };
  const have = new Map<string, Removable>(
    packs.map((p) => [p.id, { ask: t("Delete the whole modpack?"), remove: () => remove(p) }]),
  );
  return { packs, have, remove, locked };
}

export function Mods() {
  const { inst, phase, act, queue, reload } = useApp();
  const { jobs } = useQueue(queue);
  const [tab, setTab] = useState<Tab>("installed");
  const [items, setItems] = useState<Entry[]>([]);
  const [links, setLinks] = useState<Links>(NO_LINKS);
  const [find, setFind] = useState("");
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
  const { packs, have: havePacks, remove: removePack, locked } = usePacks(id ?? null, load);
  const finished = jobs.filter((j) => j.instance === id && j.state === "done").length;
  // Склад увімкнених модів: коли він змінюється, залежності питаємо знову.
  const active = useMemo(() => items.flatMap((e) => (e.enabled ? e.file : [])).join("/"), [items]);
  useEffect(() => {
    if (!id || !active) return;
    let live = true;
    // Без мережі просто не буде попередження.
    api.links(id).then(
      (l) => live && setLinks(l),
      () => {},
    );
    return () => void (live = false);
  }, [id, active, inst?.versionId, inst?.loader, finished]);
  useEffect(() => {
    setUpdates(null);
    setItems([]);
    setLinks(NO_LINKS);
    setFind("");
    void act(load);
    if (id)
      void api.icons(id).then(
        (fresh) => (fresh ? load() : undefined),
        () => {},
      );
  }, [id, load, act]);
  useEffect(() => {
    if (finished) void load().catch(() => {});
  }, [finished, load]);
  useEffect(() => {
    if (!head.current) return;
    const o = new IntersectionObserver(([e]) => setScrolled(!e.isIntersecting));
    o.observe(head.current);
    return () => o.disconnect();
  }, [id]);
  if (!inst || !id) return <p className="empty">{t("Create a profile first.")}</p>;
  const busy = phase !== "idle";
  const change = (job: () => Promise<unknown>, done?: string) =>
    void act(async () => {
      await job();
      await load();
    }, done);
  const needed = (e: Entry) => (e.enabled && e.projectId && links.needs[e.projectId]) || [];
  const wrong = items.filter((e) => e.enabled && links.wrong.includes(e.file));
  const misfit = wrong.length + links.packs.length;
  const names = (l: string[]) =>
    l.length > 2 ? t("{list} and {n} more", { list: l.slice(0, 2).join(", "), n: l.length - 2 }) : l.join(", ");
  const askDelete = (e: Entry) => {
    const l = needed(e);
    return l.length ? t("Needed by: {list}. Delete anyway?", { list: names(l) }) : t("Really delete?");
  };
  const word = find.trim().toLowerCase();
  const match = (e: Entry) => !word || `${e.title} ${e.file}`.toLowerCase().includes(word);
  const groups = GROUPS.map(([kind, name]) => ({
    kind,
    name: t(name),
    list: items.filter((e) => e.kind === kind && match(e)),
  })).filter((g) => g.list.length);
  const shown = groups.some((g) => g.kind === only) ? only : "all";
  return (
    <>
      {scrolled && (
        <div className="dl-dock">
          <Downloads slim />
        </div>
      )}
      <header className="head fixed" ref={head}>
        <h1>{t("Mods")}</h1>
        <Downloads />
        <InstancePicker />
      </header>
      {phase === "running" && (
        <p className="hint-line">
          {t("The game is still running. Mod changes take effect after you restart it.")}{" "}
          <button type="button" className="link" onClick={() => void api.stopGame()}>
            {t("Stop game")}
          </button>
        </p>
      )}
      <Tabs
        label={t("Section")}
        value={tab}
        onChange={setTab}
        options={[
          ["installed", t("My content")],
          ["mod", t("Find mods")],
          ["resourcepack", t("Resource packs")],
          ["shader", t("Shaders")],
          ["modpack", t("Modpacks")],
        ]}
      />
      {tab === "installed" ? (
        <>
          <div className="row bar">
            {items.length > FEW && (
              <input
                type="search"
                aria-label={t("Search installed")}
                placeholder={t("Search installed")}
                value={find}
                onChange={(e) => setFind(e.target.value)}
              />
            )}
            <button className="ghost" onClick={() => change(() => api.addFiles(id))}>
              {t("Add file")}
            </button>
            {updates?.length ? (
              <button
                className="ghost"
                disabled={busy}
                onClick={() => {
                  queue.add({
                    key: `${id}/updates`,
                    instance: id,
                    title: t("Updates: {n}", { n: updates.length }),
                    iconUrl: null,
                    run: () => api.updateAll(id),
                  });
                  setUpdates(null);
                }}
              >
                {t("Update all ({n})", { n: updates.length })}
              </button>
            ) : (
              <button
                className="ghost"
                disabled={!items.length}
                onClick={() => void act(async () => setUpdates(await api.updates(id)))}
              >
                {t("Check for updates")}
              </button>
            )}
            {misfit > 0 && (
              <button className="ghost warn" disabled={busy || locked} onClick={() => queue.add(fitJob(inst, act))}>
                {t("Match to {version} ({n})", { version: inst.versionId, n: misfit })}
              </button>
            )}
            {updates && (
              <span className="note">{updates.length ? updates.join(", ") : t("Everything is up to date.")}</span>
            )}
          </div>
          {groups.length > 1 && (
            <div className="chips" role="group" aria-label={t("Show")}>
              {[{ kind: "all" as const, name: t("Everything"), list: items.filter(match) }, ...groups].map((g) => (
                <button key={g.kind} type="button" aria-pressed={shown === g.kind} onClick={() => setOnly(g.kind)}>
                  {g.name} <b>{g.list.length}</b>
                </button>
              ))}
            </div>
          )}
          {items.length === 0 && !packs.length && (
            <p className="empty">{t("Nothing is installed in this profile yet.")}</p>
          )}
          {word && !groups.length && <p className="empty">{t("Nothing found.")}</p>}
          {packs.length > 0 && !word && shown === "all" && (
            <section className="group" aria-label={t("Modpacks")}>
              <h2>
                {t("Modpacks")} <span>{packs.length}</span>
              </h2>
              <ul className="rows">
                {packs.map((p) => (
                  <li key={p.id}>
                    <Icon url={p.iconUrl} />
                    <div className="grow">
                      <strong>{p.title}</strong>
                      <span>{t("Added to the profile: {n}", { n: p.count })}</span>
                    </div>
                    <Act
                      icon="trash"
                      label={t("Delete modpack")}
                      ask={t("Delete the whole modpack?")}
                      disabled={locked}
                      onClick={() => removePack(p)}
                    />
                  </li>
                ))}
              </ul>
            </section>
          )}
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
                        <Name title={e.title} project={e.projectId} />
                        <span className="line">
                          {wrong.includes(e) && <b className="bad">{t("Not for {version}", { version: inst.versionId })} · </b>}
                          {e.file}
                          {needed(e).length > 0 && ` · ${t("Needed by: {list}", { list: names(needed(e)) })}`}
                        </span>
                      </div>
                      <Act
                        icon="power"
                        label={e.enabled ? t("Disable") : t("Enable")}
                        on={e.enabled}
                        onClick={() => change(() => api.toggle(id, e))}
                      />
                      <Act
                        icon="trash"
                        label={t("Delete")}
                        ask={askDelete(e)}
                        onClick={() => change(() => api.removeContent(id, e))}
                      />
                    </li>
                  ))}
                </ul>
              </section>
            ))}
        </>
      ) : tab === "mod" && !inst.loader ? (
        <p className="empty">
          {t(
            "This profile has no mod loader. Choose another one or add Fabric, Quilt, Forge or NeoForge in “Profiles”.",
          )}
        </p>
      ) : (
        <Hits
          key={tab + id}
          note={
            tab === "modpack"
              ? t("Everything from the modpack is added to “{name}”. What you already have stays.", { name: inst.name })
              : undefined
          }
          kind={tab}
          id={id}
          have={
            tab === "modpack"
              ? havePacks
              : new Map(
                  items.map((e) => [
                    e.projectId ?? "",
                    { ask: askDelete(e), remove: () => change(() => api.removeContent(id, e)) },
                  ]),
                )
          }
          onInstall={(h) =>
            queue.add(
              tab === "modpack"
                ? packJob(id, h, reload)
                : {
                    key: `${id}/${h.projectId}`,
                    instance: id,
                    title: h.title,
                    iconUrl: h.iconUrl,
                    run: () => api.install(id, h.projectId, tab),
                  },
            )
          }
        />
      )}
    </>
  );
}

/** Назва веде на сторінку мода на Modrinth. */
function Name({ title, project }: { title: string; project: string | null }) {
  const { act } = useApp();
  return project ? (
    <button
      type="button"
      className="name"
      title={t("Open on Modrinth")}
      onClick={() => void act(() => api.openProject(project))}
    >
      {title}
    </button>
  ) : (
    <strong>{title}</strong>
  );
}

export function Hits({
  kind,
  id,
  have,
  note,
  onInstall,
}: {
  kind: Kind;
  id: string | null;
  have: Map<string, Removable>;
  note?: string;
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
      {note && <p className="hint-line">{note}</p>}
      <div className="bar">
        <input
          type="search"
          aria-label={t("Search Modrinth")}
          placeholder={t("Search Modrinth")}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      </div>
      <div className="chips" role="group" aria-label={t("Categories")}>
        <button type="button" aria-pressed={!picked.length} onClick={() => setPicked([])}>
          {t("All")}
        </button>
        {visible.map(([c, name]) => (
          <button
            key={c}
            type="button"
            aria-pressed={picked.includes(c)}
            onClick={() => setPicked((p) => (p.includes(c) ? p.filter((x) => x !== c) : [...p, c]))}
          >
            {tx(name)}
          </button>
        ))}
        {categories.length > FEW && (
          <button type="button" className="chips-more" aria-expanded={all} onClick={() => setAll(!all)}>
            {all ? t("Show less") : t("More categories")}
          </button>
        )}
      </div>
      {error && <p className="empty">{error}</p>}
      {!hits && !error && <p className="empty">{t("Searching…")}</p>}
      {hits?.length === 0 && <p className="empty">{t("Nothing found. Try another name or fewer categories.")}</p>}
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
          const mine = state === "ok" ? have.get(h.projectId) : undefined;
          return (
            <li key={h.projectId}>
              <Icon url={h.iconUrl} />
              <div className="grow">
                <Name title={h.title} project={h.projectId} />
                <span>{h.description}</span>
                <span>
                  {h.author} · {t("{n} downloads", { n: compact(h.downloads) })}
                </span>
              </div>
              {id && (
                <span className="slot">
                  {mine && (
                    <Act
                      icon="trash"
                      label={t("Delete")}
                      ask={mine.ask}
                      disabled={kind === "modpack" && jobs.some((j) => j.instance === id && ["wait", "run"].includes(j.state))}
                      onClick={() => {
                        queue.cancel(key);
                        mine.remove();
                      }}
                    />
                  )}
                </span>
              )}
              <GetButton
                state={state}
                title={h.title}
                pct={state === "run" && progress ? percent(progress) : null}
                disabled={!id && phase !== "idle"}
                onGet={() => onInstall(h)}
                onCancel={() => queue.cancel(key)}
              />
            </li>
          );
        })}
      </ul>
      {hits && hits.length < total && (
        <button className="ghost more" onClick={() => void fetch(hits.length)}>
          {t("Show more")}
        </button>
      )}
    </>
  );
}
