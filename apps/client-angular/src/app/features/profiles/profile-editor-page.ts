// Profile editor page (route `/profiles/:profileId/edit`). Phase 3 placeholder:
// the full editor (grid drag/drop, key chooser, ActionBuilder, pickers, save)
// is ported next; the route/query contract is already live.

import { ChangeDetectionStrategy, Component, computed, inject, input } from '@angular/core';
import { Location } from '@angular/common';
import { ClientStore } from '../../core/state/client-store';
import { PageFrame } from '../../core/ui/page-frame';

@Component({
  selector: 'app-profile-editor-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [PageFrame],
  template: `
    <app-page-frame
      title="Edit profile"
      [subtitle]="profile()?.name ?? 'Profile not found'"
      (close)="back()"
    >
      <div class="editor-placeholder">
        @if (profile(); as target) {
          <p>
            <strong>{{ target.name }}</strong> · {{ target.layout.columns }}×{{
              target.layout.rows
            }}
            · {{ target.keyCount }} bound {{ target.keyCount === 1 ? 'key' : 'keys' }}
          </p>
          @if (slotNumber(); as slotNumber) {
            <p class="hint">
              Requested key editor: slot {{ slotNumber + 1 }} · mode {{ mode() ?? 'edit' }}.
            </p>
          }
          <p class="hint">
            The full Angular editor (key grid, chooser, ActionBuilder, app picker and hotkey
            recorder) is ported in the next Phase 3 step.
          </p>
        } @else {
          <p class="hint">This profile no longer exists on the PC.</p>
        }
      </div>
    </app-page-frame>
  `,
})
export class ProfileEditorPage {
  readonly profileId = input.required<string>();
  readonly slot = input<string | null>(null);
  readonly mode = input<string | null>(null);

  private readonly store = inject(ClientStore);
  private readonly location = inject(Location);

  protected readonly profile = computed(() =>
    this.store.profiles().find((profile) => profile.id === this.profileId()),
  );

  protected readonly slotNumber = computed(() => {
    const raw = this.slot();
    if (raw === null || raw.trim() === '') return null;
    const value = Number(raw);
    return Number.isFinite(value) ? value : null;
  });

  protected back(): void {
    if (window.history.length > 1) {
      this.location.back();
    }
  }
}
