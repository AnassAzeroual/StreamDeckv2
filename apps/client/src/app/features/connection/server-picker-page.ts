// Server picker page (route `/connect`): mDNS-discovered PCs, pairing hints,
// remove pairing and Switch PC. Root when disconnected; opened from Settings →
// Switch PC while connected (then a back control is shown). Server names are
// read-only here and are changed only from the server app on the PC.

import { ChangeDetectionStrategy, Component, computed, effect, inject, signal } from '@angular/core';
import { Location } from '@angular/common';
import type {
  DiscoveryStatusDto_Serialize as DiscoveryStatus,
  IncompatibleServerDto_Serialize as IncompatibleServer,
  ServerDto_Serialize as ServerDto,
} from '../../core/api/bindings';
import { ClientApi } from '../../core/api/client-api';
import { errorMessage } from '../../core/api/api-error';
import { ClientUpdate, isUpdateActionable } from '../../core/platform/client-update';
import { ClientStore } from '../../core/state/client-store';
import { StartupAutoConnect } from '../../core/state/startup-auto-connect';
import { Banner } from '../../core/ui/banner';
import { Icon } from '../../core/ui/icon';
import { Spinner } from '../../core/ui/spinner';
import { ToastService } from '../../core/ui/toast';
import {
  PLATFORM_LABEL,
  STARTUP_AUTO_CONNECT_SETTLE_MS,
  canConnect,
  ctaText,
  pairingText,
  serverAddress,
  serverAriaLabel,
  sortServers,
  startupAutoConnectChoice,
  startupAutoConnectStep,
  trustWarning,
  type StartupAutoConnectStep,
} from './server-picker-helpers';

interface ServerRow {
  readonly server: ServerDto;
  readonly warning: string | null;
  readonly connectable: boolean;
  readonly cta: string | null;
  readonly address: string;
  readonly pairing: string;
  readonly aria: string;
  readonly isLast: boolean;
}

/** Highest wire protocol spoken by this client build (matches Rust PROTOCOL_VERSION). */
const CLIENT_PROTOCOL_VERSION = 7;

@Component({
  selector: 'app-connect-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Banner, Icon, Spinner],
  templateUrl: './server-picker-page.html',
  styleUrl: './server-picker-page.css',
})
export class ConnectPage {
  protected readonly store = inject(ClientStore);
  private readonly api = inject(ClientApi);
  private readonly toasts = inject(ToastService);
  private readonly location = inject(Location);
  private readonly startupAutoConnect = inject(StartupAutoConnect);
  protected readonly update = inject(ClientUpdate);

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
  protected readonly clientVersion = computed(
    () => this.store.snapshot()?.client?.appVersion ?? '',
  );
  protected readonly updateStatus = this.update.status;
  protected readonly updateActionable = computed(() => isUpdateActionable(this.update.status()));
  protected readonly updateDownloading = computed(
    () => this.update.status()?.phase === 'downloading',
  );
  protected readonly updateChecking = computed(
    () => this.update.status()?.phase === 'checking',
  );
  protected readonly releasesUrl =
    'https://github.com/AnassAzeroual/StreamDeckv2/releases/latest';
  /** Protocol mismatches where the server is newer than this client build. */
  protected readonly updateRequired = computed(() =>
    this.incompatible().filter(
      (entry) =>
        entry.protocolVersion != null && entry.protocolVersion > CLIENT_PROTOCOL_VERSION,
    ),
  );
  protected readonly otherIncompatible = computed(() =>
    this.incompatible().filter(
      (entry) =>
        entry.protocolVersion == null || entry.protocolVersion <= CLIENT_PROTOCOL_VERSION,
    ),
  );
  /** A general update banner is only needed when no specific server needs attention. */
  protected readonly showUpdateBanner = computed(
    () => this.updateActionable() && this.updateRequired().length === 0,
  );

  protected readonly busy = signal(false);
  protected readonly confirmForget = signal<string | null>(null);

  protected readonly rows = computed<readonly ServerRow[]>(() => {
    const lastId = this.store.snapshot()?.lastServerId ?? null;
    return sortServers(this.store.servers()).map((server) => ({
      server,
      warning: trustWarning(server),
      connectable: canConnect(server),
      cta: ctaText(server),
      address: serverAddress(server),
      pairing: pairingText(server),
      aria: serverAriaLabel(server),
      isLast: server.id === lastId,
    }));
  });

  /** Reactive auto-connect step derived from one-shot state and picker state. */
  protected readonly startupAutoStep = computed<StartupAutoConnectStep>(() =>
    startupAutoConnectStep({
      pending: this.startupAutoConnect.pending,
      connected: this.store.isConnected(),
      phase: this.store.phase(),
      rows: this.rows(),
      incompatibleCount: this.incompatible().length,
    }),
  );

  constructor() {
    // Auto-enter only for the initial disconnected picker with exactly one
    // connectable PC. The reactive step re-evaluates on state changes; effect
    // cleanup cancels a pending settle timer naturally.
    effect((onCleanup) => {
      const step = this.startupAutoStep();
      if (step === 'suppress') {
        this.startupAutoConnect.suppress();
        return;
      }
      if (step !== 'schedule') return;
      // Give discovery a brief moment to surface additional PCs before entering.
      const timer = setTimeout(() => this.fireStartupAutoConnect(), STARTUP_AUTO_CONNECT_SETTLE_MS);
      onCleanup(() => clearTimeout(timer));
    });
  }

  private fireStartupAutoConnect(): void {
    if (!this.startupAutoConnect.pending) return;
    if (this.store.isConnected() || this.busy() || this.store.phase() !== 'disconnected') {
      this.startupAutoConnect.suppress();
      return;
    }
    const current = this.rows();
    if (startupAutoConnectChoice(current, this.incompatible().length) !== 'auto') {
      this.startupAutoConnect.suppress();
      return;
    }
    if (!this.startupAutoConnect.claim()) return;
    void this.connect(current[0]!);
  }

  /** Suppress one-shot auto-enter; effect cleanup cancels its pending timer. */
  private cancelStartupAuto(): void {
    this.startupAutoConnect.suppress();
  }

  protected platformLabel(server: ServerDto): string {
    return PLATFORM_LABEL[server.platform] ?? 'PC';
  }

  protected incompatibleName(entry: IncompatibleServer): string {
    const label = entry.instanceLabel.trim();
    const separator = label.lastIndexOf(' [');
    return separator > 0 ? label.slice(0, separator) : label || 'StreamDeck server';
  }

  protected updateCtaLabel(compatibleServer = false): string {
    const status = this.update.status();
    switch (status?.phase) {
      case 'downloading': {
        const progress =
          status.totalBytes > 0
            ? ` ${Math.min(100, Math.round((status.bytesDownloaded / status.totalBytes) * 100))}%`
            : '';
        return `Downloading update…${progress}`;
      }
      case 'ready':
      case 'permission':
      case 'installing':
        return 'Continue update';
      default:
        return compatibleServer ? 'Download compatible version' : 'Install update';
    }
  }

  protected tapUpdate(): void {
    const status = this.update.status();
    if (!status) return;
    if (status.phase === 'available') {
      this.update.install();
      const after = this.update.status();
      if (after?.phase === 'error') {
        this.toasts.show('error', after.error ?? 'Could not start update download');
      } else {
        this.toasts.show('info', `Downloading StreamDeck ${status.latestVersion ?? 'update'}…`);
      }
    } else if (
      status.phase === 'ready' ||
      status.phase === 'permission' ||
      status.phase === 'installing'
    ) {
      this.update.install();
    }
  }

  protected retryUpdate(): void {
    this.update.retry(this.store.snapshot()?.client?.platform);
  }

  protected async connect(row: ServerRow): Promise<void> {
    if (this.busy() || !row.connectable) return;
    this.cancelStartupAuto();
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
    this.cancelStartupAuto();
    this.busy.set(true);
    try {
      await this.store.refresh(true);
    } finally {
      this.busy.set(false);
    }
  }

  protected async forget(serverId: string): Promise<void> {
    this.cancelStartupAuto();
    this.confirmForget.set(null);
    try {
      await this.api.forgetServer(serverId);
      await this.store.refresh(true);
      this.toasts.show('info', 'Pairing removed. You can pair this PC again.');
    } catch (error) {
      this.toasts.show('error', errorMessage(error));
    }
  }

  protected back(): void {
    this.cancelStartupAuto();
    this.location.back();
  }
}
