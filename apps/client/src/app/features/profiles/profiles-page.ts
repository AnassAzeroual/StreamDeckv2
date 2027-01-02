// Profiles page (route `/profiles`): switch/edit/delete top-level profiles and
// create new ones; import/export are dedicated full-page routes. Folder pages
// are excluded from this list (edited from inside their folder).

import { ChangeDetectionStrategy, Component, computed, inject, signal } from '@angular/core';
import { Location } from '@angular/common';
import { NonNullableFormBuilder, ReactiveFormsModule, Validators } from '@angular/forms';
import { toSignal } from '@angular/core/rxjs-interop';
import { Router, RouterLink } from '@angular/router';
import { ClientApi } from '../../core/api/client-api';
import { errorMessage } from '../../core/api/api-error';
import { ClientStore } from '../../core/state/client-store';
import { Banner } from '../../core/ui/banner';
import { Icon } from '../../core/ui/icon';
import { PageFrame } from '../../core/ui/page-frame';
import { Spinner } from '../../core/ui/spinner';
import { ToastService } from '../../core/ui/toast';
import {
  MAX_GRID,
  MIN_GRID,
  PROFILE_NAME_MAX,
  PROFILE_PRESETS,
  deleteProfileUrl,
  editProfileUrl,
  isPresetLayout,
  layoutErrorMessage,
  presetMatches,
  rootProfiles,
} from './profile-utils';

@Component({
  selector: 'app-profiles-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [PageFrame, ReactiveFormsModule, RouterLink, Icon, Spinner, Banner],
  template: `
    <app-page-frame
      title="Profiles"
      subtitle="Synced live to every client connected to this PC. Exports include profiles, custom actions, and inline script source; tokens and PC settings are never included."
      (close)="back()"
    >
      <div class="manager-page" data-testid="profile-manager">
        <div class="manager-toolbar">
          <a class="ghost-button" routerLink="/profiles/import">
            <app-icon name="upload" [size]="16" /> Import…
          </a>
          <a class="ghost-button" routerLink="/profiles/export">
            <app-icon name="download" [size]="16" /> Export…
          </a>
        </div>

        @if (error(); as message) {
          <app-banner kind="error">{{ message }}</app-banner>
        }

        <div class="manager-columns">
          <div class="manager-column">
            <h2 class="section-title"><app-icon name="layout-grid" [size]="16" /> Profiles</h2>
            <ul class="profile-list" aria-label="Local profiles">
              @for (profile of profiles(); track profile.id) {
                <li class="profile-row" [class.profile-active]="profile.active">
                  <div class="profile-info">
                    <div class="profile-name-row">
                      <span class="profile-name wrap-anywhere">{{ profile.name }}</span>
                      @if (profile.active) {
                        <span class="chip chip-active">
                          <app-icon name="check" [size]="12" /> Active
                        </span>
                      }
                    </div>
                    <div class="profile-meta">
                      {{ profile.layout.columns }}×{{ profile.layout.rows }} ·
                      {{ profile.keyCount }} bound {{ profile.keyCount === 1 ? 'key' : 'keys' }}
                    </div>
                  </div>
                  <div class="profile-actions">
                    @if (!profile.active) {
                      <button
                        type="button"
                        class="ghost-button small"
                        [disabled]="busyId() === profile.id"
                        (click)="activate(profile)"
                      >
                        @if (busyId() === profile.id) {
                          <app-spinner [size]="13" />
                        } @else {
                          Use
                        }
                      </button>
                    }
                    <button
                      type="button"
                      class="ghost-button small"
                      (click)="edit(profile.id)"
                      [attr.aria-label]="'Edit ' + profile.name"
                    >
                      <app-icon name="pencil" [size]="14" /> Edit
                    </button>
                    <button
                      type="button"
                      class="ghost-button small danger-text"
                      (click)="confirmDelete(profile.id)"
                      [disabled]="profiles().length <= 1"
                      [attr.aria-label]="'Delete ' + profile.name"
                      [attr.title]="
                        profiles().length <= 1
                          ? 'Keep at least one profile'
                          : 'Delete ' + profile.name
                      "
                    >
                      <app-icon name="trash-2" [size]="14" />
                    </button>
                  </div>
                </li>
              }
            </ul>
          </div>

          <div class="manager-column">
            <h2 class="section-title"><app-icon name="plus" [size]="16" /> New profile</h2>
            <form class="create-profile" [formGroup]="createForm" (submit)="create($event)">
              <label class="field">
                <span>Name</span>
                <input
                  type="text"
                  formControlName="name"
                  [attr.maxlength]="nameMax"
                  placeholder="e.g. Editing 32"
                  autocomplete="off"
                />
              </label>
              <div class="preset-row" role="group" aria-label="Grid preset">
                @for (preset of presets; track preset.label) {
                  <button
                    type="button"
                    class="preset-button"
                    [class.selected]="isPresetSelected(preset.columns, preset.rows)"
                    [attr.aria-pressed]="isPresetSelected(preset.columns, preset.rows)"
                    (click)="applyPreset(preset.columns, preset.rows)"
                  >
                    {{ preset.label }}
                  </button>
                }
              </div>
              <div class="custom-grid-row">
                <label class="field narrow">
                  <span>Columns</span>
                  <input
                    type="number"
                    formControlName="columns"
                    [attr.min]="minGrid"
                    [attr.max]="maxGrid"
                  />
                </label>
                <span class="times">×</span>
                <label class="field narrow">
                  <span>Rows</span>
                  <input
                    type="number"
                    formControlName="rows"
                    [attr.min]="minGrid"
                    [attr.max]="maxGrid"
                  />
                </label>
                <span class="muted slot-count">
                  {{ totalSlots() }} slots{{ isCustom() ? ' · custom' : '' }}
                </span>
              </div>
              @if (layoutError(); as message) {
                <p class="form-error" role="alert" data-testid="grid-error">{{ message }}</p>
              }
              <button
                type="submit"
                class="primary-button create-submit"
                [disabled]="creating() || !canCreate()"
              >
                @if (creating()) {
                  <app-spinner [size]="15" />
                } @else {
                  <app-icon name="plus" [size]="16" />
                }
                Create and edit
              </button>
            </form>
          </div>
        </div>
      </div>
    </app-page-frame>
  `,
  styles: `
    .manager-page {
      display: flex;
      flex-direction: column;
      gap: 12px;
      width: 100%;
      max-width: 1120px;
      margin: 0 auto;
    }

    .manager-columns {
      display: grid;
      grid-template-columns: minmax(0, 1.2fr) minmax(330px, 0.8fr);
      gap: 18px;
      align-items: start;
    }

    .manager-column {
      display: flex;
      flex-direction: column;
      gap: 8px;
      min-width: 0;
    }

    .manager-toolbar {
      display: flex;
      flex-wrap: wrap;
      gap: 8px;
    }

    a.ghost-button,
    a.primary-button {
      text-decoration: none;
    }

    .profile-list {
      display: flex;
      flex-direction: column;
      gap: 8px;
      margin: 0;
    }

    .profile-row {
      display: flex;
      align-items: center;
      gap: 10px;
      padding: 12px 14px;
      border-radius: 14px;
      border: 1px solid var(--border);
      background: linear-gradient(180deg, color-mix(in srgb, var(--panel) 80%, transparent), color-mix(in srgb, var(--bg-elevated) 68%, transparent));
    }

    .profile-active {
      border-color: color-mix(in srgb, var(--accent) 42%, transparent);
      background: color-mix(in srgb, var(--accent) 7%, transparent);
    }

    .profile-info {
      flex: 1;
      min-width: 0;
    }

    .profile-name-row {
      display: flex;
      align-items: center;
      gap: 7px;
      flex-wrap: wrap;
    }

    .profile-name {
      font-weight: 650;
    }

    .profile-meta {
      color: var(--muted);
      font-size: 0.8rem;
      margin-top: 2px;
    }

    .profile-actions {
      display: flex;
      align-items: center;
      flex-wrap: wrap;
      justify-content: flex-end;
      gap: 5px;
      flex: 0 0 auto;
    }

    .danger-text {
      color: var(--danger-text);
    }

    .danger-text:hover {
      border-color: color-mix(in srgb, var(--danger) 40%, transparent);
      background: color-mix(in srgb, var(--danger) 12%, transparent);
    }

    .section-title {
      display: flex;
      align-items: center;
      gap: 6px;
      font-size: 0.8rem;
      font-weight: 700;
      letter-spacing: 0.04em;
      text-transform: uppercase;
      color: var(--muted);
      margin: 8px 0 2px;
    }

    .create-profile {
      display: flex;
      flex-direction: column;
      gap: 11px;
      padding: 15px;
      border-radius: 16px;
      border: 1px solid var(--border);
      background: linear-gradient(180deg, color-mix(in srgb, var(--panel) 82%, transparent), color-mix(in srgb, var(--bg-elevated) 72%, transparent));
      box-shadow: 0 12px 32px rgba(2, 6, 23, 0.18);
    }

    .preset-row {
      display: flex;
      flex-wrap: wrap;
      gap: 6px;
    }

    .preset-button {
      min-height: 38px;
      padding: 0 12px;
      border-radius: 10px;
      border: 1px solid var(--border);
      background: color-mix(in srgb, var(--muted) 7%, transparent);
      color: var(--muted);
      font-size: 0.82rem;
      font-weight: 600;
    }

    .preset-button:hover {
      border-color: var(--border-strong);
      color: var(--text);
    }

    .preset-button.selected {
      border-color: color-mix(in srgb, var(--accent) 55%, transparent);
      background: color-mix(in srgb, var(--accent) 14%, transparent);
      color: var(--accent-text);
    }

    .custom-grid-row {
      display: flex;
      align-items: flex-end;
      gap: 7px;
      flex-wrap: wrap;
    }

    .custom-grid-row .times {
      padding-bottom: 11px;
      color: var(--faint);
    }

    .slot-count {
      padding-bottom: 11px;
      font-size: 0.8rem;
    }

    .form-error {
      margin: 0;
      color: var(--danger-text);
      font-size: 0.8rem;
    }

    .create-submit {
      align-self: flex-start;
    }

    @media (max-width: 900px) {
      .manager-page {
        max-width: 760px;
      }

      .manager-columns {
        grid-template-columns: minmax(0, 1fr);
      }
    }

    @media (max-width: 560px) {
      .profile-row {
        flex-wrap: wrap;
      }

      .profile-actions {
        width: 100%;
        justify-content: flex-start;
      }

      .create-submit {
        align-self: stretch;
      }
    }

    @media (pointer: coarse) {
      .preset-button {
        min-height: 44px;
      }
    }
  `,
})
export class ProfilesPage {
  protected readonly store = inject(ClientStore);
  private readonly api = inject(ClientApi);
  private readonly toasts = inject(ToastService);
  private readonly router = inject(Router);
  private readonly location = inject(Location);

  protected readonly presets = PROFILE_PRESETS;
  protected readonly minGrid = MIN_GRID;
  protected readonly maxGrid = MAX_GRID;
  protected readonly nameMax = PROFILE_NAME_MAX;

  protected readonly createForm = inject(NonNullableFormBuilder).group({
    name: ['', [Validators.required, Validators.maxLength(PROFILE_NAME_MAX)]],
    columns: [3, [Validators.required, Validators.min(MIN_GRID), Validators.max(MAX_GRID)]],
    rows: [5, [Validators.required, Validators.min(MIN_GRID), Validators.max(MAX_GRID)]],
  });

  private readonly formValue = toSignal(this.createForm.valueChanges, {
    initialValue: this.createForm.getRawValue(),
  });

  protected readonly profiles = computed(() =>
    rootProfiles(this.store.profiles(), this.store.customActions()),
  );

  protected readonly creating = signal(false);
  protected readonly busyId = signal<string | null>(null);
  protected readonly error = signal<string | null>(null);

  protected readonly columns = computed(() => Number(this.formValue().columns) || 0);
  protected readonly rows = computed(() => Number(this.formValue().rows) || 0);
  protected readonly totalSlots = computed(() => this.columns() * this.rows());
  protected readonly layoutError = computed(() => layoutErrorMessage(this.columns(), this.rows()));
  protected readonly layoutValid = computed(() => this.layoutError() === null);
  protected readonly isCustom = computed(() => !isPresetLayout(this.columns(), this.rows()));

  protected readonly canCreate = computed(
    () =>
      (this.formValue().name ?? '').trim().length > 0 &&
      this.layoutValid() &&
      this.createForm.valid,
  );

  protected edit(profileId: string): void {
    void this.router.navigateByUrl(editProfileUrl(profileId));
  }

  protected confirmDelete(profileId: string): void {
    void this.router.navigateByUrl(deleteProfileUrl(profileId));
  }

  protected isPresetSelected(columns: number, rows: number): boolean {
    return presetMatches(this.columns(), this.rows(), columns, rows);
  }

  protected applyPreset(columns: number, rows: number): void {
    this.createForm.patchValue({ columns, rows });
  }

  protected async create(event: Event): Promise<void> {
    event.preventDefault();
    if (this.creating() || !this.canCreate()) return;
    this.error.set(null);
    this.creating.set(true);
    try {
      const value = this.createForm.getRawValue();
      const created = await this.api.createProfile(
        value.name.trim(),
        Number(value.columns),
        Number(value.rows),
      );
      this.createForm.controls.name.setValue('');
      await this.store.refresh(true);
      this.toasts.show('success', `Created “${created.name}”.`);
      await this.router.navigateByUrl(editProfileUrl(created.id));
    } catch (error) {
      this.error.set(errorMessage(error));
    } finally {
      this.creating.set(false);
    }
  }

  protected async activate(profile: { id: string }): Promise<void> {
    if (this.busyId() !== null) return;
    this.busyId.set(profile.id);
    this.error.set(null);
    try {
      await this.api.activateProfile(profile.id, this.store.selectedServerId());
      await this.store.refresh(true);
    } catch (error) {
      this.error.set(errorMessage(error));
    } finally {
      this.busyId.set(null);
    }
  }

  protected back(): void {
    if (window.history.length > 1) {
      this.location.back();
    } else {
      void this.router.navigateByUrl('/deck');
    }
  }
}
