// The five curated, bundled key-click sounds. Selection is a local device
// preference (no server sync), persisted in localStorage. All five clips were
// provided from Pixabay under the Pixabay Content License; see
// docs/sound-credits.md for source links.

import { Injectable, signal } from '@angular/core';

export interface ClickSoundOption {
  readonly id: string;
  readonly label: string;
  readonly author: string;
  readonly file: string | null;
  readonly sourceUrl: string;
}

export const CLICK_SOUNDS: readonly ClickSoundOption[] = [
  {
    id: 'none',
    label: 'None (silent)',
    author: 'No click sound',
    file: null,
    sourceUrl: '',
  },
  {
    id: 'soft-ui-pop',
    label: 'Soft UI Pop · Light Minimal Click',
    author: 'humordome',
    file: 'sounds/soft-ui-pop-click.mp3',
    sourceUrl:
      'https://pixabay.com/sound-effects/technology-soft-ui-pop-light-minimal-click-451232/',
  },
  {
    id: 'button-click',
    label: 'Button Click',
    author: 'freesoundeffects',
    file: 'sounds/button-click.mp3',
    sourceUrl: 'https://pixabay.com/sound-effects/film-special-effects-button-click-289742/',
  },
  {
    id: 'ui-button-click',
    label: 'UI Button Click',
    author: 'Universfield',
    file: 'sounds/ui-button-click.mp3',
    sourceUrl: 'https://pixabay.com/sound-effects/film-special-effects-ui-button-click-147358/',
  },
  {
    id: 'menu-button-click',
    label: 'Menu Button Click',
    author: 'Universfield',
    file: 'sounds/menu-button-click.mp3',
    sourceUrl: 'https://pixabay.com/sound-effects/film-special-effects-menu-button-click-147356/',
  },
  {
    id: 'mouse-click',
    label: 'Sound of Mouse Click 4',
    author: 'SoundReality',
    file: 'sounds/key-click.mp3',
    sourceUrl: 'https://pixabay.com/sound-effects/technology-sound-of-mouse-click-4-478760/',
  },
];

/** The original click remains the default for existing installs. */
export const DEFAULT_CLICK_SOUND_ID = 'mouse-click';
export const CLICK_SOUND_STORAGE_KEY = 'streamdeck.key-click-sound.v1';

export function clickSoundById(id: string | null | undefined): ClickSoundOption {
  return (
    CLICK_SOUNDS.find((sound) => sound.id === id) ??
    CLICK_SOUNDS.find((sound) => sound.id === DEFAULT_CLICK_SOUND_ID)!
  );
}

@Injectable({ providedIn: 'root' })
export class ClickSoundStore {
  private readonly selected = signal<ClickSoundOption>(clickSoundById(this.readStored()));
  readonly selectedSound = this.selected.asReadonly();

  select(id: string): void {
    const sound = clickSoundById(id);
    this.selected.set(sound);
    try {
      localStorage.setItem(CLICK_SOUND_STORAGE_KEY, sound.id);
    } catch {
      // Storage can be unavailable (private mode); the in-memory choice still works.
    }
  }

  private readStored(): string | null {
    try {
      return localStorage.getItem(CLICK_SOUND_STORAGE_KEY);
    } catch {
      return null;
    }
  }
}
