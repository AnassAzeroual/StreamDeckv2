// Delete-action confirmation page extracted from the profile editor.

import { ChangeDetectionStrategy, Component, input, output } from '@angular/core';
import type { CustomActionDto_Serialize as CustomAction } from '../../core/api/bindings';
import { Banner } from '../../core/ui/banner';
import { PageFrame } from '../../core/ui/page-frame';

@Component({
  selector: 'app-delete-action-confirm',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [PageFrame, Banner],
  template: `
    <app-page-frame title="Delete action" (close)="cancel.emit()">
      <div class="confirm-page" data-testid="delete-action-confirm">
        @if (error(); as message) {
          <app-banner kind="error">{{ message }}</app-banner>
        }
        @if (action(); as target) {
          <p class="settings-help">
            Delete custom action “{{ target.name }}”? Keys bound to it in any profile will be
            cleared or become unavailable.
          </p>
          <div class="dialog-actions right">
            <button type="button" class="ghost-button" [disabled]="busy()" (click)="cancel.emit()">
              Cancel
            </button>
            <button
              type="button"
              class="primary-button"
              [disabled]="busy()"
              (click)="confirm.emit()"
            >
              Delete action
            </button>
          </div>
        } @else {
          <app-banner kind="warning">This action no longer exists.</app-banner>
          <div class="dialog-actions right">
            <button type="button" class="ghost-button" (click)="cancel.emit()">Close</button>
          </div>
        }
      </div>
    </app-page-frame>
  `,
  styles: `
    .confirm-page {
      display: flex;
      flex-direction: column;
      gap: 10px;
      width: 100%;
      max-width: 720px;
      margin: 0 auto;
    }

    .settings-help {
      margin: 0;
      color: var(--muted);
      font-size: 0.86rem;
      line-height: 1.5;
    }
  `,
})
export class DeleteActionConfirm {
  readonly action = input<CustomAction | null>(null);
  readonly busy = input(false);
  readonly error = input<string | null>(null);
  readonly cancel = output<void>();
  readonly confirm = output<void>();
}
