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
    setSwiperValue: ReturnType<typeof vi.fn>;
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
      setSwiperValue: vi.fn().mockResolvedValue(undefined),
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

  it('does nothing when tapping a controller and opens the chooser for a key slot', async () => {
    const snapshot = makeSnapshot();
    const controllerKey: DeckKey = {
      ...key(1, 'action-placeholder', 'Clipboard'),
      actionId: null,
      label: 'Clipboard',
      icon: 'clipboard',
      executable: false,
      unavailableReason: 'placeholder',
      role: 'controller',
    };
    const keySlot: DeckKey = {
      ...key(2, 'action-placeholder', 'New key 1'),
      actionId: null,
      label: 'New key 1',
      icon: 'command',
      executable: false,
      unavailableReason: 'placeholder',
    };
    store.snapshot.set({
      ...snapshot,
      deck: {
        ...deck('main', 'Main', [key(0, 'action-1', 'Open site'), controllerKey, keySlot]),
        layout: { columns: 4, rows: 2 },
        layoutOptions: {
          rowHeights: [1, 1],
          columnWidths: [1, 1, 1, 1],
          gap: 8,
        },
      },
    });
    const fixture = TestBed.createComponent(DeckPage);
    await fixture.whenStable();
    fixture.detectChanges();
    const root = fixture.nativeElement as HTMLElement;
    const router = TestBed.inject(Router);
    const navigate = vi.spyOn(router, 'navigate').mockResolvedValue(true);

    const controller = root.querySelector<HTMLButtonElement>('[data-testid="key-1"]')!;
    expect(controller.classList).toContain('key-controller');
    expect(controller.getAttribute('aria-disabled')).toBe('true');
    controller.click();
    fixture.detectChanges();
    await fixture.whenStable();
    expect(navigate).not.toHaveBeenCalled();
    expect(api.executeAction).not.toHaveBeenCalled();
    expect(feedbackPlay).not.toHaveBeenCalled();

    const slot = root.querySelector<HTMLButtonElement>('[data-testid="key-2"]')!;
    expect(slot.classList).toContain('key-key-slot');
    slot.click();
    fixture.detectChanges();
    await fixture.whenStable();
    expect(feedbackPlay).toHaveBeenCalledTimes(1);
    expect(navigate).toHaveBeenCalledWith(
      ['/profiles', 'main', 'edit'],
      expect.objectContaining({
        queryParams: expect.objectContaining({ slot: 2, mode: 'chooser' }),
      }),
    );
  });

  it('drags a swiper vertically and sends the 0–100 value to the PC', async () => {
    const snapshot = makeSnapshot();
    const swiper: DeckKey = {
      ...key(0, 'action-placeholder', 'Volume'),
      actionId: null,
      label: 'Volume',
      icon: 'volume-up',
      executable: false,
      unavailableReason: 'placeholder',
      role: 'swiper',
      swiper: { target: 'volume', axis: 'vertical' },
    };
    store.snapshot.set({
      ...snapshot,
      deck: {
        ...deck('main', 'Main', [swiper]),
        layout: { columns: 2, rows: 1 },
        layoutOptions: { rowHeights: [1], columnWidths: [1, 1], gap: 8 },
      },
    });
    const fixture = TestBed.createComponent(DeckPage);
    await fixture.whenStable();
    fixture.detectChanges();
    const root = fixture.nativeElement as HTMLElement;
    const control = root.querySelector<HTMLElement>('[data-testid="swiper-0"]')!;
    expect(control.getAttribute('role')).toBe('slider');
    expect(control.getAttribute('aria-valuenow')).toBe('50');
    control.getBoundingClientRect = () =>
      ({
        left: 0,
        top: 0,
        width: 100,
        height: 100,
        right: 100,
        bottom: 100,
        x: 0,
        y: 0,
        toJSON: () => ({}),
      }) as DOMRect;

    control.dispatchEvent(
      new PointerEvent('pointerdown', {
        pointerId: 1,
        pointerType: 'mouse',
        button: 0,
        clientX: 50,
        clientY: 25,
        bubbles: true,
      }),
    );
    fixture.detectChanges();
    expect(control.getAttribute('aria-valuenow')).toBe('75');
    control.dispatchEvent(
      new PointerEvent('pointerup', {
        pointerId: 1,
        pointerType: 'mouse',
        button: 0,
        clientX: 50,
        clientY: 25,
        bubbles: true,
      }),
    );
    fixture.detectChanges();
    expect(api.setSwiperValue).toHaveBeenLastCalledWith('volume', 75);

    control.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true }));
    fixture.detectChanges();
    expect(api.setSwiperValue).toHaveBeenLastCalledWith('volume', 80);
    expect(api.executeAction).not.toHaveBeenCalled();
    expect(feedbackPlay).not.toHaveBeenCalled();
  });

  it('turns a vertical swiper into a horizontal card in compact phone layout', async () => {
    const snapshot = makeSnapshot();
    const swiper: DeckKey = {
      ...key(0, 'action-placeholder', 'Volume'),
      actionId: null,
      label: 'Volume',
      icon: 'volume-up',
      executable: false,
      unavailableReason: 'placeholder',
      role: 'swiper',
      swiper: { target: 'volume', axis: 'vertical' },
    };
    store.snapshot.set({
      ...snapshot,
      deck: {
        ...deck('main', 'Main', [swiper]),
        layout: { columns: 2, rows: 1 },
        layoutOptions: { rowHeights: [1], columnWidths: [1, 1], gap: 8 },
      },
    });
    const fixture = TestBed.createComponent(DeckPage);
    await fixture.whenStable();
    fixture.detectChanges();
    const root = fixture.nativeElement as HTMLElement;
    const control = root.querySelector<HTMLElement>('[data-testid="swiper-0"]')!;

    (
      fixture.componentInstance as unknown as { compactLayout: { set(value: boolean): void } }
    ).compactLayout.set(true);
    fixture.detectChanges();
    expect(root.querySelector('.deck-screen')?.classList).toContain('compact-layout');
    expect(root.querySelector('.deck-screen')?.getAttribute('data-layout')).toBe('compact');
    expect(control.classList).toContain('key-swiper-horizontal');
    expect(control.getAttribute('aria-label')).toContain('horizontal');
    expect(control.getAttribute('title')).toContain('left/right');

    control.getBoundingClientRect = () =>
      ({
        left: 0,
        top: 0,
        width: 100,
        height: 100,
        right: 100,
        bottom: 100,
        x: 0,
        y: 0,
        toJSON: () => ({}),
      }) as DOMRect;
    control.dispatchEvent(
      new PointerEvent('pointerdown', {
        pointerId: 1,
        pointerType: 'touch',
        button: 0,
        clientX: 25,
        clientY: 50,
        bubbles: true,
      }),
    );
    fixture.detectChanges();
    expect(control.getAttribute('aria-valuenow')).toBe('25');
    control.dispatchEvent(
      new PointerEvent('pointerup', {
        pointerId: 1,
        pointerType: 'touch',
        button: 0,
        clientX: 25,
        clientY: 50,
        bubbles: true,
      }),
    );
    fixture.detectChanges();
    expect(api.setSwiperValue).toHaveBeenLastCalledWith('volume', 25);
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
