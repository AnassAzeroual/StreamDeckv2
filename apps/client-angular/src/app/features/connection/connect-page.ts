// Phase 1 placeholder for the server picker; the full discovery/pairing/rename
// page is ported in Phase 2. Route, guard and store wiring are already real.

import { ChangeDetectionStrategy, Component, inject } from '@angular/core';
import { Location } from '@angular/common';
import { RouterLink } from '@angular/router';
import { PageFrame } from '../../core/ui/page-frame';
import { ClientStore } from '../../core/state/client-store';
import { Icon } from '../../core/ui/icon';

@Component({
  selector: 'app-connect-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [PageFrame, RouterLink, Icon],
  template: `
    <app-page-frame
      title="Choose a PC"
      subtitle="Angular 22 foundation — full server picker is ported in Phase 2"
      (close)="close()"
    >
      <div class="foundation-copy">
        <p>
          Discovered PCs: <strong>{{ store.servers().length }}</strong> · Connection:
          <strong>{{ store.phase() }}</strong>
        </p>
        <p class="hint">
          This screen will list mDNS-discovered PCs with connect, pairing, rename and forget
          actions. The typed Tauri facade, signal store, guards and lazy router are already wired.
        </p>
        @if (store.isConnected()) {
          <a class="primary-button" routerLink="/deck">
            <app-icon name="layout-grid" [size]="16" /> Open deck
          </a>
        }
      </div>
    </app-page-frame>
  `,
  styles: `
    .foundation-copy {
      display: flex;
      flex-direction: column;
      align-items: flex-start;
      gap: 12px;
      max-width: 640px;
    }
  `,
})
export class ConnectPage {
  protected readonly store = inject(ClientStore);
  private readonly location = inject(Location);

  protected close(): void {
    // The server picker is a root route while disconnected; while connected
    // (Settings → Switch PC) closing returns to the previous page.
    if (this.store.isConnected()) {
      this.location.back();
    }
  }
}
