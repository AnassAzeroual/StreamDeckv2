// Android client updater: polls the native GitHub-release check/download bridge
// exposed by MainActivity (`StreamDeckNative`). Desktop/browser previews have
// no bridge and remain unchanged.

import { DestroyRef, Injectable, inject, signal } from '@angular/core';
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
    if (!this.native.checkForUpdate()) return;
    this.poll();
    this.continuePolling();
  }

  /** Download the available APK, or reopen the installer after a cancel/permission step. */
  install(): void {
    if (!this.native.downloadAndInstallUpdate()) return;
    this.poll();
    this.continuePolling();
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
