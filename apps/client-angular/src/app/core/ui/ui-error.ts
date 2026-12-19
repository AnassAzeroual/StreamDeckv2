// Global render/runtime error state. AppErrorHandler reports here; the app shell
// shows a recoverable full-screen error instead of a blank page.

import { Injectable, signal } from '@angular/core';
import { errorMessage } from '../api/api-error';

@Injectable({ providedIn: 'root' })
export class UiErrorService {
  readonly message = signal<string | null>(null);

  report(error: unknown): void {
    this.message.set(errorMessage(error));
  }

  clear(): void {
    this.message.set(null);
  }
}
