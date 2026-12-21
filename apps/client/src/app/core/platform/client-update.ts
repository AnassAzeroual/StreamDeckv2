// Client updater. Android polls the native GitHub-release bridge exposed by
// MainActivity (`StreamDeckNative`); the Windows Tauri shell uses Rust commands
// (PowerShell HTTPS + SHA-256, then a detached replace/relaunch helper).
// Browser previews have neither path and do nothing.

import { DestroyRef, Injectable, inject, signal } from '@angular/core';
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
export function parseClientUpdateStatus(
  raw: string | null | undefined,
): ClientUpdateStatus | null {
  if (!raw) return null;
  try {
    const value = JSON.parse(raw) as Record<string, unknown>;
    const phase = value['phase'];
    if (
      typeof phase !== 'string' ||
      !PHASES.includes(phase as ClientUpdatePhase)
    ) {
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
    ['available', 'downloading', 'ready', 'permission', 'installing'].includes(
      status.phase,
    )
  );
}

@Injectable({ providedIn: 'root' })
export class ClientUpdate {
  private readonly native = inject(NativeBridge);
  private readonly api = inject(ClientApi);
  readonly status = signal<ClientUpdateStatus | null>(null);

  private started = false;
  private pollTimer: ReturnType<typeof setTimeout> | null = null;

  constructor() {
    inject(DestroyRef).onDestroy(() => this.stopPolling());
  }

  /** Check once per app session when the deck first mounts. */
  start(): void {
    if (this.started) return;
    this.started = true;
    if (this.native.updateSupported()) {
      if (!this.native.checkForUpdate()) return;
      this.poll();
      this.continuePolling();
      return;
    }
    if (!isTauri()) return;
    this.status.set({ ...emptyStatus(), phase: 'checking' });
    void this.checkDesktop();
  }

  /** Download the available APK, or reopen the installer after a cancel/permission step. */
  install(): void {
    if (this.native.updateSupported()) {
      if (!this.native.downloadAndInstallUpdate()) return;
      this.poll();
      this.continuePolling();
      return;
    }
    if (!isTauri()) return;
    const current = this.status();
    if (!current || current.phase !== 'available') return;
    this.status.set({
      ...current,
      phase: 'downloading',
      error: null,
      message: 'Downloading and installing the update…',
    });
    void this.api.installClientUpdate().catch((error: unknown) => {
      const previous = this.status() ?? current;
      this.status.set({
        ...previous,
        phase: 'error',
        error: errorMessage(error),
      });
    });
  }

  private async checkDesktop(): Promise<void> {
    try {
      const dto = await this.api.checkClientUpdate();
      const phase = dto.phase as ClientUpdatePhase;
      if (!PHASES.includes(phase)) {
        throw new Error('Unexpected update state');
      }
      this.status.set({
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
      this.status.set({
        ...(this.status() ?? emptyStatus()),
        phase: 'error',
        error: errorMessage(error),
      });
    }
  }

  private poll(): void {
    const parsed = parseClientUpdateStatus(this.native.updateStatusJson());
    if (parsed) this.status.set(parsed);
  }

  private continuePolling(): void {
    const phase = this.status()?.phase;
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
