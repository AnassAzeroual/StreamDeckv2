import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type {
  AppSnapshotDto_Serialize as AppSnapshot,
  ServerDto_Serialize as ServerDto,
} from '../../core/api/bindings';
import { ClientApi } from '../../core/api/client-api';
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
    protocolVersion: 6,
    fingerprintShort: 'aa:bb',
  } as ServerDto;
}

function makeSnapshot(servers: ServerDto[]): AppSnapshot {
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
    incompatibleServers: [],
    selectedServerId: null,
    lastServerId: null,
  } as unknown as AppSnapshot;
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
