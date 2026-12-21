// Connecting / reconnecting / connection-error status view (route `/connecting`).

import { ChangeDetectionStrategy, Component, computed, inject, signal } from '@angular/core';
import type { ConnectionPhaseDto } from '../../core/api/bindings';
import { ClientApi } from '../../core/api/client-api';
import { errorMessage } from '../../core/api/api-error';
import { ClientStore } from '../../core/state/client-store';
import { StartupAutoConnect } from '../../core/state/startup-auto-connect';
import { Banner } from '../../core/ui/banner';
import { Icon } from '../../core/ui/icon';
import { Spinner } from '../../core/ui/spinner';
import { StatusScreen } from '../../core/ui/status-screen';

const PHASE_COPY: Record<ConnectionPhaseDto, { title: string; detail: string }> = {
  disconnected: { title: 'Disconnected', detail: 'Choose a PC to get started.' },
  connecting: { title: 'Connecting…', detail: 'Finding the PC and securing the channel.' },
  authenticating: { title: 'Signing in…', detail: 'Checking this phone’s pairing with the PC.' },
  pairing: { title: 'Pairing…', detail: 'Enter the PIN shown on the PC.' },
  syncing: { title: 'Loading deck…', detail: 'Fetching the PC’s actions and live state.' },
  connected: { title: 'Connected', detail: '' },
  reconnecting: {
    title: 'Reconnecting…',
    detail: 'The PC dropped off the network. Retrying automatically.',
  },
  error: { title: 'Could not connect', detail: 'Something needs your attention.' },
};

@Component({
  selector: 'app-connecting-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [StatusScreen, Banner, Spinner, Icon],
  template: `
    @if (phase() === 'error') {
      <app-status-screen
        title="Could not connect"
        [detail]="connection()?.message ?? 'Something needs your attention.'"
        icon="circle-alert"
        tone="error"
        role="alert"
      >
        <div class="status-banner">
          <app-banner kind="warning" [flush]="true">
            If the PC was reinstalled or its certificate changed, choose
            <strong>Back to PCs</strong>, forget the pairing, and pair again. On Android 17+, make
            sure <strong>Nearby devices</strong> is allowed for StreamDeck.
          </app-banner>
        </div>
        @if (error()) {
          <div class="status-banner">
            <app-banner kind="error" [flush]="true">{{ error() }}</app-banner>
          </div>
        }
        <button type="button" class="primary-button" [disabled]="busy()" (click)="backToPcs()">
          @if (busy()) {
            <app-spinner [size]="16" />
          } @else {
            <app-icon name="arrow-left" [size]="17" />
          }
          Back to PCs
        </button>
      </app-status-screen>
    } @else if (phase() === 'reconnecting') {
      <app-status-screen
        title="Reconnecting…"
        [detail]="detail()"
        [loading]="true"
        role="status"
      >
        @if ((connection()?.attempt ?? 0) > 0) {
          <p class="status-meta">
            Attempt {{ connection()?.attempt }}
            @if (connection()?.reconnectInMs != null) {
              · next try in {{ nextTrySeconds() }}s
            }
          </p>
        }
        <div class="status-banner">
          <app-banner kind="info" [flush]="true">
            Keep the PC’s StreamDeck server running and this phone on the same Wi‑Fi. The deck
            resumes automatically when the PC is reachable again.
          </app-banner>
        </div>
        @if (error()) {
          <div class="status-banner">
            <app-banner kind="error" [flush]="true">{{ error() }}</app-banner>
          </div>
        }
        <button type="button" class="ghost-button" [disabled]="busy()" (click)="backToPcs()">
          @if (busy()) {
            <app-spinner [size]="16" />
          } @else {
            <app-icon name="x" [size]="17" />
          }
          Cancel and choose another PC
        </button>
      </app-status-screen>
    } @else {
      <app-status-screen [title]="title()" [detail]="detail()" [loading]="true" role="status">
        @if (error()) {
          <div class="status-banner">
            <app-banner kind="error" [flush]="true">{{ error() }}</app-banner>
          </div>
        }
        <button type="button" class="ghost-button" [disabled]="busy()" (click)="backToPcs()">
          @if (busy()) {
            <app-spinner [size]="16" />
          } @else {
            <app-icon name="x" [size]="17" />
          }
          Cancel
        </button>
      </app-status-screen>
    }
  `,
})
export class ConnectingPage {
  protected readonly store = inject(ClientStore);
  private readonly api = inject(ClientApi);
  private readonly startupAutoConnect = inject(StartupAutoConnect);

  protected readonly connection = this.store.connection;
  protected readonly phase = this.store.phase;
  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);

  protected readonly copy = computed(() => PHASE_COPY[this.phase()] ?? PHASE_COPY.connecting);

  protected readonly title = computed(() => this.copy().title);

  protected readonly detail = computed(() => {
    const connection = this.connection();
    const base = connection?.message ?? this.copy().detail;
    return connection?.serverName ? `${connection.serverName} — ${base}` : base;
  });

  protected readonly nextTrySeconds = computed(() => {
    const ms = this.connection()?.reconnectInMs;
    return ms == null ? '' : Math.max(1, Math.round(ms / 1000));
  });

  protected async backToPcs(): Promise<void> {
    if (this.busy()) return;
    this.startupAutoConnect.suppress();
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
