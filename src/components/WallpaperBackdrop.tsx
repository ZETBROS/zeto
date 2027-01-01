import { useMemo, type CSSProperties } from "react";
import { getWallpaperTheme, type AppearanceSettings } from "../lib/appearance";
import type { ThemeMode } from "../types";

// 1st and 3rd dark themes: Astral Clocktower, Winter Citadel
const SNOW_THEMES = new Set(["astral-clocktower", "winter-citadel"]);
// 1st and 3rd light themes: Sunlit Skyfalls, Sakura Conservatory
const PETAL_THEMES = new Set(["sunlit-skyfalls", "sakura-conservatory"]);

export function WallpaperBackdrop({
  appearance,
  theme,
}: {
  readonly appearance: AppearanceSettings;
  readonly theme: ThemeMode;
}) {
  const spec = getWallpaperTheme(appearance.wallpaperId);
  const showSnow = theme === "dark" && SNOW_THEMES.has(appearance.wallpaperId);
  const showPetals = theme === "light" && PETAL_THEMES.has(appearance.wallpaperId);

  const snowflakes = useMemo(
    () =>
      Array.from({ length: 30 }).map((_, i) => {
        const size = 2.5 + ((i * 7) % 5);
        return {
          left: `${(i * 3.4 + ((i * 11) % 7)) % 100}%`,
          width: `${size}px`,
          height: `${size}px`,
          dur: `${11 + ((i * 5) % 10)}s`,
          delay: `${-((i * 2.3) % 14)}s`,
          drift: `${(i % 2 === 0 ? 1 : -1) * (16 + ((i * 9) % 34))}px`,
          op: `${(0.35 + ((i * 13) % 50) / 100).toFixed(2)}`,
        };
      }),
    [],
  );

  const petals = useMemo(
    () =>
      Array.from({ length: 18 }).map((_, i) => {
        const w = 7 + ((i * 3) % 6);
        return {
          left: `${(i * 5.8 + ((i * 9) % 8)) % 100}%`,
          width: `${w}px`,
          height: `${Math.round(w * 0.65)}px`,
          dur: `${12 + ((i * 4) % 9)}s`,
          delay: `${-((i * 2.7) % 16)}s`,
          drift: `${50 + ((i * 17) % 85)}px`,
        };
      }),
    [],
  );

  if (!spec.image) return null;

  return (
    <div className="zbWallpaperBackdrop" aria-hidden="true">
      <div
        className="zbWallpaperImg"
        style={{ backgroundImage: `url("${spec.image}")` }}
      />
      <div className="zbWallpaperScrim" />

      {showSnow ? (
        <div className="zbWpSnowLayer">
          {snowflakes.map((s, i) => (
            <span
              key={i}
              className="zbWpSnowflake"
              style={
                {
                  left: s.left,
                  width: s.width,
                  height: s.height,
                  "--snow-dur": s.dur,
                  "--snow-delay": s.delay,
                  "--snow-drift": s.drift,
                  "--snow-op": s.op,
                } as CSSProperties
              }
            />
          ))}
        </div>
      ) : null}

      {showPetals ? (
        <div className="zbWpPetalLayer">
          {petals.map((p, i) => (
            <span
              key={i}
              className="zbWpPetal"
              style={
                {
                  left: p.left,
                  width: p.width,
                  height: p.height,
                  "--petal-dur": p.dur,
                  "--petal-delay": p.delay,
                  "--petal-drift": p.drift,
                } as CSSProperties
              }
            />
          ))}
        </div>
      ) : null}
    </div>
  );
}
