// Server picker page (route `/connect`): mDNS-discovered PCs, pairing hints,
// live PC rename, remove pairing and Switch PC. Root when disconnected; opened
// from Settings → Switch PC while connected (then a back control is shown).

import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  ElementRef,
  computed,
  effect,
  inject,
  signal,
  viewChild,
} from '@angular/core';
import { Location } from '@angular/common';
import { FormControl, ReactiveFormsModule, Validators } from '@angular/forms';
import { toSignal } from '@angular/core/rxjs-interop';
import type {
  DiscoveryStatusDto_Serialize as DiscoveryStatus,
  IncompatibleServerDto_Serialize as IncompatibleServer,
  ServerDto_Serialize as ServerDto,
} from '../../core/api/bindings';
import { ClientApi } from '../../core/api/client-api';
import { errorMessage } from '../../core/api/api-error';
import { ClientStore } from '../../core/state/client-store';
import { StartupAutoConnect } from '../../core/state/startup-auto-connect';
import { Banner } from '../../core/ui/banner';
import { Icon } from '../../core/ui/icon';
import { Spinner } from '../../core/ui/spinner';
import { ToastService } from '../../core/ui/toast';
import {
  PLATFORM_LABEL,
  canConnect,
  ctaText,
  pairingText,
  serverAddress,
  serverAriaLabel,
  sortServers,
  startupAutoConnectChoice,
  trustWarning,
} from './server-picker-helpers';

interface ServerRow {
  readonly server: ServerDto;
  readonly warning: string | null;
  readonly connectable: boolean;
  readonly cta: string | null;
  readonly address: string;
  readonly pairing: string;
  readonly aria: string;
  readonly canRename: boolean;
  readonly isLast: boolean;
}

@Component({
  selector: 'app-connect-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [ReactiveFormsModule, Banner, Icon, Spinner],
  template: `
    <div class="picker-screen">
      <header class="picker-hero">
        @if (showBack()) {
          <button
            type="button"
            class="icon-button picker-back"
            (click)="back()"
            aria-label="Back"
            title="Back"
          >
            <app-icon name="arrow-left" [size]="18" />
          </button>
        }
        <div class="brand-mark" aria-hidden="true">
          <app-icon name="monitor-smartphone" [size]="26" />
        </div>
        <div>
          <h1>StreamDeck</h1>
          <p>Choose the PC you want to control.</p>
        </div>
        <button
          type="button"
          class="icon-button"
          (click)="refresh()"
          [disabled]="busy()"
          aria-label="Refresh discovered PCs"
          title="Refresh"
        >
          <app-icon name="refresh-cw" [size]="18" [class.spin]="busy()" />
        </button>
      </header>

      @if (discovery()?.error; as discoveryError) {
        <app-banner kind="warning">
          Local discovery could not start: {{ discoveryError }}. You can still retry; if it keeps
          failing, restart the app.
        </app-banner>
      }
      @if (discoveryInactive()) {
        <app-banner kind="info">
          Discovery is starting… PCs on the same Wi‑Fi will appear here automatically.
        </app-banner>
      }

      @if (rows().length === 0) {
        <div class="empty-state">
          <div class="empty-radar" aria-hidden="true">
            <app-icon name="radio" [size]="34" />
          </div>
          <h2>Looking for StreamDeck PCs…</h2>
          <p>
            Make sure the StreamDeck server is running on your PC, both devices are on the same
            Wi‑Fi network, and your router does not isolate clients (AP isolation).
          </p>
          @if (discovery()?.wifiOnly) {
            <p class="hint">
              On Android 17 and newer, allow <strong>Nearby devices</strong> when the system asks.
              Without it, the app cannot discover or reach PCs on your local network.
            </p>
          }
          <button type="button" class="primary-button" (click)="refresh()" [disabled]="busy()">
            @if (busy()) {
              <app-spinner [size]="16" />
            } @else {
              <app-icon name="refresh-cw" [size]="16" />
            }
            Scan again
          </button>
        </div>
      } @else {
        <ul class="server-list" aria-label="Discovered PCs">
          @for (row of rows(); track row.server.id) {
            <li class="server-item" [class.server-offline]="!row.server.online">
              <button
                type="button"
                class="server-card"
                (click)="connect(row)"
                [disabled]="!row.connectable || busy()"
                [attr.aria-label]="row.aria"
              >
                <div class="server-icon" aria-hidden="true">
                  <app-icon [name]="row.server.online ? 'monitor' : 'wifi-off'" [size]="24" />
                </div>
                <div class="server-main">
                  <div class="server-title-row">
                    <span class="server-name">{{ row.server.name }}</span>
                    @if (row.server.online) {
                      <span class="chip chip-online">
                        <app-icon name="wifi" [size]="12" /> Online
                      </span>
                    } @else {
                      <span class="chip chip-offline">Offline</span>
                    }
                    @if (row.isLast) {
                      <span class="chip">Last used</span>
                    }
                  </div>
                  <div class="server-meta">
                    {{ platformLabel(row.server) }} · {{ row.address }}
                  </div>
                  <div class="server-meta">
                    ID {{ row.server.id.slice(0, 8) }} · certificate
                    {{ row.server.fingerprintShort }}… · {{ row.pairing }}
                  </div>
                  @if (row.warning; as warning) {
                    <div class="server-warning">
                      <app-icon name="shield-alert" [size]="14" /> {{ warning }}
                    </div>
                  }
                </div>
                <div class="server-cta" aria-hidden="true">
                  @if (row.cta) {
                    <span class="cta-text">{{ row.cta }}</span>
                  }
                </div>
              </button>

              @if (row.server.paired || row.canRename) {
                <div class="server-links">
                  @if (row.canRename) {
                    <button
                      type="button"
                      class="link-button small"
                      [attr.data-testid]="'rename-pc-' + row.server.id"
                      (click)="startRename(row.server)"
                    >
                      <app-icon name="pencil" [size]="13" /> Rename PC
                    </button>
                  }
                  @if (row.server.paired) {
                    @if (confirmForget() === row.server.id) {
                      <div class="forget-confirm">
                        <span>
                          Remove the pairing with this PC? Its saved fingerprint and token are
                          deleted from this device.
                        </span>
                        <button
                          type="button"
                          class="danger-button small"
                          (click)="forget(row.server.id)"
                        >
                          Remove
                        </button>
                        <button
                          type="button"
                          class="ghost-button small"
                          (click)="confirmForget.set(null)"
                        >
                          Cancel
                        </button>
                      </div>
                    } @else {
                      <button
                        type="button"
                        class="link-button small"
                        (click)="confirmForget.set(row.server.id)"
                      >
                        Remove pairing
                      </button>
                    }
                  }
                </div>
              }

              @if (renamingId() === row.server.id) {
                <form
                  class="pc-rename-form"
                  data-testid="pc-rename-form"
                  (submit)="submitRename($event, row.server.id)"
                >
                  <label class="field grow">
                    <span>PC name</span>
                    <input
                      #renameInput
                      type="text"
                      [formControl]="renameControl"
                      maxlength="48"
                      placeholder="e.g. Editing Studio"
                      data-testid="pc-rename-input"
                      autocomplete="off"
                    />
                  </label>
                  <div class="pc-rename-actions">
                    <button
                      type="submit"
                      class="primary-button small"
                      data-testid="pc-rename-save"
                      [disabled]="renameBusy() || renameValue().trim().length === 0"
                    >
                      @if (renameBusy()) {
                        <app-spinner [size]="14" />
                      } @else {
                        Save name
                      }
                    </button>
                    <button
                      type="button"
                      class="ghost-button small"
                      [disabled]="renameBusy()"
                      (click)="cancelRename()"
                    >
                      Cancel
                    </button>
                  </div>
                  @if (renameError(); as renameFailure) {
                    <div class="form-error" role="alert" data-testid="pc-rename-error">
                      {{ renameFailure }}
                    </div>
                  }
                </form>
              }
            </li>
          }
        </ul>
      }

      @if (incompatible().length > 0) {
        <section class="incompatible" aria-label="Incompatible services">
          <h2>
            <app-icon name="circle-alert" [size]="16" /> Incompatible services
          </h2>
          <ul>
            @for (entry of incompatible(); track entry.instanceLabel + '|' + entry.reason) {
              <li>
                <strong>{{ entry.instanceLabel || 'Unknown device' }}</strong> — {{ entry.reason }}
              </li>
            }
          </ul>
        </section>
      }

      <footer class="picker-footer">
        <p>
          First time on a PC? Tap it, then enter the 6‑digit PIN shown in the server window. You
          approve the phone on the PC.
        </p>
        <p class="hint">
          Android 17+: allow <strong>Nearby devices</strong> for local network access. Local
          discovery needs Wi‑Fi and does not cross VPNs or guest networks.
        </p>
      </footer>
    </div>
  `,
  styles: `
    .picker-screen {
      height: 100dvh;
      overflow-y: auto;
      padding: calc(22px + var(--safe-top)) calc(18px + var(--safe-right))
        calc(26px + var(--safe-bottom)) calc(18px + var(--safe-left));
      max-width: 760px;
      margin: 0 auto;
      display: flex;
      flex-direction: column;
      gap: 4px;
    }

    .picker-hero {
      display: flex;
      align-items: center;
      gap: 13px;
      margin-bottom: 12px;
    }

    .picker-hero h1 {
      font-size: 1.7rem;
      font-weight: 700;
      letter-spacing: -0.02em;
      line-height: 1.15;
    }

    .picker-hero p {
      color: var(--muted);
      font-size: 0.92rem;
      margin-top: 2px;
    }

    .picker-hero > .icon-button:last-child {
      margin-left: auto;
      flex: 0 0 auto;
    }

    .picker-back {
      margin-left: 0;
    }

    .brand-mark {
      width: 52px;
      height: 52px;
      border-radius: 16px;
      display: grid;
      place-items: center;
      background: linear-gradient(145deg, rgba(56, 189, 248, 0.3), rgba(168, 85, 247, 0.22));
      border: 1px solid rgba(56, 189, 248, 0.4);
      color: #e0f4ff;
      box-shadow: 0 12px 32px -14px rgba(56, 189, 248, 0.8);
      flex: 0 0 auto;
    }

    .server-list {
      display: flex;
      flex-direction: column;
      gap: 10px;
      margin: 8px 0 4px;
    }

    .server-item {
      display: flex;
      flex-direction: column;
      gap: 4px;
    }

    .server-card {
      width: 100%;
      display: flex;
      align-items: center;
      gap: 13px;
      text-align: left;
      padding: 13px 14px;
      border-radius: var(--radius);
      border: 1px solid var(--border);
      background: linear-gradient(160deg, rgba(18, 28, 49, 0.94), rgba(10, 17, 32, 0.94));
      box-shadow: var(--shadow);
      transition:
        border-color 0.16s ease,
        transform 0.12s ease,
        background 0.16s ease;
      min-height: 78px;
    }

    .server-card:hover:not(:disabled) {
      border-color: rgba(56, 189, 248, 0.5);
      background: linear-gradient(160deg, rgba(22, 35, 62, 0.98), rgba(12, 20, 37, 0.98));
    }

    .server-card:active:not(:disabled) {
      transform: scale(0.994);
    }

    .server-card:disabled {
      opacity: 0.62;
    }

    .server-offline .server-card {
      box-shadow: none;
    }

    .server-icon {
      flex: 0 0 auto;
      width: 46px;
      height: 46px;
      border-radius: 14px;
      display: grid;
      place-items: center;
      background: rgba(56, 189, 248, 0.1);
      border: 1px solid rgba(56, 189, 248, 0.22);
      color: #bae6fd;
    }

    .server-offline .server-icon {
      background: rgba(148, 163, 184, 0.08);
      border-color: var(--border);
      color: var(--faint);
    }

    .server-main {
      flex: 1;
      min-width: 0;
      display: flex;
      flex-direction: column;
      gap: 2px;
    }

    .server-title-row {
      display: flex;
      align-items: center;
      flex-wrap: wrap;
      gap: 6px;
    }

    .server-name {
      font-weight: 650;
      font-size: 1.03rem;
      overflow-wrap: anywhere;
    }

    .server-meta {
      color: var(--muted);
      font-size: 0.78rem;
      overflow-wrap: anywhere;
      font-variant-numeric: tabular-nums;
    }

    .server-warning {
      display: flex;
      align-items: flex-start;
      gap: 5px;
      color: #fde8b8;
      font-size: 0.78rem;
      line-height: 1.35;
      margin-top: 3px;
    }

    .server-warning app-icon {
      flex: 0 0 auto;
      margin-top: 1px;
    }

    .server-cta {
      flex: 0 0 auto;
    }

    .cta-text {
      display: inline-flex;
      align-items: center;
      height: 34px;
      padding: 0 13px;
      border-radius: 10px;
      background: rgba(56, 189, 248, 0.16);
      border: 1px solid rgba(56, 189, 248, 0.42);
      color: #e0f4ff;
      font-weight: 650;
      font-size: 0.82rem;
    }

    .server-links {
      display: flex;
      align-items: center;
      justify-content: flex-end;
      flex-wrap: wrap;
      gap: 4px;
    }

    .forget-confirm {
      display: flex;
      align-items: center;
      flex-wrap: wrap;
      justify-content: flex-end;
      gap: 7px;
      font-size: 0.82rem;
      color: var(--muted);
      padding: 2px 4px;
    }

    .empty-state {
      display: flex;
      flex-direction: column;
      align-items: center;
      text-align: center;
      gap: 10px;
      padding: 32px 20px;
      border-radius: var(--radius);
      border: 1px dashed var(--border-strong);
      background: rgba(10, 17, 32, 0.55);
      margin-top: 6px;
    }

    .empty-state h2 {
      font-size: 1.15rem;
      font-weight: 650;
    }

    .empty-state p {
      color: var(--muted);
      font-size: 0.9rem;
      max-width: 430px;
    }

    .empty-radar {
      width: 68px;
      height: 68px;
      border-radius: 50%;
      display: grid;
      place-items: center;
      background: rgba(56, 189, 248, 0.1);
      border: 1px solid rgba(56, 189, 248, 0.32);
      color: var(--accent);
      animation: radar-breathe 2.4s ease-in-out infinite;
    }

    @keyframes radar-breathe {
      0%,
      100% {
        box-shadow: 0 0 0 0 rgba(56, 189, 248, 0.25);
      }
      50% {
        box-shadow: 0 0 0 14px rgba(56, 189, 248, 0);
      }
    }

    .incompatible {
      margin-top: 14px;
      padding: 12px 14px;
      border-radius: 12px;
      border: 1px solid rgba(245, 158, 11, 0.28);
      background: rgba(245, 158, 11, 0.06);
    }

    .incompatible h2 {
      display: flex;
      align-items: center;
      gap: 6px;
      font-size: 0.86rem;
      color: #fde8b8;
      margin-bottom: 6px;
    }

    .incompatible li {
      font-size: 0.82rem;
      color: var(--muted);
    }

    .picker-footer {
      margin-top: 18px;
      padding-top: 12px;
      border-top: 1px solid var(--border);
      display: flex;
      flex-direction: column;
      gap: 8px;
      color: var(--muted);
      font-size: 0.84rem;
    }

    .pc-rename-form {
      display: flex;
      align-items: flex-end;
      flex-wrap: wrap;
      gap: 8px;
      padding: 6px 4px 2px;
    }

    .pc-rename-form .field {
      flex: 1 1 220px;
    }

    .pc-rename-actions {
      display: flex;
      align-items: center;
      gap: 6px;
    }

    .form-error {
      flex-basis: 100%;
      color: #fca5a5;
      font-size: 0.8rem;
    }

    @media (max-width: 560px) {
      .picker-screen {
        padding-left: calc(13px + var(--safe-left));
        padding-right: calc(13px + var(--safe-right));
      }

      .server-card {
        padding: 11px;
        gap: 10px;
      }

      .server-icon {
        width: 40px;
        height: 40px;
        border-radius: 12px;
      }

      .server-cta {
        display: none;
      }
    }
  `,
})
export class ConnectPage {
  protected readonly store = inject(ClientStore);
  private readonly api = inject(ClientApi);
  private readonly toasts = inject(ToastService);
  private readonly location = inject(Location);
  private readonly startupAutoConnect = inject(StartupAutoConnect);
  private readonly destroyRef = inject(DestroyRef);
  private readonly renameInput = viewChild<ElementRef<HTMLInputElement>>('renameInput');
  private startupAutoTimer: ReturnType<typeof setTimeout> | null = null;

  protected readonly discovery = computed<DiscoveryStatus | null>(
    () => this.store.snapshot()?.discovery ?? null,
  );
  protected readonly discoveryInactive = computed(() => {
    const discovery = this.discovery();
    return discovery !== null && !discovery.active;
  });
  protected readonly incompatible = computed<readonly IncompatibleServer[]>(
    () => this.store.snapshot()?.incompatibleServers ?? [],
  );
  protected readonly showBack = this.store.isConnected;

  protected readonly renameControl = new FormControl('', {
    nonNullable: true,
    validators: [Validators.required, Validators.maxLength(48)],
  });
  protected readonly renameValue = toSignal(this.renameControl.valueChanges, {
    initialValue: this.renameControl.value,
  });

  protected readonly busy = signal(false);
  protected readonly confirmForget = signal<string | null>(null);
  protected readonly renamingId = signal<string | null>(null);
  protected readonly renameBusy = signal(false);
  protected readonly renameError = signal<string | null>(null);

  protected readonly rows = computed<readonly ServerRow[]>(() => {
    const connected = this.store.isConnected();
    const selectedId =
      this.store.connection()?.serverId ?? this.store.snapshot()?.selectedServerId ?? null;
    const lastId = this.store.snapshot()?.lastServerId ?? null;
    return sortServers(this.store.servers()).map((server) => ({
      server,
      warning: trustWarning(server),
      connectable: canConnect(server),
      cta: ctaText(server),
      address: serverAddress(server),
      pairing: pairingText(server),
      aria: serverAriaLabel(server),
      canRename: connected && server.online && server.id === selectedId,
      isLast: server.id === lastId,
    }));
  });

  constructor() {
    effect(() => {
      if (this.renamingId() !== null) {
        queueMicrotask(() => this.renameInput()?.nativeElement.focus());
      }
    });
    effect(() => {
      if (this.renameBusy()) {
        this.renameControl.disable({ emitEvent: false });
      } else {
        this.renameControl.enable({ emitEvent: false });
      }
    });
    // Auto-enter only for the initial disconnected picker with exactly one
    // connectable PC. The one-shot service is consumed or suppressed after the
    // first decision and by explicit disconnect/back-to-PCs/manual actions.
    effect(() => this.scheduleStartupAutoConnect());
    this.destroyRef.onDestroy(() => this.cancelStartupAutoTimer());
  }

  private cancelStartupAutoTimer(): void {
    if (this.startupAutoTimer !== null) {
      clearTimeout(this.startupAutoTimer);
      this.startupAutoTimer = null;
    }
  }

  private scheduleStartupAutoConnect(): void {
    if (!this.startupAutoConnect.pending) {
      this.cancelStartupAutoTimer();
      return;
    }
    if (this.store.snapshot() === null) return;
    if (this.store.isConnected() || this.store.phase() !== 'disconnected') {
      this.startupAutoConnect.suppress();
      this.cancelStartupAutoTimer();
      return;
    }
    const choice = startupAutoConnectChoice(
      this.rows(),
      this.incompatible().length,
    );
    if (choice === 'wait') return;
    if (choice === 'none') {
      this.startupAutoConnect.suppress();
      this.cancelStartupAutoTimer();
      return;
    }
    if (this.startupAutoTimer !== null) return;
    // Give discovery a brief moment to surface additional PCs before entering.
    this.startupAutoTimer = setTimeout(() => {
      this.startupAutoTimer = null;
      if (!this.startupAutoConnect.pending) return;
      if (
        this.store.isConnected() ||
        this.busy() ||
        this.store.phase() !== 'disconnected'
      ) {
        this.startupAutoConnect.suppress();
        return;
      }
      const current = this.rows();
      if (
        startupAutoConnectChoice(current, this.incompatible().length) === 'auto'
      ) {
        void this.connect(current[0]!);
      } else {
        this.startupAutoConnect.suppress();
      }
    }, 1200);
  }

  protected platformLabel(server: ServerDto): string {
    return PLATFORM_LABEL[server.platform] ?? 'PC';
  }

  protected async connect(row: ServerRow): Promise<void> {
    if (this.busy() || !row.connectable) return;
    this.startupAutoConnect.suppress();
    this.cancelStartupAutoTimer();
    this.busy.set(true);
    try {
      await this.api.selectServer(row.server.id);
      await this.store.refresh(true);
    } catch (error) {
      this.toasts.show('error', errorMessage(error));
    } finally {
      this.busy.set(false);
    }
  }

  protected async refresh(): Promise<void> {
    if (this.busy()) return;
    this.startupAutoConnect.suppress();
    this.cancelStartupAutoTimer();
    this.busy.set(true);
    try {
      await this.store.refresh(true);
    } finally {
      this.busy.set(false);
    }
  }

  protected async forget(serverId: string): Promise<void> {
    this.startupAutoConnect.suppress();
    this.cancelStartupAutoTimer();
    this.confirmForget.set(null);
    try {
      await this.api.forgetServer(serverId);
      await this.store.refresh(true);
      this.toasts.show('info', 'Pairing removed. You can pair this PC again.');
    } catch (error) {
      this.toasts.show('error', errorMessage(error));
    }
  }

  protected startRename(server: ServerDto): void {
    this.startupAutoConnect.suppress();
    this.cancelStartupAutoTimer();
    this.renamingId.set(server.id);
    this.renameControl.setValue(server.name);
    this.renameError.set(null);
    this.confirmForget.set(null);
  }

  protected cancelRename(): void {
    this.renamingId.set(null);
    this.renameError.set(null);
  }

  protected async submitRename(event: Event, _serverId: string): Promise<void> {
    event.preventDefault();
    this.startupAutoConnect.suppress();
    this.cancelStartupAutoTimer();
    const name = this.renameControl.getRawValue().trim();
    if (!name || this.renameBusy()) return;
    this.renameBusy.set(true);
    this.renameError.set(null);
    try {
      await this.api.renameServer(name);
      await this.store.refresh(true);
      this.renamingId.set(null);
      this.toasts.show('success', `PC renamed to “${name}”.`);
    } catch (error) {
      this.renameError.set(errorMessage(error));
    } finally {
      this.renameBusy.set(false);
    }
  }

  protected back(): void {
    this.startupAutoConnect.suppress();
    this.cancelStartupAutoTimer();
    this.location.back();
  }
}
