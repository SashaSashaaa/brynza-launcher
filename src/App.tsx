import { useCallback, useEffect, useRef, useState } from "react";
import {
  api,
  on,
  type Exit,
  type LogLine,
  type Profile,
  type Progress,
  type Settings,
  type Startup,
  type VersionList,
} from "./api";
import { Journal } from "./components/Journal";
import { Notice } from "./components/Notice";
import { Play } from "./components/Play";
import { SettingsPage } from "./components/SettingsPage";
import { Versions } from "./components/Versions";
import logo from "./assets/logo.svg";
import { errorText } from "./lib";

export type Phase = "idle" | "working" | "running";
type Page = "play" | "versions" | "journal" | "settings";

const PAGES: [Page, string][] = [
  ["play", "Гра"],
  ["versions", "Версії"],
  ["journal", "Журнал"],
  ["settings", "Налаштування"],
];
const MAX_LOG = 5000;

export default function App() {
  const [ely, setEly] = useState<Profile | null>(null);
  const [info, setInfo] = useState<Startup | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [list, setList] = useState<VersionList | null>(null);
  const [listError, setListError] = useState<string | null>(null);
  const [page, setPage] = useState<Page>("play");
  const [phase, setPhase] = useState<Phase>("idle");
  const [progress, setProgress] = useState<Progress | null>(null);
  const [message, setMessage] = useState<{ tone: "error" | "ok"; text: string } | null>(null);
  const [log, setLog] = useState<LogLine[]>([]);
  const pending = useRef<LogLine[]>([]);
  const saveTimer = useRef<number | undefined>(undefined);

  const fail = useCallback((e: unknown) => setMessage({ tone: "error", text: errorText(e) }), []);

  const loadVersions = useCallback(async () => {
    setListError(null);
    try {
      setList(await api.listVersions());
    } catch (e) {
      setListError(errorText(e));
    }
  }, []);

  useEffect(() => {
    api
      .startup()
      .then((s) => {
        setInfo(s);
        setSettings(s.settings);
        setEly(s.ely);
        if (s.gameRunning) setPhase("running");
      })
      .catch(fail);
    void loadVersions();
  }, [fail, loadVersions]);

  useEffect(() => {
    // Гра може писати тисячі рядків на секунду, тому додаємо їх пачками.
    const flush = window.setInterval(() => {
      if (pending.current.length === 0) return;
      const batch = pending.current;
      pending.current = [];
      setLog((old) => [...old, ...batch].slice(-MAX_LOG));
    }, 150);
    const offs = [
      on<Progress>("progress", setProgress),
      on<LogLine>("game-log", (l) => pending.current.push(l)),
      on<string>("game-start", () => setPhase("running")),
      on<Exit>("game-exit", ({ code, stopped }) => {
        setPhase("idle");
        if (!stopped && code !== 0) {
          setMessage({
            tone: "error",
            text: `Гра завершилася з помилкою${code === null ? "" : ` (код ${code})`}. Причина зазвичай наприкінці журналу.`,
          });
        }
      }),
    ];
    return () => {
      window.clearInterval(flush);
      offs.forEach((off) => off());
    };
  }, []);

  const change = (patch: Partial<Settings>) => {
    if (!settings) return;
    const next = { ...settings, ...patch };
    setSettings(next);
    window.clearTimeout(saveTimer.current);
    saveTimer.current = window.setTimeout(() => void api.saveSettings(next).catch(fail), 300);
  };

  if (!info || !settings) {
    return <div className="boot">{message ? message.text : null}</div>;
  }

  const versionId = settings.versionId ?? list?.latest.release ?? null;

  const work = async (job: "play" | "verify", id: string) => {
    setMessage(null);
    setProgress(null);
    setPhase("working");
    try {
      window.clearTimeout(saveTimer.current);
      await api.saveSettings(settings);
      if (job === "play") {
        pending.current = [];
        setLog([]);
      }
      const outcome = await api[job](id);
      if (job === "verify" && outcome === "done") {
        setMessage({ tone: "ok", text: `Файли версії ${id} цілі.` });
      }
      if (outcome === "done") {
        setList((l) => l && { ...l, versions: l.versions.map((v) => (v.id === id ? { ...v, installed: true } : v)) });
      }
    } catch (e) {
      fail(e);
    } finally {
      // Подія старту вже могла перевести нас у «running».
      setPhase((p) => (p === "working" ? "idle" : p));
    }
  };

  return (
    <div className="shell">
      <nav className="side" aria-label="Розділи">
        <div className="brand">
          <img src={logo} width={40} height={40} alt="" />
          <span>
            Brynza
            <br />
            Launcher
          </span>
        </div>
        {PAGES.map(([id, label]) => (
          <button key={id} className="nav" aria-current={page === id ? "page" : undefined} onClick={() => setPage(id)}>
            {label}
          </button>
        ))}
        <p className="side-foot">
          Неофіційний лаунчер, не пов'язаний із Mojang і Microsoft.
          <br />
          Версія {info.launcherVersion}
        </p>
      </nav>
      <main className={`page page-${page}`}>
        {message && (
          <div className={`toast ${message.tone}`} role={message.tone === "error" ? "alert" : "status"}>
            <span>{message.text}</span>
            {message.tone === "error" && log.length > 0 && page !== "journal" && (
              <button className="link" onClick={() => setPage("journal")}>
                Відкрити журнал
              </button>
            )}
            <button className="link" onClick={() => setMessage(null)}>
              Закрити
            </button>
          </div>
        )}
        {page === "play" && (
          <Play
            settings={settings}
            change={change}
            ely={ely}
            setEly={setEly}
            onError={fail}
            versionId={versionId}
            version={list?.versions.find((v) => v.id === versionId) ?? null}
            listError={listError}
            offlineList={list?.offline ?? false}
            retry={loadVersions}
            phase={phase}
            progress={progress}
            onPlay={() => versionId && void work("play", versionId)}
            onCancel={() => void api.cancel()}
            onStop={() => void api.stopGame()}
            onPickVersion={() => setPage("versions")}
          />
        )}
        {page === "versions" && (
          <Versions
            list={list}
            error={listError}
            retry={loadVersions}
            settings={settings}
            change={change}
            selected={versionId}
            onSelect={(id) => {
              change({ versionId: id });
              setPage("play");
            }}
          />
        )}
        {page === "journal" && <Journal log={log} running={phase === "running"} />}
        {page === "settings" && (
          <SettingsPage
            info={info}
            settings={settings}
            change={change}
            versionId={versionId}
            phase={phase}
            onVerify={() => {
              setPage("play");
              if (versionId) void work("verify", versionId);
            }}
            onError={fail}
          />
        )}
      </main>
      {!settings.noticeAccepted && <Notice onAccept={() => change({ noticeAccepted: true })} />}
    </div>
  );
}
