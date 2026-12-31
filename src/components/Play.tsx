import { useQueue } from "../queue";
import { useEffect, useRef, useState } from "react";
import { api, type Provider } from "../api";
import { useApp } from "../ctx";
import { formatDate, kindLabel, LOADERS, nicknameError, playTime } from "../lib";
import { drawScene, SCENE_H, SCENE_W } from "../scene";
import { SignIn } from "./Account";
import { Loading, Tabs } from "./ui";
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

export function Play() {
  const { settings, change, accounts, setAccount, list, listError, retry, inst, phase, work, act, go, queue } =
    useApp();
  const { jobs } = useQueue(queue);
  const left = jobs.filter((j) => j.instance === inst?.id && (j.state === "wait" || j.state === "run")).length;
  const canvas = useRef<HTMLCanvasElement>(null);
  const [touched, setTouched] = useState(false);
  const { provider } = settings;
  const version = list?.versions.find((v) => v.id === inst?.versionId);
  const nickError = provider === "offline" ? nicknameError(settings.nickname) : null;
  const showNickError = nickError && (touched || settings.nickname !== "");
  const account = accounts[provider];

  useEffect(() => {
    const ctx = canvas.current?.getContext("2d");
    if (ctx) drawScene(ctx, inst ? inst.id + inst.versionId : "brynza");
  }, [inst]);

  return (
    <>
      <section className="hero">
        <canvas ref={canvas} width={SCENE_W} height={SCENE_H} aria-hidden />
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
      {phase === "idle" && (
        <Tabs
          label={t("Sign-in method")}
          value={provider}
          options={[
            ["offline", t("Offline")],
            ["ely", "ely.by"],
            ["microsoft", "Microsoft"],
          ]}
          onChange={(p) => change({ provider: p })}
        />
      )}
      {phase === "working" ? (
        <div className="launch">
          <Loading />
        </div>
      ) : provider !== "offline" && !account && phase === "idle" ? (
        <SignIn provider={provider} />
      ) : (
        <form
          className="launch"
          onSubmit={(e) => {
            e.preventDefault();
            setTouched(true);
            if (inst && !nickError && phase === "idle" && !left) void work(() => api.play(inst.id));
          }}
        >
          {provider === "offline" ? (
            <div className="field">
              <label htmlFor="nick">{t("Offline nickname")}</label>
              <input
                id="nick"
                value={settings.nickname}
                placeholder="Steve_2026"
                autoComplete="off"
                autoCapitalize="off"
                spellCheck={false}
                maxLength={32}
                disabled={phase === "running"}
                aria-invalid={!!showNickError}
                aria-describedby="nick-note"
                onChange={(e) => change({ nickname: e.target.value })}
                onBlur={() => setTouched(true)}
              />
              <span id="nick-note" className={showNickError ? "note bad" : "note"}>
                {showNickError
                  ? nickError
                  : t("The game ties your inventory to this nickname. A new nickname is a new player.")}
              </span>
            </div>
          ) : (
            <div className="field">
              <span className="label">
                {t("{name} account", { name: provider === "ely" ? "ely.by" : "Microsoft" })}
              </span>
              <strong className="who">{account?.name}</strong>
              {phase === "idle" && (
                <span className="row">
                  <button
                    type="button"
                    className="link"
                    onClick={() =>
                      void act(async () => {
                        await api.logout(provider);
                        setAccount(provider, null);
                      })
                    }
                  >
                    {t("Sign out")}
                  </button>
                </span>
              )}
            </div>
          )}
          {phase === "running" ? (
            <button type="button" className="block stop" onClick={() => void api.stopGame()}>
              {t("Stop game")}
            </button>
          ) : (
            <button className="block play" disabled={!inst || left > 0}>
              {left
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
