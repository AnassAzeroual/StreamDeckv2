// Settings page: connection + live PC rename, current page access, Android
// keep-screen toggle. Uses a typed reactive FormControl; navigation is router
// based; the keep-screen state is persisted by the native bridge.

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
      subtitle="Connection, current page, device and app information."
      (close)="back()"
    >
      <div class="settings-page" data-testid="settings-content">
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
              <span class="settings-row-value settings-mono">{{ serverId() ?? '—' }}</span>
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
            <div class="dialog-actions">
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
              import/export layouts in the Profiles page.
            </p>
            <div class="dialog-actions">
              <a class="primary-button" routerLink="/profiles">
                <app-icon name="layout-grid" [size]="15" /> Profiles &amp; layout
              </a>
            </div>
          </div>
        </section>

        <section class="settings-section" aria-labelledby="settings-screen">
          <h3 class="section-title" id="settings-screen">
            <app-icon name="smartphone" [size]="14" /> Screen
          </h3>
          <div class="settings-card">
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
      </div>
    </app-page-frame>
  `,
  styles: `
    .settings-page {
      display: flex;
      flex-direction: column;
      gap: 14px;
      max-width: 760px;
    }

    .settings-section {
      display: flex;
      flex-direction: column;
      gap: 4px;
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
      margin: 0 0 2px;
    }

    .settings-card {
      display: flex;
      flex-direction: column;
      gap: 9px;
      padding: 11px 13px;
      border: 1px solid var(--border);
      border-radius: 13px;
      background: rgba(10, 17, 32, 0.7);
    }

    .settings-rows {
      display: grid;
      grid-template-columns: minmax(92px, 124px) minmax(0, 1fr);
      gap: 7px 12px;
      align-items: start;
    }

    .settings-row-label {
      color: var(--muted);
      font-size: 0.8rem;
      padding-top: 1px;
    }

    .settings-row-value {
      min-width: 0;
      font-size: 0.88rem;
      font-weight: 600;
      overflow-wrap: anywhere;
    }

    .settings-status {
      display: inline-flex;
      align-items: center;
      gap: 6px;
      flex-wrap: wrap;
    }

    .settings-mono {
      font-family: ui-monospace, 'SFMono-Regular', Menlo, Consolas, monospace;
      font-size: 0.78rem;
      font-weight: 500;
      word-break: break-all;
    }

    .settings-rename {
      display: flex;
      align-items: flex-end;
      flex-wrap: wrap;
      gap: 8px;
      padding-top: 2px;
    }

    .settings-rename .field {
      flex: 1 1 200px;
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
      display: flex;
      align-items: flex-start;
      gap: 5px;
      margin: 0;
      color: var(--muted);
      font-size: 0.78rem;
      line-height: 1.45;
    }

    .settings-error {
      margin: 0;
      color: #fca5a5;
      font-size: 0.78rem;
      line-height: 1.4;
    }

    .settings-toggle-row {
      display: flex;
      align-items: flex-start;
      justify-content: space-between;
      gap: 12px;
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

    a.ghost-button,
    a.primary-button {
      text-decoration: none;
    }

    @media (max-width: 560px) {
      .settings-rows {
        grid-template-columns: minmax(0, 1fr);
        gap: 1px;
      }

      .settings-row-value {
        margin-bottom: 7px;
      }

      .settings-rename .primary-button {
        flex: 1 1 auto;
        justify-content: center;
      }
    }
  `,
})
export class SettingsPage {
  protected readonly store = inject(ClientStore);
  protected readonly native = inject(NativeBridge);
  private readonly api = inject(ClientApi);
  private readonly toasts = inject(ToastService);
  private readonly router = inject(Router);
  private readonly location = inject(Location);

  private lastServerKey = '';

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

  protected back(): void {
    if (window.history.length > 1) {
      this.location.back();
    } else {
      void this.router.navigateByUrl('/deck');
    }
  }
}
