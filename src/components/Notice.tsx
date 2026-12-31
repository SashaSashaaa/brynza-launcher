import { useEffect, useRef } from "react";
import { Language } from "./Language";
import { api } from "../api";
import { t } from "../i18n";

/** Показується один раз, при першому запуску. */
export function Notice({ onAccept }: { onAccept: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
  }, []);
  return (
    <dialog ref={ref} className="notice" onCancel={(e) => e.preventDefault()} aria-labelledby="notice-title">
      <Language />
      <h2 id="notice-title">{t("Minecraft is a paid game")}</h2>
      <p>
        {t(
          "Mojang's rules (EULA) require a purchased copy. Offline mode does not replace it: the launcher does not check your license, so this is your responsibility.",
        )}
      </p>
      <p>{t("Official servers and Realms are unavailable in offline mode.")}</p>
      <div className="row">
        <button className="block" onClick={onAccept}>
          {t("Got it")}
        </button>
        <button className="link" onClick={() => void api.openSite("minecraft")}>
          {t("Open the Minecraft site")}
        </button>
      </div>
    </dialog>
  );
}
