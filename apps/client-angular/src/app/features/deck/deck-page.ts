// Phase 1 placeholder for the deck: real store selectors, ping/disconnect and
// navigation; the full header/grid/folders/feedback presentation is ported in
// Phase 2.

import { ChangeDetectionStrategy, Component, inject, signal } from '@angular/core';
import { RouterLink } from '@angular/router';
import { PageFrame } from '../../core/ui/page-frame';
import { Icon } from '../../core/ui/icon';
import { Spinner } from '../../core/ui/spinner';
import { ClientStore } from '../../core/state/client-store';
import { ClientApi } from '../../core/api/client-api';
import { errorMessage } from '../../core/api/api-error';
import { ToastService } from '../../core/ui/toast';

@Component({
  selector: 'app-deck-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [PageFrame, RouterLink, Icon, Spinner],
  template: `
    <app-page-frame
      [title]="store.serverName() ?? 'Deck'"
      [subtitle]="subtitle()"
      (close)="disconnect()"
    >
      <div class="deck-foundation">
        <div class="page-links">
          <a class="ghost-button" routerLink="/profiles">
            <app-icon name="layout-grid" [size]="16" /> Profiles &amp; layout
          </a>
          <a class="ghost-button" routerLink="/settings">
            <app-icon name="settings" [size]="16" /> Settings
          </a>
          <button type="button" class="ghost-button" [disabled]="busy()" (click)="ping()">
            @if (busy()) {
              <app-spinner [size]="15" />
            } @else {
              <app-icon name="signal" [size]="16" />
            }
            Ping
          </button>
        </div>
        <p class="hint">
          Angular 22 foundation is running: typed API, signal store, lazy router, guards and
          coalesced event refresh are wired. The full deck/key/folder UI is ported in Phase 2.
        </p>
      </div>
    </app-page-frame>
  `,
  styles: `
    .deck-foundation {
      display: flex;
      flex-direction: column;
      gap: 14px;
      max-width: 720px;
    }

    .page-links {
      display: flex;
      flex-wrap: wrap;
      gap: 8px;
    }
  `,
})
export class DeckPage {
  protected readonly store = inject(ClientStore);
  private readonly api = inject(ClientApi);
  private readonly toasts = inject(ToastService);
  protected readonly busy = signal(false);

  protected subtitle(): string {
    const deck = this.store.deck();
    if (!deck) return `${this.store.phase()} · waiting for deck`;
    return `${this.store.phase()} · ${deck.layout.columns}×${deck.layout.rows} keys · revision ${deck.revision}`;
  }

  protected async ping(): Promise<void> {
    this.busy.set(true);
    try {
      const result = await this.api.pingServer();
      this.toasts.show('info', `Round trip: ${result.rttMs} ms`);
      await this.store.refresh(true);
    } catch (error) {
      this.toasts.show('error', errorMessage(error));
    } finally {
      this.busy.set(false);
    }
  }

  protected async disconnect(): Promise<void> {
    try {
      await this.api.disconnect();
      await this.store.refresh(true);
    } catch (error) {
      this.toasts.show('error', errorMessage(error));
    }
  }
}
