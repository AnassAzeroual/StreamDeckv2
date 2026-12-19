// Transient toast state shared by the app shell and action feedback.

import { Injectable, signal } from '@angular/core';

export type ToastKind = 'success' | 'error' | 'info';

export interface ToastMessage {
  readonly id: number;
  readonly kind: ToastKind;
  readonly text: string;
}

const TOAST_DURATION_MS = 3200;

@Injectable({ providedIn: 'root' })
export class ToastService {
  readonly toast = signal<ToastMessage | null>(null);
  private timer: ReturnType<typeof setTimeout> | null = null;
  private nextId = 0;

  show(kind: ToastKind, text: string, durationMs = TOAST_DURATION_MS): void {
    this.clearTimer();
    const id = ++this.nextId;
    this.toast.set({ id, kind, text });
    this.timer = setTimeout(() => {
      this.timer = null;
      if (this.toast()?.id === id) {
        this.toast.set(null);
      }
    }, durationMs);
  }

  dismiss(): void {
    this.clearTimer();
    this.toast.set(null);
  }

  private clearTimer(): void {
    if (this.timer !== null) {
      clearTimeout(this.timer);
      this.timer = null;
    }
  }
}
