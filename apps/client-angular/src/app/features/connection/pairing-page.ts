// Phase 1 placeholder for pairing: real store state, working cancel action;
// full PIN/approval layout is ported in Phase 2.

import { ChangeDetectionStrategy, Component, inject, signal } from '@angular/core';
import { StatusScreen } from '../../core/ui/status-screen';
import { Banner } from '../../core/ui/banner';
import { Spinner } from '../../core/ui/spinner';
import { ClientStore } from '../../core/state/client-store';
import { ClientApi } from '../../core/api/client-api';
import { errorMessage } from '../../core/api/api-error';

@Component({
  selector: 'app-pairing-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [StatusScreen, Banner, Spinner],
  template: `
    <app-status-screen
      title="Pair with your PC"
      [detail]="store.pairing()?.message ?? 'Pairing is in progress.'"
      [icon]="store.pairing()?.phase === 'failed' ? 'circle-alert' : 'link'"
      [tone]="store.pairing()?.phase === 'failed' ? 'error' : 'accent'"
      role="status"
    >
      <p class="hint">
        {{ store.pairing()?.serverName ?? store.serverName() ?? 'Your PC' }} · phase:
        {{ store.pairing()?.phase }}
      </p>
      @if (error()) {
        <app-banner kind="error">{{ error() }}</app-banner>
      }
      <button type="button" class="ghost-button" [disabled]="busy()" (click)="cancel()">
        @if (busy()) {
          <app-spinner [size]="15" />
        }
        Cancel pairing
      </button>
    </app-status-screen>
  `,
})
export class PairingPage {
  protected readonly store = inject(ClientStore);
  private readonly api = inject(ClientApi);
  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);

  protected async cancel(): Promise<void> {
    this.busy.set(true);
    this.error.set(null);
    try {
      await this.api.cancelPairing();
      await this.store.refresh(true);
    } catch (cause) {
      this.error.set(errorMessage(cause));
    } finally {
      this.busy.set(false);
    }
  }
}
