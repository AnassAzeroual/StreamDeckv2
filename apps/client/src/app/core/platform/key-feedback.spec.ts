import { TestBed } from '@angular/core/testing';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { KeyFeedback } from './key-feedback';
import { clickSoundById, ClickSoundStore } from './click-sounds';

class FakeAudio {
  static instances: FakeAudio[] = [];
  readonly src: string;
  preload = '';
  volume = 1;
  currentTime = 0;
  plays = 0;
  pauses = 0;

  constructor(src: string) {
    this.src = src;
    FakeAudio.instances.push(this);
  }

  play(): Promise<void> {
    this.plays += 1;
    return Promise.resolve();
  }

  pause(): void {
    this.pauses += 1;
  }
}

describe('KeyFeedback', () => {
  let keyFeedback: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    FakeAudio.instances = [];
    localStorage.clear();
    vi.stubGlobal('Audio', FakeAudio);
    keyFeedback = vi.fn().mockReturnValue('sound');
    Object.defineProperty(window, 'StreamDeckNative', {
      value: { keyFeedback },
      configurable: true,
    });
  });

  afterEach(() => {
    TestBed.resetTestingModule();
    Reflect.deleteProperty(window, 'StreamDeckNative');
    vi.unstubAllGlobals();
  });

  it('plays the bundled click sound in normal mode', () => {
    const feedback = TestBed.inject(KeyFeedback);
    feedback.play();

    expect(keyFeedback).toHaveBeenCalledTimes(1);
    expect(FakeAudio.instances).toHaveLength(1);
    expect(FakeAudio.instances[0]!.src).toContain('sounds/key-click.mp3');
    expect(FakeAudio.instances[0]!.plays).toBe(1);
    expect(FakeAudio.instances[0]!.volume).toBeGreaterThan(0);
    expect(FakeAudio.instances[0]!.volume).toBeLessThanOrEqual(1);
  });

  it('does not play audio in vibrate mode (the native side already vibrated)', () => {
    keyFeedback.mockReturnValue('vibrate');
    const feedback = TestBed.inject(KeyFeedback);
    feedback.play();

    expect(keyFeedback).toHaveBeenCalledTimes(1);
    expect(FakeAudio.instances[0]?.plays ?? 0).toBe(0);
  });

  it('does nothing in silent mode (no sound, no vibration call)', () => {
    keyFeedback.mockReturnValue('silent');
    const feedback = TestBed.inject(KeyFeedback);
    feedback.play();

    expect(keyFeedback).toHaveBeenCalledTimes(1);
    expect(FakeAudio.instances[0]?.plays ?? 0).toBe(0);
  });

  it('falls back to sound when no native bridge is present (desktop/browser)', () => {
    Reflect.deleteProperty(window, 'StreamDeckNative');
    const feedback = TestBed.inject(KeyFeedback);
    feedback.play();

    expect(FakeAudio.instances[0]?.plays).toBe(1);
  });

  it('uses the selected sound and switches when the selection changes', () => {
    const store = TestBed.inject(ClickSoundStore);
    const feedback = TestBed.inject(KeyFeedback);
    feedback.play();
    expect(FakeAudio.instances[0]!.src).toContain('sounds/key-click.mp3');

    store.select('ui-button-click');
    feedback.play();
    expect(FakeAudio.instances[0]!.pauses).toBeGreaterThan(0);
    expect(FakeAudio.instances[1]!.src).toContain('sounds/ui-button-click.mp3');
    expect(FakeAudio.instances[1]!.plays).toBe(1);
  });

  it('plays no audio when None is selected', () => {
    const store = TestBed.inject(ClickSoundStore);
    const feedback = TestBed.inject(KeyFeedback);
    store.select('none');
    feedback.play();

    expect(FakeAudio.instances[0]!.plays).toBe(0);
    expect(FakeAudio.instances[0]!.pauses).toBeGreaterThan(0);
  });

  it('can preview a sound without selecting it', () => {
    const store = TestBed.inject(ClickSoundStore);
    const feedback = TestBed.inject(KeyFeedback);
    feedback.preview(clickSoundById('button-click'));

    const preview = FakeAudio.instances.find((audio) =>
      audio.src.includes('sounds/button-click.mp3'),
    );
    expect(preview).toBeDefined();
    expect(preview!.plays).toBe(1);
    expect(store.selectedSound().id).toBe('mouse-click');
  });

  it('does not preview the silent option', () => {
    const feedback = TestBed.inject(KeyFeedback);
    const before = FakeAudio.instances.length;
    feedback.preview(clickSoundById('none'));

    expect(FakeAudio.instances.length).toBe(before);
  });
});
