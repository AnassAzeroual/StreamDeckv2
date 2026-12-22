// Android native bridge exposed by MainActivity (`StreamDeckNative`). All calls
// are optional so browser previews and desktop builds degrade gracefully.

import { Injectable, signal } from '@angular/core';

export type KeyFeedbackMode = 'sound' | 'vibrate' | 'silent';

export interface StreamDeckNative {
  getKeepScreenOn?: () => boolean;
  setKeepScreenOn?: (enabled: boolean) => void;
  /**
   * Android only: inspect the ringer mode and, in vibrate mode, perform a
   * short haptic pulse. Returns 'sound' (play the click), 'vibrate' (haptic
   * already performed, no sound) or 'silent' (do nothing).
   */
  keyFeedback?: () => KeyFeedbackMode;
  /** Polled JSON snapshot of the Android GitHub-release updater state. */
  getUpdateStatus?: () => string;
  /** Start the Android latest-release check (runs in the background). */
  checkForUpdate?: () => void;
  /** Download the available APK (or retry opening the package installer). */
  downloadAndInstallUpdate?: () => void;
  /** Seed an available update from the connected server's version hint. */
  applyUpdateHint?: (
    version: string,
    releaseName: string,
    releaseUrl: string,
  ) => string | boolean;
}

@Injectable({ providedIn: 'root' })
export class NativeBridge {
  readonly keepScreenOn = signal(true);

  constructor() {
    this.refreshKeepScreenOn();
  }

  /** True on Android (native client platform or browser UA). */
  isAndroid(clientPlatform: string | null | undefined): boolean {
    return (
      /android/i.test(clientPlatform ?? '') || /android/i.test(navigator.userAgent)
    );
  }

  refreshKeepScreenOn(): void {
    try {
      const value = this.bridge()?.getKeepScreenOn?.();
      if (typeof value === 'boolean') {
        this.keepScreenOn.set(value);
      }
    } catch {
      // Bridge unavailable (browser preview): keep the default On.
    }
  }

  setKeepScreenOn(enabled: boolean): void {
    this.keepScreenOn.set(enabled);
    try {
      this.bridge()?.setKeepScreenOn?.(enabled);
    } catch {
      // No native bridge: the UI still reflects the local choice.
    }
  }

  /**
   * Key-press feedback policy. Android's native bridge checks the ringer mode
   * (normal → sound, vibrate → short haptic and no sound, silent → nothing);
   * desktop/browser previews always play the click sound.
   */
  keyFeedbackMode(): KeyFeedbackMode {
    try {
      const mode = this.bridge()?.keyFeedback?.();
      if (mode === 'sound' || mode === 'vibrate' || mode === 'silent') {
        return mode;
      }
    } catch {
      // Bridge unavailable or failed: fall back to the sound feedback.
    }
    return 'sound';
  }

  /** True when the native Android updater bridge is available. */
  updateSupported(): boolean {
    const bridge = this.bridge();
    return (
      typeof bridge?.getUpdateStatus === 'function' &&
      typeof bridge?.checkForUpdate === 'function' &&
      typeof bridge?.downloadAndInstallUpdate === 'function'
    );
  }

  updateStatusJson(): string | null {
    try {
      return this.bridge()?.getUpdateStatus?.() ?? null;
    } catch {
      return null;
    }
  }

  checkForUpdate(): boolean {
    try {
      if (!this.updateSupported()) return false;
      this.bridge()!.checkForUpdate!();
      return true;
    } catch {
      return false;
    }
  }

  downloadAndInstallUpdate(): boolean {
    try {
      if (!this.updateSupported()) return false;
      this.bridge()!.downloadAndInstallUpdate!();
      return true;
    } catch {
      return false;
    }
  }

  /**
   * Android only: make the native installer aware of a server-provided newer
   * version without another GitHub API request. Returns false if the bridge is
   * unavailable or the version is not newer than the installed app.
   */
  applyServerUpdateHint(
    version: string,
    releaseName: string,
    releaseUrl: string,
  ): boolean {
    try {
      const bridge = this.bridge();
      if (typeof bridge?.applyUpdateHint !== 'function') return false;
      // Android WebView Java-bridge methods are receiver-sensitive: calling a
      // detached function throws "Java bridge method can't be invoked on a
      // non-injected object". Always invoke the method on the bridge object.
      const result = bridge.applyUpdateHint(version, releaseName, releaseUrl);
      return result === true || result === 'ok';
    } catch {
      return false;
    }
  }

  private bridge(): StreamDeckNative | undefined {
    return (window as unknown as { StreamDeckNative?: StreamDeckNative })
      .StreamDeckNative;
  }
}
