import { useEffect, useState } from "react";
import { api, type Hit, type Instance, type Loader } from "../api";
import { useApp } from "../ctx";
import { errorText, filterVersions, formatTime, gigabytes, kindLabel, LOADERS, playTime } from "../lib";
import { Downloads } from "./Downloads";
import { fitJob, Hits, packJob, usePacks } from "./Mods";
import { Act, Loading, SceneView, Tabs } from "./ui";
import { t } from "../i18n";
import type { Key } from "../locales/uk";
import type { Scene } from "../scene";

const BACKGROUNDS: [Scene | null, Key][] = [
  [null, "Automatic"],
  ["sunset", "Sunset"],
  ["lagoon", "Lagoon"],
  ["lilac", "Lilac"],
  ["dawn", "Dawn"],
  ["snow", "Snow"],
  ["desert", "Desert"],
  ["nether", "Nether"],
  ["end", "The End"],
];

const EMPTY: Instance = {
  id: "",
  name: "",
  versionId: "",
  loader: null,
  loaderVersion: null,
  memoryMb: null,
  lastPlayed: null,
  played: 0,
  scene: null,
};

export function Instances() {
  const { instances, inst, change, reload, phase, work, act, list, go, queue } = useApp();
  const [edit, setEdit] = useState<Instance | null>(null);
  const [packs, setPacks] = useState(false);
  const [fresh, setFresh] = useState(false);
  const into = fresh ? null : (inst?.id ?? null);
  const { have } = usePacks(into);
  const imported = async (project: string | null) => {
    const i = await work(() => api.importPack(project, into), t("Modpack installed."));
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
          <h1>{t("Modpacks")}</h1>
          <Downloads />
          <button className="ghost" onClick={() => void imported(null)}>
            {t("From .mrpack file")}
          </button>
          <button className="ghost" onClick={() => setPacks(false)}>
            {t("Back")}
          </button>
        </header>
        {inst && (
          <Tabs
            label={t("Where to install")}
            value={into ? "into" : "new"}
            onChange={(v) => setFresh(v === "new")}
            options={[
              ["into", t("Add to “{name}”", { name: inst.name })],
              ["new", t("As a new profile")],
            ]}
          />
        )}
        <Hits
          key={into}
          kind="modpack"
          id={into}
          have={have}
          note={
            into
              ? t("Everything from the modpack is added to “{name}”. What you already have stays.", {
                  name: inst!.name,
                })
              : t("The modpack gets a separate profile. Your other profiles do not change.")
          }
          onInstall={(h: Hit) => (into ? queue.add(packJob(into, h, reload)) : void imported(h.projectId))}
        />
      </>
    );
  return (
    <>
      <header className="head">
        <h1>{t("Profiles")}</h1>
        <button className="ghost" onClick={() => setPacks(true)}>
          {t("Modpacks")}
        </button>
        <button className="block small" onClick={() => setEdit({ ...EMPTY, versionId: list?.latest.release ?? "" })}>
          {t("New profile")}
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
                {i.played > 0 && ` · ${playTime(i.played)}`}
              </span>
            </button>
            <Act icon="edit" label={t("Edit")} onClick={() => setEdit(i)} />
            <Act
              icon="copy"
              label={t("Copy")}
              onClick={() =>
                void act(async () => {
                  await api.copyInstance(i.id);
                  await reload();
                }, t("Copy created."))
              }
            />
            <Act icon="export" label={t("Export")} onClick={() => void act(() => api.exportPack(i.id))} />
            <Act
              icon="trash"
              label={t("Delete")}
              ask={t("Along with its worlds?")}
              disabled={phase !== "idle"}
              onClick={() =>
                void act(async () => {
                  await api.deleteInstance(i.id);
                  await reload();
                }, t("Profile moved to the trash."))
              }
            />
          </li>
        ))}
      </ul>
    </>
  );
}

function Editor({ start, onClose }: { start: Instance; onClose: () => void }) {
  const { settings, change, list, listError, reload, act, info, queue } = useApp();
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
  const moved = !!start.id && (i.versionId !== start.versionId || i.loader !== start.loader);
  const ready = i.versionId && (!i.loader || i.loaderVersion);
  return (
    <>
      <header className="head">
        <h1>{start.id ? t("Edit profile") : t("New profile")}</h1>
        <button className="ghost" onClick={onClose}>
          {t("Cancel")}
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
              if (moved && s.loader && (await api.content(s.id)).some((e) => e.kind === "mod" && e.enabled))
                queue.add(fitJob(s, act));
              onClose();
            })
          }
        >
          {t("Save")}
        </button>
      </header>
      <div className="split">
        <div className="settings">
          <div className="field">
            <label htmlFor="i-name">{t("Name")}</label>
            <input
              id="i-name"
              value={i.name}
              maxLength={60}
              placeholder={t("For example, Survival")}
              onChange={(e) => set({ name: e.target.value })}
            />
          </div>
          <div className="field">
            <label htmlFor="i-loader">{t("Mod loader")}</label>
            <select
              id="i-loader"
              value={i.loader ?? ""}
              onChange={(e) => set({ loader: (e.target.value || null) as Loader | null, loaderVersion: null })}
            >
              <option value="">{t("No mods")}</option>
              {Object.entries(LOADERS).map(([id, name]) => (
                <option key={id} value={id}>
                  {name}
                </option>
              ))}
            </select>
            {i.loader &&
              (builds?.length ? (
                <select
                  aria-label={t("Loader version")}
                  value={i.loaderVersion ?? ""}
                  onChange={(e) => set({ loaderVersion: e.target.value })}
                >
                  {builds.map((b) => (
                    <option key={b}>{b}</option>
                  ))}
                </select>
              ) : (
                <span className={error || builds ? "note bad" : "note"}>
                  {error ??
                    (builds
                      ? t("{loader} does not support {version}.", { loader: LOADERS[i.loader], version: i.versionId })
                      : t("Looking for versions…"))}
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
              {t("Separate memory limit")}
              {i.memoryMb ? `: ${gigabytes(i.memoryMb)}` : ""}
            </label>
            {i.memoryMb !== null && (
              <input
                type="range"
                aria-label={t("Memory")}
                min={1024}
                max={Math.max(2048, Math.min(32768, Math.floor(info.totalMemoryMb / 512) * 512))}
                step={512}
                value={i.memoryMb}
                onChange={(e) => set({ memoryMb: Number(e.target.value) })}
              />
            )}
          </div>
          <div className="field">
            <span className="label">{t("Background")}</span>
            <div className="scenes" role="group" aria-label={t("Background")}>
              {BACKGROUNDS.map(([id, name]) => (
                <button key={name} type="button" aria-pressed={i.scene === id} onClick={() => set({ scene: id })}>
                  <SceneView seed={i.id + i.versionId} scene={id} />
                  {t(name)}
                </button>
              ))}
            </div>
          </div>
          {start.id && i.versionId !== start.versionId && (
            <p className="note bad">
              {t(
                "Worlds will be upgraded to the new version and may not open in the old one. Create a backup in “Worlds” first.",
              )}
            </p>
          )}
          {moved && i.loader && (
            <p className="note">
              {t("After saving, mods are replaced with builds for this version. Those without one are turned off.")}
            </p>
          )}
        </div>
        <div className="pick">
          <input
            type="search"
            aria-label={t("Search versions")}
            placeholder={t("Version, for example 1.12.2")}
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
              {t("Snapshots")}
            </label>
            <label className="check">
              <input
                type="checkbox"
                checked={settings.showOld}
                onChange={(e) => change({ showOld: e.target.checked })}
              />
              {t("Beta, alpha and older")}
            </label>
          </div>
          {listError && <p className="note bad">{listError}</p>}
          <ul className="versions">
            {versions.map((v) => (
              <li key={v.id}>
                <button aria-pressed={v.id === i.versionId} onClick={() => set({ versionId: v.id })}>
                  <strong>{v.id}</strong>
                  <span>{kindLabel(v)}</span>
                  <span className="state">{v.installed ? t("Downloaded") : ""}</span>
                </button>
              </li>
            ))}
          </ul>
        </div>
      </div>
    </>
  );
}
