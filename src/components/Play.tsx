import { useQueue } from "../queue";
import { useEffect, useRef, useState } from "react";
import { api, type Provider } from "../api";
import { useApp } from "../ctx";
import { formatDate, kindLabel, LOADERS, nicknameError } from "../lib";
import { drawScene, SCENE_H, SCENE_W } from "../scene";
import { SignIn } from "./Account";
import { Loading, Tabs } from "./ui";

const ACCESS: Record<Provider, [boolean, string, string][]> = {
  offline: [
    [true, "Одиночна гра", "Після першого завантаження працює без інтернету"],
    [true, "Гра в локальній мережі", "Світ має відкрити гравець, який теж увійшов офлайн"],
    [true, "Сервери з online-mode=false", "Нік там не захищений: на серверах без AuthMe ним може зайти будь-хто"],
    [false, "Офіційні сервери та Realms", "Потрібен вхід через Microsoft"],
    [false, "Власний скін", "Щоб побачити свій скін в одиночній грі, потрібен мод CustomSkinLoader"],
  ],
  ely: [
    [true, "Одиночна гра", "Якщо ely.by не відповідає, гра запуститься офлайн під тим самим ніком"],
    [true, "Сервери ely.by", "Сервери, які приймають вхід через ely.by"],
    [true, "Власний скін", "Скін із твого профілю ely.by. Плагіни серверів можуть його замінити"],
    [false, "Офіційні сервери та Realms", "Вони приймають лише вхід через Microsoft"],
  ],
  microsoft: [
    [true, "Одиночна гра", "Без інтернету гра запуститься під тим самим ніком"],
    [true, "Офіційні сервери та Realms", "Для Realms потрібна окрема підписка"],
    [true, "Власний скін", "Застосувати можна в розділі «Скіни»"],
  ],
};
const TITLE = { offline: "в офлайн-режимі", ely: "з ely.by", microsoft: "з Microsoft" };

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
          <h1>{inst?.name ?? "Немає профілю"}</h1>
          {inst && (
            <p>
              {inst.versionId}
              {inst.loader && ` · ${LOADERS[inst.loader]}`}
              {version && ` · ${kindLabel(version)}, ${formatDate(version.releaseTime)}`}
              {version?.installed && " · завантажено"}
            </p>
          )}
        </div>
        <button className="ghost" onClick={() => go("instances")} disabled={phase === "working"}>
          Змінити профіль
        </button>
      </section>
      {(listError || list?.offline) && (
        <p className="hint-line">
          {listError ?? "Немає мережі: можна грати у вже завантажені версії."}{" "}
          <button className="link" onClick={retry}>
            Спробувати ще раз
          </button>
        </p>
      )}
      {phase === "idle" && (
        <Tabs
          label="Спосіб входу"
          value={provider}
          options={[
            ["offline", "Офлайн"],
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
              <label htmlFor="nick">Нік для офлайн-гри</label>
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
                {showNickError ? nickError : "За ніком гра розпізнає твій інвентар. Новий нік — новий гравець."}
              </span>
            </div>
          ) : (
            <div className="field">
              <span className="label">Акаунт {provider === "ely" ? "ely.by" : "Microsoft"}</span>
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
                    Вийти
                  </button>
                </span>
              )}
            </div>
          )}
          {phase === "running" ? (
            <button type="button" className="block stop" onClick={() => void api.stopGame()}>
              Зупинити гру
            </button>
          ) : (
            <button className="block play" disabled={!inst || left > 0}>
              {left ? `Чекаю моди: ${left}` : version && !version.installed ? "Завантажити й грати" : "Грати"}
            </button>
          )}
        </form>
      )}
      <section className="access" aria-labelledby="access-title">
        <h2 id="access-title">Що доступно {TITLE[provider]}</h2>
        <ul>
          {ACCESS[provider].map(([ok, name, detail]) => (
            <li key={name} className={ok ? "yes" : "no"}>
              <span className="mark" aria-hidden />
              <strong>
                {name}
                <span className="sr"> — {ok ? "доступно" : "недоступно"}</span>
              </strong>
              <span>{detail}</span>
            </li>
          ))}
        </ul>
      </section>
    </>
  );
}
