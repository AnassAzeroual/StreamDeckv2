// Deck key-press feedback: a short click sound on desktop and Android normal
// mode; a quick haptic pulse (no sound) on Android vibrate mode; nothing at all
// on Android silent mode. The ringer-mode decision is made by the native
// StreamDeckNative bridge so Web Audio never bypasses silent/vibrate.

import { Injectable, inject } from '@angular/core';
import { NativeBridge } from './native-bridge';
import { ClickSoundOption, ClickSoundStore } from './click-sounds';

@Injectable({ providedIn: 'root' })
export class KeyFeedback {
  private readonly native = inject(NativeBridge);
  private readonly soundStore = inject(ClickSoundStore);
  private audio: HTMLAudioElement | null = null;
  private audioId: string | null = null;
  private previewAudio: HTMLAudioElement | null = null;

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

  /** Play a specific bundled sound in Settings without changing the selection. */
  preview(sound: ClickSoundOption): void {
    if (this.native.keyFeedbackMode() !== 'sound') return;
    if (!sound.file) {
      this.stopPreview();
      return;
    }
    try {
      this.stopPreview();
      const audio = new Audio(new URL(sound.file, document.baseURI).href);
      audio.preload = 'auto';
      audio.volume = 0.55;
      this.previewAudio = audio;
      void audio.play().catch(() => {
        // Preview failures must never break Settings.
      });
    } catch {
      // Ignore playback failures.
    }
  }

  stopPreview(): void {
    if (!this.previewAudio) return;
    try {
      this.previewAudio.pause();
    } catch {
      // Ignore pause failures.
    }
    this.previewAudio = null;
  }

  private ensureAudio(): HTMLAudioElement | null {
    const sound = this.soundStore.selectedSound();
    if (!sound.file) {
      if (this.audio) {
        try {
          this.audio.pause();
        } catch {
          // Ignore pause failures.
        }
        this.audio = null;
        this.audioId = null;
      }
      return null;
    }
    if (this.audio && this.audioId === sound.id) return this.audio;
    if (this.audio) {
      try {
        this.audio.pause();
      } catch {
        // Ignore pause failures.
      }
    }
    try {
      const url = new URL(sound.file, document.baseURI).href;
      const audio = new Audio(url);
      audio.preload = 'auto';
      audio.volume = 0.55;
      this.audio = audio;
      this.audioId = sound.id;
      return audio;
    } catch {
      return null;
    }
  }
}
