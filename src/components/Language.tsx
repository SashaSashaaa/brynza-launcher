import { useApp } from "../ctx";
import { LANGS, t, type Lang } from "../i18n";

const FLAGS: Record<Lang, [string, string][]> = {
  en: [
    ["#1f3a8a", "M0 0h18v12H0z"],
    [
      "#fff",
      "M0 0h3v1h2v1h2v1h1V0h2v3h1V2h2V1h2V0h3v2h-2v1h-2v1h5v4h-5v1h2v1h2v2h-3v-1h-2v-1h-2V9h-1v3H8V9H7v1H5v1H3v1H0v-2h2V9h2V8H0V4h4V3H2V2H0z",
    ],
    ["#d2233c", "M8 0h2v5h8v2h-8v5H8V7H0V5h8z"],
  ],
  uk: [
    ["#2f6fd6", "M0 0h18v6H0z"],
    ["#ffd63d", "M0 6h18v6H0z"],
  ],
  ru: [
    ["#fff", "M0 0h18v4H0z"],
    ["#2a50b8", "M0 4h18v4H0z"],
    ["#d2233c", "M0 8h18v4H0z"],
  ],
  pl: [
    ["#fff", "M0 0h18v6H0z"],
    ["#dc2545", "M0 6h18v6H0z"],
  ],
  de: [
    ["#0b0b0d", "M0 0h18v4H0z"],
    ["#dd2222", "M0 4h18v4H0z"],
    ["#ffce1f", "M0 8h18v4H0z"],
  ],
};

export function Language() {
  const { settings, change } = useApp();
  return (
    <div className="langs" role="group" aria-label={t("Language")}>
      {LANGS.map(([id, name]) => (
        <button
          key={id}
          type="button"
          lang={id}
          aria-pressed={settings.lang === id}
          onClick={() => change({ lang: id })}
        >
          <svg width={27} height={18} viewBox="0 0 18 12" shapeRendering="crispEdges" aria-hidden>
            {FLAGS[id].map(([fill, d]) => (
              <path key={fill} fill={fill} d={d} />
            ))}
          </svg>
          {name}
        </button>
      ))}
    </div>
  );
}
