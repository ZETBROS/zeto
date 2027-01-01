import { Check, Moon, Palette, Sun } from "lucide-react";
import {
  WALLPAPER_THEMES,
  type AppearanceSettings,
  type WallpaperThemeSpec,
} from "../../lib/appearance";
import type { ThemeMode } from "../../types";

export function AppearanceTab({
  theme,
  appearance,
  onSelectThemeMode,
  onSelectWallpaper,
  onUpdateAppearance,
}: {
  readonly theme: ThemeMode;
  readonly appearance: AppearanceSettings;
  readonly onSelectThemeMode: (mode: ThemeMode) => void;
  readonly onSelectWallpaper: (id: WallpaperThemeSpec["id"]) => void;
  readonly onUpdateAppearance: (patch: Partial<AppearanceSettings>) => void;
}) {
  const classicTheme = WALLPAPER_THEMES.find((t) => t.id === "classic")!;
  const darkFantasy = WALLPAPER_THEMES.filter((t) => t.id !== "classic" && t.mode === "dark");
  const lightFantasy = WALLPAPER_THEMES.filter((t) => t.id !== "classic" && t.mode === "light");

  const renderCard = (spec: WallpaperThemeSpec) => {
    const active = appearance.wallpaperId === spec.id;
    return (
      <button
        key={spec.id}
        type="button"
        className={`zbWpCard${active ? " zbWpCard--active" : ""}`}
        aria-pressed={active}
        onClick={() => onSelectWallpaper(spec.id)}
      >
        <div
          className={`zbWpThumb${spec.image ? "" : " zbWpThumb--classic"}`}
          style={spec.image ? { backgroundImage: `url("${spec.image}")` } : undefined}
        >
          <div className="zbWpThumbBadges">
            <span className="zbWpBadge">
              {spec.id === "classic" ? (
                <Palette size={11} />
              ) : spec.mode === "dark" ? (
                <Moon size={10} />
              ) : (
                <Sun size={10} />
              )}
              <span>{spec.id === "classic" ? "Auto" : spec.mode === "dark" ? "Dark" : "Light"}</span>
            </span>
          </div>
        </div>
        <div className="zbWpCardBody">
          <div className="zbWpCardTitleRow">
            <span style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
              {active ? <Check size={13} style={{ color: "var(--accent)" }} /> : null}
              {spec.name}
            </span>
            <span className="zbWpSwatches" aria-hidden="true">
              {spec.swatches.map((hex, i) => (
                <span key={i} className="zbWpSwatch" style={{ background: hex }} />
              ))}
            </span>
          </div>
          <div className="zbWpCardDesc">{spec.description}</div>
        </div>
      </button>
    );
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 14 }}>
      {/* Base Mode */}
      <div className="zbCard" style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
        <div>
          <strong style={{ fontSize: 14, color: "var(--ink)" }}>Color Mode</strong>
          <div className="zbMuted" style={{ fontSize: 12.5, marginTop: 2 }}>
            Choosing any wallpaper below automatically switches Dark or Light mode and updates the full color palette.
          </div>
        </div>
        <div style={{ display: "inline-flex", gap: 6 }}>
          <button
            type="button"
            className={`zbBtn${theme === "dark" ? " zbBtn--primary" : ""}`}
            onClick={() => onSelectThemeMode("dark")}
          >
            <Moon size={14} />
            <span>Dark</span>
          </button>
          <button
            type="button"
            className={`zbBtn${theme === "light" ? " zbBtn--primary" : ""}`}
            onClick={() => onSelectThemeMode("light")}
          >
            <Sun size={14} />
            <span>Light</span>
          </button>
        </div>
      </div>

      {/* Wallpaper Themes */}
      <div className="zbCard" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        <div>
          <strong style={{ fontSize: 14, color: "var(--ink)" }}>Dark Fantasy Worlds</strong>
          <div className="zbMuted" style={{ fontSize: 12, marginTop: 2 }}>
            Switches the full app to dark frosted glass with matching accent colors.
          </div>
        </div>
        <div className="zbWpGrid">{darkFantasy.map(renderCard)}</div>

        <div style={{ height: 1, background: "var(--border)" }} />

        <div>
          <strong style={{ fontSize: 14, color: "var(--ink)" }}>Light Fantasy Worlds</strong>
          <div className="zbMuted" style={{ fontSize: 12, marginTop: 2 }}>
            Switches the full app to bright airy glass with matching pastel accents.
          </div>
        </div>
        <div className="zbWpGrid">{lightFantasy.map(renderCard)}</div>

        <div style={{ height: 1, background: "var(--border)" }} />

        <div>
          <strong style={{ fontSize: 14, color: "var(--ink)" }}>Default Solid Surface</strong>
        </div>
        <div className="zbWpGrid">{renderCard(classicTheme)}</div>
      </div>

      {/* Background & Glass Controls */}
      <div className="zbCard" style={{ display: "flex", flexDirection: "column", gap: 14 }}>
        <strong style={{ fontSize: 14, color: "var(--ink)" }}>Background &amp; Glass</strong>

        <div className="zbSliderRow">
          <div className="zbSliderHead">
            <strong style={{ color: "var(--ink)" }}>Background dim</strong>
            <span className="zbMuted" style={{ fontFamily: "var(--font-mono)", fontSize: 12 }}>
              {appearance.dimLevel}%
            </span>
          </div>
          <input
            type="range"
            className="zbRange"
            min={0}
            max={75}
            step={1}
            aria-label="Background dim percentage"
            value={appearance.dimLevel}
            onChange={(e) => onUpdateAppearance({ dimLevel: Number(e.target.value) })}
          />
        </div>

        <div className="zbSliderRow">
          <div className="zbSliderHead">
            <strong style={{ color: "var(--ink)" }}>Background blur</strong>
            <span className="zbMuted" style={{ fontFamily: "var(--font-mono)", fontSize: 12 }}>
              {appearance.blurPx}px
            </span>
          </div>
          <input
            type="range"
            className="zbRange"
            min={0}
            max={14}
            step={1}
            aria-label="Background blur in pixels"
            value={appearance.blurPx}
            onChange={(e) => onUpdateAppearance({ blurPx: Number(e.target.value) })}
          />
        </div>
      </div>
    </div>
  );
}
