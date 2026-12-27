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

  it('defines four distinct app themes', () => {
    expect(APP_THEMES.map((theme) => theme.id)).toEqual([
      'midnight',
      'aurora',
      'daylight',
      'blush',
    ]);
    expect(new Set(APP_THEMES.map((theme) => theme.themeColor)).size).toBe(4);
  });

  it('defaults to Midnight and marks the document', () => {
    const store = TestBed.inject(AppThemeStore);
    expect(store.theme().id).toBe('midnight');
    expect(document.documentElement.dataset['theme']).toBe('midnight');
    expect(meta?.content).toBe('#070b14');
  });

  it('switches themes, updates browser chrome and persists the choice', () => {
    const store = TestBed.inject(AppThemeStore);
    store.select('aurora');
    expect(store.theme().id).toBe('aurora');
    expect(document.documentElement.dataset['theme']).toBe('aurora');
    expect(meta?.content).toBe('#08110f');
    expect(localStorage.getItem(APP_THEME_STORAGE_KEY)).toBe('aurora');

    store.select('daylight');
    expect(store.theme().id).toBe('daylight');
    expect(document.documentElement.dataset['theme']).toBe('daylight');
    expect(meta?.content).toBe('#f2eee4');
    expect(localStorage.getItem(APP_THEME_STORAGE_KEY)).toBe('daylight');

    store.select('blush');
    expect(store.theme().id).toBe('blush');
    expect(document.documentElement.dataset['theme']).toBe('blush');
    expect(meta?.content).toBe('#fff5f7');
    expect(localStorage.getItem(APP_THEME_STORAGE_KEY)).toBe('blush');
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
