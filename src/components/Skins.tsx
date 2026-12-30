import { useCallback, useEffect, useRef, useState } from "react";
import { api, type Skin } from "../api";
import { useApp } from "../ctx";
import { drawFront, loadImage } from "../skin";
import { Skin3D } from "./Skin3D";
import { SkinEditor } from "./SkinEditor";
import { Confirm, InstancePicker } from "./ui";

function Thumb({ skin }: { skin: Skin }) {
  const ref = useRef<HTMLCanvasElement>(null);
  useEffect(() => {
    let live = true;
    void loadImage(skin.image).then(
      (i) => {
        const c = ref.current?.getContext("2d");
        if (live && c) drawFront(c, i, skin.slim);
      },
      () => {},
    );
    return () => void (live = false);
  }, [skin]);
  return <canvas ref={ref} width={16} height={32} aria-hidden />;
}

export function Skins() {
  const { settings, change, inst, act, phase } = useApp();
  const [skins, setSkins] = useState<Skin[] | null>(null);
  const [picked, setPicked] = useState<string | null>(settings.skinId);
  const [query, setQuery] = useState("");
  const [url, setUrl] = useState("");
  const [edit, setEdit] = useState<Skin | "new" | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const load = useCallback(async () => setSkins(await api.skins()), []);
  useEffect(() => void act(load), [load]);
  const skin = skins?.find((s) => s.id === picked) ?? skins?.[0];
  const q = query.trim().toLowerCase();
  const shown = skins?.filter((s) => `${s.name} ${s.tags}`.toLowerCase().includes(q));
  const run = (job: () => Promise<unknown>) =>
    void act(async () => {
      await job();
      await load();
    });
  const png = (s: Skin) => s.image.split(",")[1];
  if (edit)
    return (
      <SkinEditor
        skin={edit === "new" ? null : edit}
        onClose={(id) => {
          setEdit(null);
          if (id) setPicked(id);
          void act(load);
        }}
      />
    );
  return (
    <>
      <header className="head">
        <h1>Скіни</h1>
        <button className="ghost" onClick={() => run(() => api.importSkins(false))}>
          З файлу
        </button>
        <button className="ghost" onClick={() => run(() => api.importSkins(true))}>
          З папки
        </button>
        <button className="block small" onClick={() => setEdit("new")}>
          Намалювати
        </button>
      </header>
      <form
        className="row bar"
        onSubmit={(e) => {
          e.preventDefault();
          run(async () => {
            await api.importSkinUrl(url.trim());
            setUrl("");
          });
        }}
      >
        <input
          className="grow"
          aria-label="Посилання на PNG"
          placeholder="Посилання на PNG: https://…"
          value={url}
          onChange={(e) => setUrl(e.target.value)}
        />
        <button className="ghost" disabled={!url.trim()}>
          Додати
        </button>
        <input
          type="search"
          aria-label="Пошук скіна"
          placeholder="Назва або тег"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      </form>
      {skins?.length === 0 && (
        <p className="empty">Бібліотека порожня. Додай PNG 64×64 чи 64×32 або намалюй свій скін.</p>
      )}
      {skin && (
        <div className="split skins">
          <ul className="grid">
            {shown?.map((s) => (
              <li key={s.id}>
                <button
                  aria-pressed={s.id === skin.id}
                  onClick={() => {
                    setPicked(s.id);
                    setNote(null);
                  }}
                >
                  <Thumb skin={s} />
                  <span>{s.name}</span>
                </button>
              </li>
            ))}
          </ul>
          <aside>
            <Skin3D image={skin.image} slim={skin.slim} />
            <strong>{skin.name}</strong>
            <select
              aria-label="Модель"
              value={skin.slim ? "slim" : "classic"}
              onChange={(e) =>
                run(() =>
                  api.saveSkin({
                    id: skin.id,
                    name: skin.name,
                    tags: skin.tags,
                    slim: e.target.value === "slim",
                    png: png(skin),
                  }),
                )
              }
            >
              <option value="classic">Classic — широкі руки</option>
              <option value="slim">Slim — тонкі руки</option>
            </select>
            {settings.provider === "offline" && <InstancePicker />}
            <button
              className="block small"
              disabled={!inst || phase !== "idle"}
              onClick={() =>
                inst &&
                void act(async () => {
                  setNote(await api.applySkin(skin.id, inst.id));
                  if (settings.provider === "offline") change({ skinId: skin.id });
                })
              }
            >
              {settings.provider === "ely" ? "Застосувати на ely.by" : "Застосувати"}
            </button>
            {note ? (
              <p className="note" role="status">
                {note}
              </p>
            ) : (
              settings.provider === "offline" && (
                <p className="note">
                  Для офлайн-гри лаунчер установить мод CustomSkinLoader. Плагіни серверів можуть показати інший скін.
                </p>
              )
            )}
            <div className="row">
              <button className="ghost" onClick={() => setEdit(skin)}>
                Редагувати
              </button>
              <button className="ghost" onClick={() => void act(() => api.exportSkin(skin.id, skin.name))}>
                Зберегти PNG
              </button>
              <button
                className="ghost"
                onClick={() =>
                  void act(async () => {
                    const blob = new Blob([Uint8Array.from(atob(png(skin)), (c) => c.charCodeAt(0))], {
                      type: "image/png",
                    });
                    await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
                    setNote("Скопійовано.");
                  })
                }
              >
                Копіювати
              </button>
              <Confirm ask="Точно видалити?" onYes={() => run(() => api.deleteSkin(skin.id))}>
                Видалити
              </Confirm>
            </div>
          </aside>
        </div>
      )}
    </>
  );
}
