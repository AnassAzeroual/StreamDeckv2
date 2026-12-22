import { signal } from '@angular/core';
import { Location } from '@angular/common';
import { TestBed } from '@angular/core/testing';
import {
  ActivatedRoute,
  convertToParamMap,
  type ParamMap,
  provideRouter,
  Router,
} from '@angular/router';
import { BehaviorSubject } from 'rxjs';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type {
  AppSnapshotDto_Serialize as AppSnapshot,
  CustomActionDto_Serialize as CustomAction,
  DeckDto_Serialize as DeckDto,
  DeckKeyDto_Serialize as DeckKey,
} from '../../core/api/bindings';
import { ClientApi } from '../../core/api/client-api';
import { KeyFeedback } from '../../core/platform/key-feedback';
import { ClientStore } from '../../core/state/client-store';
import { DeckPage } from './deck-page';

function key(slot: number, actionId: string, label: string): DeckKey {
  return {
    slot,
    actionId,
    label,
    icon: 'zap',
    color: null,
    executable: true,
    unavailableReason: null,
    active: false,
    running: false,
    pending: false,
    feedback: null,
    flash: null,
    description: null,
    countdownSeconds: null,
    countdownTotalMs: null,
    countdownStyle: null,
  };
}

function deck(profileId: string, name: string, keys: DeckKey[]): DeckDto {
  return {
    serverId: 'srv-1',
    profileId,
    profileName: name,
    layout: { columns: 3, rows: 2 },
    keys,
    revision: 1,
    connected: true,
  };
}

function makeSnapshot(): AppSnapshot {
  return {
    connection: {
      phase: 'connected',
      serverId: 'srv-1',
      serverName: 'anass PC',
      message: null,
      attempt: 0,
      reconnectInMs: null,
      rttMs: 5,
    },
    client: {
      id: 'client-1',
      name: 'Test client',
      platform: 'windows',
      appVersion: '0.4.13',
    },
    pairing: { phase: 'idle', message: null, serverId: null, serverName: null },
    profiles: [
      { id: 'main', name: 'Main', layout: { columns: 3, rows: 2 }, keyCount: 1, active: true },
      {
        id: 'folder-1',
        name: 'Tools',
        layout: { columns: 3, rows: 2 },
        keyCount: 1,
        active: false,
      },
    ],
    deck: deck('main', 'Main', [key(0, 'action-1', 'Open site')]),
    profileDecks: [deck('folder-1', 'Tools', [key(0, 'folder-key-1', 'Inside folder')])],
    customActions: [
      {
        id: 'folder-action',
        name: 'Tools',
        description: null,
        icon: 'folder',
        color: null,
        feedback: 'momentary',
        concurrency: 'drop',
        initialActive: false,
        steps: [{ type: 'folder', profileId: 'folder-1' }],
      },
    ] as unknown as CustomAction[],
    activeProfileId: 'main',
  } as unknown as AppSnapshot;
}

describe('DeckPage', () => {
  let api: {
    executeAction: ReturnType<typeof vi.fn>;
    pingServer: ReturnType<typeof vi.fn>;
    disconnect: ReturnType<typeof vi.fn>;
  };
  let feedbackPlay: ReturnType<typeof vi.fn>;
  let queryParams: BehaviorSubject<ParamMap>;
  let store: {
    snapshot: ReturnType<typeof signal<AppSnapshot | null>>;
    connection: ReturnType<typeof signal<AppSnapshot['connection'] | null>>;
    phase: ReturnType<typeof signal<AppSnapshot['connection']['phase']>>;
    isConnected: ReturnType<typeof signal<boolean>>;
    refresh: ReturnType<typeof vi.fn>;
    customActions: ReturnType<typeof signal<CustomAction[]>>;
    profiles: ReturnType<typeof signal<AppSnapshot['profiles']>>;
  };

  beforeEach(async () => {
    feedbackPlay = vi.fn();
    api = {
      executeAction: vi.fn().mockResolvedValue(undefined),
      pingServer: vi.fn().mockResolvedValue({ rttMs: 7 }),
      disconnect: vi.fn().mockResolvedValue(undefined),
    };
    queryParams = new BehaviorSubject(convertToParamMap({}));
    const snapshot = signal<AppSnapshot | null>(makeSnapshot());
    store = {
      snapshot,
      connection: signal(snapshot()!.connection),
      phase: signal('connected'),
      isConnected: signal(true),
      refresh: vi.fn().mockResolvedValue(undefined),
      customActions: signal(snapshot()!.customActions),
      profiles: signal(snapshot()!.profiles),
    };
    await TestBed.configureTestingModule({
      imports: [DeckPage],
      providers: [
        provideRouter([]),
        { provide: ActivatedRoute, useValue: { queryParamMap: queryParams.asObservable() } },
        { provide: ClientApi, useValue: api },
        { provide: ClientStore, useValue: store },
        // Key-press audio is covered by KeyFeedback's own spec; keep jsdom quiet.
        { provide: KeyFeedback, useValue: { play: feedbackPlay } },
      ],
    }).compileComponents();
  });

  afterEach(() => {
    TestBed.resetTestingModule();
  });

  it('renders the deck and executes a key action', async () => {
    const fixture = TestBed.createComponent(DeckPage);
    await fixture.whenStable();
    fixture.detectChanges();
    const root = fixture.nativeElement as HTMLElement;

    expect(root.textContent).toContain('anass PC');
    expect(root.querySelector('[data-testid="deck-client-version"]')?.textContent).toContain(
      'v0.4.13',
    );
    expect(root.textContent).toContain('Open site');
    const tile = root.querySelector<HTMLButtonElement>('[data-testid="key-0"]');
    expect(tile).not.toBeNull();
    tile!.click();
    await fixture.whenStable();

    expect(feedbackPlay).toHaveBeenCalledTimes(1);
    expect(api.executeAction).toHaveBeenCalledWith('action-1');
  });

  it('renders ring and bar wait presentations from countdown metadata', async () => {
    const snapshot = makeSnapshot();
    const timer: DeckKey = {
      ...key(0, 'action-1', 'Timer'),
      running: true,
      countdownSeconds: 4,
      countdownTotalMs: 8_000,
      countdownStyle: 'ring',
    };
    store.snapshot.set({ ...snapshot, deck: deck('main', 'Main', [timer]) });

    const fixture = TestBed.createComponent(DeckPage);
    await fixture.whenStable();
    fixture.detectChanges();
    const root = fixture.nativeElement as HTMLElement;

    expect(root.querySelector('.key-progress-ring')).not.toBeNull();
    expect(root.querySelector('.key-progress-bar')).toBeNull();
    expect(root.querySelector('[data-testid="key-countdown-0"]')?.textContent).toContain('4');
    expect(root.querySelector('[data-testid="key-0"]')?.classList).toContain('key-wait-ring');

    store.snapshot.set({
      ...snapshot,
      deck: deck('main', 'Main', [{ ...timer, countdownSeconds: 2, countdownStyle: 'bar' }]),
    });
    fixture.detectChanges();
    expect(root.querySelector('.key-progress-ring')).toBeNull();
    expect(root.querySelector('.key-progress-bar')).not.toBeNull();
    expect(root.querySelector<HTMLElement>('.key-progress-bar-fill')?.style.width).toBe('25%');
    expect(root.querySelector('[data-testid="key-countdown-0"]')).toBeNull();
  });

  it('hides the header for the full screen deck and restores it with the floating button', async () => {
    const fixture = TestBed.createComponent(DeckPage);
    await fixture.whenStable();
    fixture.detectChanges();
    const root = fixture.nativeElement as HTMLElement;

    expect(root.querySelector('.deck-header')).not.toBeNull();
    expect(root.querySelector('[data-testid="deck-restore-header"]')).toBeNull();
    root.querySelector<HTMLButtonElement>('[data-testid="deck-fullscreen-button"]')!.click();
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
    expect(root.querySelector('.deck-header')).toBeNull();
    expect(root.querySelector('.deck-screen')?.classList).toContain('immersive');
    expect(root.querySelector('[data-testid="deck-restore-header"]')).not.toBeNull();

    root.querySelector<HTMLButtonElement>('[data-testid="deck-restore-header"]')!.click();
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
    expect(root.querySelector('.deck-header')).not.toBeNull();
    expect(root.querySelector('.deck-screen')?.classList).not.toContain('immersive');
  });

  it('renders a folder page from the URL query, shifts keys, and wires Back', async () => {
    const fixture = TestBed.createComponent(DeckPage);
    await fixture.whenStable();
    fixture.detectChanges();
    const root = fixture.nativeElement as HTMLElement;

    queryParams.next(convertToParamMap({ folder: ['folder-1'] }));
    fixture.detectChanges();
    await fixture.whenStable();

    expect(root.textContent).toContain('Tools');
    expect(root.textContent).toContain('Inside folder');
    expect(root.querySelector('[data-testid="folder-back"]')).not.toBeNull();
    expect(root.querySelector('[data-testid="key-0"]')).toBeNull();

    const location = TestBed.inject(Location);
    const back = vi.spyOn(location, 'back');
    root.querySelector<HTMLButtonElement>('[data-testid="folder-back"]')!.click();
    expect(back).toHaveBeenCalledTimes(1);
  });

  it('opens the key editor route intent on long-press', async () => {
    const fixture = TestBed.createComponent(DeckPage);
    await fixture.whenStable();
    fixture.detectChanges();
    const router = TestBed.inject(Router);
    const navigate = vi.spyOn(router, 'navigate').mockResolvedValue(true);
    const root = fixture.nativeElement as HTMLElement;
    const tile = root.querySelector<HTMLButtonElement>('[data-testid="key-0"]')!;
    vi.useFakeTimers();
    try {
      tile.dispatchEvent(new PointerEvent('pointerdown', { pointerType: 'touch', bubbles: true }));
      await vi.advanceTimersByTimeAsync(600);
      expect(navigate).toHaveBeenCalledWith(['/profiles', 'main', 'edit'], {
        queryParams: { slot: 0, mode: 'edit', depth: 0, folder: [] },
      });
    } finally {
      vi.useRealTimers();
    }
  });
});
