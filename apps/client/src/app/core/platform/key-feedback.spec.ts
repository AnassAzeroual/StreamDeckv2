import { TestBed } from '@angular/core/testing';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { KeyFeedback } from './key-feedback';

class FakeAudio {
  static instances: FakeAudio[] = [];
  readonly src: string;
  preload = '';
  volume = 1;
  currentTime = 0;
  plays = 0;

  constructor(src: string) {
    this.src = src;
    FakeAudio.instances.push(this);
  }

  play(): Promise<void> {
    this.plays += 1;
    return Promise.resolve();
  }
}

describe('KeyFeedback', () => {
  let keyFeedback: ReturnType<typeof vi.fn>;

  beforeEach(() => {
    FakeAudio.instances = [];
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
});
