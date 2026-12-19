// Phase 1 placeholder for connecting/reconnecting status; wired to real store
// state and a working cancel/back action.

import { ChangeDetectionStrategy, Component, inject, signal } from '@angular/core';
import { StatusScreen } from '../../core/ui/status-screen';
import { Banner } from '../../core/ui/banner';
import { Spinner } from '../../core/ui/spinner';
import { ClientStore } from '../../core/state/client-store';
import { ClientApi } from '../../core/api/client-api';
import { errorMessage } from '../../core/api/api-error';

@Component({
  selector: 'app-connecting-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [StatusScreen, Banner, Spinner],
  template: `
    <app-status-screen
      [title]="title()"
      [detail]="store.connection()?.message ?? null"
      icon="wifi"
      tone="accent"
      role="status"
    >
      @if (error()) {
        <app-banner kind="error">{{ error() }}</app-banner>
      }
      <button type="button" class="ghost-button" [disabled]="busy()" (click)="backToPcs()">
        @if (busy()) {
          <app-spinner [size]="15" />
        }
        Back to PCs
      </button>
    </app-status-screen>
  `,
})
export class ConnectingPage {
  protected readonly store = inject(ClientStore);
  private readonly api = inject(ClientApi);
  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);

  protected title(): string {
    switch (this.store.phase()) {
      case 'connecting':
        return 'Connecting to your PC…';
      case 'authenticating':
        return 'Authenticating…';
      case 'syncing':
        return 'Syncing your deck…';
      case 'reconnecting':
        return 'Reconnecting…';
      case 'error':
        return 'Connection failed';
      default:
        return 'Connecting…';
    }
  }

  protected async backToPcs(): Promise<void> {
    this.busy.set(true);
    this.error.set(null);
    try {
      await this.api.disconnect();
      await this.store.refresh(true);
    } catch (cause) {
      this.error.set(errorMessage(cause));
    } finally {
      this.busy.set(false);
    }
  }
}
