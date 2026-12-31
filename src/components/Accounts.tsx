import { useState, type FormEvent, type ReactNode } from "react";
import { api, type Account, type DeviceCode, type Provider } from "../api";
import { useApp } from "../ctx";
import { errorText, nicknameError } from "../lib";
import { t } from "../i18n";
import { ElyLogin } from "./ElyLogin";
import { Act, Confirm, ProviderIcon } from "./ui";

type Mode = "info" | "add" | "help" | "edit" | Provider;

export function Accounts() {
  const { info, accounts, account, setAccounts, change, act, go, phase } = useApp();
  const [mode, setMode] = useState<Mode>(accounts.length ? "info" : "add");
  const busy = phase !== "idle";

  /** Доданий акаунт одразу стає вибраним; `old` — той, на чиє місце він став. */
  const done = (a: Account, old?: string) => {
    setAccounts((all) =>
      all.some((x) => x.id === (old ?? a.id)) ? all.map((x) => (x.id === (old ?? a.id) ? a : x)) : [...all, a],
    );
    change({ account: a.id });
    setMode("info");
  };
  const remove = (a: Account) =>
    void act(async () => {
      await api.removeAccount(a.id);
      const rest = accounts.filter((x) => x.id !== a.id);
      setAccounts(() => rest);
      change({ account: rest[0]?.id ?? null });
      setMode(rest.length ? "info" : "add");
    });
  const panel = (title: string, back: Mode | null, children: ReactNode) => (
    <section className="acc-panel">
      <h2>
        {back && <Act icon="back" label={t("Back")} onClick={() => setMode(back)} />}
        {title}
      </h2>
      {children}
    </section>
  );
  const start = accounts.length ? "info" : null;

  return (
    <>
      <header className="head">
        <h1>{t("Accounts")}</h1>
      </header>
      <div className="acc">
        <section className="acc-list" aria-label={t("Accounts")}>
          <ul>
            {accounts.map((a) => (
              <li key={a.id}>
                <button
                  type="button"
                  aria-pressed={a.id === account?.id}
                  disabled={busy}
                  onClick={() => {
                    change({ account: a.id });
                    setMode(mode === "edit" ? "edit" : "info");
                  }}
                >
                  <ProviderIcon provider={a.provider} />
                  <span>{a.name}</span>
                </button>
              </li>
            ))}
          </ul>
          <footer>
            <Act icon="add" label={t("Add account")} disabled={busy} onClick={() => setMode("add")} />
            <Act
              icon="edit"
              label={t("Change or delete")}
              disabled={busy || !account}
              onClick={() => setMode("edit")}
            />
            <Act icon="home" label={t("Back to the game")} onClick={() => go("play")} />
          </footer>
        </section>
        {mode === "info" &&
          panel(
            t("Account manager"),
            null,
            <>
              <p>{t("Click an account to play with it.")}</p>
              <p>{t("The buttons under the list add an account, change or delete the chosen one, and return to the game.")}</p>
            </>,
          )}
        {mode === "add" &&
          panel(
            t("Add account"),
            start,
            <div className="acc-ways">
              <Way provider="ely" name={t("ely.by (skin system)")} onClick={() => setMode("ely")} />
              <Way
                provider="microsoft"
                name="Microsoft"
                off={info.microsoftEnabled ? undefined : t("Microsoft sign-in is not available yet")}
                onClick={() => setMode("microsoft")}
              />
              <Way provider="offline" name={t("Offline (no password)")} onClick={() => setMode("offline")} />
              <button type="button" className="link" onClick={() => setMode("help")}>
                {t("Which one should I choose?")}
              </button>
            </div>,
          )}
        {mode === "help" &&
          panel(
            t("Which one should I choose?"),
            "add",
            <>
              <p>{t("ely.by: a free account with a skin. Works in singleplayer and on servers that accept ely.by.")}</p>
              <p>{t("Microsoft: for those who bought Minecraft. Opens official servers and Realms.")}</p>
              <p>{t("Offline: just a nickname. Enough for singleplayer and servers with online-mode=false.")}</p>
              <button type="button" className="link" onClick={() => void api.openSite("minecraft")}>
                {t("Buy Minecraft")}
              </button>
            </>,
          )}
        {mode === "offline" && panel(t("Offline account"), "add", <Nickname onDone={done} />)}
        {mode === "ely" && panel(t("{name} account", { name: "ely.by" }), "add", <ElyLogin onLogin={done} />)}
        {mode === "microsoft" &&
          panel(t("{name} account", { name: "Microsoft" }), "add", <MicrosoftLogin onLogin={done} />)}
        {mode === "edit" &&
          account &&
          panel(
            t("Editing"),
            "info",
            <>
              {account.provider === "offline" ? (
                <Nickname key={account.id} old={account} onDone={(a) => done(a, account.id)} />
              ) : (
                <>
                  <p className="acc-name">
                    <ProviderIcon provider={account.provider} />
                    <span>{account.name}</span>
                  </p>
                  <button type="button" className="ghost" onClick={() => setMode(account.provider)}>
                    {t("Sign in again")}
                  </button>
                </>
              )}
              <Confirm key={`${account.id}/x`} ask={t("Delete the account?")} disabled={busy} onYes={() => remove(account)}>
                {t("Delete account")}
              </Confirm>
              <p className="note">{t("Only the entry in the launcher is deleted. Your worlds stay.")}</p>
            </>,
          )}
      </div>
    </>
  );
}

function Way({ provider, name, off, onClick }: { provider: Provider; name: string; off?: string; onClick: () => void }) {
  return (
    <button type="button" className="ghost" disabled={!!off} onClick={onClick}>
      <ProviderIcon provider={provider} />
      <span>
        {name}
        {off && <small>{off}</small>}
      </span>
    </button>
  );
}

function Nickname({ old, onDone }: { old?: Account; onDone: (a: Account) => void }) {
  const [name, setName] = useState(old?.name ?? "");
  const [error, setError] = useState<string | null>(null);
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    const bad = nicknameError(name);
    setError(bad);
    if (bad) return;
    try {
      onDone(await api.offline(name, old?.id ?? null));
    } catch (err) {
      setError(errorText(err));
    }
  };
  return (
    <form className="acc-form" noValidate onSubmit={(e) => void submit(e)}>
      <div className="field">
        <label htmlFor="nick">{t("Nickname")}</label>
        <input
          id="nick"
          value={name}
          placeholder="Steve_2026"
          autoFocus
          autoComplete="off"
          autoCapitalize="off"
          spellCheck={false}
          maxLength={32}
          aria-invalid={!!error}
          aria-describedby="nick-note"
          onChange={(e) => {
            setName(e.target.value);
            setError(null);
          }}
        />
        <span id="nick-note" className={error ? "note bad" : "note"} role={error ? "alert" : undefined}>
          {error ?? t("The game ties your inventory to this nickname. A new nickname is a new player.")}
        </span>
      </div>
      <button className="block small" disabled={old && name.trim() === old.name}>
        {old ? t("Change") : t("Add")}
      </button>
    </form>
  );
}

function MicrosoftLogin({ onLogin }: { onLogin: (a: Account) => void }) {
  const [code, setCode] = useState<DeviceCode | null>(null);
  const [error, setError] = useState<string | null>(null);
  const start = async () => {
    setError(null);
    try {
      setCode(await api.msStart());
      const a = await api.msWait();
      if (a) return onLogin(a);
    } catch (e) {
      setError(errorText(e));
    }
    setCode(null);
  };
  return (
    <div className="acc-form">
      {code && (
        <div className="field">
          <span className="label">{t("Enter this code on the Microsoft site")}</span>
          <strong className="who select">{code.user_code}</strong>
        </div>
      )}
      <p className={error ? "note bad" : "note"}>
        {error ??
          (code ? t("Waiting for confirmation in the browser…") : t("You need an account that owns Java Edition."))}
      </p>
      {code ? (
        <div className="row">
          <button type="button" className="block small" onClick={() => void api.openSite("microsoft-code")}>
            {t("Open site")}
          </button>
          <button type="button" className="ghost" onClick={() => void api.cancel()}>
            {t("Cancel")}
          </button>
        </div>
      ) : (
        <button type="button" className="block small" onClick={() => void start()}>
          {t("Sign in")}
        </button>
      )}
    </div>
  );
}
