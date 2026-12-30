import { useCallback, useEffect, useState } from "react";
import { api, type World } from "../api";
import { useApp } from "../ctx";
import { formatTime, megabytes } from "../lib";
import { Confirm, InstancePicker } from "./ui";

export function Worlds() {
  const { inst, phase, act } = useApp();
  const [worlds, setWorlds] = useState<World[] | null>(null);
  const id = inst?.id;
  const load = useCallback(async () => {
    if (id) setWorlds(await api.worlds(id));
  }, [id]);
  useEffect(() => void act(load), [load]);
  if (!id) return <p className="empty">Спершу створи профіль.</p>;
  const run = (job: () => Promise<unknown>, done: string) =>
    void act(async () => {
      await job();
      await load();
    }, done);
  const busy = phase !== "idle";
  return (
    <>
      <header className="head">
        <h1>Світи</h1>
        <InstancePicker />
      </header>
      {busy && <p className="hint-line">Закрий гру, щоб копіювати або відновлювати світи.</p>}
      {worlds?.length === 0 && <p className="empty">У цьому профілі ще немає світів.</p>}
      <ul className="rows">
        {worlds?.map((w) => (
          <li key={w.name} className="world">
            <div className="grow">
              <strong>{w.name}</strong>
              <span>
                {w.exists ? `${formatTime(w.modified)} · ${megabytes(w.size)} МБ` : "Світ видалено, але копії лишилися"}
              </span>
            </div>
            <button
              className="ghost"
              disabled={busy || !w.exists}
              onClick={() => run(() => api.backup(id, w.name), "Копію світу створено.")}
            >
              Створити копію
            </button>
            {w.backups.length > 0 && (
              <ul>
                {w.backups.map((b) => (
                  <li key={b.file}>
                    <span className="grow">
                      {formatTime(b.created)} · {megabytes(b.size)} МБ
                    </span>
                    <Confirm
                      ask="Замінити світ?"
                      disabled={busy}
                      onYes={() =>
                        run(
                          () => api.restore(id, w.name, b.file),
                          "Світ відновлено. Попередній стан теж збережено як копію.",
                        )
                      }
                    >
                      Відновити
                    </Confirm>
                    <Confirm
                      ask="Точно видалити?"
                      onYes={() => run(() => api.forgetBackup(id, w.name, b.file), "Копію видалено.")}
                    >
                      Видалити
                    </Confirm>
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
