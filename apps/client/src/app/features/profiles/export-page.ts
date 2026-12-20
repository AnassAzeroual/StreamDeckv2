// Export page (route `/profiles/export`): builds a portable ProfileBundle,
// saves via the dialog/fs plugin -> Rust fallback, or offers copyable JSON.

import {
  ChangeDetectionStrategy,
  Component,
  inject,
  signal,
} from '@angular/core';
import { Location } from '@angular/common';
import { Router } from '@angular/router';
import { ClientApi } from '../../core/api/client-api';
import { errorMessage } from '../../core/api/api-error';
import { Banner } from '../../core/ui/banner';
import { Icon } from '../../core/ui/icon';
import { PageFrame } from '../../core/ui/page-frame';
import { Spinner } from '../../core/ui/spinner';
import { ToastService } from '../../core/ui/toast';

@Component({
  selector: 'app-export-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [PageFrame, Banner, Icon, Spinner],
  template: `
    <app-page-frame
      title="Export profiles"
      subtitle="All profiles plus custom actions and inline script source in one portable ProfileBundle. Importing it restores runnable actions. Tokens, fingerprints, and preferences are never included."
      (close)="back()"
    >
      <div class="export-page" data-testid="export-dialog">
        @if (error(); as message) {
          <app-banner kind="error">{{ message }}</app-banner>
        }
        @if (json() === null && !error()) {
          <div class="loading-row">
            <app-spinner [size]="18" /> Building export…
          </div>
        }
        @if (json(); as bundle) {
          <div class="dialog-actions">
            <button type="button" class="primary-button" [disabled]="busy()" (click)="saveFile()">
              @if (busy()) {
                <app-spinner [size]="15" />
              } @else {
                <app-icon name="download" [size]="16" />
              }
              Save to file…
            </button>
            <button type="button" class="ghost-button" (click)="copy()">
              @if (copied()) {
                <app-icon name="check" [size]="16" />
              }
              Copy JSON
            </button>
          </div>
          <label class="field">
            <span>Bundle JSON (also works as a manual fallback)</span>
            <textarea
              class="json-textarea"
              [value]="bundle"
              readonly
              rows="10"
              spellcheck="false"
              (focus)="selectAll($event)"
            ></textarea>
          </label>
          <p class="hint">
            On Android, choose a destination in the system file picker. If the save fails, select the
            JSON above and paste it into any file or note.
          </p>
        }
        <div class="dialog-actions right">
          <button type="button" class="ghost-button" (click)="back()">Close</button>
        </div>
      </div>
    </app-page-frame>
  `,
  styles: `
    .export-page {
      display: flex;
      flex-direction: column;
      gap: 12px;
      width: 100%;
      max-width: 960px;
      margin: 0 auto;
    }

    .loading-row {
      display: flex;
      align-items: center;
      gap: 9px;
      padding: 18px 4px;
      color: var(--muted);
      font-size: 0.9rem;
    }
  `,
})
export class ExportPage {
  private readonly api = inject(ClientApi);
  private readonly toasts = inject(ToastService);
  private readonly router = inject(Router);
  private readonly location = inject(Location);

  protected readonly json = signal<string | null>(null);
  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly copied = signal(false);
  private copiedTimer: ReturnType<typeof setTimeout> | null = null;

  constructor() {
    void this.load();
  }

  private async load(): Promise<void> {
    try {
      this.json.set(await this.api.exportProfiles());
    } catch (error) {
      this.error.set(errorMessage(error));
    }
  }

  protected async saveFile(): Promise<void> {
    const json = this.json();
    if (!json || this.busy()) return;
    this.busy.set(true);
    this.error.set(null);
    try {
      const outcome = await this.api.pickAndExport(json);
      if (outcome === 'saved') {
        this.toasts.show('success', 'Profile bundle saved.');
        this.back();
      } else if (outcome === 'failed') {
        this.error.set('Automatic save failed. Copy the JSON below and save it manually.');
      }
    } finally {
      this.busy.set(false);
    }
  }

  protected async copy(): Promise<void> {
    const json = this.json();
    if (!json) return;
    try {
      await navigator.clipboard.writeText(json);
      this.copied.set(true);
      this.toasts.show('info', 'Copied bundle JSON to the clipboard.');
      if (this.copiedTimer !== null) clearTimeout(this.copiedTimer);
      this.copiedTimer = setTimeout(() => this.copied.set(false), 2000);
    } catch {
      this.error.set('Clipboard is unavailable. Select the text above and copy it manually.');
    }
  }

  protected selectAll(event: Event): void {
    (event.target as HTMLTextAreaElement).select();
  }

  protected back(): void {
    if (window.history.length > 1) {
      this.location.back();
    } else {
      void this.router.navigateByUrl('/profiles');
    }
  }
}
