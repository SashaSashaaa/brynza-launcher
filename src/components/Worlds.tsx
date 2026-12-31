import { useCallback, useEffect, useRef, useState } from "react";
import { api, on, type Schematic, type World } from "../api";
import { useApp } from "../ctx";
import { formatTime, megabytes } from "../lib";
import { useQueue } from "../queue";
import { Downloads } from "./Downloads";
import { Act, InstancePicker, Tabs } from "./ui";
import { t } from "../i18n";

const LITEMATICA = "litematica";

export function Worlds() {
  const { inst, phase, act, queue } = useApp();
  const { jobs } = useQueue(queue);
  const [tab, setTab] = useState<"worlds" | "schematics">("worlds");
  const [worlds, setWorlds] = useState<World[] | null>(null);
  const [schematics, setSchematics] = useState<Schematic[] | null>(null);
  const [viewer, setViewer] = useState(true);
  const [adding, setAdding] = useState(false);
  const id = inst?.id;
  const current = useRef(id);
  current.current = id;
  const load = useCallback(async () => {
    if (!id) return;
    const [w, s, mods] = await Promise.all([api.worlds(id), api.schematics(id), api.content(id)]);
    if (current.current !== id) return;
    setWorlds(w);
    setSchematics(s);
    setViewer(mods.some((m) => m.enabled && /litematica|forgematica/i.test(m.title + m.file)));
  }, [id]);
  const finished = jobs.filter((j) => j.instance === id && j.state === "done").length;
  useEffect(() => void act(load), [act, load]);
  useEffect(() => {
    if (finished) void load().catch(() => {});
  }, [finished, load]);
  const add = useCallback(
    async (files: string[] | null) => {
      if (!id) return;
      let names: string[] = [];
      setAdding(true);
      const ok = await act(async () => {
        try {
          const r = await api.addMaps(id, files);
          names = [...r.maps, ...r.schematics];
          if (names.length) setTab(r.maps.length ? "worlds" : "schematics");
        } finally {
          await load();
        }
      });
      setAdding(false);
      if (ok && names.length) void act(async () => {}, t("Added: {list}.", { list: names.join(", ") }));
    },
    [id, act, load],
  );
  const busyAdding = useRef(adding);
  busyAdding.current = adding;
  useEffect(
    () =>
      on<{ paths: string[] }>("tauri://drag-drop", (e) => !busyAdding.current && e.paths.length && void add(e.paths)),
    [add],
  );
  if (!id) return <p className="empty">{t("Create a profile first.")}</p>;
  const run = (job: () => Promise<unknown>, done: string) =>
    void act(async () => {
      await job();
      await load();
    }, done);
  const busy = phase !== "idle";
  const key = `${id}/${LITEMATICA}`;
  const job = jobs.find((j) => j.key === key);
  return (
    <>
      <header className="head fixed">
        <h1>{t("Worlds")}</h1>
        <Downloads />
        <InstancePicker />
      </header>
      <Tabs
        label={t("Section")}
        value={tab}
        onChange={setTab}
        options={[
          ["worlds", t("Worlds")],
          ["schematics", t("Schematics")],
        ]}
      />
      <div className="row bar">
        <button className="ghost" disabled={adding} onClick={() => void add(null)}>
          {tab === "worlds" ? t("Add map") : t("Add schematic")}
        </button>
        <button
          className="ghost"
          onClick={() => void act(() => api.openSite(tab === "worlds" ? "maps" : "schematics"))}
        >
          {t("Find on the web")}
        </button>
      </div>
      <p className="note intro">
        {t("Pick a file or drag it into this window: a .zip map, .litematic, .schem, .schematic or .nbt.")}
      </p>
      {tab === "schematics" ? (
        <>
          {!viewer && (
            <div className="row bar">
              <span className="note">
                {inst.loader === "fabric" || inst.loader === "quilt"
                  ? t("Litematica shows schematics in the game. It is not in this profile yet.")
                  : t("Schematics need a profile with Fabric or Quilt and the Litematica mod.")}
              </span>
              {(inst.loader === "fabric" || inst.loader === "quilt") && (
                <button
                  className="ghost"
                  disabled={job?.state === "wait" || job?.state === "run"}
                  onClick={() =>
                    queue.add({
                      key,
                      instance: id,
                      title: "Litematica",
                      iconUrl: null,
                      run: () => api.install(id, LITEMATICA, "mod"),
                    })
                  }
                >
                  {t("Install Litematica")}
                </button>
              )}
            </div>
          )}
          {schematics?.length === 0 && <p className="empty">{t("This profile has no schematics yet.")}</p>}
          <ul className="rows">
            {schematics?.map((s) => (
              <li key={s.file}>
                <div className="grow">
                  <strong>{s.file}</strong>
                  <span>{t("{n} MB", { n: megabytes(Math.max(s.size, 104858)) })}</span>
                </div>
                <Act
                  icon="trash"
                  label={t("Delete")}
                  ask={t("Really delete?")}
                  onClick={() => run(() => api.removeSchematic(id, s.file), t("Schematic deleted."))}
                />
              </li>
            ))}
          </ul>
        </>
      ) : (
        <>
          {busy && <p className="hint-line">{t("Close the game to copy or restore worlds.")}</p>}
          {worlds?.length === 0 && <p className="empty">{t("This profile has no worlds yet.")}</p>}
          <ul className="rows">
            {worlds?.map((w) => (
              <li key={w.name} className="world">
                <div className="grow">
                  <strong>{w.name}</strong>
                  <span>
                    {w.exists
                      ? [
                          formatTime(w.modified),
                          t("{n} MB", { n: megabytes(w.size) }),
                          w.version && t("last opened in {version}", { version: w.version }),
                        ]
                          .filter(Boolean)
                          .join(" · ")
                      : t("The world was deleted, but its backups remain")}
                  </span>
                </div>
                <Act
                  icon="save"
                  label={t("Create backup")}
                  disabled={busy || !w.exists}
                  onClick={() => run(() => api.backup(id, w.name), t("World backup created."))}
                />
                {w.exists && (
                  <Act
                    icon="trash"
                    label={t("Delete")}
                    ask={t("Delete the world?")}
                    disabled={busy}
                    onClick={() => run(() => api.deleteWorld(id, w.name), t("World moved to the trash."))}
                  />
                )}
                {w.backups.length > 0 && (
                  <ul>
                    {w.backups.map((b) => (
                      <li key={b.file}>
                        <span className="grow">
                          {formatTime(b.created)} · {t("{n} MB", { n: megabytes(b.size) })}
                        </span>
                        <Act
                          icon="retry"
                          label={t("Restore")}
                          ask={t("Replace the world?")}
                          disabled={busy}
                          onClick={() =>
                            run(
                              () => api.restore(id, w.name, b.file),
                              t("World restored. The previous state was saved as a backup too."),
                            )
                          }
                        />
                        <Act
                          icon="trash"
                          label={t("Delete")}
                          ask={t("Really delete?")}
                          onClick={() => run(() => api.forgetBackup(id, w.name, b.file), t("Backup deleted."))}
                        />
                      </li>
                    ))}
                  </ul>
                )}
              </li>
            ))}
          </ul>
        </>
      )}
    </>
  );
}
