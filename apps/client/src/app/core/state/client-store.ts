// Root client state: one AppSnapshot signal, coalesced/stale-safe event
// refresh, feedback toasts, and derived connection selectors.
//
// Event bursts (one core event emits several typed Tauri events) are debounced
// into a single getAppSnapshot call. Explicit action refreshes bypass the
// debounce, and every request has a sequence number so a slow older response
// can never overwrite newer state.

import {
  DestroyRef,
  Injectable,
  computed,
  inject,
  signal,
} from '@angular/core';
import type {
  AppSnapshotDto_Serialize as AppSnapshot,
  ScriptLanguageDto,
  ServerPlatformDto,
} from '../api/bindings';
import { ClientApi, type FeedbackPayload } from '../api/client-api';
import { errorMessage } from '../api/api-error';
import { ClientEvents, type Unlisten } from '../api/event-bridge';
import { ToastService } from '../ui/toast';
import { applicationIconKey } from './application-icons';

/** Coalesce rapid event bursts into one snapshot fetch. */
export const EVENT_REFRESH_DELAY_MS = 80;

@Injectable({ providedIn: 'root' })
export class ClientStore {
  private readonly api = inject(ClientApi);
  private readonly clientEvents = inject(ClientEvents);
  private readonly toasts = inject(ToastService);

  readonly snapshot = signal<AppSnapshot | null>(null);
  readonly bootError = signal<string | null>(null);
  readonly syncError = signal<string | null>(null);
  readonly liveUpdatesError = signal<string | null>(null);

  readonly connection = computed(() => this.snapshot()?.connection ?? null);
  readonly phase = computed(
    () => this.snapshot()?.connection.phase ?? 'disconnected',
  );
  readonly isConnected = computed(() => this.phase() === 'connected');
  readonly serverName = computed(
    () => this.connection()?.serverName ?? null,
  );
  readonly selectedServerId = computed(
    () => this.connection()?.serverId ?? null,
  );
  readonly pairing = computed(() => this.snapshot()?.pairing ?? null);
  readonly servers = computed(() => this.snapshot()?.servers ?? []);
  /** OS of the connected server, used for platform-appropriate defaults/labels. */
  readonly serverPlatform = computed<ServerPlatformDto | null>(() => {
    const id = this.connection()?.serverId;
    if (!id) return null;
    return this.servers().find((server) => server.id === id)?.platform ?? null;
  });
  /**
   * Script interpreters reported by the connected server.
   * `null` means an older server did not report the capability; the editor
   * keeps its legacy fixed list in that case.
   */
  readonly serverScriptLanguages = computed<readonly ScriptLanguageDto[] | null>(
    () => this.connection()?.availableScriptLanguages ?? null,
  );
  readonly deck = computed(() => this.snapshot()?.deck ?? null);
  readonly profiles = computed(() => this.snapshot()?.profiles ?? []);
  readonly customActions = computed(() => this.snapshot()?.customActions ?? []);
  /** Older cached pages preserved for an explicit one-time import offer. */
  readonly importOffer = computed(
    () => this.snapshot()?.pendingProfileImport ?? null,
  );
  readonly applications = computed(() => this.snapshot()?.applications ?? []);
  readonly systemActions = computed(
    () => this.snapshot()?.systemActions ?? [],
  );
  readonly userAccounts = computed(
    () => this.snapshot()?.userAccounts ?? [],
  );
  /**
   * Application identity -> PNG data URL, loaded once per application set via
   * the separate `get_application_icons` command (kept out of snapshot refreshes).
   */
  readonly applicationIcons = signal<ReadonlyMap<string, string>>(new Map());
  readonly activeProfileId = computed(
    () => this.snapshot()?.activeProfileId ?? null,
  );

  private started = false;
  private unlisten: Unlisten | null = null;
  private timer: ReturnType<typeof setTimeout> | null = null;
  private requestSeq = 0;
  private iconRequestSeq = 0;
  private iconSignature = '';

  constructor() {
    inject(DestroyRef).onDestroy(() => this.stop());
  }

  /** Subscribe to shell events and fetch the initial snapshot. */
  async start(): Promise<void> {
    if (this.started) return;
    this.started = true;
    try {
      this.unlisten = await this.clientEvents.subscribe(
        () => this.scheduleRefresh(),
        (feedback) => this.onFeedback(feedback),
      );
      this.liveUpdatesError.set(null);
    } catch (error) {
      console.warn('event subscription failed', error);
      this.liveUpdatesError.set(
        'Live updates are unavailable; actions still refresh manually.',
      );
    }
    await this.refresh(false);
  }

  /** Stop event delivery and ignore any in-flight response. */
  stop(): void {
    this.started = false;
    if (this.timer !== null) {
      clearTimeout(this.timer);
      this.timer = null;
    }
    this.unlisten?.();
    this.unlisten = null;
    this.requestSeq += 1;
  }

  /** Refresh now; `silent` keeps the boot screen from replacing the UI. */
  async refresh(silent = false): Promise<void> {
    if (this.timer !== null) {
      clearTimeout(this.timer);
      this.timer = null;
    }
    const request = ++this.requestSeq;
    try {
      const next = await this.api.getAppSnapshot();
      if (request !== this.requestSeq) return;
      this.snapshot.set(next);
      this.bootError.set(null);
      this.syncError.set(null);
      void this.loadApplicationIcons(next);
    } catch (error) {
      if (request !== this.requestSeq) return;
      const message = errorMessage(error);
      if (silent) {
        this.syncError.set(message);
      } else {
        this.bootError.set(message);
      }
    }
  }

  /**
   * Fetch application icons when the connected PC's app list changes. Icons are
   * optional: failures leave monograms in place and later refreshes retry; a
   * disconnect clears the cache so a reconnect picks up the new server's icons.
   */
  private async loadApplicationIcons(snapshot: AppSnapshot): Promise<void> {
    const apps = snapshot.applications ?? [];
    if (snapshot.connection.phase !== 'connected' || apps.length === 0) {
      this.iconRequestSeq += 1;
      this.iconSignature = '';
      if (this.applicationIcons().size > 0) {
        this.applicationIcons.set(new Map());
      }
      return;
    }
    const signature = `${snapshot.connection.serverId ?? ''}|${apps
      .map((application) => applicationIconKey(application))
      .join('\n')}`;
    if (signature === this.iconSignature) return;
    const request = ++this.iconRequestSeq;
    try {
      const icons = await this.api.getApplicationIcons();
      if (request !== this.iconRequestSeq) return;
      const current = this.snapshot();
      if (current?.connection.phase !== 'connected') return;
      const currentSignature = `${current.connection.serverId ?? ''}|${(current.applications ?? [])
        .map((application) => applicationIconKey(application))
        .join('\n')}`;
      if (currentSignature !== signature) return;
      const map = new Map<string, string>();
      for (const item of icons) {
        map.set(applicationIconKey(item), item.icon);
      }
      this.applicationIcons.set(map);
      this.iconSignature = signature;
    } catch {
      // Icons are an enhancement; keep monograms and retry on a later refresh.
    }
  }

  /** Debounced event-driven refresh (coalesces bursts). */
  scheduleRefresh(): void {
    if (this.timer !== null) return;
    this.timer = setTimeout(() => {
      this.timer = null;
      void this.refresh(true);
    }, EVENT_REFRESH_DELAY_MS);
  }

  private onFeedback(feedback: FeedbackPayload): void {
    if (feedback.outcome.status === 'failed') {
      this.toasts.show('error', feedback.outcome.message);
    } else if (feedback.outcome.status === 'succeeded') {
      this.toasts.show('success', 'Action completed.');
    } else {
      this.toasts.show('info', 'Action cancelled.');
    }
    // The snapshot event emitted alongside feedback schedules the refresh.
  }

  /** Replace the fresh server's empty Home with older cached pages/actions. */
  async applyProfileImportOffer(): Promise<void> {
    try {
      const report = await this.api.applyProfileImportOffer();
      this.toasts.show(
        'success',
        `Imported ${report.total} page${report.total === 1 ? '' : 's'} from this device.`,
      );
      await this.refresh(true);
    } catch (error) {
      this.toasts.show('error', errorMessage(error));
    }
  }

  /** Keep the clean default Home and discard the older cached pages. */
  async dismissProfileImportOffer(): Promise<void> {
    try {
      await this.api.dismissProfileImportOffer();
      await this.refresh(true);
    } catch (error) {
      this.toasts.show('error', errorMessage(error));
    }
  }
}
