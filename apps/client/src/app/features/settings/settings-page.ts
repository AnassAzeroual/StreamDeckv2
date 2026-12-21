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
import { StatusDot } from '../../core/ui/status-dot';
import { ToastService } from '../../core/ui/toast';

@Component({
  selector: 'app-settings-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [PageFrame, ReactiveFormsModule, RouterLink, Icon, Spinner, StatusDot],
  templateUrl: './settings-page.html',
  styleUrl: './settings-page.css',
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
