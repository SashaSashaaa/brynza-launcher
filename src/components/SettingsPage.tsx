import { useApp } from "../ctx";
import { api } from "../api";
import { gigabytes } from "../lib";
import { Loading } from "./ui";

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
        <h1>Налаштування</h1>
      </header>
      {phase === "working" && (
        <div className="launch">
          <Loading />
        </div>
      )}
      <div className="settings">
        <div className="field">
          <label htmlFor="mem">Пам'ять для гри: {gigabytes(settings.memoryMb)}</label>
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
              ? `Комп'ютер має ${gigabytes(info.totalMemoryMb)}. Якщо віддати грі майже все, система може гальмувати.`
              : "Для гри без модів зазвичай вистачає 2–4 ГБ."}
          </span>
        </div>
        <div className="field">
          <label htmlFor="java">Власна Java</label>
          <input
            id="java"
            value={settings.javaPath ?? ""}
            placeholder={EXAMPLE[info.os]}
            spellCheck={false}
            onChange={(e) => change({ javaPath: e.target.value || null })}
          />
          <span className="note">Залиш порожнім, і лаунчер сам завантажить потрібну Java з серверів Mojang.</span>
        </div>
        <div className="field">
          <span className="label">Файли гри</span>
          <code>{info.dataDir}</code>
          <div className="row">
            <button
              className="ghost"
              disabled={!inst}
              onClick={() => inst && void act(() => api.openGameFolder(inst.id))}
            >
              Відкрити папку профілю
            </button>
            <button
              className="ghost"
              disabled={!inst || phase !== "idle"}
              onClick={() => inst && void work(() => api.verify(inst.id), `Файли версії ${inst.versionId} цілі.`)}
            >
              Перевірити файли{inst ? ` ${inst.versionId}` : ""}
            </button>
          </div>
          <span className="note">Перевірка порівнює хеші файлів і завантажує пошкоджені заново.</span>
        </div>
      </div>
    </>
  );
}
