// Client updater. Android uses the native GitHub-release bridge exposed by
// MainActivity; the Windows Tauri shell uses Rust commands (PowerShell HTTPS +
// SHA-256, then a detached replace/relaunch helper).
//
// The connected server is also an update source: its Hello / server-info
// includes its own app version. If that version is newer than this client and
// the local GitHub check failed or was rate-limited, the server's version is
// shown as an available update. Installing it uses the deterministic release
// asset URL for that version, so a rate-limited GitHub API cannot block it.
// Browser previews have neither path and do nothing.

import { computed, DestroyRef, Injectable, inject, signal } from '@angular/core';
import { isTauri } from '@tauri-apps/api/core';
import { errorMessage } from '../api/api-error';
import { ClientApi } from '../api/client-api';
import { NativeBridge } from './native-bridge';

export type ClientUpdatePhase =
  | 'idle'
  | 'checking'
  | 'available'
  | 'up_to_date'
  | 'downloading'
  | 'ready'
  | 'permission'
  | 'installing'
  | 'error';

export interface ClientUpdateStatus {
  readonly phase: ClientUpdatePhase;
  readonly currentVersion: string;
  readonly latestVersion: string | null;
  readonly releaseName: string | null;
  readonly releaseUrl: string | null;
  readonly assetName: string | null;
  readonly bytesDownloaded: number;
  readonly totalBytes: number;
  readonly error: string | null;
  readonly message: string | null;
}

const PHASES: readonly ClientUpdatePhase[] = [
  'idle',
  'checking',
  'available',
  'up_to_date',
  'downloading',
  'ready',
  'permission',
  'installing',
  'error',
];

const ACTIVE_PHASES: readonly ClientUpdatePhase[] = ['checking', 'downloading'];
const INSTALLING_PHASES: readonly ClientUpdatePhase[] = [
  'downloading',
  'ready',
  'permission',
  'installing',
];

function emptyStatus(): ClientUpdateStatus {
  return {
    phase: 'idle',
    currentVersion: '',
    latestVersion: null,
    releaseName: null,
    releaseUrl: null,
    assetName: null,
    bytesDownloaded: 0,
    totalBytes: 0,
    error: null,
    message: null,
  };
}

/** Parse the native bridge's JSON snapshot, ignoring malformed payloads. */
export function parseClientUpdateStatus(raw: string | null | undefined): ClientUpdateStatus | null {
  if (!raw) return null;
  try {
    const value = JSON.parse(raw) as Record<string, unknown>;
    const phase = value['phase'];
    if (typeof phase !== 'string' || !PHASES.includes(phase as ClientUpdatePhase)) {
      return null;
    }
    const text = (key: string): string | null => {
      const field = value[key];
      return typeof field === 'string' && field.length > 0 ? field : null;
    };
    const count = (key: string): number => {
      const field = value[key];
      return typeof field === 'number' && Number.isFinite(field) ? field : 0;
    };
    return {
      phase: phase as ClientUpdatePhase,
      currentVersion: text('currentVersion') ?? '',
      latestVersion: text('latestVersion'),
      releaseName: text('releaseName'),
      releaseUrl: text('releaseUrl'),
      assetName: text('assetName'),
      bytesDownloaded: count('bytesDownloaded'),
      totalBytes: count('totalBytes'),
      error: text('error'),
      message: text('message'),
    };
  } catch {
    return null;
  }
}

/** Whether the deck header should show the download/update button. */
export function isUpdateActionable(status: ClientUpdateStatus | null): boolean {
  return (
    status !== null &&
    ['available', 'downloading', 'ready', 'permission', 'installing'].includes(status.phase)
  );
}

/** Desktop update checks use the Rust updater on Windows and macOS. */
export function isDesktopUpdatePlatform(platform: string | null | undefined): boolean {
  return ['windows', 'macos'].includes(platform?.trim().toLowerCase() ?? '');
}

/** Compare dotted numeric versions; a leading v and prerelease/build suffix are ignored. */
export function isNewerVersion(candidate: string, current: string): boolean {
  const parse = (value: string): number[] | null => {
    const core = value.trim().replace(/^v/i, '').split(/[+-]/)[0] ?? '';
    if (core.length === 0) return null;
    const parts = core.split('.');
    const numbers: number[] = [];
    for (const part of parts) {
      if (!/^\d+$/.test(part)) return null;
      const number = Number(part);
      if (!Number.isSafeInteger(number)) return null;
      numbers.push(number);
    }
    return numbers;
  };
  const newer = parse(candidate);
  const installed = parse(current);
  if (newer === null || installed === null) return false;
  for (let index = 0; index < Math.max(newer.length, installed.length); index += 1) {
    const a = newer[index] ?? 0;
    const b = installed[index] ?? 0;
    if (a !== b) return a > b;
  }
  return false;
}

@Injectable({ providedIn: 'root' })
export class ClientUpdate {
  private readonly native = inject(NativeBridge);
  private readonly api = inject(ClientApi);

  private readonly rawStatus = signal<ClientUpdateStatus | null>(null);
  private readonly serverHint = signal<{
    serverVersion: string;
    clientVersion: string;
  } | null>(null);
  private readonly hintSuppressed = signal(false);

  /** Effective status: the local/native check, overlaid by a newer server version. */
  readonly status = computed<ClientUpdateStatus | null>(() => this.effectiveStatus());

  private started = false;
  private pollTimer: ReturnType<typeof setTimeout> | null = null;

  constructor() {
    inject(DestroyRef).onDestroy(() => this.stopPolling());
  }

  /**
   * Supply the connected server's app version. It is a rate-limit-independent
   * hint: a newer server means this client should update to at least that
   * version. Unchanged hints do not reset a failed/suppressed install attempt.
   */
  observeServerVersion(
    serverVersion: string | null | undefined,
    clientVersion: string | null | undefined,
    clientPlatform: string | null | undefined,
  ): void {
    if (!this.native.updateSupported() && !isDesktopUpdatePlatform(clientPlatform)) {
      this.serverHint.set(null);
      return;
    }
    const next = serverVersion && clientVersion ? { serverVersion, clientVersion } : null;
    const previous = this.serverHint();
    if (
      previous?.serverVersion === next?.serverVersion &&
      previous?.clientVersion === next?.clientVersion
    ) {
      return;
    }
    this.serverHint.set(next);
    if (next && previous?.serverVersion !== next.serverVersion) {
      this.hintSuppressed.set(false);
    }
  }

  /** Check once per app session on supported desktop clients. */
  start(clientPlatform: string | null | undefined): void {
    if (this.started) return;
    if (this.native.updateSupported()) {
      this.started = true;
      if (!this.native.checkForUpdate()) return;
      this.poll();
      this.continuePolling();
      return;
    }
    if (!isDesktopUpdatePlatform(clientPlatform) || !isTauri()) return;
    this.started = true;
    this.rawStatus.set({ ...emptyStatus(), phase: 'checking' });
    void this.checkDesktop();
  }

  /**
   * Re-run the check after an error or a stale result.
   *
   * The startup check is intentionally once per session; this explicit retry
   * clears that latch without discarding the rest of app state.
   */
  retry(clientPlatform: string | null | undefined): void {
    if (this.rawStatus()?.phase === 'checking') return;
    this.stopPolling();
    this.started = false;
    this.rawStatus.set(null);
    this.start(clientPlatform);
  }

  /** Download the available APK, or reopen the installer after a cancel/permission step. */
  install(): void {
    const current = this.status();
    if (!current) return;
    if (this.native.updateSupported()) {
      const hint = this.serverHint();
      if (current.phase === 'available' && hint && current.latestVersion === hint.serverVersion) {
        const prepared = this.native.applyServerUpdateHint(
          hint.serverVersion,
          current.releaseName ?? '',
          current.releaseUrl ?? '',
        );
        // If the native check already made this exact version available, it can
        // download even if the hint call reports a bridge/result problem.
        if (!prepared && this.rawStatus()?.phase !== 'available') return;
      }
      if (!this.native.downloadAndInstallUpdate()) return;
      this.hintSuppressed.set(true);
      this.poll();
      this.continuePolling();
      return;
    }
    if (!isTauri()) return;
    if (current.phase !== 'available') return;
    this.hintSuppressed.set(true);
    this.rawStatus.set({
      ...current,
      phase: 'downloading',
      error: null,
      message: 'Downloading and installing the update…',
    });
    void this.api.installClientUpdate(current.latestVersion).catch((error: unknown) => {
      this.rawStatus.set({
        ...(this.rawStatus() ?? current),
        phase: 'error',
        error: errorMessage(error),
        message: null,
      });
    });
  }

  private effectiveStatus(): ClientUpdateStatus | null {
    const base = this.rawStatus();
    const hint = this.serverHint();
    if (
      hint === null ||
      this.hintSuppressed() ||
      !isNewerVersion(hint.serverVersion, hint.clientVersion)
    ) {
      return base;
    }
    if (base && INSTALLING_PHASES.includes(base.phase)) return base;
    if (
      base?.phase === 'available' &&
      base.latestVersion !== null &&
      isNewerVersion(base.latestVersion, hint.serverVersion)
    ) {
      return base;
    }
    const sameRelease = base?.phase === 'available' && base.latestVersion === hint.serverVersion;
    return {
      ...(base ?? emptyStatus()),
      phase: 'available',
      currentVersion: hint.clientVersion,
      latestVersion: hint.serverVersion,
      releaseName: sameRelease ? (base?.releaseName ?? null) : null,
      releaseUrl: sameRelease ? (base?.releaseUrl ?? null) : null,
      bytesDownloaded: 0,
      totalBytes: 0,
      error: null,
      message: `Server app is running v${hint.serverVersion}. Update this client to match it.`,
    };
  }

  private async checkDesktop(): Promise<void> {
    try {
      const dto = await this.api.checkClientUpdate();
      const phase = dto.phase as ClientUpdatePhase;
      if (!PHASES.includes(phase)) {
        throw new Error('Unexpected update state');
      }
      this.rawStatus.set({
        phase,
        currentVersion: dto.currentVersion,
        latestVersion: dto.latestVersion ?? null,
        releaseName: dto.releaseName ?? null,
        releaseUrl: dto.releaseUrl ?? null,
        assetName: dto.assetName ?? null,
        bytesDownloaded: dto.bytesDownloaded ?? 0,
        totalBytes: dto.totalBytes ?? 0,
        error: dto.error ?? null,
        message: dto.message ?? null,
      });
    } catch (error) {
      this.rawStatus.set({
        ...(this.rawStatus() ?? emptyStatus()),
        phase: 'error',
        error: errorMessage(error),
      });
    }
  }

  private poll(): void {
    const parsed = parseClientUpdateStatus(this.native.updateStatusJson());
    if (parsed) this.rawStatus.set(parsed);
  }

  private continuePolling(): void {
    const phase = this.rawStatus()?.phase;
    if (!phase || !ACTIVE_PHASES.includes(phase)) {
      this.stopPolling();
      return;
    }
    if (this.pollTimer !== null) return;
    this.pollTimer = setTimeout(() => {
      this.pollTimer = null;
      this.poll();
      this.continuePolling();
    }, 350);
  }

  private stopPolling(): void {
    if (this.pollTimer !== null) {
      clearTimeout(this.pollTimer);
      this.pollTimer = null;
    }
  }
}
