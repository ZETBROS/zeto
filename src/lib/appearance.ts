import type { ThemeMode } from "../types";

export type WallpaperThemeId =
  | "classic"
  | "astral-clocktower"
  | "moonlit-cascade"
  | "winter-citadel"
  | "sunlit-skyfalls"
  | "alpine-dawn"
  | "sakura-conservatory";

export interface WallpaperThemeSpec {
  readonly id: WallpaperThemeId;
  readonly name: string;
  readonly mode: ThemeMode;
  readonly image: string | null;
  readonly description: string;
  readonly defaultDim: number;
  readonly defaultBlur: number;
  readonly swatches: readonly [string, string, string];
}

export interface AppearanceSettings {
  readonly wallpaperId: WallpaperThemeId;
  readonly dimLevel: number;
  readonly blurPx: number;
  readonly lastDarkWallpaperId: WallpaperThemeId;
  readonly lastLightWallpaperId: WallpaperThemeId;
}

const STORAGE_KEY = "zeto:appearance:v1";

export const WALLPAPER_THEMES: readonly WallpaperThemeSpec[] = [
  {
    id: "classic",
    name: "Classic Matte",
    mode: "dark",
    image: null,
    description: "Solid neutral graphite or crisp paper canvas matching your Dark / Light toggle.",
    defaultDim: 0,
    defaultBlur: 0,
    swatches: ["#1c1c1e", "#22c5d4", "#ececec"],
  },
  {
    id: "astral-clocktower",
    name: "Astral Clocktower",
    mode: "dark",
    image: "/wallpapers/astral-clocktower.jpg",
    description: "Floating twilight clocktower above clouds with warm brass astrolabe glow.",
    defaultDim: 28,
    defaultBlur: 0,
    swatches: ["#0d1726", "#e0b467", "#55c6d4"],
  },
  {
    id: "moonlit-cascade",
    name: "Moonlit Cascade",
    mode: "dark",
    image: "/wallpapers/moonlit-cascade.jpg",
    description: "Twin waterfalls plunging into a bioluminescent sapphire lagoon under moonlight.",
    defaultDim: 30,
    defaultBlur: 0,
    swatches: ["#0b1922", "#36e0d4", "#8fd3de"],
  },
  {
    id: "winter-citadel",
    name: "Winter Citadel",
    mode: "dark",
    image: "/wallpapers/winter-citadel.jpg",
    description: "Blue-hour aurora valley with a distant crystal spire over snowy peaks.",
    defaultDim: 26,
    defaultBlur: 0,
    swatches: ["#0e1726", "#7dd3fc", "#b8d4f0"],
  },
  {
    id: "sunlit-skyfalls",
    name: "Sunlit Skyfalls",
    mode: "light",
    image: "/wallpapers/sunlit-skyfalls.jpg",
    description: "Floating morning sky-islands with turquoise cascades and bright ivory clouds.",
    defaultDim: 28,
    defaultBlur: 0,
    swatches: ["#eef6f8", "#0b7a86", "#d8ecf0"],
  },
  {
    id: "alpine-dawn",
    name: "Alpine Dawn",
    mode: "light",
    image: "/wallpapers/alpine-dawn.jpg",
    description: "Pastel rose-gold alpine snow valley bathed in calm morning mist.",
    defaultDim: 24,
    defaultBlur: 0,
    swatches: ["#f5f4f8", "#35658e", "#e8d5d0"],
  },
  {
    id: "sakura-conservatory",
    name: "Sakura Conservatory",
    mode: "light",
    image: "/wallpapers/sakura-conservatory.jpg",
    description: "Sunlit ivory-jade glass conservatory with warm morning light and blossoms.",
    defaultDim: 26,
    defaultBlur: 0,
    swatches: ["#faf6f4", "#b34b6e", "#dce6df"],
  },
];

export const DEFAULT_APPEARANCE: AppearanceSettings = {
  wallpaperId: "classic",
  dimLevel: 28,
  blurPx: 0,
  lastDarkWallpaperId: "astral-clocktower",
  lastLightWallpaperId: "sunlit-skyfalls",
};

const VALID_IDS = new Set<string>(WALLPAPER_THEMES.map((t) => t.id));

export function isWallpaperThemeId(raw: unknown): raw is WallpaperThemeId {
  return typeof raw === "string" && VALID_IDS.has(raw);
}

export function getWallpaperTheme(id: WallpaperThemeId): WallpaperThemeSpec {
  return WALLPAPER_THEMES.find((t) => t.id === id) ?? WALLPAPER_THEMES[0];
}

export function clampAppearance(raw: Partial<AppearanceSettings> | null | undefined): AppearanceSettings {
  const src = raw ?? {};
  const wallpaperId = isWallpaperThemeId(src.wallpaperId)
    ? src.wallpaperId
    : DEFAULT_APPEARANCE.wallpaperId;
  const lastDarkWallpaperId =
    isWallpaperThemeId(src.lastDarkWallpaperId) && getWallpaperTheme(src.lastDarkWallpaperId).mode === "dark"
      ? src.lastDarkWallpaperId
      : DEFAULT_APPEARANCE.lastDarkWallpaperId;
  const lastLightWallpaperId =
    isWallpaperThemeId(src.lastLightWallpaperId) && getWallpaperTheme(src.lastLightWallpaperId).mode === "light"
      ? src.lastLightWallpaperId
      : DEFAULT_APPEARANCE.lastLightWallpaperId;
  const dim = Number(src.dimLevel);
  const blur = Number(src.blurPx);
  return {
    wallpaperId,
    dimLevel: Number.isFinite(dim) ? Math.max(0, Math.min(75, Math.round(dim))) : DEFAULT_APPEARANCE.dimLevel,
    blurPx: Number.isFinite(blur) ? Math.max(0, Math.min(14, Math.round(blur))) : DEFAULT_APPEARANCE.blurPx,
    lastDarkWallpaperId,
    lastLightWallpaperId,
  };
}

export function loadAppearance(): AppearanceSettings {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return DEFAULT_APPEARANCE;
    return clampAppearance(JSON.parse(raw) as Partial<AppearanceSettings>);
  } catch {
    return DEFAULT_APPEARANCE;
  }
}

export function saveAppearance(next: AppearanceSettings): void {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
  } catch {
    // ignore storage quota errors
  }
}

export function applyAppearanceToRoot(appearance: AppearanceSettings, themeMode?: ThemeMode): void {
  const root = document.documentElement;
  const spec = getWallpaperTheme(appearance.wallpaperId);
  const resolvedMode = themeMode ?? (spec.id === "classic" ? undefined : spec.mode);
  if (resolvedMode === "dark" || resolvedMode === "light") {
    root.setAttribute("data-theme", resolvedMode);
  }
  root.setAttribute("data-wallpaper", appearance.wallpaperId);
  root.style.setProperty("--zb-wp-dim", `${(appearance.dimLevel / 100).toFixed(2)}`);
  root.style.setProperty("--zb-wp-blur", `${appearance.blurPx}px`);
}

export function selectWallpaperPreset(
  current: AppearanceSettings,
  presetId: WallpaperThemeId,
  currentMode: ThemeMode,
): { readonly appearance: AppearanceSettings; readonly nextMode: ThemeMode } {
  const spec = getWallpaperTheme(presetId);
  if (presetId === "classic") {
    return {
      nextMode: currentMode,
      appearance: {
        ...current,
        wallpaperId: "classic",
      },
    };
  }
  return {
    nextMode: spec.mode,
    appearance: {
      ...current,
      wallpaperId: spec.id,
      dimLevel: spec.defaultDim,
      blurPx: spec.defaultBlur,
      ...(spec.mode === "dark"
        ? { lastDarkWallpaperId: spec.id }
        : { lastLightWallpaperId: spec.id }),
    },
  };
}

export function syncWallpaperForModeToggle(
  current: AppearanceSettings,
  nextMode: ThemeMode,
): AppearanceSettings {
  if (current.wallpaperId === "classic") return current;
  const activeSpec = getWallpaperTheme(current.wallpaperId);
  if (activeSpec.mode === nextMode) return current;
  const targetId =
    nextMode === "dark" ? current.lastDarkWallpaperId : current.lastLightWallpaperId;
  const targetSpec = getWallpaperTheme(targetId);
  return {
    ...current,
    wallpaperId: targetSpec.id,
  };
}
