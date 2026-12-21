// Server picker page (route `/connect`): mDNS-discovered PCs, pairing hints,
// live PC rename, remove pairing and Switch PC. Root when disconnected; opened
// from Settings → Switch PC while connected (then a back control is shown).

import {
  ChangeDetectionStrategy,
  Component,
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
  readonly canRename: boolean;
  readonly isLast: boolean;
}

@Component({
  selector: 'app-connect-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [ReactiveFormsModule, Banner, Icon, Spinner],
  templateUrl: './server-picker-page.html',
  styleUrl: './server-picker-page.css',
})
export class ConnectPage {
  protected readonly store = inject(ClientStore);
  private readonly api = inject(ClientApi);
  private readonly toasts = inject(ToastService);
  private readonly location = inject(Location);
  private readonly startupAutoConnect = inject(StartupAutoConnect);
  private readonly renameInput = viewChild<ElementRef<HTMLInputElement>>('renameInput');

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

  protected startRename(server: ServerDto): void {
    this.cancelStartupAuto();
    this.renamingId.set(server.id);
    this.renameControl.setValue(server.name);
    this.renameError.set(null);
    this.confirmForget.set(null);
  }

  protected cancelRename(): void {
    this.renamingId.set(null);
    this.renameError.set(null);
  }

  protected async submitRename(event: Event): Promise<void> {
    event.preventDefault();
    this.cancelStartupAuto();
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
    this.cancelStartupAuto();
    this.location.back();
  }
}
