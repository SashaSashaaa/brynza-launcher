import { useState } from "react";
import { api, type DeviceCode, type Provider } from "../api";
import { useApp } from "../ctx";
import { errorText } from "../lib";
import { ElyLogin } from "./ElyLogin";
import { t } from "../i18n";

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
        {t(
          "Microsoft sign-in is ready in the code but is waiting for access to the Minecraft API. For now, play offline or through ely.by.",
        )}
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
        <span className="label">
          {code ? t("Enter this code on the Microsoft site") : t("{name} account", { name: "Microsoft" })}
        </span>
        {code && <strong className="who select">{code.user_code}</strong>}
        <span className={error ? "note bad" : "note"}>
          {error ??
            (code ? t("Waiting for confirmation in the browser…") : t("You need an account that owns Java Edition."))}
        </span>
      </div>
      {code ? (
        <>
          <button className="ghost" onClick={() => void api.cancel()}>
            {t("Cancel")}
          </button>
          <button className="block" onClick={() => void api.openSite("microsoft-code")}>
            {t("Open site")}
          </button>
        </>
      ) : (
        <button className="block" onClick={() => void start()}>
          {t("Sign in")}
        </button>
      )}
    </div>
  );
}
