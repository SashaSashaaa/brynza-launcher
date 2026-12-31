import { useEffect, useRef, useState } from "react";
import { SkinViewer, WalkingAnimation } from "skinview3d";
import { t } from "../i18n";

export function Skin3D({ image, slim, tick = 0 }: { image: string | HTMLCanvasElement; slim: boolean; tick?: number }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const viewer = useRef<SkinViewer | null>(null);
  const [walk, setWalk] = useState(true);
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    try {
      const v = new SkinViewer({ canvas: canvas.current!, width: 240, height: 320 });
      v.zoom = 0.85;
      v.controls.enableZoom = false;
      v.playerObject.rotation.y = 0.5;
      viewer.current = v;
      return () => {
        v.dispose();
        viewer.current = null;
      };
    } catch {
      setFailed(true);
    }
  }, []);
  useEffect(() => {
    void viewer.current?.loadSkin(image as string, { model: slim ? "slim" : "default" });
  }, [image, slim, tick]);
  useEffect(() => {
    if (viewer.current) viewer.current.animation = walk ? new WalkingAnimation() : null;
  }, [walk]);
  if (failed) return <p className="note">{t("3D preview is unavailable: this system does not support WebGL.")}</p>;
  return (
    <div className="viewer">
      <canvas ref={canvas} aria-label={t("3D skin preview. Drag to rotate")} />
      <label className="check">
        <input type="checkbox" checked={walk} onChange={(e) => setWalk(e.target.checked)} />
        {t("Walking")}
      </label>
    </div>
  );
}
