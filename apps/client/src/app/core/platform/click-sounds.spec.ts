import { TestBed } from '@angular/core/testing';
import { afterEach, describe, expect, it } from 'vitest';
import {
  CLICK_SOUNDS,
  CLICK_SOUND_STORAGE_KEY,
  ClickSoundStore,
  DEFAULT_CLICK_SOUND_ID,
  clickSoundById,
} from './click-sounds';

describe('click sounds', () => {
  afterEach(() => {
    localStorage.clear();
    TestBed.resetTestingModule();
  });

  it('contains the silent option plus the five curated sounds with unique ids', () => {
    expect(CLICK_SOUNDS).toHaveLength(6);
    expect(new Set(CLICK_SOUNDS.map((sound) => sound.id)).size).toBe(6);
    expect(CLICK_SOUNDS.some((sound) => sound.id === 'none' && sound.file === null)).toBe(true);
    expect(
      CLICK_SOUNDS.filter((sound) => sound.file !== null).every((sound) =>
        sound.file!.startsWith('sounds/'),
      ),
    ).toBe(true);
    expect(clickSoundById('not-a-sound').id).toBe(DEFAULT_CLICK_SOUND_ID);
    expect(clickSoundById(null).id).toBe(DEFAULT_CLICK_SOUND_ID);
  });

  it('selects a sound and persists the choice', () => {
    const first = TestBed.inject(ClickSoundStore);
    expect(first.selectedSound().id).toBe(DEFAULT_CLICK_SOUND_ID);
    first.select('ui-button-click');
    expect(first.selectedSound().id).toBe('ui-button-click');
    expect(localStorage.getItem(CLICK_SOUND_STORAGE_KEY)).toBe('ui-button-click');

    TestBed.resetTestingModule();
    const restored = TestBed.inject(ClickSoundStore);
    expect(restored.selectedSound().id).toBe('ui-button-click');
  });

  it('selects and restores the silent None option', () => {
    const store = TestBed.inject(ClickSoundStore);
    store.select('none');
    expect(store.selectedSound().id).toBe('none');
    expect(store.selectedSound().file).toBeNull();
    expect(localStorage.getItem(CLICK_SOUND_STORAGE_KEY)).toBe('none');

    TestBed.resetTestingModule();
    expect(TestBed.inject(ClickSoundStore).selectedSound().id).toBe('none');
  });

  it('restores the default for an unknown stored value', () => {
    localStorage.setItem(CLICK_SOUND_STORAGE_KEY, 'gone');
    const store = TestBed.inject(ClickSoundStore);
    expect(store.selectedSound().id).toBe(DEFAULT_CLICK_SOUND_ID);
  });
});
