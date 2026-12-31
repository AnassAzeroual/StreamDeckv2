// Deck page: live grid, folder pages, key feedback/countdowns, header controls.
// All presentation is component-scoped; cards use the same visual language as
// the React client, including compact mobile header and landscape reflow.

import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  HostListener,
  computed,
  effect,
  inject,
  signal,
} from '@angular/core';
import { isTauri } from '@tauri-apps/api/core';
import { Location } from '@angular/common';
import { ActivatedRoute, Router, RouterLink } from '@angular/router';
import { toSignal } from '@angular/core/rxjs-interop';
import { map } from 'rxjs';
import { ClientApi } from '../../core/api/client-api';
import { errorMessage } from '../../core/api/api-error';
import type {
  DeckKeyDto_Serialize as DeckKey,
  SwiperAxisDto,
  SwiperConfigDto_Serialize as SwiperConfig,
  SwiperTargetDto,
} from '../../core/api/bindings';
import { backgroundArtCss, backgroundArtRepeat, backgroundArtSize } from '../profiles/key-style';
import { KeyFeedback } from '../../core/platform/key-feedback';
import {
  ClientUpdate,
  isUpdateActionable,
  type ClientUpdatePhase,
} from '../../core/platform/client-update';
import { ClientStore } from '../../core/state/client-store';
import { StartupAutoConnect } from '../../core/state/startup-auto-connect';
import { folderTargetForAction } from '../../core/state/folders';
import { Banner } from '../../core/ui/banner';
import { Icon } from '../../core/ui/icon';
import { Spinner } from '../../core/ui/spinner';
import { StatusDot } from '../../core/ui/status-dot';
import { ToastService } from '../../core/ui/toast';
import { buildDeckView, type DeckCellView } from './deck-view';
import { LongPressGate } from './long-press';

/** Narrow or touch-first viewports use the phone card list instead of the desktop grid. */
const COMPACT_LAYOUT_MEDIA = '(max-width: 760px), (pointer: coarse)';

@Component({
  selector: 'app-deck-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Banner, Icon, Spinner, RouterLink, StatusDot],
  templateUrl: './deck-page.html',
  styleUrl: './deck-page.css',
})
export class DeckPage {
  protected readonly backgroundArtCss = backgroundArtCss;
  protected readonly backgroundArtSize = backgroundArtSize;
  protected readonly backgroundArtRepeat = backgroundArtRepeat;
  protected readonly store = inject(ClientStore);
  private readonly api = inject(ClientApi);
  private readonly startupAutoConnect = inject(StartupAutoConnect);
  private readonly keyFeedback = inject(KeyFeedback);
  protected readonly update = inject(ClientUpdate);
  private readonly toasts = inject(ToastService);
  private readonly router = inject(Router);
  private readonly route = inject(ActivatedRoute);
  private readonly location = inject(Location);
  private readonly destroyRef = inject(DestroyRef);

  protected readonly connection = this.store.connection;
  protected readonly phase = this.store.phase;
  protected readonly connected = this.store.isConnected;
  protected readonly reconnecting = computed(() => this.phase() === 'reconnecting');
  protected readonly pingBusy = signal(false);
  /** Hide the header and give the deck the whole window. */
  protected readonly headerHidden = signal(false);
  /**
   * Phone-friendly card layout. Enabled for narrow windows and touch-first
   * devices; desktop mouse/trackpad windows keep the pixel-faithful grid.
   */
  protected readonly compactLayout = signal(false);
  /** Active main profile, whose Layout manager page can be opened. */
  protected readonly layoutProfileId = computed(() => {
    const view = this.view();
    return view && view.folderId === null && view.deck ? view.deck.profileId : null;
  });
  /** Local swiper values (0–100), shared by all swipers targeting the same system value. */
  protected readonly swiperValues = signal<Record<SwiperTargetDto, number>>({
    volume: 50,
    brightness: 50,
  });
  private swiperDrag: {
    pointerId: number;
    target: SwiperTargetDto;
  } | null = null;
  private swiperSendTimer: ReturnType<typeof setTimeout> | null = null;
  private swiperPending: { target: SwiperTargetDto; value: number } | null = null;
  private swiperErrorShown = false;
  private fullscreenRequested = false;
  protected readonly updatePhase = computed<ClientUpdatePhase | null>(
    () => this.update.status()?.phase ?? null,
  );
  protected readonly showUpdateButton = computed(() => isUpdateActionable(this.update.status()));
  protected readonly updateDownloading = computed(() => this.updatePhase() === 'downloading');
  protected readonly updateTitle = computed(() => {
    const status = this.update.status();
    if (!status) return 'Update StreamDeck';
    if (status.phase === 'downloading') {
      const progress =
        status.totalBytes > 0
          ? ` ${Math.min(100, Math.round((status.bytesDownloaded / status.totalBytes) * 100))}%`
          : '';
      return `Downloading StreamDeck ${status.latestVersion ?? 'update'}…${progress}`;
    }
    if (status.phase === 'permission') {
      return 'Allow StreamDeck to install the update, then return';
    }
    if (status.phase === 'ready' || status.phase === 'installing') {
      return `Install StreamDeck ${status.latestVersion ?? 'update'}`;
    }
    return `Download and install StreamDeck ${status.latestVersion ?? 'update'}`;
  });

  // Folder navigation is URL state (`/deck?folder=a&folder=b`), so browser and
  // Android hardware back move one folder level at a time and deep links work.
  private readonly queryFolderPath = toSignal(
    this.route.queryParamMap.pipe(map((params) => params.getAll('folder'))),
    { initialValue: [] as string[] },
  );
  private readonly folderPath = computed(() =>
    this.queryFolderPath().filter((id) => id.length > 0),
  );

  protected readonly view = computed(() => {
    const snapshot = this.store.snapshot();
    return snapshot ? buildDeckView(snapshot, this.folderPath()) : null;
  });

  protected readonly serverName = computed(() => {
    const snapshot = this.store.snapshot();
    const connection = snapshot?.connection;
    return (
      connection?.serverName ??
      snapshot?.servers.find((server) => server.id === connection?.serverId)?.name ??
      'StreamDeck'
    );
  });

  protected readonly clientVersion = computed(
    () => this.store.snapshot()?.client?.appVersion ?? '',
  );

  protected readonly rttMs = computed(() => this.connection()?.rttMs ?? null);
  private readonly longPress = new LongPressGate();
  private lastUpdatePhase: ClientUpdatePhase | null = null;

  constructor() {
    if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
      const media = window.matchMedia(COMPACT_LAYOUT_MEDIA);
      this.compactLayout.set(media.matches);
      const onMediaChange = (event: MediaQueryListEvent): void => {
        this.compactLayout.set(event.matches);
      };
      media.addEventListener('change', onMediaChange);
      this.destroyRef.onDestroy(() => media.removeEventListener('change', onMediaChange));
    }
    effect(() => {
      const status = this.update.status();
      if (!status || status.phase === this.lastUpdatePhase) return;
      this.lastUpdatePhase = status.phase;
      if (status.phase === 'available') {
        this.toasts.show(
          'info',
          `StreamDeck ${status.latestVersion ?? 'update'} is available. Tap the download icon to install it.`,
        );
      } else if (status.phase === 'error') {
        this.toasts.show('error', status.error ?? 'Update check failed');
      } else if (status.phase === 'permission') {
        this.toasts.show(
          'info',
          status.message ?? 'Allow StreamDeck to install the update, then return to the app.',
        );
      }
    });
    this.destroyRef.onDestroy(() => {
      if (this.fullscreenRequested) void this.setWindowFullscreen(false);
      if (this.swiperSendTimer !== null) clearTimeout(this.swiperSendTimer);
    });
  }

  /** Enter fullscreen/immersive mode: hide the header and expand the grid. */
  protected async enterImmersive(): Promise<void> {
    if (this.headerHidden()) return;
    this.headerHidden.set(true);
    await this.setWindowFullscreen(true);
  }

  /** Restore the header and leave native/browser fullscreen. */
  protected async exitImmersive(): Promise<void> {
    if (!this.headerHidden()) return;
    this.headerHidden.set(false);
    await this.setWindowFullscreen(false);
  }

  @HostListener('document:keydown.escape', ['$event'])
  protected onDeckEscape(event: Event): void {
    if (!this.headerHidden()) return;
    event.preventDefault();
    void this.exitImmersive();
  }

  protected openLayout(): void {
    const profileId = this.layoutProfileId();
    if (!profileId) {
      this.toasts.show('info', 'Open the main profile to manage its layout.');
      return;
    }
    if (!this.connected()) {
      this.toasts.show('error', 'Connect to the PC to edit the layout.');
      return;
    }
    void this.router.navigate(['/profiles', profileId, 'layout']);
  }

  private async setWindowFullscreen(enabled: boolean): Promise<void> {
    this.fullscreenRequested = enabled;
    try {
      if (isTauri()) {
        const { getCurrentWindow } = await import('@tauri-apps/api/window');
        await getCurrentWindow().setFullscreen(enabled);
      } else if (enabled) {
        await document.documentElement.requestFullscreen?.();
      } else if (document.fullscreenElement) {
        await document.exitFullscreen?.();
      }
    } catch {
      // The header still hides and frees the deck area on platforms where the
      // window API cannot enter fullscreen (some Android builds).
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

  protected countdownFontSize(iconSize: number): number {
    return Math.round(iconSize * 1.25);
  }

  protected readonly ringRadius = 23;
  protected readonly ringCircumference = 2 * Math.PI * 23;

  protected showCountdownNumber(key: DeckKey): boolean {
    if (key.countdownSeconds == null) return false;
    return (
      key.countdownStyle == null || key.countdownStyle === 'number' || key.countdownStyle === 'ring'
    );
  }

  protected showWaitRing(key: DeckKey): boolean {
    return key.countdownSeconds != null && key.countdownStyle === 'ring';
  }

  protected showWaitBar(key: DeckKey): boolean {
    return key.countdownSeconds != null && key.countdownStyle === 'bar';
  }

  protected ringSize(iconSize: number): number {
    return Math.max(34, Math.round(iconSize * 1.9));
  }

  protected countdownFraction(key: DeckKey): number {
    if (key.countdownSeconds == null) return 0;
    const totalMs = key.countdownTotalMs ?? key.countdownSeconds * 1000;
    const totalSeconds = Math.max(1, Math.ceil(totalMs / 1000));
    return Math.max(0, Math.min(1, key.countdownSeconds / totalSeconds));
  }

  protected countdownPercent(key: DeckKey): number {
    return Math.round(this.countdownFraction(key) * 100);
  }

  protected ringDashOffset(key: DeckKey): number {
    return this.ringCircumference * (1 - this.countdownFraction(key));
  }

  protected onTilePointerDown(event: PointerEvent, slot: number): void {
    this.longPress.start(event.pointerType, () => this.openKey(slot, 'edit'));
  }

  protected onTileClick(tile: DeckCellView): void {
    if (this.longPress.consumeClick()) return;
    // Controllers are named decorative tiles: a tap does nothing. Long-press
    // or right-click still opens the key editor if you want to turn one into
    // an executable action key.
    if (tile.controller) return;
    // Every normal tap/click on a deck key gets click feedback; long-press
    // (edit) and right-click never reach this point.
    this.keyFeedback.play();
    if (tile.placeholder) {
      this.openKey(tile.key.slot, 'chooser');
      return;
    }
    const actionId = tile.key.actionId;
    if (!tile.canRun || !actionId) return;
    this.execute(actionId);
  }

  protected gridColumn(tile: DeckCellView, custom: boolean): string | null {
    return custom ? `${tile.column + 1} / span ${tile.columnSpan}` : null;
  }

  protected gridRow(tile: DeckCellView, custom: boolean): string | null {
    return custom ? `${tile.row + 1} / span ${tile.rowSpan}` : null;
  }

  protected swiperValue(target: SwiperTargetDto): number {
    return this.swiperValues()[target] ?? 50;
  }

  protected effectiveSwiperAxis(axis: SwiperAxisDto): SwiperAxisDto {
    return this.compactLayout() ? 'horizontal' : axis;
  }

  protected onSwiperPointerDown(event: PointerEvent, config: SwiperConfig): void {
    if (event.pointerType === 'mouse' && event.button !== 0) return;
    event.preventDefault();
    const element = event.currentTarget as HTMLElement;
    try {
      element.setPointerCapture(event.pointerId);
    } catch {
      // Synthetic/unsupported pointer capture: events still arrive while inside.
    }
    this.swiperDrag = {
      pointerId: event.pointerId,
      target: config.target,
    };
    this.swiperErrorShown = false;
    this.applySwiperPointer(event, element, config);
  }

  protected onSwiperPointerMove(event: PointerEvent, config: SwiperConfig): void {
    if (!this.swiperDrag || this.swiperDrag.pointerId !== event.pointerId) return;
    event.preventDefault();
    this.applySwiperPointer(event, event.currentTarget as HTMLElement, config);
  }

  protected onSwiperPointerUp(event: PointerEvent, config: SwiperConfig): void {
    if (!this.swiperDrag || this.swiperDrag.pointerId !== event.pointerId) return;
    const element = event.currentTarget as HTMLElement;
    this.applySwiperPointer(event, element, config);
    try {
      element.releasePointerCapture(event.pointerId);
    } catch {
      // ignore
    }
    this.swiperDrag = null;
    this.flushSwiperSend();
  }

  protected onSwiperPointerCancel(event: PointerEvent): void {
    if (this.swiperDrag?.pointerId === event.pointerId) this.swiperDrag = null;
    this.flushSwiperSend();
  }

  protected onSwiperKeydown(event: KeyboardEvent, config: SwiperConfig): void {
    const current = this.swiperValue(config.target);
    let next: number | null = null;
    if (event.key === 'ArrowUp' || event.key === 'ArrowRight') next = current + 5;
    else if (event.key === 'ArrowDown' || event.key === 'ArrowLeft') next = current - 5;
    else if (event.key === 'Home') next = 0;
    else if (event.key === 'End') next = 100;
    if (next === null) return;
    event.preventDefault();
    this.swiperErrorShown = false;
    this.updateSwiperValue(config.target, Math.max(0, Math.min(100, next)), true);
  }

  private applySwiperPointer(
    event: PointerEvent,
    element: HTMLElement,
    config: SwiperConfig,
  ): void {
    const rect = element.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const fraction =
      this.effectiveSwiperAxis(config.axis) === 'horizontal'
        ? (event.clientX - rect.left) / rect.width
        : 1 - (event.clientY - rect.top) / rect.height;
    const value = Math.max(0, Math.min(100, Math.round(fraction * 100)));
    this.updateSwiperValue(config.target, value, false);
  }

  private updateSwiperValue(target: SwiperTargetDto, value: number, immediate: boolean): void {
    const next = Math.max(0, Math.min(100, Math.round(value)));
    this.swiperValues.update((values) => ({ ...values, [target]: next }));
    this.swiperPending = { target, value: next };
    if (immediate) {
      this.flushSwiperSend();
      return;
    }
    if (this.swiperSendTimer === null) {
      this.swiperSendTimer = setTimeout(() => {
        this.swiperSendTimer = null;
        this.flushSwiperSend();
      }, 80);
    }
  }

  private flushSwiperSend(): void {
    if (this.swiperSendTimer !== null) {
      clearTimeout(this.swiperSendTimer);
      this.swiperSendTimer = null;
    }
    const pending = this.swiperPending;
    this.swiperPending = null;
    if (!pending) return;
    void this.api.setSwiperValue(pending.target, pending.value).catch((error: unknown) => {
      if (this.swiperErrorShown) return;
      this.swiperErrorShown = true;
      this.toasts.show('error', errorMessage(error));
    });
  }

  protected onEmptyKeyClick(slot: number): void {
    this.keyFeedback.play();
    this.openKey(slot, 'chooser');
  }

  protected onTileContextMenu(event: MouseEvent, slot: number): void {
    event.preventDefault();
    event.stopPropagation();
    this.longPress.reset();
    this.openKey(slot, 'edit');
  }

  protected cancelPress(): void {
    this.longPress.cancel();
  }

  protected openKey(slot: number, mode: 'edit' | 'chooser'): void {
    const snapshot = this.store.snapshot();
    const target = this.view()?.folderId ?? snapshot?.activeProfileId ?? null;
    if (!target) {
      this.toasts.show('error', 'Choose or create a profile before editing keys.');
      return;
    }
    // `folder` lets the key editor return to the same folder view after a
    // dirty-guard discard (explicit navigation fallback).
    void this.router.navigate(['/profiles', target, 'edit'], {
      queryParams: { slot, mode, depth: this.folderPath().length, folder: this.folderPath() },
    });
  }

  private execute(actionId: string): void {
    const target = folderTargetForAction(this.store.customActions(), actionId);
    if (target) {
      if (this.store.profiles().some((profile) => profile.id === target)) {
        this.openFolder(target);
      } else {
        this.toasts.show('error', 'That folder page no longer exists on the PC.');
        void this.store.refresh(true);
      }
      return;
    }
    void this.runAction(actionId);
  }

  /** Push a folder level into the URL query so hardware/browser back pops it. */
  private openFolder(profileId: string): void {
    void this.router.navigate([], {
      relativeTo: this.route,
      queryParams: { folder: [...this.folderPath(), profileId] },
      queryParamsHandling: 'merge',
    });
  }

  protected backFolder(): void {
    this.keyFeedback.play();
    if (this.folderPath().length > 0) {
      this.location.back();
    }
  }

  protected homeFolder(): void {
    this.keyFeedback.play();
    void this.router.navigate([], {
      relativeTo: this.route,
      queryParams: { folder: null },
      queryParamsHandling: 'merge',
    });
  }

  private async runAction(actionId: string): Promise<void> {
    try {
      await this.api.executeAction(actionId);
    } catch (error) {
      this.toasts.show('error', errorMessage(error));
      void this.store.refresh(true);
    }
  }

  protected async ping(): Promise<void> {
    if (this.pingBusy()) return;
    this.pingBusy.set(true);
    try {
      const result = await this.api.pingServer();
      await this.store.refresh(true);
      this.toasts.show('info', `Round trip: ${result.rttMs} ms`);
    } catch (error) {
      this.toasts.show('error', errorMessage(error));
    } finally {
      this.pingBusy.set(false);
    }
  }

  protected openSettings(): void {
    void this.router.navigateByUrl('/settings');
  }

  protected async disconnect(): Promise<void> {
    try {
      this.startupAutoConnect.suppress();
      await this.api.disconnect();
      await this.store.refresh(true);
    } catch (error) {
      this.toasts.show('error', errorMessage(error));
    }
  }
}
