import { useApp } from "../ctx";
import { api } from "../api";
import { gigabytes } from "../lib";
import { Language } from "./Language";
import { Loading } from "./ui";
import { t } from "../i18n";

const EXAMPLE = {
  macos: "/Library/Java/JavaVirtualMachines/…/Contents/Home/bin/java",
  windows: "C:\\Program Files\\Java\\…\\bin\\java.exe",
  linux: "/usr/lib/jvm/…/bin/java",
};

export function SettingsPage() {
  const { info, settings, change, inst, phase, act, work } = useApp();
  const max = Math.max(2048, Math.min(32768, Math.floor(info.totalMemoryMb / 512) * 512));
  const tooMuch = settings.memoryMb > info.totalMemoryMb * 0.75;
  return (
    <>
      <header className="head">
        <h1>{t("Settings")}</h1>
      </header>
      {phase === "working" && (
        <div className="launch">
          <Loading />
        </div>
      )}
      <div className="settings">
        <div className="field">
          <span className="label">{t("Language")}</span>
          <Language />
        </div>
        <div className="field">
          <label htmlFor="mem">{t("Memory for the game: {size}", { size: gigabytes(settings.memoryMb) })}</label>
          <input
            id="mem"
            type="range"
            min={1024}
            max={max}
            step={512}
            value={Math.min(settings.memoryMb, max)}
            onChange={(e) => change({ memoryMb: Number(e.target.value) })}
          />
          <span className={tooMuch ? "note bad" : "note"}>
            {tooMuch
              ? t("This computer has {size}. If the game gets almost all of it, the system may slow down.", {
                  size: gigabytes(info.totalMemoryMb),
                })
              : t("2–4 GB is usually enough without mods.")}
          </span>
        </div>
        <div className="field">
          <label className="check">
            <input
              type="checkbox"
              checked={settings.fullscreen}
              onChange={(e) => change({ fullscreen: e.target.checked })}
            />
            {t("Start the game in fullscreen")}
          </label>
          <span className="note">
            {t("To leave it, turn off “Fullscreen” in the game's video settings. Works from version 1.6.")}
          </span>
        </div>
        <div className="field">
          <label htmlFor="java">{t("Custom Java")}</label>
          <input
            id="java"
            value={settings.javaPath ?? ""}
            placeholder={EXAMPLE[info.os]}
            spellCheck={false}
            onChange={(e) => change({ javaPath: e.target.value || null })}
          />
          <span className="note">
            {t("Leave empty and the launcher will download the right Java from Mojang's servers.")}
          </span>
        </div>
        <div className="field">
          <span className="label">{t("Game files")}</span>
          <code>{info.dataDir}</code>
          <div className="row">
            <button
              className="ghost"
              disabled={!inst}
              onClick={() => inst && void act(() => api.openGameFolder(inst.id))}
            >
              {t("Open profile folder")}
            </button>
            <button
              className="ghost"
              disabled={!inst || phase !== "idle"}
              onClick={() =>
                inst &&
                void work(
                  () => api.verify(inst.id),
                  t("The files of version {version} are intact.", { version: inst.versionId }),
                )
              }
            >
              {t("Check files")}
              {inst ? ` ${inst.versionId}` : ""}
            </button>
          </div>
          <span className="note">{t("The check compares file hashes and downloads damaged files again.")}</span>
        </div>
        <p className="note">
          {t("Version {version}", { version: info.launcherVersion })}
          {" · "}
          {t("Unofficial launcher, not affiliated with Mojang or Microsoft.")}
        </p>
      </div>
    </>
  );
}
