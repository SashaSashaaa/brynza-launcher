import { useState } from "react";
import { api, type DeviceCode, type Provider } from "../api";
import { useApp } from "../ctx";
import { errorText } from "../lib";
import { ElyLogin } from "./ElyLogin";

export function SignIn({ provider }: { provider: Provider }) {
  const { setAccount } = useApp();
  return provider === "ely" ? <ElyLogin onLogin={(p) => setAccount("ely", p)} /> : <MicrosoftLogin />;
}

function MicrosoftLogin() {
  const { info, setAccount } = useApp();
  const [code, setCode] = useState<DeviceCode | null>(null);
  const [error, setError] = useState<string | null>(null);
  if (!info.microsoftEnabled)
    return (
      <p className="launch hint-line">
        Вхід через Microsoft готовий у коді, але чекає на схвалення доступу до Minecraft API. Поки що грай офлайн або
        через ely.by.
      </p>
    );
  const start = async () => {
    setError(null);
    try {
      setCode(await api.msStart());
      const p = await api.msWait();
      if (p) setAccount("microsoft", p);
    } catch (e) {
      setError(errorText(e));
    }
    setCode(null);
  };
  return (
    <div className="launch">
      <div className="field">
        <span className="label">{code ? "Введи цей код на сайті Microsoft" : "Акаунт Microsoft"}</span>
        {code && <strong className="who select">{code.user_code}</strong>}
        <span className={error ? "note bad" : "note"}>
          {error ?? (code ? "Чекаю на підтвердження в браузері…" : "Потрібен акаунт із купленою Java Edition.")}
        </span>
      </div>
      {code ? (
        <>
          <button className="ghost" onClick={() => void api.cancel()}>
            Скасувати
          </button>
          <button className="block" onClick={() => void api.openSite("microsoft-code")}>
            Відкрити сайт
          </button>
        </>
      ) : (
        <button className="block" onClick={() => void start()}>
          Увійти
        </button>
      )}
    </div>
  );
}
