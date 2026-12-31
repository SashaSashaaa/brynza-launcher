import { useCallback, useEffect, useState } from "react";
import { api, type World } from "../api";
import { useApp } from "../ctx";
import { formatTime, megabytes } from "../lib";
import { Act, InstancePicker } from "./ui";
import { t } from "../i18n";

export function Worlds() {
  const { inst, phase, act } = useApp();
  const [worlds, setWorlds] = useState<World[] | null>(null);
  const id = inst?.id;
  const load = useCallback(async () => {
    if (id) setWorlds(await api.worlds(id));
  }, [id]);
  useEffect(() => void act(load), [load]);
  if (!id) return <p className="empty">{t("Create a profile first.")}</p>;
  const run = (job: () => Promise<unknown>, done: string) =>
    void act(async () => {
      await job();
      await load();
    }, done);
  const busy = phase !== "idle";
  return (
    <>
      <header className="head">
        <h1>{t("Worlds")}</h1>
        <InstancePicker />
      </header>
      {busy && <p className="hint-line">{t("Close the game to copy or restore worlds.")}</p>}
      {worlds?.length === 0 && <p className="empty">{t("This profile has no worlds yet.")}</p>}
      <ul className="rows">
        {worlds?.map((w) => (
          <li key={w.name} className="world">
            <div className="grow">
              <strong>{w.name}</strong>
              <span>
                {w.exists
                  ? `${formatTime(w.modified)} · ${t("{n} MB", { n: megabytes(w.size) })}`
                  : t("The world was deleted, but its backups remain")}
              </span>
            </div>
            <Act
              icon="save"
              label={t("Create backup")}
              disabled={busy || !w.exists}
              onClick={() => run(() => api.backup(id, w.name), t("World backup created."))}
            />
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
  );
}
