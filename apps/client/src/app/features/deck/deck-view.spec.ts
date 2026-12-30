import { describe, expect, it } from 'vitest';
import type {
  AppSnapshotDto_Serialize as AppSnapshot,
  CustomActionDto_Serialize as CustomAction,
  DeckDto_Serialize as DeckDto,
  DeckKeyDto_Serialize as DeckKey,
} from '../../core/api/bindings';
import {
  buildDeckView,
  densityFor,
  folderDisplayDeck,
  iconSizeFor,
  keyBadge,
  keyClasses,
  tileAriaLabel,
} from './deck-view';

function key(partial: Partial<DeckKey> & { slot: number }): DeckKey {
  return {
    actionId: `action-${partial.slot}`,
    label: `Key ${partial.slot}`,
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
    ...partial,
  };
}

function deck(partial: Partial<DeckDto> = {}): DeckDto {
  return {
    serverId: 'srv-1',
    profileId: 'main',
    profileName: 'Main',
    layout: { columns: 3, rows: 2 },
    keys: [],
    revision: 1,
    connected: true,
    ...partial,
  };
}

function snapshot(partial: Partial<AppSnapshot> = {}): AppSnapshot {
  return {
    connection: {
      phase: 'connected',
      serverId: 'srv-1',
      serverName: 'PC',
      message: null,
      attempt: 0,
      reconnectInMs: null,
      rttMs: 3,
    },
    pairing: { phase: 'idle', message: null, serverId: null, serverName: null },
    profiles: [
      { id: 'main', name: 'Main', layout: { columns: 3, rows: 2 }, keyCount: 1, active: true },
      {
        id: 'folder-1',
        name: 'Tools',
        layout: { columns: 3, rows: 3 },
        keyCount: 2,
        active: false,
      },
      {
        id: 'folder-2',
        name: 'Nested',
        layout: { columns: 2, rows: 2 },
        keyCount: 0,
        active: false,
      },
    ],
    profileDecks: [],
    deck: deck({ keys: [key({ slot: 1, label: 'Open site' })] }),
    ...partial,
  } as unknown as AppSnapshot;
}

const folderDeck = deck({
  profileId: 'folder-1',
  profileName: 'Tools',
  layout: { columns: 3, rows: 3 },
  keys: [
    key({ slot: 0, actionId: 'f0', label: 'First' }),
    key({ slot: 8, actionId: 'f8', label: 'Last' }),
  ],
});

describe('deck view', () => {
  it('builds root cells, classes, aria labels and badges', () => {
    const view = buildDeckView(
      snapshot({
        deck: deck({
          keys: [
            key({ slot: 0, label: 'On', feedback: 'toggle', active: true }),
            key({
              slot: 1,
              label: 'Broken',
              executable: false,
              unavailableReason: 'not_on_server',
              description: 'Missing',
            }),
            key({ slot: 3, flash: 'success', countdownSeconds: 4 }),
          ],
        }),
      }),
      [],
    );

    expect(view.customLayout).toBe(false);
    expect(view.folderId).toBeNull();
    expect(view.backSlot).toBeNull();
    expect(view.homeSlot).toBeNull();
    expect(view.cells).toHaveLength(6);
    const on = view.cells[0];
    expect(on?.classes).toContain('key-active');
    expect(on?.aria).toContain('on');
    expect(on?.title).toBe('On');

    const broken = view.cells[1];
    expect(broken?.canRun).toBe(false);
    expect(broken?.classes).toContain('key-unavailable');
    expect(broken?.badge).toEqual({ text: 'Not on PC', kind: 'badge-unavailable' });
    expect(broken?.title).toBe('This action is not configured on the connected PC.');

    const countdown = view.cells[3];
    expect(countdown?.aria).toContain('4 seconds remaining');
    expect(countdown?.badge).toEqual({ text: 'Done', kind: 'badge-success' });
    expect(view.cells[2]).toBeNull();
  });

  it('shifts folder keys after the reserved Back cell', () => {
    const view = buildDeckView(snapshot({ profileDecks: [folderDeck] }), ['folder-1']);

    expect(view.folderId).toBe('folder-1');
    expect(view.folderProfileName).toBe('Tools');
    expect(view.backSlot).toBe(0);
    expect(view.homeSlot).toBeNull();
    expect(view.columns).toBe(3);
    expect(view.rows).toBe(3);
    expect(view.deck?.keys.map((entry) => entry.slot).sort()).toEqual([1, 2]);
    expect(view.cells[1]?.key.label).toBe('First');
    expect(view.cells[2]?.key.label).toBe('Last');
  });

  it('reserves Back and Home at folder depth > 1', () => {
    const nestedDeck = deck({
      profileId: 'folder-2',
      profileName: 'Nested',
      layout: { columns: 3, rows: 2 },
      keys: [key({ slot: 0, actionId: 'nested-0', label: 'Nested key' })],
    });
    const view = buildDeckView(snapshot({ profileDecks: [folderDeck, nestedDeck] }), [
      'folder-1',
      'folder-2',
    ]);

    expect(view.homeSlot).toBe(1);
    expect(view.backSlot).toBe(0);
    expect(view.deck?.keys.map((entry) => entry.slot).sort()).toEqual([2]);
    expect(view.cells[2]?.key.label).toBe('Nested key');
  });

  it('reports a missing folder page without crashing', () => {
    const view = buildDeckView(snapshot({ profileDecks: [] }), ['folder-1']);
    expect(view.folderId).toBe('folder-1');
    expect(view.folderMissing).toBe(true);
    expect(view.deck).toBeNull();
    expect(view.backSlot).toBe(0);
  });

  it('moves a legacy last-cell folder key to the first free display cell', () => {
    const shifted = folderDisplayDeck(
      deck({
        layout: { columns: 2, rows: 2 },
        keys: [key({ slot: 0 }), key({ slot: 3 })],
      }),
      1,
    );
    expect(shifted.keys.map((entry) => entry.slot).sort()).toEqual([1, 2]);
  });

  it('computes density and icon sizes at breakpoints', () => {
    expect([15, 28, 40, 56].map(iconSizeFor)).toEqual([26, 21, 18, 15]);
    expect(densityFor(15)).toBe('density-sm');
    expect(densityFor(28)).toBe('density-md');
    expect(densityFor(40)).toBe('density-lg');
    expect(densityFor(56)).toBe('density-xl');
  });

  it('formats aria labels and badges for running/cancelled/unavailable keys', () => {
    const running = key({
      slot: 0,
      label: 'Script',
      actionId: 'a1',
      running: true,
      flash: 'cancelled',
    });
    expect(tileAriaLabel(running)).toContain('running');
    expect(keyBadge(running)).toEqual({ text: 'Cancelled', kind: 'badge-cancelled' });
    expect(keyBadge(key({ slot: 1, unavailableReason: 'disabled' }))).toEqual({
      text: 'Disabled',
      kind: 'badge-unavailable',
    });
  });

  it('adds the selected wait presentation class only while a countdown is active', () => {
    expect(keyClasses(key({ slot: 0, countdownSeconds: 5, countdownStyle: 'ring' }))).toContain(
      'key-wait-ring',
    );
    expect(keyClasses(key({ slot: 0, countdownSeconds: 5, countdownStyle: 'bar' }))).toContain(
      'key-wait-bar',
    );
    expect(keyClasses(key({ slot: 0, countdownSeconds: 5, countdownStyle: 'pulse' }))).toContain(
      'key-wait-pulse',
    );
    expect(
      keyClasses(key({ slot: 0, countdownSeconds: null, countdownStyle: 'ring' })),
    ).not.toContain('key-wait-ring');
  });

  it('paints the lit state only for active keys using Toggle feedback', () => {
    expect(keyClasses(key({ slot: 0, feedback: 'toggle', active: true }))).toContain('key-active');
    expect(keyClasses(key({ slot: 0, feedback: 'momentary', active: true }))).not.toContain(
      'key-active',
    );
  });

  it('applies the animation preset from the bound custom action', () => {
    const custom = {
      id: 'custom.bounce',
      name: 'Bouncy',
      description: null,
      icon: 'zap',
      color: null,
      feedback: 'momentary',
      animation: 'bounce',
      initialActive: false,
      concurrency: 'drop',
      steps: [{ type: 'wait', ms: 1, style: 'none' }],
    } as CustomAction;
    const view = buildDeckView(
      snapshot({
        deck: deck({ keys: [key({ slot: 1, actionId: 'custom.bounce' })] }),
        customActions: [custom],
      }),
      [],
    );
    expect(view.cells[1]?.animation).toBe('bounce');
    expect(view.cells[1]?.classes).toContain('key-anim-bounce');
    expect(keyClasses(key({ slot: 0 }), 'ripple')).toContain('key-anim-ripple');
  });

  it('maps background, font, and text-position appearance to deck classes', () => {
    const styled = key({
      slot: 0,
      appearance: {
        backgroundColor: '#102030',
        backgroundImage: 'aurora',
        backgroundAnimation: 'drift',
        textColor: '#f8fafc',
        textFont: 'mono',
        textSize: 'large',
        textAlign: 'right',
        textValign: 'bottom',
      },
    });
    const classes = keyClasses(styled);
    expect(classes).toContain('key-has-bg');
    expect(classes).toContain('key-has-art');
    expect(classes).toContain('key-bg-anim-drift');
    expect(classes).toContain('key-has-text');
    expect(classes).toContain('key-font-mono');
    expect(classes).toContain('key-text-large');
    expect(classes).toContain('key-halign-right');
    expect(classes).toContain('key-valign-bottom');
  });

  it('suppresses flash feedback classes and badges when feedback is None', () => {
    const quiet = key({ slot: 0, feedback: 'none', flash: 'success' });
    expect(keyClasses(quiet)).not.toContain('key-flash-success');
    expect(keyBadge(quiet)).toBeNull();

    const momentary = key({ slot: 0, feedback: 'momentary', flash: 'success' });
    expect(keyClasses(momentary)).toContain('key-flash-success');
    expect(keyBadge(momentary)).toEqual({ text: 'Done', kind: 'badge-success' });
  });

  it('renders label-only placeholder keys as editable controller tiles', () => {
    const controller = key({
      slot: 0,
      actionId: null,
      label: 'Fader 1',
      icon: 'volume-up',
      executable: false,
      unavailableReason: 'placeholder',
      role: 'controller',
    });
    expect(keyClasses(controller)).toContain('key-placeholder');
    expect(keyClasses(controller)).toContain('key-controller');
    expect(keyBadge(controller)).toBeNull();
    expect(tileAriaLabel(controller)).toContain('controller');

    const view = buildDeckView(snapshot({ deck: deck({ keys: [controller] }) }), []);
    expect(view.customLayout).toBe(true);
    const cell = view.cells[0];
    expect(cell?.placeholder).toBe(true);
    expect(cell?.controller).toBe(true);
    expect(cell?.canRun).toBe(false);
    expect(cell?.title).toContain('Controller');
    expect(cell?.classes).toContain('key-placeholder');
  });

  it('marks unbound key slots as chooser placeholders rather than controllers', () => {
    const slotKey = key({
      slot: 0,
      actionId: null,
      label: 'New key 1',
      icon: 'command',
      executable: false,
      unavailableReason: 'placeholder',
    });
    expect(keyClasses(slotKey)).toContain('key-key-slot');
    expect(keyClasses(slotKey)).not.toContain('key-controller');
    expect(tileAriaLabel(slotKey)).toContain('key slot');
    const view = buildDeckView(snapshot({ deck: deck({ keys: [slotKey] }) }), []);
    expect(view.cells[0]?.placeholder).toBe(true);
    expect(view.cells[0]?.controller).toBe(false);
    expect(view.cells[0]?.title).toContain('Key slot');
  });

  it('exposes interactive swiper target and drag axis on the deck cell', () => {
    const swiper = key({
      slot: 0,
      actionId: null,
      label: 'Volume',
      icon: 'volume-up',
      executable: false,
      unavailableReason: 'placeholder',
      role: 'swiper',
      swiper: { target: 'volume', axis: 'vertical' },
    });
    const view = buildDeckView(
      snapshot({
        deck: deck({
          layout: { columns: 3, rows: 2 },
          layoutOptions: { rowHeights: [1, 1], columnWidths: [1, 1, 1], gap: 8 },
          keys: [swiper],
        }),
      }),
      [],
    );
    expect(view.customLayout).toBe(true);
    expect(view.cells[0]?.swiper).toEqual({ target: 'volume', axis: 'vertical' });
    expect(view.cells[0]?.controller).toBe(false);
    expect(view.cells[0]?.classes).toContain('key-swiper');
    expect(view.cells[0]?.title).toContain('Swiper');
  });

  it('applies explicit placement, spans, and weighted row/column tracks', () => {
    const view = buildDeckView(
      snapshot({
        deck: deck({
          layout: { columns: 3, rows: 2 },
          layoutOptions: {
            rowHeights: [2, 1],
            columnWidths: [1, 2, 1],
            gap: 10,
          },
          keys: [
            key({
              slot: 0,
              label: 'Display',
              role: 'controller',
              actionId: null,
              icon: 'monitor',
              executable: false,
              unavailableReason: 'placeholder',
              placement: { column: 0, row: 0, columnSpan: 2, rowSpan: 1 },
            }),
            key({
              slot: 2,
              label: 'Pad',
              role: 'controller',
              actionId: null,
              icon: 'star',
              executable: false,
              unavailableReason: 'placeholder',
              placement: { column: 1, row: 1, columnSpan: 1, rowSpan: 1 },
            }),
          ],
        }),
      }),
      [],
    );

    expect(view.customLayout).toBe(true);
    expect(view.columnTemplate).toBe('1fr 2fr 1fr');
    expect(view.rowTemplate).toBe('2fr 1fr');
    expect(view.gapPx).toBe(10);
    expect(view.aspectRatio).toBe('4 / 3');
    expect(view.cells[0]).toMatchObject({
      column: 0,
      row: 0,
      columnSpan: 2,
      rowSpan: 1,
      placeholder: true,
    });
    expect(view.cells[2]).toMatchObject({
      column: 1,
      row: 1,
      columnSpan: 1,
      rowSpan: 1,
    });
    expect(view.spaces.map((space) => space.slot)).toEqual([2, 3, 5]);
    expect(view.spaces[0]).toMatchObject({
      row: 0,
      column: 2,
      columnSpan: 1,
      rowSpan: 1,
    });
  });
});
