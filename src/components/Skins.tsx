import { useCallback, useEffect, useRef, useState } from "react";
import { api, type Skin } from "../api";
import { useApp } from "../ctx";
import { drawFront, loadImage } from "../skin";
import { Skin3D } from "./Skin3D";
import { SkinEditor } from "./SkinEditor";
import { Act, InstancePicker } from "./ui";
import { t } from "../i18n";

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
  const { settings, change, account, inst, act, phase } = useApp();
  const provider = account?.provider ?? "offline";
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
        <h1>{t("Skins")}</h1>
        <button className="ghost" onClick={() => run(() => api.importSkins(false))}>
          {t("From file")}
        </button>
        <button className="ghost" onClick={() => run(() => api.importSkins(true))}>
          {t("From folder")}
        </button>
        <button className="block small" onClick={() => setEdit("new")}>
          {t("Draw")}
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
          aria-label={t("PNG link")}
          placeholder={t("PNG link: https://…")}
          value={url}
          onChange={(e) => setUrl(e.target.value)}
        />
        <button className="ghost" disabled={!url.trim()}>
          {t("Add")}
        </button>
        <input
          type="search"
          aria-label={t("Search skins")}
          placeholder={t("Name or tag")}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
      </form>
      {skins?.length === 0 && (
        <p className="empty">{t("Your library is empty. Add a 64×64 or 64×32 PNG, or draw your own skin.")}</p>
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
              aria-label={t("Model")}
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
              <option value="classic">{t("Classic: wide arms")}</option>
              <option value="slim">{t("Slim: thin arms")}</option>
            </select>
            {provider === "offline" && <InstancePicker />}
            <button
              className="block small"
              disabled={!inst || phase !== "idle"}
              onClick={() =>
                inst &&
                void act(async () => {
                  setNote(await api.applySkin(skin.id, inst.id));
                  if (provider === "offline") change({ skinId: skin.id });
                })
              }
            >
              {provider === "ely" ? t("Apply on ely.by") : t("Apply")}
            </button>
            {note ? (
              <p className="note" role="status">
                {note}
              </p>
            ) : (
              provider === "offline" && (
                <p className="note">
                  {t(
                    "For offline play the launcher will install the CustomSkinLoader mod. Server plugins may show a different skin.",
                  )}
                </p>
              )
            )}
            <div className="row">
              <Act icon="edit" label={t("Edit skin")} onClick={() => setEdit(skin)} />
              <Act
                icon="get"
                label={t("Save PNG")}
                onClick={() => void act(() => api.exportSkin(skin.id, skin.name))}
              />
              <Act
                icon="copy"
                label={t("Copy")}
                onClick={() =>
                  void act(async () => {
                    const blob = new Blob([Uint8Array.from(atob(png(skin)), (c) => c.charCodeAt(0))], {
                      type: "image/png",
                    });
                    await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
                    setNote(t("Copied."));
                  })
                }
              />
              <Act
                icon="trash"
                label={t("Delete")}
                ask={t("Really delete?")}
                onClick={() => run(() => api.deleteSkin(skin.id))}
              />
            </div>
          </aside>
        </div>
      )}
    </>
  );
}
