import { TestBed } from '@angular/core/testing';
import { APP_THEMES, APP_THEME_STORAGE_KEY, AppThemeStore, applyAppTheme } from './app-theme';

describe('AppThemeStore', () => {
  let meta: HTMLMetaElement | null;

  beforeEach(() => {
    localStorage.clear();
    delete document.documentElement.dataset['theme'];
    meta = document.querySelector<HTMLMetaElement>('meta[name="theme-color"]');
    if (!meta) {
      meta = document.createElement('meta');
      meta.name = 'theme-color';
      document.head.append(meta);
    }
  });

  afterEach(() => {
    TestBed.resetTestingModule();
    localStorage.clear();
    delete document.documentElement.dataset['theme'];
  });

  it('defines three distinct app themes', () => {
    expect(APP_THEMES.map((theme) => theme.id)).toEqual(['midnight', 'ember', 'daylight']);
    expect(new Set(APP_THEMES.map((theme) => theme.themeColor)).size).toBe(3);
  });

  it('defaults to Midnight and marks the document', () => {
    const store = TestBed.inject(AppThemeStore);
    expect(store.theme().id).toBe('midnight');
    expect(document.documentElement.dataset['theme']).toBe('midnight');
    expect(meta?.content).toBe('#070b14');
  });

  it('switches themes, updates browser chrome and persists the choice', () => {
    const store = TestBed.inject(AppThemeStore);
    store.select('ember');
    expect(store.theme().id).toBe('ember');
    expect(document.documentElement.dataset['theme']).toBe('ember');
    expect(meta?.content).toBe('#0e0a08');
    expect(localStorage.getItem(APP_THEME_STORAGE_KEY)).toBe('ember');

    store.select('daylight');
    expect(store.theme().id).toBe('daylight');
    expect(document.documentElement.dataset['theme']).toBe('daylight');
    expect(meta?.content).toBe('#f2eee4');
    expect(localStorage.getItem(APP_THEME_STORAGE_KEY)).toBe('daylight');
  });

  it('restores a stored theme and falls back from an unknown value', () => {
    localStorage.setItem(APP_THEME_STORAGE_KEY, 'daylight');
    expect(TestBed.inject(AppThemeStore).theme().id).toBe('daylight');

    TestBed.resetTestingModule();
    localStorage.setItem(APP_THEME_STORAGE_KEY, 'not-a-theme');
    expect(TestBed.inject(AppThemeStore).theme().id).toBe('midnight');
  });

  it('applies a theme directly for the pre-boot script path', () => {
    applyAppTheme('daylight');
    expect(document.documentElement.dataset['theme']).toBe('daylight');
    expect(meta?.content).toBe('#f2eee4');
  });
});
