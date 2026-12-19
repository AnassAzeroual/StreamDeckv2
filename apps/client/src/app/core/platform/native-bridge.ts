// Android native bridge exposed by MainActivity (`StreamDeckNative`). All calls
// are optional so browser previews and desktop builds degrade gracefully.

import { Injectable, signal } from '@angular/core';

export interface StreamDeckNative {
  getKeepScreenOn?: () => boolean;
  setKeepScreenOn?: (enabled: boolean) => void;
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

  private bridge(): StreamDeckNative | undefined {
    return (window as unknown as { StreamDeckNative?: StreamDeckNative })
      .StreamDeckNative;
  }
}
