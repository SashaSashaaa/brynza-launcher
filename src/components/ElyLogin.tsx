import { useState, type FormEvent } from "react";
import { api, type Account } from "../api";
import { errorText } from "../lib";
import { t } from "../i18n";

export function ElyLogin({ onLogin }: { onLogin: (a: Account) => void }) {
  const [login, setLogin] = useState("");
  const [password, setPassword] = useState("");
  const [code, setCode] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const submit = async (e: FormEvent) => {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const account = await api.elyLogin(login, password, code ?? "");
      if (account) return onLogin(account);
      setCode("");
    } catch (err) {
      setError(errorText(err));
    }
    setBusy(false);
  };

  return (
    <form className="acc-form" onSubmit={(e) => void submit(e)}>
      <div className="field">
        <label htmlFor="ely-login">{t("Nickname or email")}</label>
        <input
          id="ely-login"
          value={login}
          required
          autoFocus
          autoComplete="username"
          spellCheck={false}
          autoCapitalize="off"
          onChange={(e) => setLogin(e.target.value)}
        />
        <span className={error ? "note bad" : "note"} role={error ? "alert" : undefined}>
          {error ??
            (code === null
              ? t("Your password goes only to ely.by and is never stored.")
              : t("Enter the code from your two-factor app."))}{" "}
          <button type="button" className="link" onClick={() => void api.openSite("ely-register")}>
            {t("Create account")}
          </button>
        </span>
      </div>
      {code === null ? (
        <div className="field">
          <label htmlFor="ely-pass">{t("Password")}</label>
          <input
            id="ely-pass"
            type="password"
            value={password}
            required
            autoComplete="current-password"
            onChange={(e) => setPassword(e.target.value)}
          />
        </div>
      ) : (
        <div className="field">
          <label htmlFor="ely-code">{t("Code")}</label>
          <input
            id="ely-code"
            value={code}
            required
            autoFocus
            inputMode="numeric"
            autoComplete="one-time-code"
            onChange={(e) => setCode(e.target.value)}
          />
        </div>
      )}
      <button className="block small" disabled={busy}>
        {busy ? t("Signing in…") : t("Sign in")}
      </button>
    </form>
  );
}
