// Deck key-press feedback: a short click sound on desktop and Android normal
// mode; a quick haptic pulse (no sound) on Android vibrate mode; nothing at all
// on Android silent mode. The ringer-mode decision is made by the native
// StreamDeckNative bridge so Web Audio never bypasses silent/vibrate.

import { Injectable, inject } from '@angular/core';
import { NativeBridge } from './native-bridge';

@Injectable({ providedIn: 'root' })
export class KeyFeedback {
  private readonly native = inject(NativeBridge);
  private audio: HTMLAudioElement | null = null;

  constructor() {
    this.ensureAudio();
  }

  /** Play the configured key click, respecting the phone's ringer mode. */
  play(): void {
    // Android: 'vibrate' already performed the haptic pulse natively;
    // 'silent' must do nothing (no sound, no vibration).
    if (this.native.keyFeedbackMode() !== 'sound') return;
    const audio = this.ensureAudio();
    if (!audio) return;
    try {
      audio.currentTime = 0;
      void audio.play().catch(() => {
        // Autoplay/asset errors must never break a key press.
      });
    } catch {
      // Ignore playback failures.
    }
  }

  private ensureAudio(): HTMLAudioElement | null {
    if (this.audio) return this.audio;
    try {
      const url = new URL('sounds/key-click.mp3', document.baseURI).href;
      const audio = new Audio(url);
      audio.preload = 'auto';
      audio.volume = 0.55;
      this.audio = audio;
      return audio;
    } catch {
      return null;
    }
  }
}
