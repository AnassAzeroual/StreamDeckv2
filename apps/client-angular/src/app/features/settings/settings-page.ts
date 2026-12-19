// Phase 1 placeholder for Settings; real route/guard/store/back wiring is in
// place, full connection/keep-screen sections are ported in Phase 2.

import { ChangeDetectionStrategy, Component, inject } from '@angular/core';
import { Location } from '@angular/common';
import { RouterLink } from '@angular/router';
import { PageFrame } from '../../core/ui/page-frame';
import { ClientStore } from '../../core/state/client-store';

@Component({
  selector: 'app-settings-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [PageFrame, RouterLink],
  template: `
    <app-page-frame title="Settings" subtitle="Angular migration foundation" (close)="back()">
      <p class="hint">
        Connected to <strong>{{ store.serverName() ?? '—' }}</strong> ·
        {{ store.phase() }} · {{ store.deck()?.layout.columns ?? 0 }}×{{ store.deck()?.layout.rows ?? 0 }} keys.
      </p>
      <div class="dialog-actions">
        <a class="ghost-button" routerLink="/connect">Switch PC</a>
        <a class="ghost-button" routerLink="/profiles">Profiles &amp; layout</a>
      </div>
      <p class="hint">
        Connection details, rename, Profiles &amp; layout and the Android Keep screen toggle are
        ported in Phase 2.
      </p>
    </app-page-frame>
  `,
})
export class SettingsPage {
  protected readonly store = inject(ClientStore);
  private readonly location = inject(Location);

  protected back(): void {
    this.location.back();
  }
}
