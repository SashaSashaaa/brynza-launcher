import { useEffect, useState } from "react";
import { useApp } from "../ctx";
import { percent } from "../lib";
import { share, useQueue } from "../queue";
import { Icon } from "./ui";

/** Черга завантажень: стоїть у заголовку, а після прокручування — тонкою смугою зверху. */
export function Downloads({ slim }: { slim?: boolean }) {
  const { queue } = useApp();
  const { jobs, progress } = useQueue(queue);
  const [open, setOpen] = useState(false);
  const now = jobs.find((j) => j.state === "run");
  const waiting = jobs.filter((j) => j.state === "wait").length;
  const failed = jobs.filter((j) => j.state === "fail").length;
  const pct = progress && percent(progress);
  const total = share(jobs, progress);
  useEffect(() => {
    if (now || failed || !jobs.length) return;
    const t = window.setTimeout(() => queue.clear(), 5000);
    return () => window.clearTimeout(t);
  }, [now, failed, jobs, queue]);
  useEffect(() => {
    if (!jobs.length) setOpen(false);
  }, [jobs.length]);
  if (!jobs.length || (slim && !now)) return null;
  const shown = now ?? jobs[jobs.length - 1];
  return (
    <section className={slim ? "dl slim" : "dl"} aria-label="Завантаження">
      <button type="button" className="dl-main" aria-expanded={open} onClick={() => setOpen(!open)}>
        <Icon url={shown.iconUrl} size={slim ? 24 : 36} />
        <span className="dl-text">
          <strong>
            {now ? now.title : failed ? `Не вдалося встановити: ${failed}` : `Готово, встановлено: ${jobs.length}`}
          </strong>
          {!slim && (
            <span>
              {now ? (waiting ? `Ще в черзі: ${waiting}` : "Останнє в черзі") : failed ? "Показати, що сталося" : ""}
            </span>
          )}
        </span>
        {now && <span className="dl-pct">{pct == null ? "…" : `${pct}%`}</span>}
        {slim && waiting > 0 && <span className="note">ще {waiting}</span>}
      </button>
      <div
        className="dl-bar"
        role="progressbar"
        aria-label={shown.title}
        aria-valuenow={now ? (pct ?? undefined) : 100}
      >
        <i className={now && pct == null ? "wait" : ""} style={{ width: `${now ? (pct ?? 100) : 100}%` }} />
      </div>
      {open && (
        <div className="dl-list">
          <ul>
            {jobs.map((j) => (
              <li key={j.key}>
                <Icon url={j.iconUrl} size={28} />
                <span className="dl-text">
                  <strong>{j.title}</strong>
                  <span className={j.state === "fail" ? "bad" : ""}>
                    {j.state === "run"
                      ? pct == null
                        ? "Шукаю залежності"
                        : `Завантажую, ${pct}%`
                      : j.state === "wait"
                        ? "У черзі"
                        : j.state === "done"
                          ? "Установлено"
                          : j.error}
                  </span>
                </span>
                {j.state === "fail" && (
                  <button type="button" className="link" onClick={() => queue.add(j)}>
                    Повторити
                  </button>
                )}
                {j.state !== "done" && (
                  <button type="button" className="link" onClick={() => queue.cancel(j.key)}>
                    {j.state === "fail" ? "Прибрати" : "Скасувати"}
                  </button>
                )}
              </li>
            ))}
          </ul>
          <footer>
            <span className="note">{total === null ? "" : `Усього готово ${total}%`}</span>
            <button type="button" className="link" onClick={() => (now ? queue.cancelAll() : queue.clear())}>
              {now ? "Скасувати все" : "Очистити"}
            </button>
          </footer>
        </div>
      )}
    </section>
  );
}
