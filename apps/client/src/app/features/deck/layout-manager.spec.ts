import { ComponentFixture, TestBed } from '@angular/core/testing';
import { Router, provideRouter } from '@angular/router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ProfileDto_Serialize as ProfileDto } from '../../core/api/bindings';
import { ClientApi } from '../../core/api/client-api';
import { ClientStore } from '../../core/state/client-store';
import { ToastService } from '../../core/ui/toast';
import { LayoutManager } from './layout-manager';

function profileFixture(): ProfileDto {
  return {
    id: 'p1',
    name: 'Main',
    layout: { columns: 3, rows: 2 },
    keys: [
      {
        slot: 0,
        actionId: 'action-1',
        label: 'Hello',
        icon: null,
        color: null,
      },
      {
        slot: 2,
        actionId: null,
        label: 'Fader 1',
        icon: 'volume-up',
        color: null,
        role: 'controller',
      },
    ],
    appearance: { theme: 'midnight', accent: null },
  };
}

function customProfileFixture(): ProfileDto {
  return {
    id: 'p1',
    name: 'Studio',
    layout: { columns: 4, rows: 3 },
    keys: [
      {
        slot: 0,
        actionId: null,
        label: 'Display',
        icon: 'monitor',
        color: '#38bdf8',
        placement: { column: 0, row: 0, columnSpan: 3, rowSpan: 1 },
        role: 'controller',
      },
      {
        slot: 3,
        actionId: null,
        label: 'Knob 1',
        icon: 'settings',
        color: null,
        placement: { column: 3, row: 0, columnSpan: 1, rowSpan: 1 },
        role: 'controller',
      },
      {
        slot: 4,
        actionId: null,
        label: 'Pad 1',
        icon: 'star',
        color: null,
        placement: { column: 0, row: 1, columnSpan: 2, rowSpan: 1 },
        role: 'controller',
      },
    ],
    appearance: { theme: 'midnight', accent: null },
    layoutOptions: { rowHeights: [1, 2, 1], columnWidths: [1, 1, 1, 1], gap: 6 },
  };
}

describe('LayoutManager', () => {
  let saved: ProfileDto[];
  let api: { getProfile: ReturnType<typeof vi.fn>; saveProfile: ReturnType<typeof vi.fn> };
  let store: { refresh: ReturnType<typeof vi.fn> };
  let toast: { show: ReturnType<typeof vi.fn> };
  let router: Router;

  beforeEach(async () => {
    saved = [];
    api = {
      getProfile: vi.fn(async () => profileFixture()),
      saveProfile: vi.fn(async (profile: ProfileDto) => {
        saved.push(profile);
        return profile;
      }),
    };
    store = { refresh: vi.fn(async () => undefined) };
    toast = { show: vi.fn() };
    await TestBed.configureTestingModule({
      imports: [LayoutManager],
      providers: [
        provideRouter([]),
        { provide: ClientApi, useValue: api },
        { provide: ClientStore, useValue: store },
        { provide: ToastService, useValue: toast },
      ],
    }).compileComponents();
    router = TestBed.inject(Router);
    vi.spyOn(router, 'navigate').mockResolvedValue(true);
    vi.spyOn(router, 'navigateByUrl').mockResolvedValue(true);
  });

  afterEach(() => {
    TestBed.resetTestingModule();
  });

  async function create(): Promise<ComponentFixture<LayoutManager>> {
    const fixture = TestBed.createComponent(LayoutManager);
    fixture.componentRef.setInput('profileId', 'p1');
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
    return fixture;
  }

  function prepareGrid(root: HTMLElement, width = 300, height = 200): void {
    const canvas = root.querySelector<HTMLElement>('[data-testid="layout-canvas"]')!;
    canvas.style.padding = '0px';
    canvas.style.border = '0px';
    canvas.style.columnGap = '0px';
    canvas.style.rowGap = '0px';
    canvas.getBoundingClientRect = () =>
      ({
        left: 0,
        top: 0,
        right: width,
        bottom: height,
        width,
        height,
        x: 0,
        y: 0,
        toJSON: () => ({}),
      }) as DOMRect;
  }

  function pointer(
    target: EventTarget,
    type: string,
    x: number,
    y: number,
    pointerId = 1,
    pointerType = 'mouse',
  ): void {
    target.dispatchEvent(
      new PointerEvent(type, {
        bubbles: true,
        cancelable: true,
        pointerId,
        pointerType,
        button: 0,
        clientX: x,
        clientY: y,
      }),
    );
  }

  it('omits the header and keeps Cancel as the way back to the deck', async () => {
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;

    expect(root.querySelector('.layout-head')).toBeNull();
    expect(root.querySelector('[data-testid="layout-close"]')).toBeNull();
    expect(root.querySelector('.layout-foot')?.textContent).not.toContain('Tip:');
    expect(root.querySelector('.layout-panel')?.getAttribute('aria-label')).toBe(
      'Layout manager — Main',
    );

    const cancel = [...root.querySelectorAll<HTMLButtonElement>('button')].find(
      (button) => button.textContent?.trim() === 'Cancel',
    );
    expect(cancel).not.toBeUndefined();
    cancel!.click();
    fixture.detectChanges();
    expect(router.navigateByUrl).toHaveBeenCalledWith('/deck');
  });

  it('collapses and reopens the layout options from the toggle', async () => {
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;
    const toggle = root.querySelector<HTMLButtonElement>('[data-testid="layout-controls-toggle"]')!;
    const controls = root.querySelector<HTMLElement>('.layout-controls')!;

    expect(toggle.getAttribute('aria-expanded')).toBe('true');
    expect(controls.classList.contains('controls-collapsed')).toBe(false);
    expect(root.querySelector('[data-testid="layout-controls-meta"]')?.textContent).toContain(
      '3 × 2',
    );

    toggle.click();
    fixture.detectChanges();
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    expect(controls.classList.contains('controls-collapsed')).toBe(true);

    toggle.click();
    fixture.detectChanges();
    expect(toggle.getAttribute('aria-expanded')).toBe('true');
    expect(controls.classList.contains('controls-collapsed')).toBe(false);
  });

  it('shows the dynamic grid and adds, names, and saves a controller', async () => {
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;
    expect(root.querySelectorAll('.layout-cell')).toHaveLength(6);
    expect(root.querySelector('[data-testid="layout-counts"]')?.textContent).toContain('1 keys');
    expect(root.querySelector('[data-testid="layout-counts"]')?.textContent).toContain(
      '1 controllers',
    );

    root.querySelector<HTMLButtonElement>('[data-testid="layout-cell-1"]')!.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="layout-add-controller"]')!.click();
    fixture.detectChanges();

    const nameInput = root.querySelector<HTMLInputElement>('[data-testid="layout-name"]')!;
    expect(nameInput.value).toBe('Controller 2');
    nameInput.value = 'Knob A';
    nameInput.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();

    root.querySelector<HTMLButtonElement>('[data-testid="layout-save"]')!.click();
    await fixture.whenStable();
    fixture.detectChanges();

    expect(api.saveProfile).toHaveBeenCalledTimes(1);
    const payload = saved[0]!;
    expect(payload.layout).toEqual({ columns: 3, rows: 2 });
    expect(payload.keys.find((key) => key.slot === 1)).toMatchObject({
      actionId: null,
      label: 'Knob A',
      icon: 'volume-up',
    });
    expect(payload.keys.find((key) => key.slot === 0)?.actionId).toBe('action-1');
    expect(payload.keys.find((key) => key.slot === 2)?.label).toBe('Fader 1');
    expect(store.refresh).toHaveBeenCalledWith(true);
    expect(router.navigateByUrl).toHaveBeenCalledWith('/deck');
  });

  it('skips default tile names that are already in use', async () => {
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;

    root.querySelector<HTMLButtonElement>('[data-testid="layout-cell-2"]')!.click();
    fixture.detectChanges();
    const existing = root.querySelector<HTMLInputElement>('[data-testid="layout-name"]')!;
    existing.value = 'Controller 2';
    existing.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();

    root.querySelector<HTMLButtonElement>('[data-testid="layout-cell-1"]')!.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="layout-add-controller"]')!.click();
    fixture.detectChanges();
    expect(root.querySelector<HTMLInputElement>('[data-testid="layout-name"]')?.value).toBe(
      'Controller 3',
    );
  });

  it('saves the layout before opening the key editor and returns to the manager page', async () => {
    api.getProfile.mockResolvedValue(customProfileFixture());
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;

    root.querySelector<HTMLButtonElement>('[data-testid="layout-cell-0"]')!.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="layout-width-dec"]')!.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="layout-open-key-editor"]')!.click();
    await fixture.whenStable();
    fixture.detectChanges();

    expect(api.saveProfile).toHaveBeenCalledTimes(1);
    const savedDisplay = saved[0]!.keys.find((key) => key.slot === 0)!;
    expect(savedDisplay.placement).toEqual({
      column: 0,
      row: 0,
      columnSpan: 2,
      rowSpan: 1,
    });
    expect(router.navigate).toHaveBeenCalledWith(['/profiles', 'p1', 'edit'], {
      queryParams: { slot: 0, mode: 'edit', from: 'layout', depth: 0 },
    });
    expect(router.navigateByUrl).not.toHaveBeenCalled();
  });

  it('warns and removes tiles outside a shrunken grid', async () => {
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;
    const removeColumn = root.querySelector<HTMLButtonElement>(
      'button[aria-label="Remove a column"]',
    )!;
    removeColumn.click();
    fixture.detectChanges();
    expect(root.querySelector('[data-testid="layout-columns"]')?.textContent).toContain('2');
    expect(root.querySelector('.layout-note')?.textContent).toContain('1 tile');
    expect(root.querySelectorAll('.layout-cell')).toHaveLength(4);

    removeColumn.click();
    fixture.detectChanges();
    expect(root.querySelector('[data-testid="layout-columns"]')?.textContent).toContain('1');
    expect(root.querySelector('.layout-note')).toBeNull();
    expect(root.querySelectorAll('.layout-cell')).toHaveLength(2);
  });

  it('edits spans, row heights, column widths and gap for a custom layout', async () => {
    api.getProfile.mockResolvedValue(customProfileFixture());
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;

    expect(root.querySelectorAll('.layout-cell')).toHaveLength(9);
    expect(root.querySelector('[data-testid="layout-counts"]')?.textContent).toContain(
      '3 controllers',
    );
    expect(root.querySelector('[data-testid="layout-gap"]')?.textContent).toContain('6px');
    const display = root.querySelector<HTMLButtonElement>('[data-testid="layout-cell-0"]')!;
    expect(display.style.gridColumn).toBe('1 / span 3');
    expect(display.textContent).toContain('Display');
    display.click();
    fixture.detectChanges();
    expect(root.querySelector('[data-testid="layout-item-width"]')?.textContent).toContain('3');
    expect(root.querySelector('[data-testid="layout-row-weight"]')?.textContent).toContain('1×');

    root.querySelector<HTMLButtonElement>('[data-testid="layout-width-dec"]')!.click();
    root.querySelector<HTMLButtonElement>('[data-testid="layout-row-height-inc"]')!.click();
    root.querySelector<HTMLButtonElement>('[data-testid="layout-col-width-inc"]')!.click();
    root.querySelector<HTMLButtonElement>('button[aria-label="Increase gap"]')!.click();
    fixture.detectChanges();

    expect(root.querySelector('[data-testid="layout-item-width"]')?.textContent).toContain('2');
    expect(root.querySelector('[data-testid="layout-row-weight"]')?.textContent).toContain('2×');
    expect(root.querySelector('[data-testid="layout-column-weight"]')?.textContent).toContain('2×');

    root.querySelector<HTMLButtonElement>('[data-testid="layout-save"]')!.click();
    await fixture.whenStable();
    fixture.detectChanges();

    expect(api.saveProfile).toHaveBeenCalledTimes(1);
    const payload = saved[0]!;
    expect(payload.layout).toEqual({ columns: 4, rows: 3 });
    expect(payload.layoutOptions).toEqual({
      rowHeights: [2, 2, 1],
      columnWidths: [2, 1, 1, 1],
      gap: 7,
    });
    const outgoing = payload.keys.find((key) => key.slot === 0)!;
    expect(outgoing.label).toBe('Display');
    expect(outgoing.role).toBe('controller');
    expect(outgoing.placement).toEqual({
      column: 0,
      row: 0,
      columnSpan: 2,
      rowSpan: 1,
    });
    expect(payload.keys).toHaveLength(3);
  });

  it('moves a tile and rejects moving it onto another tile', async () => {
    api.getProfile.mockResolvedValue(customProfileFixture());
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;

    root.querySelector<HTMLButtonElement>('[data-testid="layout-cell-3"]')!.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="layout-move-down"]')!.click();
    fixture.detectChanges();
    expect(root.querySelector('[data-testid="layout-item-row"]')?.textContent).toContain('2');
    expect(root.querySelector('[data-testid="layout-cell-7"]')).not.toBeNull();

    root.querySelector<HTMLButtonElement>('[data-testid="layout-cell-4"]')!.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="layout-move-up"]')!.click();
    fixture.detectChanges();
    expect(root.querySelector('.layout-error')?.textContent).toContain('already occupied');
    expect(root.querySelector('[data-testid="layout-item-row"]')?.textContent).toContain('2');
  });

  it('moves Remove to a top-right X and keeps Open key editor as the primary action', async () => {
    api.getProfile.mockResolvedValue(customProfileFixture());
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;

    root.querySelector<HTMLButtonElement>('[data-testid="layout-cell-0"]')!.click();
    fixture.detectChanges();

    const remove = root.querySelector<HTMLButtonElement>('[data-testid="layout-remove"]')!;
    expect(remove.getAttribute('aria-label')).toBe('Remove tile');
    expect(remove.closest('.inspector-head')).not.toBeNull();

    const actions = root.querySelector('.inspector-actions')!;
    expect(actions.textContent).toContain('Open key editor');
    expect(actions.textContent).not.toContain('Remove');
    expect(actions.querySelector('.key-editor-button')).not.toBeNull();
    expect(actions.querySelector('button')?.textContent?.trim()).toBe('Open key editor');
    expect(actions.querySelector('.key-editor-reflection')).not.toBeNull();
    expect(actions.querySelector('.key-editor-reflection')?.textContent?.trim()).toBe('');
    expect(actions.querySelector('.key-editor-reflection app-icon')).toBeNull();

    remove.click();
    fixture.detectChanges();
    expect(root.querySelector('[data-testid="layout-counts"]')?.textContent).toContain(
      '2 controllers',
    );
  });

  it('adds a swiper, configures target and axis, and saves the swiper config', async () => {
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;

    root.querySelector<HTMLButtonElement>('[data-testid="layout-cell-1"]')!.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="layout-add-swiper"]')!.click();
    fixture.detectChanges();

    expect(root.querySelector('[data-testid="layout-counts"]')?.textContent).toContain('1 swipers');
    expect(root.querySelector('[data-testid="layout-swiper-config"]')).not.toBeNull();
    expect(root.querySelector('[data-testid="layout-open-key-editor"]')).toBeNull();
    const nameInput = root.querySelector<HTMLInputElement>('[data-testid="layout-name"]')!;
    expect(nameInput.value).toBe('Volume');
    root
      .querySelector<HTMLButtonElement>('[data-testid="layout-swiper-target-brightness"]')!
      .click();
    fixture.detectChanges();
    expect(nameInput.value).toBe('Brightness');
    nameInput.value = 'Brightness swiper';
    nameInput.dispatchEvent(new Event('input', { bubbles: true }));
    root.querySelector<HTMLButtonElement>('[data-testid="layout-swiper-axis-horizontal"]')!.click();
    fixture.detectChanges();

    root.querySelector<HTMLButtonElement>('[data-testid="layout-save"]')!.click();
    await fixture.whenStable();
    fixture.detectChanges();

    const payload = saved[0]!;
    const swiper = payload.keys.find((key) => key.label === 'Brightness swiper')!;
    expect(swiper).toMatchObject({
      actionId: null,
      role: 'swiper',
      icon: 'lightbulb',
      placement: { column: 1, row: 0, columnSpan: 1, rowSpan: 1 },
      swiper: { target: 'brightness', axis: 'horizontal' },
    });
    expect(swiper.slot).toBe(1);
    expect(router.navigateByUrl).toHaveBeenCalledWith('/deck');
  });

  it('renames a controller converted to a swiper after its feature target', async () => {
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;

    root.querySelector<HTMLButtonElement>('[data-testid="layout-cell-2"]')!.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="layout-kind-swiper"]')!.click();
    fixture.detectChanges();

    const nameInput = root.querySelector<HTMLInputElement>('[data-testid="layout-name"]')!;
    expect(nameInput.value).toBe('Volume');
    root
      .querySelector<HTMLButtonElement>('[data-testid="layout-swiper-target-brightness"]')!
      .click();
    fixture.detectChanges();
    expect(nameInput.value).toBe('Brightness');
    root.querySelector<HTMLButtonElement>('[data-testid="layout-swiper-target-volume"]')!.click();
    fixture.detectChanges();
    expect(nameInput.value).toBe('Volume');
  });

  it('saves icon edits made on several controllers in one session', async () => {
    api.getProfile.mockResolvedValueOnce(customProfileFixture());
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;

    for (const slot of [0, 3, 4]) {
      root.querySelector<HTMLButtonElement>(`[data-testid="layout-cell-${slot}"]`)!.click();
      fixture.detectChanges();
      const icon = root.querySelector<HTMLSelectElement>('[data-testid="layout-icon"]')!;
      icon.value = 'fader';
      icon.dispatchEvent(new Event('change', { bubbles: true }));
      fixture.detectChanges();
    }

    root.querySelector<HTMLButtonElement>('[data-testid="layout-save"]')!.click();
    await fixture.whenStable();
    fixture.detectChanges();

    const payload = saved[0]!;
    for (const slot of [0, 3, 4]) {
      expect(payload.keys.find((key) => key.slot === slot)?.icon).toBe('fader');
    }
  });

  it('creates a merged controller tile by dragging across empty cells', async () => {
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;
    prepareGrid(root);
    const canvas = root.querySelector<HTMLElement>('[data-testid="layout-canvas"]')!;
    const start = root.querySelector<HTMLButtonElement>('[data-testid="layout-cell-1"]')!;

    // Start at row 0 / column 1 and drag down one cell: a 1 × 2 selection.
    pointer(start, 'pointerdown', 150, 50);
    pointer(canvas, 'pointermove', 150, 150);
    fixture.detectChanges();
    expect(root.querySelector('[data-testid="layout-drag-preview"]')?.textContent).toContain(
      '1 × 2',
    );
    pointer(canvas, 'pointerup', 150, 150);
    fixture.detectChanges();

    const dialog = root.querySelector<HTMLElement>('[data-testid="layout-create-dialog"]')!;
    expect(dialog).not.toBeNull();
    expect(dialog.textContent).toContain('New 1 × 2 tile');
    expect(dialog.querySelector('[data-testid="layout-create-key"]')).not.toBeNull();
    expect(dialog.querySelector('[data-testid="layout-create-controller"]')).not.toBeNull();
    expect(dialog.querySelector('[data-testid="layout-create-swiper"]')).not.toBeNull();

    dialog.querySelector<HTMLButtonElement>('[data-testid="layout-create-controller"]')!.click();
    fixture.detectChanges();

    expect(root.querySelector('[data-testid="layout-create-dialog"]')).toBeNull();
    expect(root.querySelector<HTMLInputElement>('[data-testid="layout-name"]')?.value).toBe(
      'Controller 2',
    );
    const merged = root.querySelector<HTMLButtonElement>('[data-testid="layout-cell-1"]')!;
    expect(merged.getAttribute('aria-label')).toContain(
      'controller, column 2, row 1, 1 by 2 cells',
    );
    expect(root.querySelector('[data-testid="layout-counts"]')?.textContent).toContain(
      '2 controllers',
    );

    root.querySelector<HTMLButtonElement>('[data-testid="layout-save"]')!.click();
    await fixture.whenStable();
    const created = saved[0]!.keys.find((key) => key.label === 'Controller 2')!;
    expect(created).toMatchObject({
      slot: 1,
      role: 'controller',
      placement: { column: 1, row: 0, columnSpan: 1, rowSpan: 2 },
    });
  });

  it('creates a merged key slot from a drag and lets you choose its kind', async () => {
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;
    prepareGrid(root);
    const canvas = root.querySelector<HTMLElement>('[data-testid="layout-canvas"]')!;
    const start = root.querySelector<HTMLButtonElement>('[data-testid="layout-cell-3"]')!;

    // Row 1 / column 0 → row 1 / column 1: a 2 × 1 selection.
    pointer(start, 'pointerdown', 50, 150);
    pointer(canvas, 'pointermove', 150, 150);
    pointer(canvas, 'pointerup', 150, 150);
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="layout-create-key"]')!.click();
    fixture.detectChanges();

    expect(root.querySelector<HTMLInputElement>('[data-testid="layout-name"]')?.value).toBe(
      'New key 1',
    );
    expect(root.querySelector('[data-testid="layout-counts"]')?.textContent).toContain('2 keys');
    root.querySelector<HTMLButtonElement>('[data-testid="layout-save"]')!.click();
    await fixture.whenStable();
    const created = saved[0]!.keys.find((key) => key.label === 'New key 1')!;
    expect(created).toMatchObject({
      slot: 3,
      actionId: null,
      placement: { column: 0, row: 1, columnSpan: 2, rowSpan: 1 },
    });
    expect(created.role).toBeUndefined();
  });

  it('rejects a drag selection that would overlap an occupied tile', async () => {
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;
    prepareGrid(root);
    const canvas = root.querySelector<HTMLElement>('[data-testid="layout-canvas"]')!;
    const start = root.querySelector<HTMLButtonElement>('[data-testid="layout-cell-1"]')!;

    // Start on an empty cell and drag over the controller at row 0 / column 2.
    pointer(start, 'pointerdown', 150, 50);
    pointer(canvas, 'pointermove', 250, 50);
    fixture.detectChanges();
    expect(root.querySelector('[data-testid="layout-drag-preview"]')?.classList).toContain(
      'invalid',
    );
    pointer(canvas, 'pointerup', 250, 50);
    fixture.detectChanges();

    expect(root.querySelector('[data-testid="layout-create-dialog"]')).toBeNull();
    expect(root.querySelector('.layout-error')?.textContent).toContain('overlaps');
    expect(root.querySelector('[data-testid="layout-counts"]')?.textContent).toContain('1 keys');
    expect(root.querySelector('[data-testid="layout-counts"]')?.textContent).toContain(
      '1 controllers',
    );
    expect(root.querySelectorAll('.layout-cell.occupied')).toHaveLength(2);
  });

  it('resizes a tile by dragging its corner handle', async () => {
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;
    prepareGrid(root);
    const canvas = root.querySelector<HTMLElement>('[data-testid="layout-canvas"]')!;
    const corner = root.querySelector<HTMLElement>('[data-testid="layout-resize-0-se"]')!;

    pointer(corner, 'pointerdown', 50, 50);
    pointer(canvas, 'pointermove', 150, 150);
    fixture.detectChanges();
    expect(root.querySelector('[data-testid="layout-drag-preview"]')?.textContent).toContain(
      '2 × 2',
    );
    pointer(canvas, 'pointerup', 150, 150);
    fixture.detectChanges();
    expect(
      root
        .querySelector<HTMLButtonElement>('[data-testid="layout-cell-0"]')
        ?.getAttribute('aria-label'),
    ).toContain('2 by 2 cells');

    root.querySelector<HTMLButtonElement>('[data-testid="layout-save"]')!.click();
    await fixture.whenStable();
    const hello = saved[0]!.keys.find((key) => key.label === 'Hello')!;
    expect(hello.placement).toEqual({ column: 0, row: 0, columnSpan: 2, rowSpan: 2 });
  });

  it('moves a tile to another grid cell by dragging it', async () => {
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;
    prepareGrid(root);
    const canvas = root.querySelector<HTMLElement>('[data-testid="layout-canvas"]')!;
    const tile = root.querySelector<HTMLButtonElement>('[data-testid="layout-cell-0"]')!;

    pointer(tile, 'pointerdown', 50, 50);
    pointer(canvas, 'pointermove', 150, 150);
    pointer(canvas, 'pointerup', 150, 150);
    fixture.detectChanges();
    expect(root.querySelector<HTMLInputElement>('[data-testid="layout-name"]')?.value).toBe(
      'Hello',
    );
    const moved = root.querySelector<HTMLButtonElement>('[data-testid="layout-cell-4"]')!;
    expect(moved.getAttribute('aria-label')).toContain('column 2, row 2, 1 by 1 cells');

    root.querySelector<HTMLButtonElement>('[data-testid="layout-save"]')!.click();
    await fixture.whenStable();
    const hello = saved[0]!.keys.find((key) => key.label === 'Hello')!;
    expect(hello).toMatchObject({
      slot: 4,
      placement: { column: 1, row: 1, columnSpan: 1, rowSpan: 1 },
    });
  });

  it('leaves vertical touch swipes for scrolling while horizontal touch drags still work', async () => {
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;
    prepareGrid(root);
    const canvas = root.querySelector<HTMLElement>('[data-testid="layout-canvas"]')!;
    const tile = root.querySelector<HTMLButtonElement>('[data-testid="layout-cell-0"]')!;

    // A vertical touch swipe must not start a tile move or show a drag preview.
    pointer(tile, 'pointerdown', 50, 50, 1, 'touch');
    pointer(canvas, 'pointermove', 50, 150, 1, 'touch');
    fixture.detectChanges();
    expect(root.querySelector('[data-testid="layout-drag-preview"]')).toBeNull();
    pointer(canvas, 'pointerup', 50, 150, 1, 'touch');
    fixture.detectChanges();
    expect(root.querySelector('[data-testid="layout-cell-0"]')).not.toBeNull();
    expect(root.querySelector('[data-testid="layout-name"]')).toBeNull();

    // A clearly horizontal touch drag still moves the tile.
    pointer(tile, 'pointerdown', 50, 50, 2, 'touch');
    pointer(canvas, 'pointermove', 150, 50, 2, 'touch');
    fixture.detectChanges();
    expect(root.querySelector('[data-testid="layout-drag-preview"]')?.textContent).toContain(
      '1 × 1',
    );
    pointer(canvas, 'pointerup', 150, 50, 2, 'touch');
    fixture.detectChanges();
    expect(root.querySelector('[data-testid="layout-cell-1"]')).not.toBeNull();
  });

  it('applies the RØDECaster-style studio template with spans and weighted rows', async () => {
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;

    root.querySelector<HTMLButtonElement>('[data-testid="layout-studio-template"]')!.click();
    fixture.detectChanges();

    expect(root.querySelector('[data-testid="layout-columns"]')?.textContent).toContain('8');
    expect(root.querySelector('[data-testid="layout-rows"]')?.textContent).toContain('7');
    expect(root.querySelector('[data-testid="layout-counts"]')?.textContent).toContain('1 keys');
    expect(root.querySelector('[data-testid="layout-counts"]')?.textContent).toContain(
      '24 controllers',
    );
    expect(root.querySelector('[data-testid="layout-counts"]')?.textContent).toContain('8 spaces');
    expect(root.querySelectorAll('.layout-cell')).toHaveLength(33);

    const display = root.querySelector<HTMLButtonElement>('[data-testid="layout-cell-0"]')!;
    expect(display.style.gridColumn).toBe('1 / span 4');
    // The existing "Hello" action key is moved into the template, not replaced.
    expect(display.textContent).toContain('Hello');
    display.click();
    fixture.detectChanges();
    expect(root.querySelector('[data-testid="layout-row-weight"]')?.textContent).toContain('2×');

    root.querySelector<HTMLButtonElement>('[data-testid="layout-save"]')!.click();
    await fixture.whenStable();
    fixture.detectChanges();

    const payload = saved[0]!;
    expect(payload.layout).toEqual({ columns: 8, rows: 7 });
    expect(payload.layoutOptions).toEqual({
      rowHeights: [2, 2, 2, 1, 3, 3, 2],
      columnWidths: [1, 1, 1, 1, 1, 1, 1, 1],
      gap: 8,
    });
    expect(payload.keys).toHaveLength(25);
    const hello = payload.keys.find((key) => key.actionId === 'action-1')!;
    expect(hello.label).toBe('Hello');
    expect(hello.placement).toEqual({ column: 0, row: 0, columnSpan: 4, rowSpan: 1 });
    expect(hello.role).toBeUndefined();
    expect(payload.keys.find((key) => key.label === 'Hello')?.actionId).toBe('action-1');
    const fader = payload.keys.find((key) => key.label === 'Fader 1')!;
    expect(fader.role).toBe('controller');
    expect(fader.icon).toBe('volume-up');
    expect(fader.placement).toEqual({
      column: 0,
      row: 4,
      columnSpan: 2,
      rowSpan: 2,
    });
  });

  it('keeps extra existing keys in spacer cells instead of dropping them', async () => {
    const many: ProfileDto = {
      id: 'p1',
      name: 'Many',
      layout: { columns: 6, rows: 5 },
      keys: Array.from({ length: 26 }, (_, index) => ({
        slot: index,
        actionId: null,
        label: `Key ${index + 1}`,
        icon: 'star',
        color: null,
        role: 'controller' as const,
      })),
      appearance: { theme: 'midnight', accent: null },
    };
    api.getProfile.mockResolvedValue(many);
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;

    root.querySelector<HTMLButtonElement>('[data-testid="layout-studio-template"]')!.click();
    fixture.detectChanges();

    expect(root.querySelector('[data-testid="layout-rows"]')?.textContent).toContain('7');
    expect(root.querySelector('[data-testid="layout-counts"]')?.textContent).toContain(
      '26 controllers',
    );
    expect(root.querySelector('[data-testid="layout-counts"]')?.textContent).toContain('7 spaces');
    expect(root.querySelectorAll('.layout-cell')).toHaveLength(33);
    expect(root.querySelector('[data-testid="layout-cell-24"]')?.textContent).toContain('Key 26');
    expect(root.querySelector('.layout-note')?.textContent).toContain('kept all 26 existing tiles');
    expect(root.querySelector('.layout-note')?.textContent).toContain('extra tile moved');

    root.querySelector<HTMLButtonElement>('[data-testid="layout-save"]')!.click();
    await fixture.whenStable();
    fixture.detectChanges();

    const payload = saved[0]!;
    expect(payload.keys).toHaveLength(26);
    expect(payload.keys.map((key) => key.label)).toContain('Key 26');
    const extra = payload.keys.find((key) => key.label === 'Key 26')!;
    expect(extra.placement).toEqual({ column: 0, row: 3, columnSpan: 1, rowSpan: 1 });
    expect(payload.layout).toEqual({ columns: 8, rows: 7 });
  });
});
