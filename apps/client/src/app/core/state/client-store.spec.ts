import { TestBed } from '@angular/core/testing';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { AppSnapshotDto_Serialize as AppSnapshot } from '../api/bindings';
import { ClientApi, type FeedbackPayload } from '../api/client-api';
import { ClientEvents } from '../api/event-bridge';
import { ToastService } from '../ui/toast';
import { applicationIconKey } from './application-icons';
import { ClientStore, EVENT_REFRESH_DELAY_MS } from './client-store';

function connected(name = 'PC'): AppSnapshot {
  return {
    connection: {
      phase: 'connected',
      serverId: 'srv-1',
      serverName: name,
      message: null,
      attempt: 0,
      reconnectInMs: null,
      rttMs: 4,
    },
    pairing: { phase: 'idle', message: null, serverId: null, serverName: null },
    deck: {
      serverId: 'srv-1',
      profileId: 'p1',
      profileName: 'Main',
      layout: { columns: 5, rows: 3 },
      keys: [],
      revision: 1,
      connected: true,
    },
  } as unknown as AppSnapshot;
}

function disconnected(): AppSnapshot {
  return {
    connection: {
      phase: 'disconnected',
      serverId: null,
      serverName: null,
      message: null,
      attempt: 0,
      reconnectInMs: null,
      rttMs: null,
    },
    pairing: { phase: 'idle', message: null, serverId: null, serverName: null },
    deck: null,
  } as unknown as AppSnapshot;
}

function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((res) => {
    resolve = res;
  });
  return { promise, resolve };
}

describe('ClientStore', () => {
  let api: {
    getAppSnapshot: ReturnType<typeof vi.fn>;
    getApplicationIcons: ReturnType<typeof vi.fn>;
  };
  let events: { subscribe: ReturnType<typeof vi.fn> };

  beforeEach(() => {
    vi.useFakeTimers();
    api = { getAppSnapshot: vi.fn(), getApplicationIcons: vi.fn().mockResolvedValue([]) };
    events = { subscribe: vi.fn().mockResolvedValue(() => undefined) };
    TestBed.configureTestingModule({
      providers: [
        { provide: ClientApi, useValue: api },
        { provide: ClientEvents, useValue: events },
      ],
    });
  });

  afterEach(() => {
    TestBed.resetTestingModule();
    vi.useRealTimers();
  });

  it('coalesces event bursts into one snapshot refresh', async () => {
    api.getAppSnapshot.mockResolvedValue(connected());
    const store = TestBed.inject(ClientStore);

    await store.start();
    expect(api.getAppSnapshot).toHaveBeenCalledTimes(1);
    expect(store.isConnected()).toBe(true);
    expect(store.serverName()).toBe('PC');

    api.getAppSnapshot.mockClear();
    store.scheduleRefresh();
    store.scheduleRefresh();
    store.scheduleRefresh();
    expect(api.getAppSnapshot).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(EVENT_REFRESH_DELAY_MS);
    expect(api.getAppSnapshot).toHaveBeenCalledTimes(1);

    await vi.advanceTimersByTimeAsync(EVENT_REFRESH_DELAY_MS);
    expect(api.getAppSnapshot).toHaveBeenCalledTimes(1);
  });

  it('exposes the OS of the connected server for platform-aware defaults', async () => {
    const snapshot = connected();
    (snapshot as { servers?: unknown[] }).servers = [
      { id: 'srv-1', name: 'Mac PC', platform: 'macos' },
    ];
    api.getAppSnapshot.mockResolvedValue(snapshot);
    const store = TestBed.inject(ClientStore);

    await store.start();
    expect(store.serverPlatform()).toBe('macos');

    const disconnectedSnapshot = disconnected();
    (disconnectedSnapshot as { servers?: unknown[] }).servers = [
      { id: 'srv-1', name: 'Mac PC', platform: 'macos' },
    ];
    api.getAppSnapshot.mockResolvedValue(disconnectedSnapshot);
    await store.refresh(true);
    expect(store.serverPlatform()).toBeNull();
  });

  it('exposes OS actions advertised by the server snapshot', async () => {
    const withOsActions = connected();
    (withOsActions as { systemActions: unknown[] }).systemActions = [
      {
        id: 'os.shutdown',
        name: 'Shut down',
        description: 'Shut down this PC',
        icon: 'power',
        target: 'shutdown.exe',
        args: ['/s', '/t', '0'],
      },
    ];
    api.getAppSnapshot.mockResolvedValue(withOsActions);
    const store = TestBed.inject(ClientStore);

    await store.start();
    expect(store.systemActions()).toHaveLength(1);
    expect(store.systemActions()[0]?.name).toBe('Shut down');
  });

  it('exposes interpreter availability from the connected server', async () => {
    const snapshot = connected();
    (snapshot.connection as { availableScriptLanguages?: string[] }).availableScriptLanguages = [
      'sh',
      'bash',
    ];
    api.getAppSnapshot.mockResolvedValue(snapshot);
    const store = TestBed.inject(ClientStore);

    await store.start();
    expect(store.serverScriptLanguages()).toEqual(['sh', 'bash']);

    api.getAppSnapshot.mockResolvedValue(disconnected());
    await store.refresh(true);
    expect(store.serverScriptLanguages()).toBeNull();
  });

  it('loads application icons separately from snapshots and caches them per app set', async () => {
    const withApps = connected();
    (withApps as { applications: unknown[] }).applications = [
      { name: 'Notepad', path: 'C:\\Windows\\notepad.exe', args: [] },
      { name: 'Calculator', path: 'explorer.exe', args: ['shell:AppsFolder\\calc!App'] },
    ];
    api.getAppSnapshot.mockResolvedValue(withApps);
    api.getApplicationIcons.mockResolvedValue([
      { name: 'Notepad', path: 'C:\\Windows\\notepad.exe', args: [], icon: 'data:image/png;base64,AA' },
    ]);
    const store = TestBed.inject(ClientStore);

    await store.start();
    await Promise.resolve();
    await Promise.resolve();

    expect(api.getApplicationIcons).toHaveBeenCalledTimes(1);
    expect(store.applicationIcons().size).toBe(1);
    expect(store.applicationIcons().get(applicationIconKey(withApps.applications[0]!))).toBe(
      'data:image/png;base64,AA',
    );

    // A refresh with the same app set must not re-fetch icons.
    await store.refresh(true);
    await Promise.resolve();
    expect(api.getApplicationIcons).toHaveBeenCalledTimes(1);

    // Disconnecting clears the cache; the next connection reloads icons.
    api.getAppSnapshot.mockResolvedValue(disconnected());
    await store.refresh(true);
    await Promise.resolve();
    expect(store.applicationIcons().size).toBe(0);

    api.getAppSnapshot.mockResolvedValue(withApps);
    await store.refresh(true);
    await Promise.resolve();
    await Promise.resolve();
    expect(api.getApplicationIcons).toHaveBeenCalledTimes(2);
  });

  it('ignores an older snapshot that resolves after a newer request', async () => {
    const first = deferred<AppSnapshot>();
    const second = deferred<AppSnapshot>();
    api.getAppSnapshot
      .mockReturnValueOnce(first.promise)
      .mockReturnValueOnce(second.promise);
    const store = TestBed.inject(ClientStore);

    const older = store.refresh(true);
    const newer = store.refresh(true);

    second.resolve(connected('New PC'));
    await newer;
    expect(store.serverName()).toBe('New PC');

    first.resolve(connected('Old PC'));
    await older;
    expect(store.serverName()).toBe('New PC');
  });

  it('surfaces boot errors, silent sync errors, and clears them on success', async () => {
    api.getAppSnapshot.mockRejectedValueOnce(new Error('storage unavailable'));
    const store = TestBed.inject(ClientStore);

    await store.refresh(false);
    expect(store.bootError()).toBe('storage unavailable');
    expect(store.snapshot()).toBeNull();

    api.getAppSnapshot.mockResolvedValueOnce(connected());
    await store.refresh(false);
    expect(store.bootError()).toBeNull();
    expect(store.snapshot()).not.toBeNull();

    api.getAppSnapshot.mockRejectedValueOnce(new Error('transport lost'));
    await store.refresh(true);
    expect(store.syncError()).toBe('transport lost');
    expect(store.bootError()).toBeNull();

    api.getAppSnapshot.mockResolvedValueOnce(connected());
    await store.refresh(true);
    expect(store.syncError()).toBeNull();
  });

  it('maps action feedback to toast messages', async () => {
    api.getAppSnapshot.mockResolvedValue(connected());
    let feedback: ((payload: FeedbackPayload) => void) | undefined;
    events.subscribe.mockImplementation(
      async (_onChange: () => void, onFeedback: (payload: FeedbackPayload) => void) => {
        feedback = onFeedback;
        return () => undefined;
      },
    );
    const store = TestBed.inject(ClientStore);
    const toasts = TestBed.inject(ToastService);
    await store.start();

    feedback?.({ actionId: 'a1', outcome: { status: 'failed', message: 'boom' }, durationMs: 2 });
    expect(toasts.toast()).toMatchObject({ kind: 'error', text: 'boom' });

    feedback?.({ actionId: 'a1', outcome: { status: 'succeeded' }, durationMs: 2 });
    expect(toasts.toast()).toMatchObject({ kind: 'success', text: 'Action completed.' });

    feedback?.({ actionId: 'a1', outcome: { status: 'cancelled' }, durationMs: 2 });
    expect(toasts.toast()).toMatchObject({ kind: 'info', text: 'Action cancelled.' });
  });

  it('stops delivering events after stop()', async () => {
    api.getAppSnapshot.mockResolvedValueOnce(disconnected());
    const unlisten = vi.fn();
    events.subscribe.mockResolvedValue(unlisten);
    const store = TestBed.inject(ClientStore);
    await store.start();
    store.stop();
    expect(unlisten).toHaveBeenCalledTimes(1);
  });
});
