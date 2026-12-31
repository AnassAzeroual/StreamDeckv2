// Settings page: connection info, current page access, device information and
// Android keep-screen toggle. The server name is read-only here; only the
// server app on the PC can rename it.

import { ChangeDetectionStrategy, Component, computed, inject } from '@angular/core';
import { Location } from '@angular/common';
import { Router, RouterLink } from '@angular/router';
import { ClientStore } from '../../core/state/client-store';
import { NativeBridge } from '../../core/platform/native-bridge';
import { KeyFeedback } from '../../core/platform/key-feedback';
import { APP_THEMES, AppThemeStore, type AppThemeId } from '../../core/platform/app-theme';
import {
  CLICK_SOUNDS,
  ClickSoundStore,
  type ClickSoundOption,
} from '../../core/platform/click-sounds';
import { Icon } from '../../core/ui/icon';
import { PageFrame } from '../../core/ui/page-frame';
import { StatusDot } from '../../core/ui/status-dot';
import { ToastService } from '../../core/ui/toast';

@Component({
  selector: 'app-settings-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [PageFrame, RouterLink, Icon, StatusDot],
  templateUrl: './settings-page.html',
  styleUrl: './settings-page.css',
})
export class SettingsPage {
  protected readonly store = inject(ClientStore);
  protected readonly native = inject(NativeBridge);
  private readonly clickSoundStore = inject(ClickSoundStore);
  private readonly appThemeStore = inject(AppThemeStore);
  private readonly keyFeedback = inject(KeyFeedback);
  private readonly toasts = inject(ToastService);
  private readonly router = inject(Router);
  private readonly location = inject(Location);

  protected readonly clickSounds = CLICK_SOUNDS;
  protected readonly themes = APP_THEMES;
  protected readonly selectedTheme = computed(() => this.appThemeStore.theme().id);
  protected readonly selectedSoundId = computed(() => this.clickSoundStore.selectedSound().id);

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

  protected readonly serverId = computed(() => this.server()?.id ?? this.selectedId() ?? null);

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
    // Refresh the native keep-screen value when Settings opens.
    this.native.refreshKeepScreenOn();
  }

  protected selectSound(sound: ClickSoundOption): void {
    this.clickSoundStore.select(sound.id);
    this.toasts.show('success', `Key click sound set to “${sound.label}”.`);
  }

  protected selectTheme(id: AppThemeId): void {
    this.appThemeStore.select(id);
  }

  protected previewSound(sound: ClickSoundOption): void {
    this.keyFeedback.preview(sound);
  }

  protected onThemeSelect(event: Event): void {
    const id = (event.target as HTMLSelectElement).value as AppThemeId;
    if (this.themes.some((theme) => theme.id === id)) this.selectTheme(id);
  }

  protected onSoundSelect(event: Event): void {
    const id = (event.target as HTMLSelectElement).value;
    const sound = this.clickSounds.find((entry) => entry.id === id);
    if (sound) this.selectSound(sound);
  }

  protected previewSelectedSound(): void {
    const sound =
      this.clickSounds.find((entry) => entry.id === this.selectedSoundId()) ?? this.clickSounds[0];
    if (sound) this.previewSound(sound);
  }

  protected back(): void {
    if (window.history.length > 1) {
      this.location.back();
    } else {
      void this.router.navigateByUrl('/deck');
    }
  }
}
