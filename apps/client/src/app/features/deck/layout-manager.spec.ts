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
