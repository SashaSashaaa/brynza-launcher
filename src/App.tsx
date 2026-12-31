import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  api,
  on,
  type Advice,
  type Exit,
  type Instance,
  type LogLine,
  type Profile,
  type Progress,
  type Provider,
  type Settings,
  type Startup,
  type VersionList,
} from "./api";
import logo from "./assets/logo.svg";
import { Instances } from "./components/Instances";
import { Journal } from "./components/Journal";
import { Mods } from "./components/Mods";
import { Notice } from "./components/Notice";
import { Play } from "./components/Play";
import { SettingsPage } from "./components/SettingsPage";
import { Worlds } from "./components/Worlds";
import { AppCtx, type Ctx, type Page, type Phase } from "./ctx";
import { errorText } from "./lib";
import { Queue, share, useQueue } from "./queue";
import { setLang, t, tx } from "./i18n";
import type { Key } from "./locales/uk";

const PAGES: [Page, Key][] = [
  ["play", "Play"],
  ["instances", "Profiles"],
  ["mods", "Mods"],
  ["skins", "Skins"],
  ["worlds", "Worlds"],
  ["journal", "Log"],
  ["settings", "Settings"],
];
const Skins = lazy(() => import("./components/Skins").then((m) => ({ default: m.Skins })));
const MAX_LOG = 5000;
const queue = new Queue(() => void api.cancelQueue());

export default function App() {
  const [info, setInfo] = useState<Startup | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [accounts, setAccounts] = useState<Partial<Record<Provider, Profile | null>>>({});
  const [list, setList] = useState<VersionList | null>(null);
  const [listError, setListError] = useState<string | null>(null);
  const [instances, setInstances] = useState<Instance[] | null>(null);
  const [page, setPage] = useState<Page>("play");
  const [phase, setPhase] = useState<Phase>("idle");
  const [progress, setProgress] = useState<Progress | null>(null);
  const [message, setMessage] = useState<{ tone: "error" | "ok"; text: string } | null>(null);
  const go = useCallback((p: Page) => {
    setPage(p);
    setMessage((m) => (m?.tone === "ok" ? null : m));
  }, []);
  const [log, setLog] = useState<LogLine[]>([]);
  const [advice, setAdvice] = useState<Advice[]>([]);
  const [update, setUpdate] = useState<string | null>(null);
  const pending = useRef<LogLine[]>([]);
  const tail = useRef<string[]>([]);
  const saveTimer = useRef<number | undefined>(undefined);
  const latest = useRef<Settings | null>(null);
  latest.current = settings;

  const fail = useCallback((e: unknown) => setMessage({ tone: "error", text: errorText(e) }), []);
  const reload = useCallback(async () => setInstances(await api.instances()), []);
  const retry = useCallback(async () => {
    setListError(null);
    try {
      setList(await api.listVersions());
    } catch (e) {
      setListError(errorText(e));
    }
  }, []);

  useEffect(() => {
    api.startup().then((s) => {
      setInfo(s);
      // Вкладка Microsoft недоступна, тож збережений вибір повертаємо на робочу.
      const stuck = s.settings.provider === "microsoft" && !s.microsoftEnabled;
      setSettings(stuck ? { ...s.settings, provider: s.ely ? "ely" : "offline" } : s.settings);
      setAccounts({ ely: s.ely, microsoft: s.microsoft });
      if (s.gameRunning) setPhase("running");
    }, fail);
    void reload().catch(fail);
    void retry();
    void api.checkUpdate().then(setUpdate, () => {});
  }, [fail, reload, retry]);

  const first = useRef(false);
  useEffect(() => {
    if (instances?.length !== 0 || !list || !settings || first.current) return;
    first.current = true;
    const versionId = settings.versionId ?? list.latest.release;
    api
      .saveInstance({
        id: "",
        name: "Minecraft",
        versionId,
        loader: null,
        loaderVersion: null,
        memoryMb: null,
        lastPlayed: null,
        played: 0,
        scene: null,
      })
      .then(reload)
      .catch(fail)
      .finally(() => (first.current = false));
  }, [instances, list, settings, reload, fail]);

  const inst = instances?.find((i) => i.id === settings?.instanceId) ?? instances?.[0] ?? null;
  const instId = useRef<string | null>(null);
  instId.current = inst?.id ?? null;

  useEffect(() => {
    const flush = window.setInterval(() => {
      if (pending.current.length === 0) return;
      const batch = pending.current;
      pending.current = [];
      setLog((old) => [...old, ...batch].slice(-MAX_LOG));
    }, 150);
    const offs = [
      on<Progress>("progress", setProgress),
      on<Progress>("queue-progress", (p) => queue.setProgress(p)),
      on<LogLine>("game-log", (l) => {
        if (l.source === "Brynza Launcher") l.text = tx(l.text);
        pending.current.push(l);
        tail.current.push(l.text);
        if (tail.current.length > 2000) tail.current.splice(0, 1000);
      }),
      on<string>("game-start", () => setPhase("running")),
      on<Exit>("game-exit", ({ code, stopped }) => {
        setPhase("idle");
        void reload().catch(() => {});
        if (stopped || code === 0) return;
        setMessage({
          tone: "error",
          text: code === null ? t("The game crashed.") : t("The game crashed (code {code}).", { code }),
        });
        if (instId.current) void api.diagnose(instId.current, tail.current.join("\n")).then(setAdvice, () => {});
      }),
    ];
    return () => {
      window.clearInterval(flush);
      offs.forEach((off) => off());
    };
  }, [reload]);

  const change = useCallback(
    (patch: Partial<Settings>) => {
      const next = { ...latest.current!, ...patch };
      latest.current = next;
      setSettings(next);
      window.clearTimeout(saveTimer.current);
      saveTimer.current = window.setTimeout(() => void api.saveSettings(next).catch(fail), 300);
    },
    [fail],
  );
  const save = useCallback(async () => {
    window.clearTimeout(saveTimer.current);
    await api.saveSettings(latest.current!);
  }, []);
  const act = useCallback<Ctx["act"]>(
    async (job, done) => {
      try {
        setMessage(null);
        if (latest.current) await save();
        await job();
        if (done) setMessage({ tone: "ok", text: typeof done === "string" ? done : done() });
        return true;
      } catch (e) {
        fail(e);
        return false;
      }
    },
    [fail, save],
  );
  const work = useCallback<Ctx["work"]>(
    async (job, done) => {
      setMessage(null);
      setProgress(null);
      setPhase("working");
      try {
        await save();
        pending.current = [];
        tail.current = [];
        setAdvice([]);
        setLog([]);
        const r = await job();
        if (r === null || r === "cancelled") return null;
        if (done) setMessage({ tone: "ok", text: done });
        return r;
      } catch (e) {
        fail(e);
        return null;
      } finally {
        setPhase((p) => (p === "working" ? "idle" : p));
        void api.listVersions().then(setList, () => {});
      }
    },
    [fail, save],
  );

  const ctx = useMemo<Ctx | null>(
    () =>
      info &&
      settings && {
        info,
        settings,
        change,
        accounts,
        list,
        listError,
        retry: () => void retry(),
        instances: instances ?? [],
        inst,
        reload,
        phase,
        progress,
        work,
        act,
        go,
        queue,
        setAccount: (p, v) => setAccounts((a) => ({ ...a, [p]: v })),
      },
    [go, info, settings, change, accounts, list, listError, retry, instances, inst, reload, phase, progress, work, act],
  );
  const { jobs, progress: loaded } = useQueue(queue);
  const total = share(jobs, loaded);
  useEffect(() => {
    if (message?.tone !== "ok") return;
    const t = window.setTimeout(() => setMessage(null), 5000);
    return () => window.clearTimeout(t);
  }, [message]);
  if (settings) setLang(settings.lang);
  if (!ctx || !info || !settings) return <div className="boot">{message?.text}</div>;

  return (
    <AppCtx.Provider value={ctx}>
      <div className="shell">
        <nav className="side" aria-label={t("Sections")}>
          <div className="brand">
            <img src={logo} width={40} height={40} alt="" />
            <span>
              Brynza
              <br />
              Launcher
            </span>
          </div>
          {PAGES.map(([id, label]) => (
            <button key={id} className="nav" aria-current={page === id ? "page" : undefined} onClick={() => go(id)}>
              {t(label)}
              {id === "mods" && total !== null && <span className="nav-load">{total}%</span>}
            </button>
          ))}
          <div className="side-foot">
            {update && (
              <button className="link" onClick={() => void api.openSite("releases")}>
                {t("Update to {version}", { version: update })}
              </button>
            )}
            <p>
              {t("Unofficial launcher, not affiliated with Mojang or Microsoft.")}
              <br />
              {t("Version {version}", { version: info.launcherVersion })}
            </p>
          </div>
        </nav>
        <main className={`page page-${page}`}>
          {message && (
            <div className={`toast ${message.tone}`} role={message.tone === "error" ? "alert" : "status"}>
              <span>{message.text}</span>
              {message.tone === "error" && log.length > 0 && page !== "journal" && (
                <button className="link" onClick={() => go("journal")}>
                  {advice.length ? t("What to do") : t("Open log")}
                </button>
              )}
              <button className="link" onClick={() => setMessage(null)}>
                {t("Close")}
              </button>
            </div>
          )}
          {page === "play" && <Play />}
          {page === "instances" && <Instances />}
          {page === "mods" && <Mods />}
          {page === "skins" && (
            <Suspense>
              <Skins />
            </Suspense>
          )}
          {page === "worlds" && <Worlds />}
          {page === "journal" && <Journal log={log} running={phase === "running"} advice={advice} />}
          {page === "settings" && <SettingsPage />}
        </main>
        {!settings.noticeAccepted && <Notice onAccept={() => change({ noticeAccepted: true })} />}
      </div>
    </AppCtx.Provider>
  );
}
