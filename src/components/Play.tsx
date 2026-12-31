import { useEffect, useRef, useState } from "react";
import { useQueue } from "../queue";
import { api, type Provider } from "../api";
import { useApp } from "../ctx";
import { formatDate, kindLabel, LOADERS, playTime } from "../lib";
import { Loading, ProviderIcon, SceneView } from "./ui";
import { t } from "../i18n";
import type { Key } from "../locales/uk";

const ACCESS: Record<Provider, [boolean, Key, Key][]> = {
  offline: [
    [true, "Singleplayer", "Works without internet after the first download"],
    [true, "LAN play", "The world must be opened by a player who is also offline"],
    [
      true,
      "Servers with online-mode=false",
      "Your nickname is not protected there: without AuthMe anyone can join under it",
    ],
    [false, "Official servers and Realms", "Requires a Microsoft account"],
    [false, "Custom skin", "To see your skin in singleplayer you need the CustomSkinLoader mod"],
  ],
  ely: [
    [true, "Singleplayer", "If ely.by does not respond, the game starts offline under the same nickname"],
    [true, "ely.by servers", "Servers that accept ely.by sign-in"],
    [true, "Custom skin", "The skin from your ely.by profile. Server plugins may replace it"],
    [false, "Official servers and Realms", "They accept only Microsoft sign-in"],
  ],
  microsoft: [
    [true, "Singleplayer", "Without internet the game starts under the same nickname"],
    [true, "Official servers and Realms", "Realms needs a separate subscription"],
    [true, "Custom skin", "Apply it in “Skins”"],
  ],
};
const TITLE: Record<Provider, Key> = {
  offline: "What works offline",
  ely: "What works with ely.by",
  microsoft: "What works with Microsoft",
};

const NOTE: Record<Provider, Key> = {
  offline: "The game ties your inventory to this nickname. A new nickname is a new player.",
  ely: "Signed in through ely.by",
  microsoft: "Signed in through Microsoft",
};

/** Вибір акаунта; список лягає поверх сторінки й нічого не зсуває. */
function Who({ disabled }: { disabled: boolean }) {
  const { accounts, account, change, go } = useApp();
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const show = open && !disabled;
  useEffect(() => {
    if (!show) return;
    const items = () => [...box.current!.querySelectorAll<HTMLButtonElement>("ul button")];
    (items().find((b) => b.ariaCurrent) ?? items()[0]).focus();
    const away = (e: PointerEvent) => box.current?.contains(e.target as Node) || setOpen(false);
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setOpen(false);
        box.current?.querySelector("button")?.focus();
      }
      const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
      if (!step) return;
      e.preventDefault();
      const all = items();
      all[(all.indexOf(document.activeElement as HTMLButtonElement) + step + all.length) % all.length].focus();
    };
    document.addEventListener("pointerdown", away);
    document.addEventListener("keydown", key);
    return () => {
      document.removeEventListener("pointerdown", away);
      document.removeEventListener("keydown", key);
    };
  }, [show]);
  return (
    <div
      className="who-pick"
      ref={box}
      onBlur={(e) => e.relatedTarget && !box.current?.contains(e.relatedTarget) && setOpen(false)}
    >
      <button
        type="button"
        className="who-now"
        aria-expanded={show}
        aria-labelledby="who who-name"
        disabled={disabled}
        onClick={() => (accounts.length ? setOpen(!open) : go("accounts"))}
      >
        <ProviderIcon provider={account?.provider ?? "offline"} />
        <span id="who-name">{account?.name ?? t("Not chosen")}</span>
      </button>
      {show && (
        <ul>
          {accounts.map((a) => (
            <li key={a.id}>
              <button
                type="button"
                aria-current={a.id === account?.id || undefined}
                onClick={() => {
                  change({ account: a.id });
                  setOpen(false);
                }}
              >
                <ProviderIcon provider={a.provider} />
                <span>{a.name}</span>
              </button>
            </li>
          ))}
          <li>
            <button type="button" onClick={() => go("accounts")}>
              <Gear />
              <span>{t("Manage accounts…")}</span>
            </button>
          </li>
        </ul>
      )}
    </div>
  );
}

const Gear = () => (
  <svg className="who-icon" width={26} height={26} viewBox="0 0 12 12" shapeRendering="crispEdges" aria-hidden>
    <path
      fill="currentColor"
      fillRule="evenodd"
      d="M5 1h2v1h1V1h2v2h1v2h-1v2h1v2h-1v2H8v-1H7v1H5v-1H4v1H2V9H1V7h1V5H1V3h1V1h2v1h1zM5 5v2h2V5z"
    />
  </svg>
);

export function Play() {
  const { account, list, listError, retry, inst, phase, work, go, queue } = useApp();
  const { jobs } = useQueue(queue);
  const left = jobs.filter((j) => j.instance === inst?.id && (j.state === "wait" || j.state === "run")).length;
  const provider = account?.provider ?? "offline";
  const version = list?.versions.find((v) => v.id === inst?.versionId);

  return (
    <>
      <section className="hero">
        <SceneView seed={inst ? inst.id + inst.versionId : "brynza"} scene={inst?.scene} />
        <div className="hero-text">
          <h1>{inst?.name ?? t("No profile")}</h1>
          {inst && (
            <p>
              {inst.versionId}
              {inst.loader && ` · ${LOADERS[inst.loader]}`}
              {version && ` · ${kindLabel(version)}, ${formatDate(version.releaseTime)}`}
              {version?.installed && ` · ${t("downloaded")}`}
              {inst.played > 0 && ` · ${playTime(inst.played)}`}
            </p>
          )}
        </div>
        <button className="ghost" onClick={() => go("instances")} disabled={phase === "working"}>
          {t("Switch profile")}
        </button>
      </section>
      {(listError || list?.offline) && (
        <p className="hint-line">
          {listError ?? t("No network: you can play versions that are already downloaded.")}{" "}
          <button className="link" onClick={retry}>
            {t("Try again")}
          </button>
        </p>
      )}
      {phase === "working" ? (
        <div className="launch">
          <Loading />
        </div>
      ) : (
        <form
          className="launch"
          onSubmit={(e) => {
            e.preventDefault();
            if (!account) go("accounts");
            else if (inst && phase === "idle" && !left) void work(() => api.play(inst.id));
          }}
        >
          <div className="field">
            <span className="label" id="who">
              {t("Account")}
            </span>
            <Who disabled={phase !== "idle"} />
            <span className="note">{t(NOTE[provider])}</span>
          </div>
          {phase === "running" ? (
            <button type="button" className="block stop" onClick={() => void api.stopGame()}>
              {t("Stop game")}
            </button>
          ) : (
            <button className="block play" disabled={!!account && (!inst || left > 0)}>
              {!account
                ? t("Add account")
                : left
                ? t("Waiting for mods: {n}", { n: left })
                : version && !version.installed
                  ? t("Download and play")
                  : t("Start game")}
            </button>
          )}
        </form>
      )}
      <section className="access" aria-labelledby="access-title">
        <h2 id="access-title">{t(TITLE[provider])}</h2>
        <ul>
          {ACCESS[provider].map(([ok, name, detail]) => (
            <li key={name} className={ok ? "yes" : "no"}>
              <span className="mark" aria-hidden />
              <strong>
                {t(name)}
                <span className="sr">: {ok ? t("available") : t("unavailable")}</span>
              </strong>
              <span>{t(detail)}</span>
            </li>
          ))}
        </ul>
      </section>
    </>
  );
}
