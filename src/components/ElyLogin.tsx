import { useState, type FormEvent } from "react";
import { api, type Profile } from "../api";
import { errorText } from "../lib";

export function ElyLogin({ onLogin }: { onLogin: (p: Profile) => void }) {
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
      const profile = await api.elyLogin(login, password, code ?? "");
      if (profile) onLogin(profile);
      else setCode("");
    } catch (err) {
      setError(errorText(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <form className="launch login" onSubmit={(e) => void submit(e)}>
      <div className="field">
        <label htmlFor="ely-login">Нік або пошта</label>
        <input
          id="ely-login"
          value={login}
          required
          autoComplete="username"
          spellCheck={false}
          autoCapitalize="off"
          onChange={(e) => setLogin(e.target.value)}
        />
        <span className={error ? "note bad" : "note"} role={error ? "alert" : undefined}>
          {error ??
            (code === null
              ? "Пароль іде лише на ely.by і ніде не зберігається."
              : "Введи код із застосунку двофакторного захисту.")}{" "}
          <button type="button" className="link" onClick={() => void api.openSite("ely-register")}>
            Створити акаунт
          </button>
        </span>
      </div>
      {code === null ? (
        <div className="field">
          <label htmlFor="ely-pass">Пароль</label>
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
          <label htmlFor="ely-code">Код</label>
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
      <button className="block" disabled={busy}>
        {busy ? "Входжу…" : "Увійти"}
      </button>
    </form>
  );
}
