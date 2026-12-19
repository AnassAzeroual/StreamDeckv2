// Phase 1 placeholder for the Profiles page; ported with full create/import/
// export/delete flows in Phase 3.

import { ChangeDetectionStrategy, Component, inject } from '@angular/core';
import { Location } from '@angular/common';
import { PageFrame } from '../../core/ui/page-frame';
import { ClientStore } from '../../core/state/client-store';

@Component({
  selector: 'app-profiles-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [PageFrame],
  template: `
    <app-page-frame
      title="Profiles & layout"
      [subtitle]="store.profiles().length + ' profile(s)'"
      (close)="back()"
    >
      <p class="hint">
        Active profile: <strong>{{ activeName() }}</strong>
      </p>
      <p class="hint">
        The full Profiles page (create, switch, edit, delete, import/export) and the editor are
        ported in Phase 3.
      </p>
    </app-page-frame>
  `,
})
export class ProfilesPage {
  protected readonly store = inject(ClientStore);
  private readonly location = inject(Location);

  protected activeName(): string {
    const active = this.store.activeProfileId();
    return this.store.profiles().find((profile) => profile.id === active)?.name ?? '—';
  }

  protected back(): void {
    this.location.back();
  }
}
