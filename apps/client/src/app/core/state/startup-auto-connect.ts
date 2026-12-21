// One-shot auto-enter for a single-PC server list.
//
// The automatic connection is allowed only once per app start and only while
// the picker is reached as the initial disconnected screen. An explicit
// disconnect (deck power-off, connecting-page "back to PCs") or a connection
// that starts without going through the picker suppresses it for this app
// session, so a deliberate return to the PC list stays on the list.
//
// State machine (terminal states never change again):
//   available --claim()--> consumed     (auto-enter actually started)
//   available --suppress()--> suppressed (user action / non-eligible state)
// Invariant: `pending` is true exactly while `status()` is `'available'`.

import { Injectable, signal } from '@angular/core';

export type StartupAutoConnectStatus = 'available' | 'consumed' | 'suppressed';

@Injectable({ providedIn: 'root' })
export class StartupAutoConnect {
  private readonly state = signal<StartupAutoConnectStatus>('available');

  /** Reactive one-shot status; effects can watch this for natural cleanup. */
  readonly status = this.state.asReadonly();

  /** Whether the one-shot startup auto-enter is still unused. */
  get pending(): boolean {
    return this.state() === 'available';
  }

  /** Consume the one-shot auto-enter. Returns whether it was still available. */
  claim(): boolean {
    if (this.state() !== 'available') return false;
    this.state.set('consumed');
    return true;
  }

  /** Disable auto-enter for the rest of this app session (no-op once resolved). */
  suppress(): void {
    if (this.state() === 'available') {
      this.state.set('suppressed');
    }
  }
}
