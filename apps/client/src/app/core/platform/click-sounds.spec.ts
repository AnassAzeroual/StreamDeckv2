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

  it('contains exactly the five curated sounds with unique ids and bundled files', () => {
    expect(CLICK_SOUNDS).toHaveLength(5);
    expect(new Set(CLICK_SOUNDS.map((sound) => sound.id)).size).toBe(5);
    expect(CLICK_SOUNDS.every((sound) => sound.file.startsWith('sounds/'))).toBe(
      true,
    );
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

  it('restores the default for an unknown stored value', () => {
    localStorage.setItem(CLICK_SOUND_STORAGE_KEY, 'gone');
    const store = TestBed.inject(ClickSoundStore);
    expect(store.selectedSound().id).toBe(DEFAULT_CLICK_SOUND_ID);
  });
});
