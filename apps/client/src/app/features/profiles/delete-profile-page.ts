// Full-page delete-profile confirmation (route `/profiles/:profileId/delete`).
// Hardware/browser back cancels through normal route history.

import {
  ChangeDetectionStrategy,
  Component,
  computed,
  inject,
  input,
  signal,
} from '@angular/core';
import { Location } from '@angular/common';
import { Router } from '@angular/router';
import { ClientApi } from '../../core/api/client-api';
import { errorMessage } from '../../core/api/api-error';
import { ClientStore } from '../../core/state/client-store';
import { Banner } from '../../core/ui/banner';
import { PageFrame } from '../../core/ui/page-frame';
import { Spinner } from '../../core/ui/spinner';
import { ToastService } from '../../core/ui/toast';

@Component({
  selector: 'app-delete-profile-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [PageFrame, Banner, Spinner],
  template: `
    <app-page-frame
      title="Delete profile"
      [subtitle]="profile()?.name ?? 'Profile not found'"
      (close)="back()"
    >
      <div class="delete-page">
        @if (profile(); as target) {
          @if (error(); as message) {
            <app-banner kind="error">{{ message }}</app-banner>
          }
          <p>
            Delete <strong>{{ target.name }}</strong> ({{ target.layout.columns }}×{{
              target.layout.rows
            }},
            {{ target.keyCount }} bound {{ target.keyCount === 1 ? 'key' : 'keys' }})?
          </p>
          <p class="hint">
            This removes the profile from every connected client. Custom actions it references are
            not deleted; keys on other profiles are unaffected.
          </p>
          <div class="dialog-actions">
            <button type="button" class="ghost-button" [disabled]="busy()" (click)="back()">
              Cancel
            </button>
            <button
              type="button"
              class="danger-button"
              [disabled]="busy()"
              (click)="confirmDelete()"
            >
              @if (busy()) {
                <app-spinner [size]="14" />
              } @else {
                Delete profile
              }
            </button>
          </div>
        } @else {
          <app-banner kind="warning">
            This profile no longer exists on the PC. It may have been deleted from another client.
          </app-banner>
          <div class="dialog-actions">
            <button type="button" class="primary-button" (click)="back()">Back to profiles</button>
          </div>
        }
      </div>
    </app-page-frame>
  `,
  styles: `
    .delete-page {
      display: flex;
      flex-direction: column;
      gap: 12px;
      width: 100%;
      max-width: 720px;
      margin: 0 auto;
    }

    .delete-page p {
      font-size: 0.94rem;
      line-height: 1.5;
    }
  `,
})
export class DeleteProfilePage {
  readonly profileId = input.required<string>();

  protected readonly store = inject(ClientStore);
  private readonly api = inject(ClientApi);
  private readonly toasts = inject(ToastService);
  private readonly router = inject(Router);
  private readonly location = inject(Location);

  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);

  protected readonly profile = computed(() =>
    this.store.profiles().find((profile) => profile.id === this.profileId()),
  );

  protected async confirmDelete(): Promise<void> {
    const target = this.profile();
    if (!target || this.busy()) return;
    this.busy.set(true);
    this.error.set(null);
    try {
      await this.api.deleteProfile(target.id);
      await this.store.refresh(true);
      this.toasts.show('info', `Deleted “${target.name}”.`);
      await this.router.navigateByUrl('/profiles', { replaceUrl: true });
    } catch (error) {
      this.error.set(errorMessage(error));
    } finally {
      this.busy.set(false);
    }
  }

  protected back(): void {
    if (window.history.length > 1) {
      this.location.back();
    } else {
      void this.router.navigateByUrl('/profiles');
    }
  }
}
