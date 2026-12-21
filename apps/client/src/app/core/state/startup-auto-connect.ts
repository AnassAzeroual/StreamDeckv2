// One-shot auto-enter for a single-PC server list.
//
// The automatic connection is allowed only once per app start and only while
// the picker is reached as the initial disconnected screen. An explicit
// disconnect (deck power-off, connecting-page "back to PCs") or a connection
// that starts without going through the picker suppresses it for this app
// session, so a deliberate return to the PC list stays on the list.

import { Injectable } from '@angular/core';

@Injectable({ providedIn: 'root' })
export class StartupAutoConnect {
  private available = true;

  /** Whether the one-shot startup auto-enter is still unused. */
  get pending(): boolean {
    return this.available;
  }

  /** Consume the one-shot auto-enter. Returns whether it was still available. */
  claim(): boolean {
    const wasAvailable = this.available;
    this.available = false;
    return wasAvailable;
  }

  /** Disable auto-enter for the rest of this app session. */
  suppress(): void {
    this.available = false;
  }
}
