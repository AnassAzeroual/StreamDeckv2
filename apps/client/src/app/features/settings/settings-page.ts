// Settings page: connection + live PC rename, current page access, device
// information and Android keep-screen toggle. Uses a typed reactive
// FormControl; navigation is router based; the keep-screen state is persisted
// by the native bridge.

import {
  ChangeDetectionStrategy,
  Component,
  computed,
  effect,
  inject,
  signal,
} from '@angular/core';
import { Location } from '@angular/common';
import { FormControl, ReactiveFormsModule, Validators } from '@angular/forms';
import { toSignal } from '@angular/core/rxjs-interop';
import { Router, RouterLink } from '@angular/router';
import { ClientApi } from '../../core/api/client-api';
import { errorMessage } from '../../core/api/api-error';
import { ClientStore } from '../../core/state/client-store';
import { NativeBridge } from '../../core/platform/native-bridge';
import { KeyFeedback } from '../../core/platform/key-feedback';
import {
  CLICK_SOUNDS,
  ClickSoundStore,
  type ClickSoundOption,
} from '../../core/platform/click-sounds';
import { Icon } from '../../core/ui/icon';
import { PageFrame } from '../../core/ui/page-frame';
import { Spinner } from '../../core/ui/spinner';
import { ToastService } from '../../core/ui/toast';

@Component({
  selector: 'app-settings-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [PageFrame, ReactiveFormsModule, RouterLink, Icon, Spinner],
  template: `
    <app-page-frame
      title="Settings"
      subtitle="Connection, current page, key sound, device and app information."
      (close)="back()"
    >
      <div class="settings-page" data-testid="settings-content">
        <div class="settings-column">
          <section class="settings-section" aria-labelledby="settings-connection">
            <h3 class="section-title" id="settings-connection">
              <app-icon name="monitor-smartphone" [size]="14" /> Connection
            </h3>
            <div class="settings-card">
              <div class="settings-rows">
                <span class="settings-row-label">PC</span>
                <span class="settings-row-value" data-testid="settings-server-name">
                  {{ server()?.name ?? connection()?.serverName ?? '—' }}
                </span>
                <span class="settings-row-label">Status</span>
                <span class="settings-row-value settings-status">
                  <span [class]="'status-dot ' + statusDotClass()"></span>
                  {{ phaseLabel() }}
                  @if (rttMs() != null && connected()) {
                    <span class="chip chip-rtt">{{ rttMs() }} ms</span>
                  }
                </span>
                <span class="settings-row-label">Address</span>
                <span class="settings-row-value">{{ address() }}</span>
                <span class="settings-row-label">Server ID</span>
                <span class="settings-row-value">
                  <span class="settings-mono" [title]="serverId() ?? ''">{{ serverId() ?? '—' }}</span>
                </span>
                <span class="settings-row-label">Protocol</span>
                <span class="settings-row-value">{{ protocol() }}</span>
              </div>

              <form class="settings-rename" (submit)="submitRename($event)">
                <label class="field" for="settings-pc-name">
                  <span>PC name</span>
                  <input
                    id="settings-pc-name"
                    [formControl]="nameControl"
                    maxlength="48"
                    placeholder="PC name"
                    autocomplete="off"
                  />
                </label>
                <button
                  type="submit"
                  class="primary-button"
                  [disabled]="!canRename() || renameBusy() || renameDisabled()"
                >
                  @if (renameBusy()) {
                    <app-spinner [size]="14" />
                  } @else {
                    <app-icon name="pencil" [size]="14" />
                  }
                  {{ renameBusy() ? 'Saving…' : 'Rename PC' }}
                </button>
              </form>
              @if (renameError(); as error) {
                <p class="settings-error" role="alert">{{ error }}</p>
              } @else {
                <p class="settings-help">
                  The new name is saved on the PC and pushed to every connected client (1–48
                  characters).
                </p>
              }
              <div class="settings-actions">
                <a class="ghost-button" routerLink="/connect">
                  <app-icon name="monitor-smartphone" [size]="15" /> Switch PC
                </a>
              </div>
            </div>
          </section>

          <section class="settings-section" aria-labelledby="settings-page">
            <h3 class="section-title" id="settings-page">
              <app-icon name="layout-grid" [size]="14" /> Current page
            </h3>
            <div class="settings-card">
              <div class="settings-rows">
                <span class="settings-row-label">Active page</span>
                <span class="settings-row-value">{{ activeProfile()?.name ?? 'No page selected' }}</span>
                <span class="settings-row-label">Grid</span>
                <span class="settings-row-value">
                  @if (activeProfile(); as profile) {
                    {{ profile.layout.columns }} × {{ profile.layout.rows }} · {{ profile.keyCount }}
                    key{{ profile.keyCount === 1 ? '' : 's' }}
                  } @else {
                    —
                  }
                </span>
              </div>
              <p class="settings-help">
                Switch pages, create or rename pages, change the grid, drag &amp; drop keys, and
                import or export layouts from the Profiles page.
              </p>
              <div class="settings-actions">
                <a class="primary-button" routerLink="/profiles">
                  <app-icon name="layout-grid" [size]="15" /> Profiles &amp; layout
                </a>
              </div>
            </div>
          </section>
        </div>

        <div class="settings-column">
          <section class="settings-section" aria-labelledby="settings-device">
            <h3 class="section-title" id="settings-device">
              <app-icon name="monitor" [size]="14" /> Device
            </h3>
            <div class="settings-card">
              <div class="settings-rows">
                <span class="settings-row-label">This device</span>
                <span class="settings-row-value" data-testid="settings-client-name">
                  {{ client()?.name ?? '—' }}
                </span>
                <span class="settings-row-label">Platform</span>
                <span class="settings-row-value" data-testid="settings-client-platform">
                  {{ client()?.platform ?? '—' }}
                </span>
                <span class="settings-row-label">App version</span>
                <span class="settings-row-value" data-testid="settings-client-version">
                  {{ client()?.appVersion ?? '—' }}
                </span>
              </div>
              <div class="settings-divider" role="presentation"></div>
              <div class="settings-toggle-row">
                <div class="settings-toggle-copy">
                  <div class="settings-row-value">Keep screen on</div>
                  <p class="settings-help">{{ keepScreenHelp() }}</p>
                </div>
                @if (isAndroid()) {
                  <div class="toggle-group" role="group" aria-label="Keep screen on">
                    <button
                      type="button"
                      class="toggle-option"
                      [class.toggle-option-active]="native.keepScreenOn()"
                      [attr.aria-pressed]="native.keepScreenOn()"
                      data-testid="keep-screen-on"
                      (click)="native.setKeepScreenOn(true)"
                    >
                      On
                    </button>
                    <button
                      type="button"
                      class="toggle-option"
                      [class.toggle-option-active]="!native.keepScreenOn()"
                      [attr.aria-pressed]="!native.keepScreenOn()"
                      data-testid="keep-screen-off"
                      (click)="native.setKeepScreenOn(false)"
                    >
                      Off
                    </button>
                  </div>
                } @else {
                  <span class="chip">Android only</span>
                }
              </div>
            </div>
          </section>

          <section class="settings-section" aria-labelledby="settings-sounds">
            <h3 class="section-title" id="settings-sounds">
              <app-icon name="volume-2" [size]="14" /> Key click sound
            </h3>
            <div class="settings-card">
              <p class="settings-help">
                Choose the sound played when you press a deck key. Preview any sound first,
                then select it.
              </p>
              <div class="sound-list" role="radiogroup" aria-label="Key click sound">
                @for (sound of clickSounds; track sound.id) {
                  <div class="sound-row" [class.sound-selected]="selectedSoundId() === sound.id">
                    <button
                      type="button"
                      class="sound-select"
                      role="radio"
                      [attr.aria-checked]="selectedSoundId() === sound.id"
                      [attr.data-testid]="'sound-select-' + sound.id"
                      (click)="selectSound(sound)"
                    >
                      <span class="sound-radio" aria-hidden="true"></span>
                      <span class="sound-copy">
                        <span class="sound-name">{{ sound.label }}</span>
                        <span class="sound-author">{{ sound.author }} · Pixabay</span>
                      </span>
                    </button>
                    <button
                      type="button"
                      class="sound-preview"
                      [attr.aria-label]="'Preview ' + sound.label"
                      [attr.data-testid]="'sound-preview-' + sound.id"
                      title="Preview sound"
                      (click)="previewSound(sound)"
                    >
                      <app-icon name="play" [size]="12" /> Preview
                    </button>
                  </div>
                }
              </div>
              <p class="settings-help">
                Saved on this device only. Deck presses use this sound in normal ringer mode;
                Android vibrate/silent modes still follow the system setting. Sounds are bundled
                from Pixabay under the Pixabay Content License.
              </p>
            </div>
          </section>
        </div>
      </div>
    </app-page-frame>
  `,
  styles: `
    .settings-page {
      display: grid;
      grid-template-columns: minmax(0, 1.1fr) minmax(320px, 0.9fr);
      gap: 18px;
      align-items: start;
      width: 100%;
      max-width: 1140px;
      margin: 0 auto;
    }

    .settings-column {
      display: flex;
      flex-direction: column;
      gap: 18px;
      min-width: 0;
    }

    .settings-section {
      display: flex;
      flex-direction: column;
      gap: 8px;
      min-width: 0;
    }

    .section-title {
      display: flex;
      align-items: center;
      gap: 6px;
      font-size: 0.78rem;
      font-weight: 700;
      letter-spacing: 0.055em;
      text-transform: uppercase;
      color: var(--muted);
      margin: 0;
      padding-left: 2px;
    }

    .settings-card {
      display: flex;
      flex-direction: column;
      gap: 12px;
      padding: 16px 18px;
      border: 1px solid var(--border);
      border-radius: 16px;
      background:
        linear-gradient(180deg, rgba(15, 26, 46, 0.82), rgba(8, 15, 29, 0.72));
      box-shadow: 0 12px 32px rgba(2, 6, 23, 0.18);
    }

    .settings-rows {
      display: grid;
      grid-template-columns: 96px minmax(0, 1fr);
      gap: 9px 14px;
      align-items: start;
    }

    .settings-row-label {
      color: var(--muted);
      font-size: 0.82rem;
      line-height: 1.45;
      padding-top: 1px;
    }

    .settings-row-value {
      min-width: 0;
      font-size: 0.9rem;
      font-weight: 600;
      line-height: 1.45;
      overflow-wrap: anywhere;
    }

    .settings-status {
      display: inline-flex;
      align-items: center;
      gap: 7px;
      flex-wrap: wrap;
    }

    .settings-mono {
      display: inline-block;
      max-width: 100%;
      padding: 3px 8px;
      border: 1px solid rgba(148, 163, 184, 0.16);
      border-radius: 8px;
      background: rgba(4, 9, 18, 0.55);
      font-family: ui-monospace, 'SFMono-Regular', Menlo, Consolas, monospace;
      font-size: 0.76rem;
      font-weight: 500;
      line-height: 1.4;
      word-break: break-all;
    }

    .settings-rename {
      display: flex;
      align-items: flex-end;
      flex-wrap: wrap;
      gap: 10px;
      margin-top: 2px;
      padding-top: 13px;
      border-top: 1px solid rgba(148, 163, 184, 0.12);
    }

    .settings-rename .field {
      flex: 1 1 220px;
      margin: 0;
    }

    .settings-rename .field input {
      min-height: 38px;
      padding: 7px 10px;
      font-size: 0.9rem;
    }

    .settings-rename .primary-button {
      min-height: 38px;
      padding: 7px 12px;
      font-size: 0.84rem;
    }

    .settings-help {
      margin: 0;
      color: var(--muted);
      font-size: 0.8rem;
      line-height: 1.5;
    }

    .settings-error {
      margin: 0;
      color: #fca5a5;
      font-size: 0.8rem;
      line-height: 1.45;
    }

    .settings-actions {
      display: flex;
      flex-wrap: wrap;
      gap: 8px;
      margin-top: 1px;
    }

    .settings-divider {
      height: 1px;
      margin: 2px 0;
      background: rgba(148, 163, 184, 0.12);
    }

    .settings-toggle-row {
      display: flex;
      align-items: flex-start;
      justify-content: space-between;
      gap: 16px;
    }

    .settings-toggle-copy {
      display: flex;
      flex-direction: column;
      gap: 4px;
      min-width: 0;
    }

    .toggle-group {
      display: inline-flex;
      flex: 0 0 auto;
      gap: 2px;
      padding: 3px;
      border: 1px solid var(--border);
      border-radius: 999px;
      background: rgba(4, 9, 18, 0.72);
    }

    .toggle-option {
      min-height: 32px;
      padding: 5px 14px;
      border: 0;
      border-radius: 999px;
      background: transparent;
      color: var(--muted);
      font: inherit;
      font-size: 0.8rem;
      font-weight: 650;
      cursor: pointer;
      transition:
        background 0.15s ease,
        color 0.15s ease;
    }

    .toggle-option:hover:not(.toggle-option-active) {
      color: var(--text);
    }

    .toggle-option-active {
      background: linear-gradient(135deg, #38bdf8, #0ea5e9);
      color: #04101f;
      box-shadow: 0 2px 8px rgba(56, 189, 248, 0.28);
    }

    .toggle-option:focus-visible {
      outline: 2px solid var(--accent);
      outline-offset: 2px;
    }

    .sound-list {
      display: flex;
      flex-direction: column;
      gap: 6px;
      margin: 0;
      padding: 0;
    }

    .sound-row {
      display: flex;
      align-items: center;
      gap: 8px;
      padding: 7px 8px;
      border: 1px solid rgba(148, 163, 184, 0.16);
      border-radius: 12px;
      background: rgba(4, 9, 18, 0.45);
    }

    .sound-row.sound-selected {
      border-color: var(--accent);
      background: rgba(56, 189, 248, 0.08);
    }

    .sound-select {
      flex: 1 1 auto;
      min-width: 0;
      display: flex;
      align-items: center;
      gap: 9px;
      padding: 2px;
      border: 0;
      background: transparent;
      color: inherit;
      text-align: left;
      font: inherit;
      cursor: pointer;
    }

    .sound-radio {
      flex: 0 0 auto;
      display: grid;
      place-items: center;
      width: 16px;
      height: 16px;
      border: 1px solid var(--border);
      border-radius: 50%;
    }

    .sound-row.sound-selected .sound-radio {
      border-color: var(--accent);
    }

    .sound-row.sound-selected .sound-radio::after {
      content: '';
      width: 8px;
      height: 8px;
      border-radius: 50%;
      background: var(--accent);
    }

    .sound-copy {
      display: flex;
      flex-direction: column;
      gap: 1px;
      min-width: 0;
    }

    .sound-name {
      color: var(--text);
      font-size: 0.82rem;
      font-weight: 650;
      line-height: 1.3;
    }

    .sound-author {
      color: var(--muted);
      font-size: 0.68rem;
      line-height: 1.3;
    }

    .sound-preview {
      flex: 0 0 auto;
      display: inline-flex;
      align-items: center;
      gap: 5px;
      min-height: 30px;
      padding: 4px 9px;
      border: 1px solid var(--border);
      border-radius: 999px;
      background: rgba(4, 9, 18, 0.5);
      color: var(--accent);
      font: inherit;
      font-size: 0.7rem;
      font-weight: 650;
      cursor: pointer;
    }

    .sound-preview:hover {
      border-color: var(--accent);
      background: rgba(56, 189, 248, 0.08);
    }

    .sound-select:focus-visible,
    .sound-preview:focus-visible {
      outline: 2px solid var(--accent);
      outline-offset: 2px;
    }

    a.ghost-button,
    a.primary-button {
      text-decoration: none;
    }

    @media (max-width: 980px) {
      .settings-page {
        grid-template-columns: minmax(0, 1fr);
        max-width: 760px;
      }
    }

    @media (max-width: 560px) {
      .settings-card {
        padding: 13px 14px;
      }

      .settings-rows {
        grid-template-columns: minmax(0, 1fr);
        gap: 1px;
      }

      .settings-row-value {
        margin-bottom: 8px;
      }

      .settings-rename .primary-button {
        flex: 1 1 auto;
        justify-content: center;
      }

      .settings-toggle-row {
        flex-wrap: wrap;
      }
    }
  `,
})
export class SettingsPage {
  protected readonly store = inject(ClientStore);
  protected readonly native = inject(NativeBridge);
  private readonly clickSoundStore = inject(ClickSoundStore);
  private readonly keyFeedback = inject(KeyFeedback);
  private readonly api = inject(ClientApi);
  private readonly toasts = inject(ToastService);
  private readonly router = inject(Router);
  private readonly location = inject(Location);

  private lastServerKey = '';
  protected readonly clickSounds = CLICK_SOUNDS;
  protected readonly selectedSoundId = computed(
    () => this.clickSoundStore.selectedSound().id,
  );

  protected readonly nameControl = new FormControl('', {
    nonNullable: true,
    validators: [Validators.required, Validators.maxLength(48)],
  });
  protected readonly nameValue = toSignal(this.nameControl.valueChanges, {
    initialValue: this.nameControl.value,
  });

  protected readonly renameBusy = signal(false);
  protected readonly renameError = signal<string | null>(null);

  protected readonly snapshot = this.store.snapshot;
  protected readonly connection = this.store.connection;
  protected readonly phase = this.store.phase;
  protected readonly connected = this.store.isConnected;
  protected readonly rttMs = computed(() => this.connection()?.rttMs ?? null);
  protected readonly client = computed(() => this.snapshot()?.client ?? null);

  protected readonly selectedId = computed(
    () => this.connection()?.serverId ?? this.snapshot()?.selectedServerId ?? null,
  );

  protected readonly server = computed(() => {
    const snapshot = this.snapshot();
    const selected = this.selectedId();
    return (
      snapshot?.servers.find((entry) => entry.id === selected) ??
      snapshot?.servers.find((entry) => entry.id === snapshot.selectedServerId)
    );
  });

  protected readonly serverId = computed(
    () => this.server()?.id ?? this.selectedId() ?? null,
  );

  protected readonly activeProfile = computed(() => {
    const snapshot = this.snapshot();
    const activeId = snapshot?.activeProfileId ?? null;
    return (
      snapshot?.profiles.find((profile) => profile.id === activeId) ??
      snapshot?.profiles.find((profile) => profile.active)
    );
  });

  protected readonly isAndroid = computed(() =>
    this.native.isAndroid(this.snapshot()?.client.platform),
  );

  protected readonly canRename = computed(
    () => this.connected() && (this.server()?.online ?? false),
  );

  protected readonly renameDisabled = computed(() => {
    const value = this.nameValue().trim();
    const server = this.server();
    return value.length === 0 || value === (server?.name ?? '');
  });

  protected readonly phaseLabel = computed(() => {
    const phase = this.phase();
    return phase.charAt(0).toUpperCase() + phase.slice(1);
  });

  protected readonly statusDotClass = computed(() =>
    this.connected()
      ? 'dot-online'
      : this.phase() === 'reconnecting'
        ? 'dot-warn'
        : 'dot-offline',
  );

  protected readonly address = computed(() => {
    const server = this.server();
    if (!server) return '—';
    const address = server.addresses[0];
    return address ? `${address}:${server.port}` : `port ${server.port}`;
  });

  protected readonly protocol = computed(() => {
    const server = this.server();
    if (!server) return 'v6';
    return `v${server.protocolVersion} · pairing ${server.pairing === 'disabled' ? 'disabled' : 'PIN'}`;
  });

  protected readonly keepScreenHelp = computed(() => {
    if (!this.isAndroid()) return 'Available on Android only.';
    return this.native.keepScreenOn()
      ? 'The display stays awake while the deck is in the foreground. Leaving or exiting restores the normal timeout; the power button still turns the screen off.'
      : 'The display follows the normal screen timeout while the deck is open.';
  });

  constructor() {
    // Keep the PC name field in sync when the server name/id changes (but do not
    // clobber the user's in-progress typing on unrelated snapshot refreshes).
    effect(() => {
      const server = this.server();
      const key = server ? `${server.id}\u0000${server.name}` : '';
      if (key === this.lastServerKey) return;
      this.lastServerKey = key;
      this.nameControl.setValue(server?.name ?? '');
      this.renameError.set(null);
    });

    // Reactive forms are disabled through the control, not the DOM attribute.
    effect(() => {
      const disabled = !this.canRename() || this.renameBusy();
      if (disabled === this.nameControl.disabled) return;
      if (disabled) {
        this.nameControl.disable({ emitEvent: false });
      } else {
        this.nameControl.enable({ emitEvent: false });
      }
    });

    // Refresh the native keep-screen value when Settings opens.
    this.native.refreshKeepScreenOn();
  }

  protected async submitRename(event: Event): Promise<void> {
    event.preventDefault();
    const value = this.nameControl.getRawValue().trim();
    const server = this.server();
    if (!server || !this.canRename() || !value || this.renameBusy() || value === server.name) {
      return;
    }
    this.renameBusy.set(true);
    this.renameError.set(null);
    try {
      await this.api.renameServer(value);
      await this.store.refresh(true);
      this.toasts.show('success', `PC renamed to “${value}”.`);
    } catch (error) {
      this.renameError.set(errorMessage(error));
    } finally {
      this.renameBusy.set(false);
    }
  }

  protected selectSound(sound: ClickSoundOption): void {
    this.clickSoundStore.select(sound.id);
    this.toasts.show('success', `Key click sound set to “${sound.label}”.`);
  }

  protected previewSound(sound: ClickSoundOption): void {
    this.keyFeedback.preview(sound);
  }

  protected back(): void {
    if (window.history.length > 1) {
      this.location.back();
    } else {
      void this.router.navigateByUrl('/deck');
    }
  }
}
