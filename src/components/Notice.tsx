import { useEffect, useRef } from "react";
import { api } from "../api";

/** Показується один раз, при першому запуску. */
export function Notice({ onAccept }: { onAccept: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
  }, []);
  return (
    <dialog ref={ref} className="notice" onCancel={(e) => e.preventDefault()} aria-labelledby="notice-title">
      <h2 id="notice-title">Minecraft — платна гра</h2>
      <p>
        Щоб грати за правилами Mojang (EULA), потрібна куплена копія. Офлайн-режим її не замінює: лаунчер не перевіряє
        ліцензію, тож за це відповідаєш ти.
      </p>
      <p>Офіційні сервери та Realms в офлайн-режимі недоступні.</p>
      <div className="row">
        <button className="block" onClick={onAccept}>
          Зрозуміло
        </button>
        <button className="link" onClick={() => void api.openSite("minecraft")}>
          Відкрити сайт Minecraft
        </button>
      </div>
    </dialog>
  );
}
