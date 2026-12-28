// Root shell: boot/error screens, routed pages, global banners, toasts, and
// connection-state -> route synchronization. Feature pages are lazy routes.

import {
  ChangeDetectionStrategy,
  Component,
  HostListener,
  computed,
  effect,
  inject,
} from '@angular/core';
import { Location } from '@angular/common';
import { Router, RouterOutlet } from '@angular/router';
import { Banner } from './core/ui/banner';
import { Icon } from './core/ui/icon';
import { StatusScreen } from './core/ui/status-screen';
import { ToastMessageView } from './core/ui/toast-message';
import { UiErrorService } from './core/ui/ui-error';
import { ClientStore } from './core/state/client-store';
import { isRootRoute, syncTargetFor } from './core/state/navigation';
import { StartupAutoConnect } from './core/state/startup-auto-connect';
import { ClientUpdate } from './core/platform/client-update';
import { AppThemeStore } from './core/platform/app-theme';
import { FogOverlay } from './core/ui/fog-overlay';
import { MoonOverlay } from './core/ui/moon-overlay';
import { RainOverlay } from './core/ui/rain-overlay';
import { SunnyOverlay } from './core/ui/sunny-overlay';

@Component({
  selector: 'app-root',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [
    RouterOutlet,
    ToastMessageView,
    StatusScreen,
    Banner,
    Icon,
    RainOverlay,
    FogOverlay,
    SunnyOverlay,
    MoonOverlay,
  ],
  templateUrl: './app.html',
  styleUrl: './app.css',
})
export class App {
  protected readonly store = inject(ClientStore);
  protected readonly errors = inject(UiErrorService);
  private readonly router = inject(Router);
  private readonly location = inject(Location);
  private readonly startupAutoConnect = inject(StartupAutoConnect);
  private readonly update = inject(ClientUpdate);
  private readonly themeStore = inject(AppThemeStore);

  protected readonly rainyDay = computed(() => this.themeStore.theme().id === 'rainy-day');
  protected readonly foggyDay = computed(() => this.themeStore.theme().id === 'foggy-day');
  protected readonly sunnyDay = computed(() => this.themeStore.theme().id === 'sunny-day');
  protected readonly moonNight = computed(() => this.themeStore.theme().id === 'moon-night');

  constructor() {
    // Update availability must not depend on a successful deck connection:
    // protocol mismatches and offline servers still need an install path.
    effect(() => this.update.start(this.store.snapshot()?.client?.platform));
    effect(() => {
      const snapshot = this.store.snapshot();
      const serverVersion = snapshot?.connection.serverVersion;
      if (serverVersion) {
        this.update.observeServerVersion(
          serverVersion,
          snapshot?.client.appVersion ?? null,
          snapshot?.client.platform ?? null,
        );
      }
    });
    // State changes (disconnect, pairing, reconnect) invalidate the current
    // route. The effect runs in the zoneless app and only navigates when the
    // path is incompatible with the snapshot.
    effect(() => this.syncRoute());
  }

  protected retryBoot(): void {
    void this.store.refresh(false);
  }

  protected retrySync(): void {
    void this.store.refresh(true);
  }

  protected importOlderPages(): void {
    void this.store.applyProfileImportOffer();
  }

  protected keepCleanHome(): void {
    void this.store.dismissProfileImportOffer();
  }

  protected reload(): void {
    window.location.reload();
  }

  @HostListener('document:keydown.escape', ['$event'])
  protected onEscape(event: Event): void {
    if (
      !(event instanceof KeyboardEvent) ||
      event.defaultPrevented ||
      this.errors.message() !== null ||
      this.store.snapshot() === null ||
      isRootRoute(this.router.url)
    ) {
      return;
    }
    event.preventDefault();
    this.location.back();
  }

  private syncRoute(): void {
    if (this.errors.message() !== null) return;
    const snapshot = this.store.snapshot();
    if (snapshot === null) return;
    // If the app starts (or becomes) connected without passing through the
    // picker, the one-shot startup auto-enter must not fire on a later
    // deliberate disconnect/back-to-PCs.
    if (snapshot.connection.phase !== 'disconnected') {
      this.startupAutoConnect.suppress();
    }
    const path = this.router.url.split('?')[0] ?? '';
    const target = syncTargetFor(snapshot, path);
    if (target !== null && target !== path) {
      // State-driven transitions (connect, pairing, disconnect, reconnect) must
      // replace the current history entry: they are not user navigation, and
      // Android hardware back should not step through transient states.
      void this.router.navigateByUrl(target, { replaceUrl: true });
    }
  }
}
