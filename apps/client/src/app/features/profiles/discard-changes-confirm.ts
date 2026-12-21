// Unsaved-changes discard confirmation page extracted from the profile editor.

import { ChangeDetectionStrategy, Component, output } from '@angular/core';
import { PageFrame } from '../../core/ui/page-frame';

@Component({
  selector: 'app-discard-changes-confirm',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [PageFrame],
  template: `
    <app-page-frame title="Discard unsaved changes?" (close)="cancel.emit()">
      <div class="confirm-page" data-testid="discard-changes-confirm">
        <p class="settings-help">
          This page has unsaved edits. If you discard them, the page will stay as it was saved on
          the PC.
        </p>
        <div class="dialog-actions right">
          <button type="button" class="ghost-button" (click)="cancel.emit()">Keep editing</button>
          <button type="button" class="primary-button" (click)="confirm.emit()">
            Discard changes
          </button>
        </div>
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
export class DiscardChangesConfirm {
  readonly cancel = output<void>();
  readonly confirm = output<void>();
}
