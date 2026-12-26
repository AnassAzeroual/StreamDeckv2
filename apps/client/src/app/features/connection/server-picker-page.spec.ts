import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type {
  AppSnapshotDto_Serialize as AppSnapshot,
  IncompatibleServerDto_Serialize as IncompatibleServer,
  ServerDto_Serialize as ServerDto,
} from '../../core/api/bindings';
import { ClientApi } from '../../core/api/client-api';
import { ClientUpdate, type ClientUpdateStatus } from '../../core/platform/client-update';
import { ClientStore } from '../../core/state/client-store';
import { StartupAutoConnect } from '../../core/state/startup-auto-connect';
import { ToastService } from '../../core/ui/toast';
import { ConnectPage } from './server-picker-page';

function server(id: string, name: string): ServerDto {
  return {
    id,
    name,
    online: true,
    paired: false,
    pairing: 'pin',
    trust: 'unpaired',
    platform: 'windows',
    addresses: ['192.168.1.10'],
    port: 35465,
    protocolVersion: 8,
    fingerprintShort: 'aa:bb',
  } as ServerDto;
}

function makeSnapshot(servers: ServerDto[], incompatible: IncompatibleServer[] = []): AppSnapshot {
  return {
    connection: { phase: 'disconnected', serverId: null, serverName: null },
    client: {
      id: 'client-1',
      name: 'Test client',
      platform: 'windows',
      appVersion: '0.4.13',
    },
    pairing: { phase: 'idle', message: null },
    profiles: [],
    deck: null,
    customActions: [],
    servers,
    discovery: { active: true, message: null },
    incompatibleServers: incompatible,
    selectedServerId: null,
    lastServerId: null,
  } as unknown as AppSnapshot;
}

function availableUpdate(version = '0.4.32'): ClientUpdateStatus {
  return {
    phase: 'available',
    currentVersion: '0.4.31',
    latestVersion: version,
    releaseName: `StreamDeck v${version}`,
    releaseUrl: `https://github.com/AnassAzeroual/StreamDeckv2/releases/tag/v${version}`,
    assetName: null,
    bytesDownloaded: 0,
    totalBytes: 0,
    error: null,
    message: null,
  };
}

describe('ConnectPage startup auto-connect', () => {
  let api: {
    selectServer: ReturnType<typeof vi.fn>;
    forgetServer: ReturnType<typeof vi.fn>;
  };
  let serversSignal: ReturnType<typeof signal<ServerDto[]>>;
  let phaseSignal: ReturnType<typeof signal<string>>;
  let snapshotSignal: ReturnType<typeof signal<AppSnapshot | null>>;
  let refresh: ReturnType<typeof vi.fn>;

  async function setup(initialServers: ServerDto[]): Promise<void> {
    api = {
      selectServer: vi.fn().mockResolvedValue(undefined),
      forgetServer: vi.fn().mockResolvedValue(undefined),
    };
    serversSignal = signal(initialServers);
    phaseSignal = signal('disconnected');
    snapshotSignal = signal(makeSnapshot(initialServers));
    refresh = vi.fn().mockResolvedValue(undefined);
    const store = {
      snapshot: snapshotSignal,
      connection: signal(null),
      phase: phaseSignal,
      isConnected: signal(false),
      servers: serversSignal,
      refresh,
    };
    await TestBed.configureTestingModule({
      imports: [ConnectPage],
      providers: [
        provideRouter([]),
        { provide: ClientApi, useValue: api },
        { provide: ClientStore, useValue: store },
        { provide: ToastService, useValue: { show: vi.fn() } },
      ],
    }).compileComponents();
  }

  afterEach(() => {
    vi.useRealTimers();
    TestBed.resetTestingModule();
  });

  it('auto-enters the only connectable PC after the settle delay', async () => {
    await setup([server('srv-1', 'Studio PC')]);
    vi.useFakeTimers();
    const fixture = TestBed.createComponent(ConnectPage);
    fixture.detectChanges();
    const startup = TestBed.inject(StartupAutoConnect);

    vi.advanceTimersByTime(1199);
    expect(api.selectServer).not.toHaveBeenCalled();
    expect(startup.status()).toBe('available');

    await vi.advanceTimersByTimeAsync(1);
    fixture.detectChanges();
    expect(api.selectServer).toHaveBeenCalledTimes(1);
    expect(api.selectServer).toHaveBeenCalledWith('srv-1');
    expect(refresh).toHaveBeenCalledWith(true);
    expect(startup.status()).toBe('consumed');
  });

  it('stays on the list and suppresses when more than one connectable PC is present', async () => {
    await setup([server('srv-1', 'Studio PC'), server('srv-2', 'Office PC')]);
    vi.useFakeTimers();
    const fixture = TestBed.createComponent(ConnectPage);
    fixture.detectChanges();
    const startup = TestBed.inject(StartupAutoConnect);

    await vi.advanceTimersByTimeAsync(2000);
    fixture.detectChanges();
    expect(api.selectServer).not.toHaveBeenCalled();
    expect(startup.status()).toBe('suppressed');
  });

  it('shows the client app version on the picker', async () => {
    await setup([server('srv-1', 'Studio PC'), server('srv-2', 'Office PC')]);
    const fixture = TestBed.createComponent(ConnectPage);
    fixture.detectChanges();
    await fixture.whenStable();
    const root = fixture.nativeElement as HTMLElement;
    expect(root.querySelector('[data-testid="picker-client-version"]')?.textContent).toContain(
      'v0.4.13',
    );
  });

  it('cancels the pending settle timer when a second PC appears', async () => {
    await setup([server('srv-1', 'Studio PC')]);
    vi.useFakeTimers();
    const fixture = TestBed.createComponent(ConnectPage);
    fixture.detectChanges();
    const startup = TestBed.inject(StartupAutoConnect);

    vi.advanceTimersByTime(600);
    const next = [server('srv-1', 'Studio PC'), server('srv-2', 'Office PC')];
    serversSignal.set(next);
    snapshotSignal.set(makeSnapshot(next));
    fixture.detectChanges();

    await vi.advanceTimersByTimeAsync(1000);
    fixture.detectChanges();
    expect(api.selectServer).not.toHaveBeenCalled();
    expect(startup.status()).toBe('suppressed');
  });

  it('does not auto-enter after a manual picker action suppresses it', async () => {
    await setup([server('srv-1', 'Studio PC')]);
    vi.useFakeTimers();
    const fixture = TestBed.createComponent(ConnectPage);
    fixture.detectChanges();
    const startup = TestBed.inject(StartupAutoConnect);

    await (fixture.componentInstance as unknown as { refresh: () => Promise<void> }).refresh();
    await vi.advanceTimersByTimeAsync(1500);
    fixture.detectChanges();
    expect(api.selectServer).not.toHaveBeenCalled();
    expect(startup.status()).toBe('suppressed');
  });
});

describe('ConnectPage update surfaces', () => {
  afterEach(() => {
    TestBed.resetTestingModule();
  });

  async function setup(
    snapshot: AppSnapshot,
    status: ClientUpdateStatus | null,
  ): Promise<{ install: ReturnType<typeof vi.fn>; retry: ReturnType<typeof vi.fn> }> {
    const install = vi.fn();
    const retry = vi.fn();
    const statusSignal = signal<ClientUpdateStatus | null>(status);
    const store = {
      snapshot: signal(snapshot),
      connection: signal(null),
      phase: signal('disconnected'),
      isConnected: signal(false),
      servers: signal(snapshot.servers),
      refresh: vi.fn().mockResolvedValue(undefined),
    };
    await TestBed.configureTestingModule({
      imports: [ConnectPage],
      providers: [
        provideRouter([]),
        { provide: ClientApi, useValue: { selectServer: vi.fn(), forgetServer: vi.fn() } },
        { provide: ClientStore, useValue: store },
        { provide: ToastService, useValue: { show: vi.fn() } },
        {
          provide: ClientUpdate,
          useValue: {
            status: statusSignal,
            install,
            retry,
            start: vi.fn(),
            observeServerVersion: vi.fn(),
          },
        },
      ],
    }).compileComponents();
    return { install, retry };
  }

  it('shows an update banner on the disconnected server picker', async () => {
    const { install } = await setup(makeSnapshot([]), availableUpdate());
    const fixture = TestBed.createComponent(ConnectPage);
    fixture.detectChanges();
    const root = fixture.nativeElement as HTMLElement;
    const banner = root.querySelector('[data-testid="picker-update-banner"]');
    expect(banner?.textContent).toContain('Update available');
    expect(banner?.textContent).toContain('0.4.32');
    const button = root.querySelector<HTMLButtonElement>('[data-testid="picker-update-install"]');
    expect(button?.textContent).toContain('Install update');
    button?.click();
    expect(install).toHaveBeenCalledTimes(1);
  });

  it('shows a macOS server as Update required with a compatible download action', async () => {
    const mac = {
      instanceLabel: 'macOS [e47b525b]',
      serverId: 'e47b525b-0000-4000-8000-000000000000',
      protocolVersion: 10,
      reason:
        'server speaks protocol version 10, but this build supports protocol versions 7, 8, 9',
    } as IncompatibleServer;
    const { install } = await setup(makeSnapshot([], [mac]), availableUpdate());
    const fixture = TestBed.createComponent(ConnectPage);
    fixture.detectChanges();
    const root = fixture.nativeElement as HTMLElement;
    const card = root.querySelector('[data-testid="server-update-required"]');
    expect(card?.textContent).toContain('macOS');
    expect(card?.textContent).toContain('Update required');
    expect(card?.textContent).toContain('Protocol v10');
    expect(card?.textContent).toContain('newer');
    expect(root.querySelector('[data-testid="picker-update-banner"]')).toBeNull();
    const button = root.querySelector<HTMLButtonElement>('[data-testid="server-update-download"]');
    expect(button?.textContent).toContain('Download compatible version');
    button?.click();
    expect(install).toHaveBeenCalledTimes(1);
  });

  it('offers retry and a release-page fallback when the update check fails', async () => {
    const mac = {
      instanceLabel: 'macOS [e47b525b]',
      serverId: 'e47b525b-0000-4000-8000-000000000000',
      protocolVersion: 10,
      reason:
        'server speaks protocol version 10, but this build supports protocol versions 7, 8, 9',
    } as IncompatibleServer;
    const failed = {
      ...availableUpdate(),
      phase: 'error' as const,
      latestVersion: null,
      releaseUrl: null,
      error: 'update service unavailable',
    };
    const { retry } = await setup(makeSnapshot([], [mac]), failed);
    const fixture = TestBed.createComponent(ConnectPage);
    fixture.detectChanges();
    const root = fixture.nativeElement as HTMLElement;
    expect(root.querySelector('[data-testid="server-update-download"]')).toBeNull();
    expect(
      root.querySelector<HTMLButtonElement>('[data-testid="server-update-retry"]')?.textContent,
    ).toContain('Check for updates');
    expect(
      root.querySelector<HTMLAnchorElement>('[data-testid="server-update-release-link"]')?.href,
    ).toContain('/releases/latest');
    root.querySelector<HTMLButtonElement>('[data-testid="server-update-retry"]')?.click();
    expect(retry).toHaveBeenCalledWith('windows');
  });
});
