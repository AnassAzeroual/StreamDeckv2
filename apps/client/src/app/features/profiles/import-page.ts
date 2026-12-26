// Import page (route `/profiles/import`): merge/replace mode, file picker with
// fs-plugin -> Rust fallback, or pasted bundle JSON. All-or-nothing import.

import {
  ChangeDetectionStrategy,
  Component,
  computed,
  inject,
  signal,
} from '@angular/core';
import { Location } from '@angular/common';
import {
  NonNullableFormBuilder,
  ReactiveFormsModule,
} from '@angular/forms';
import { toSignal } from '@angular/core/rxjs-interop';
import { Router } from '@angular/router';
import type { ImportModeDto } from '../../core/api/bindings';
import { ClientApi } from '../../core/api/client-api';
import { errorMessage } from '../../core/api/api-error';
import { ClientStore } from '../../core/state/client-store';
import { Banner } from '../../core/ui/banner';
import { Icon } from '../../core/ui/icon';
import { PageFrame } from '../../core/ui/page-frame';
import { Spinner } from '../../core/ui/spinner';
import { ToastService } from '../../core/ui/toast';

@Component({
  selector: 'app-import-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [PageFrame, ReactiveFormsModule, Banner, Icon, Spinner],
  template: `
    <app-page-frame
      title="Import profiles"
      subtitle="All-or-nothing import of profiles and custom actions. Bundles can contain executable scripts, so only import files you trust."
      (close)="back()"
    >
      <div class="import-page" data-testid="import-dialog">
        <form [formGroup]="form" (submit)="importText($event)">
          <fieldset class="mode-group">
            <legend>Import mode</legend>
            <label class="mode-option" [class.selected]="mode() === 'merge'">
              <input type="radio" formControlName="mode" value="merge" />
              <span>
                <strong>Merge</strong> — upsert matching profiles and custom actions, add new ones,
                keep the rest.
              </span>
            </label>
            <label class="mode-option" [class.selected]="mode() === 'replace'">
              <input type="radio" formControlName="mode" value="replace" />
              <span>
                <strong>Replace</strong> — swap the entire shared profile set and custom actions for
                the imported set.
              </span>
            </label>
          </fieldset>

          @if (error(); as message) {
            <app-banner kind="error">{{ message }}</app-banner>
          }

          <div class="dialog-actions">
            <button
              type="button"
              class="primary-button"
              [disabled]="busy()"
              (click)="importFile()"
            >
              @if (busy()) {
                <app-spinner [size]="15" />
              } @else {
                <app-icon name="upload" [size]="16" />
              }
              Choose JSON file…
            </button>
            <span class="muted">or paste a bundle below</span>
          </div>

          <label class="field">
            <span>Profile bundle JSON</span>
            <textarea
              class="json-textarea"
              formControlName="text"
              placeholder='{ "format": "streamdeck.profiles", "schema_version": 1, "profiles": [ ... ] }'
              spellcheck="false"
              rows="8"
            ></textarea>
          </label>
          <div class="dialog-actions right">
            <button type="button" class="ghost-button" [disabled]="busy()" (click)="back()">
              Cancel
            </button>
            <button
              type="submit"
              class="primary-button"
              [disabled]="busy() || text().trim().length === 0"
            >
              @if (busy()) {
                <app-spinner [size]="15" />
              } @else {
                <app-icon name="upload" [size]="16" />
              }
              Import pasted JSON
            </button>
          </div>
        </form>

        <p class="hint">
          On Android, file pickers return content URIs; the app tries the file-system plugin first,
          then a direct path, and finally this paste box. Imported custom actions and inline scripts
          are installed on the connected PC and run when their key is pressed (nothing runs
          automatically on import). Bundles carry no tokens or server settings — only import bundles
          you trust.
        </p>
      </div>
    </app-page-frame>
  `,
  styles: `
    .import-page {
      display: flex;
      flex-direction: column;
      gap: 12px;
      width: 100%;
      max-width: 960px;
      margin: 0 auto;
    }

    form {
      display: flex;
      flex-direction: column;
      gap: 10px;
    }

    .mode-group {
      border: 0;
      padding: 0;
      margin: 0 0 4px;
      display: flex;
      flex-direction: column;
      gap: 6px;
    }

    .mode-group legend {
      font-size: 0.78rem;
      font-weight: 600;
      letter-spacing: 0.03em;
      text-transform: uppercase;
      color: var(--muted);
      margin-bottom: 4px;
    }

    .mode-option {
      display: flex;
      align-items: flex-start;
      gap: 8px;
      padding: 9px 11px;
      border-radius: 11px;
      border: 1px solid var(--border);
      background: color-mix(in srgb, var(--bg) 50%, transparent);
      font-size: 0.86rem;
      cursor: pointer;
    }

    .mode-option.selected {
      border-color: color-mix(in srgb, var(--accent) 48%, transparent);
      background: color-mix(in srgb, var(--accent) 8%, transparent);
    }

    .mode-option input {
      margin-top: 2px;
      accent-color: var(--accent);
    }
  `,
})
export class ImportPage {
  protected readonly store = inject(ClientStore);
  private readonly api = inject(ClientApi);
  private readonly toasts = inject(ToastService);
  private readonly router = inject(Router);
  private readonly location = inject(Location);
  private readonly fb = inject(NonNullableFormBuilder);

  protected readonly form = this.fb.group({
    mode: this.fb.control<ImportModeDto>('merge'),
    text: [''],
  });

  private readonly modeValue = toSignal(this.form.controls.mode.valueChanges, {
    initialValue: this.form.controls.mode.value,
  });
  private readonly textValue = toSignal(this.form.controls.text.valueChanges, {
    initialValue: this.form.controls.text.value,
  });

  protected readonly mode = computed<ImportModeDto>(() => this.modeValue() ?? 'merge');
  protected readonly text = computed(() => this.textValue() ?? '');
  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);

  protected async importFile(): Promise<void> {
    if (this.busy()) return;
    this.error.set(null);
    this.busy.set(true);
    try {
      const report = await this.api.pickAndImport(this.mode());
      if (!report) {
        this.busy.set(false);
        return;
      }
      await this.finish(report);
    } catch (error) {
      this.error.set(errorMessage(error));
      this.busy.set(false);
    }
  }

  protected async importText(event: Event): Promise<void> {
    event.preventDefault();
    if (this.busy()) return;
    this.error.set(null);
    const text = this.form.controls.text.getRawValue().trim();
    if (!text) {
      this.error.set('Paste a StreamDeck profile bundle first.');
      return;
    }
    this.busy.set(true);
    try {
      const report = await this.api.importProfiles(text, this.mode());
      await this.finish(report);
    } catch (error) {
      this.error.set(errorMessage(error));
      this.busy.set(false);
    }
  }

  private async finish(report: { added: number; replaced: number; total: number }): Promise<void> {
    await this.store.refresh(true);
    this.toasts.show(
      'success',
      `Imported: ${report.added} added, ${report.replaced} replaced, ${report.total} total.`,
    );
    this.back();
  }

  protected back(): void {
    if (window.history.length > 1) {
      this.location.back();
    } else {
      void this.router.navigateByUrl('/profiles');
    }
  }
}
