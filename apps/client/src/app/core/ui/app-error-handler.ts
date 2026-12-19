// Routes uncaught Angular errors to the recoverable full-screen error state.

import { ErrorHandler, Injectable, inject } from '@angular/core';
import { UiErrorService } from './ui-error';

@Injectable()
export class AppErrorHandler implements ErrorHandler {
  private readonly errors = inject(UiErrorService);

  handleError(error: unknown): void {
    console.error('StreamDeck UI error', error);
    this.errors.report(error);
  }
}
