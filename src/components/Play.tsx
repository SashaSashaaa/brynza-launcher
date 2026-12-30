import { useEffect, useRef, useState } from "react";
import type { Phase } from "../App";
import { api, type Profile, type Progress, type Provider, type Settings, type Version } from "../api";
import { ElyLogin } from "./ElyLogin";
import { formatDate, kindLabel, megabytes, nicknameError, percent } from "../lib";
import { drawScene, SCENE_H, SCENE_W } from "../scene";

interface Props {
  settings: Settings;
  change: (patch: Partial<Settings>) => void;
  ely: Profile | null;
  setEly: (p: Profile | null) => void;
  onError: (e: unknown) => void;
  versionId: string | null;
  version: Version | null;
  listError: string | null;
  offlineList: boolean;
  retry: () => void;
  phase: Phase;
  progress: Progress | null;
  onPlay: () => void;
  onCancel: () => void;
  onStop: () => void;
  onPickVersion: () => void;
}

const ACCESS: Record<Provider, [boolean, string, string][]> = {
  offline: [
    [true, "Одиночна гра", "Після першого завантаження працює без інтернету"],
    [true, "Гра в локальній мережі", "Світ має відкрити гравець, який теж увійшов офлайн"],
    [true, "Сервери з online-mode=false", "Нік там не захищений: на серверах без AuthMe ним може зайти будь-хто"],
    [false, "Офіційні сервери та Realms", "Потрібен вхід через Microsoft — він з'явиться пізніше"],
    [false, "Власний скін", "Щоб побачити свій скін в одиночній грі, потрібен мод CustomSkinLoader"],
  ],
  ely: [
    [true, "Одиночна гра", "Якщо ely.by не відповідає, гра запуститься офлайн під тим самим ніком"],
    [true, "Сервери ely.by", "Сервери, які приймають вхід через ely.by"],
    [true, "Власний скін", "Скін із твого профілю ely.by. Плагіни серверів можуть його замінити"],
    [false, "Офіційні сервери та Realms", "Вони приймають лише вхід через Microsoft"],
  ],
};

export function Play(p: Props) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [touched, setTouched] = useState(false);
  const isEly = p.settings.provider === "ely";
  const nickError = isEly ? null : nicknameError(p.settings.nickname);
  const showNickError = nickError && (touched || p.settings.nickname !== "");

  useEffect(() => {
    const ctx = canvas.current?.getContext("2d");
    if (ctx) drawScene(ctx, p.versionId ?? "brynza");
  }, [p.versionId]);

  return (
    <>
      <section className="hero">
        <canvas ref={canvas} width={SCENE_W} height={SCENE_H} aria-hidden />
        <div className="hero-text">
          <h1>{p.versionId ?? "Версію не вибрано"}</h1>
          {p.version && (
            <p>
              {kindLabel(p.version)}, {formatDate(p.version.releaseTime)}
              {p.version.installed ? " · завантажено" : ""}
            </p>
          )}
        </div>
        <button className="ghost" onClick={p.onPickVersion} disabled={p.phase === "working"}>
          Змінити версію
        </button>
      </section>

      {(p.listError || p.offlineList) && (
        <p className="hint-line">
          {p.listError ?? "Немає мережі: можна грати у вже завантажені версії."}{" "}
          <button className="link" onClick={p.retry}>
            Спробувати ще раз
          </button>
        </p>
      )}

      {p.phase === "idle" && (
        <div className="tabs" role="group" aria-label="Спосіб входу">
          {(["offline", "ely"] as const).map((id) => (
            <button key={id} aria-pressed={p.settings.provider === id} onClick={() => p.change({ provider: id })}>
              {id === "ely" ? "ely.by" : "Офлайн"}
            </button>
          ))}
        </div>
      )}
      {isEly && !p.ely && p.phase === "idle" ? (
        <ElyLogin onLogin={p.setEly} />
      ) : (
        <form
          className="launch"
          onSubmit={(e) => {
            e.preventDefault();
            setTouched(true);
            if (!nickError && p.phase === "idle") p.onPlay();
          }}
        >
          {p.phase === "working" ? (
            <Loading progress={p.progress} onCancel={p.onCancel} />
          ) : (
            <>
              {isEly ? (
                <div className="field">
                  <span className="label">Акаунт ely.by</span>
                  <strong className="who">{p.ely?.name}</strong>
                  <span className="row note">
                    <button
                      type="button"
                      className="link"
                      onClick={() => void api.openSite("ely-skins").catch(p.onError)}
                    >
                      Змінити скін на ely.by
                    </button>
                    {p.phase === "idle" && (
                      <button
                        type="button"
                        className="link"
                        onClick={() => void api.elyLogout().then(() => p.setEly(null), p.onError)}
                      >
                        Вийти
                      </button>
                    )}
                  </span>
                </div>
              ) : (
                <div className="field">
                  <label htmlFor="nick">Нік для офлайн-гри</label>
                  <input
                    id="nick"
                    value={p.settings.nickname}
                    placeholder="Steve_2026"
                    autoComplete="off"
                    autoCapitalize="off"
                    spellCheck={false}
                    maxLength={32}
                    disabled={p.phase === "running"}
                    aria-invalid={!!showNickError}
                    aria-describedby="nick-note"
                    onChange={(e) => p.change({ nickname: e.target.value })}
                    onBlur={() => setTouched(true)}
                  />
                  <span id="nick-note" className={showNickError ? "note bad" : "note"}>
                    {showNickError ? nickError : "За ніком гра розпізнає твій інвентар. Новий нік — новий гравець."}
                  </span>
                </div>
              )}
              {p.phase === "running" ? (
                <button type="button" className="block stop" onClick={p.onStop}>
                  Зупинити гру
                </button>
              ) : (
                <button type="submit" className="block play" disabled={!p.versionId}>
                  {p.version && !p.version.installed ? "Завантажити й грати" : "Грати"}
                </button>
              )}
            </>
          )}
        </form>
      )}

      <section className="access" aria-labelledby="access-title">
        <h2 id="access-title">Що доступно {isEly ? "з ely.by" : "в офлайн-режимі"}</h2>
        <ul>
          {ACCESS[p.settings.provider].map(([ok, name, detail]) => (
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

const CELLS = 32;

function Loading({ progress, onCancel }: { progress: Progress | null; onCancel: () => void }) {
  const pct = progress && percent(progress);
  const lit = pct == null ? 0 : Math.round((pct / 100) * CELLS);
  return (
    <div className="loading">
      <div className="loading-head">
        <span>{progress?.stage ?? "Готуюся"}</span>
        {progress && pct != null && (
          <span className="num">
            {megabytes(progress.doneBytes)} з {megabytes(progress.totalBytes)} МБ
          </span>
        )}
      </div>
      <div
        className={pct == null ? "cells wait" : "cells"}
        role="progressbar"
        aria-label={progress?.stage ?? "Підготовка"}
        aria-valuenow={pct ?? undefined}
        aria-valuemin={0}
        aria-valuemax={100}
      >
        {Array.from({ length: CELLS }, (_, i) => (
          <i key={i} className={i < lit ? "on" : ""} />
        ))}
      </div>
      <button type="button" className="link" onClick={onCancel}>
        Скасувати
      </button>
    </div>
  );
}
