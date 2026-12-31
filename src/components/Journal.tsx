import { useEffect, useMemo, useRef, useState } from "react";
import type { Advice, LogLine } from "../api";
import { t, tx } from "../i18n";

const BAD = new Set(["WARN", "ERROR", "FATAL"]);

export function Journal({ log, running, advice }: { log: LogLine[]; running: boolean; advice: Advice[] }) {
  const [onlyBad, setOnlyBad] = useState(false);
  const [copied, setCopied] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const stick = useRef(true);
  const lines = useMemo(() => (onlyBad ? log.filter((l) => BAD.has(l.level)) : log), [log, onlyBad]);

  // Прокручуємо донизу, лише якщо користувач сам не піднявся вище.
  useEffect(() => {
    if (stick.current && box.current) box.current.scrollTop = box.current.scrollHeight;
  }, [lines]);

  const copy = async () => {
    await navigator.clipboard.writeText(lines.map((l) => `[${l.level}] ${l.text}`).join("\n"));
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1500);
  };

  return (
    <>
      <header className="head">
        <h1>{t("Log")}</h1>
        <label className="check">
          <input type="checkbox" checked={onlyBad} onChange={(e) => setOnlyBad(e.target.checked)} />
          {t("Warnings and errors only")}
        </label>
        <button className="ghost" onClick={() => void copy()} disabled={lines.length === 0}>
          {copied ? t("Copied") : t("Copy")}
        </button>
      </header>
      {advice.length > 0 && (
        <ul className="advice">
          {advice.map((a) => (
            <li key={a.title}>
              <strong>{tx(a.title)}</strong>
              <span>{tx(a.advice)}</span>
            </li>
          ))}
        </ul>
      )}
      {lines.length === 0 ? (
        <p className="empty">
          {log.length > 0
            ? t("No warnings or errors.")
            : running
              ? t("Waiting for the first game messages…")
              : t("Game messages will appear here after launch.")}
        </p>
      ) : (
        <div
          className="log"
          ref={box}
          tabIndex={0}
          role="log"
          aria-label={t("Game messages")}
          onScroll={(e) => {
            const el = e.currentTarget;
            stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
          }}
        >
          {lines.map((l, i) => (
            <div key={i} className={BAD.has(l.level) ? l.level.toLowerCase() : undefined}>
              {l.text}
            </div>
          ))}
        </div>
      )}
    </>
  );
}
