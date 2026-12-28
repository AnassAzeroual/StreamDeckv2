// App-wide visual theme preference. It is a local device setting (like the key
// click sound): persisted in localStorage and applied to <html data-theme>.
// index.html applies the stored theme before Angular boots to avoid a flash.

import { Injectable, signal } from '@angular/core';

export type AppThemeId =
  | 'midnight'
  | 'aurora'
  | 'daylight'
  | 'blush'
  | 'rainy-day'
  | 'foggy-day'
  | 'sunny-day'
  | 'moon-night';

export interface AppThemeOption {
  readonly id: AppThemeId;
  readonly label: string;
  readonly description: string;
  readonly themeColor: string;
  readonly scheme: 'dark' | 'light';
}

export const APP_THEMES: readonly AppThemeOption[] = [
  {
    id: 'midnight',
    label: 'Midnight',
    description: 'Deep navy with electric cyan and a violet night glow.',
    themeColor: '#070b14',
    scheme: 'dark',
  },
  {
    id: 'aurora',
    label: 'Aurora',
    description: 'Deep emerald night with teal light and violet aurora.',
    themeColor: '#08110f',
    scheme: 'dark',
  },
  {
    id: 'daylight',
    label: 'Daylight',
    description: 'Warm linen paper with deep teal and terracotta accents.',
    themeColor: '#f2eee4',
    scheme: 'light',
  },
  {
    id: 'blush',
    label: 'Blush',
    description: 'Soft rose-petal white with pink and berry accents.',
    themeColor: '#fff5f7',
    scheme: 'light',
  },
  {
    id: 'rainy-day',
    label: 'Rainy day',
    description: 'Dark storm window with falling rain and glass keys.',
    themeColor: '#04070d',
    scheme: 'dark',
  },
  {
    id: 'foggy-day',
    label: 'Foggy day',
    description: 'Cold silver-blue volumetric mist with frosted glass keys.',
    themeColor: '#0a0f1a',
    scheme: 'dark',
  },
  {
    id: 'sunny-day',
    label: 'Sunny day',
    description: 'One UI daylight with golden sunbeams, lens flare and frosted glass keys.',
    themeColor: '#d2e7f9',
    scheme: 'light',
  },
  {
    id: 'moon-night',
    label: 'Moon night',
    description: 'Clear indigo night with twinkling stars, falling stars and a full moon.',
    themeColor: '#040817',
    scheme: 'dark',
  },
];

export const DEFAULT_APP_THEME: AppThemeId = 'midnight';
export const APP_THEME_STORAGE_KEY = 'streamdeck.app-theme.v1';

export function appThemeById(id: string | null | undefined): AppThemeOption {
  return (
    APP_THEMES.find((theme) => theme.id === id) ??
    APP_THEMES.find((theme) => theme.id === DEFAULT_APP_THEME)!
  );
}

/** Apply the theme to the document and browser chrome metadata. */
export function applyAppTheme(id: AppThemeId): void {
  const root = document.documentElement;
  root.dataset['theme'] = id;
  const meta = document.querySelector<HTMLMetaElement>('meta[name="theme-color"]');
  if (meta) meta.content = appThemeById(id).themeColor;
  syncNativeWindowTheme(id);
}

/** Keep the macOS/Windows titlebar and native controls in the same mode. */
function syncNativeWindowTheme(id: AppThemeId): void {
  if (typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window)) return;
  const scheme = appThemeById(id).scheme;
  void import('@tauri-apps/api/window')
    .then(({ getCurrentWindow }) => getCurrentWindow().setTheme(scheme))
    .catch(() => {
      // Theme preference is still applied in the webview if native sync fails.
    });
}

@Injectable({ providedIn: 'root' })
export class AppThemeStore {
  private readonly current = signal<AppThemeOption>(appThemeById(this.readInitial()));

  readonly theme = this.current.asReadonly();

  constructor() {
    applyAppTheme(this.current().id);
  }

  select(id: string): void {
    const theme = appThemeById(id);
    this.current.set(theme);
    applyAppTheme(theme.id);
    try {
      localStorage.setItem(APP_THEME_STORAGE_KEY, theme.id);
    } catch {
      // Storage can be unavailable (private mode); the in-memory choice still works.
    }
  }

  private readInitial(): string | null {
    try {
      return (
        localStorage.getItem(APP_THEME_STORAGE_KEY) ??
        document.documentElement.dataset['theme'] ??
        null
      );
    } catch {
      return document.documentElement.dataset['theme'] ?? null;
    }
  }
}
