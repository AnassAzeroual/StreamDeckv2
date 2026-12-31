import { describe, expect, it } from 'vitest';
import type {
  ApplicationDto,
  CustomActionDto_Serialize as CustomAction,
  ProfileDto_Serialize as ProfileDto,
  ProfileKeyDto_Serialize as ProfileKey,
} from '../../core/api/bindings';
import {
  applicationHue,
  applicationInitials,
  buildCustomActionMap,
  buildEditorCells,
  buildResolvedActionMap,
  buildVisibleApplications,
  chooserSearchMatches,
  clearLabelsForAction,
  displayProfileForEditor,
  folderProfileId,
  folderProfileReferenced,
  folderProfileToCreate,
  initialEditorSlot,
  parseCollapsedSections,
  planLayoutChange,
  referencedActionIds,
  resolveEditorSlot,
  selectDirtyActionsToSave,
  serializeCollapsedSections,
  serverActionsFor,
  sortedCustomActions,
  storedProfileForSave,
  toggleCollapsedSection,
  type ResolvedAction,
} from './profile-editor-view';
import { layoutErrorMessage } from './profile-utils';

function key(slot: number, actionId: string | null, label: string | null = null): ProfileKey {
  return { slot, actionId, label, icon: null, color: null };
}

function profile(keys: ProfileKey[], columns = 4, rows = 4): ProfileDto {
  return {
    id: 'main',
    name: 'Main',
    layout: { columns, rows },
    keys,
    appearance: { theme: 'dark', accent: null },
  } as unknown as ProfileDto;
}

const custom: CustomAction = {
  id: 'custom.1',
  name: 'My Script',
  description: null,
  icon: 'terminal',
  color: null,
  feedback: 'momentary',
  initialActive: false,
  concurrency: 'drop',
  steps: [{ type: 'script', language: 'python', code: 'print(1)', timeoutMs: 1000, delayMs: 0 }],
} as unknown as CustomAction;

describe('profile-editor-view', () => {
  it('builds reserved, bound, unavailable and dragged cells', () => {
    const keys = new Map<number, ProfileKey>([
      [2, key(2, 'custom.1')],
      [4, key(4, 'missing')],
    ]);
    const actions = new Map<string, ResolvedAction>([
      [
        'custom.1',
        {
          id: 'custom.1',
          name: 'My Script',
          description: null,
          icon: 'terminal',
          color: null,
          feedback: 'momentary',
          enabled: true,
        },
      ],
    ]);
    const cells = buildEditorCells({
      profile: profile([...keys.values()]),
      folderPage: true,
      folderDepth: 2,
      reservedSlots: 2,
      selectedSlot: 2,
      drag: { from: 2, over: 4 },
      keyMap: keys,
      actionById: actions,
      hasCatalog: true,
    });
    expect(cells).toHaveLength(16);
    expect(cells[0]).toMatchObject({ reserved: true, label: 'Back', icon: 'arrow-left' });
    expect(cells[1]).toMatchObject({ reserved: true, isHome: true, label: 'Home', icon: 'home' });
    expect(cells[2]).toMatchObject({ label: 'My Script', icon: 'terminal', unavailable: false });
    expect(cells[2]?.classes).toContain('selected');
    expect(cells[2]?.classes).toContain('editor-cell-dragging');
    expect(cells[4]).toMatchObject({ label: 'missing', unavailable: true });
    expect(cells[4]?.classes).toContain('editor-cell-drop-target');
    expect(cells[0]?.aria).toContain('fixed in folder pages');
    expect(cells[2]?.aria).toBe('Slot 3: My Script');
  });

  it('validates grid dimensions, drops out-of-range keys and notes removals', () => {
    const keys = [key(0, 'a'), key(5, 'b')];
    const shrunk = planLayoutChange({
      keys,
      nextColumns: 2,
      nextRows: 2,
      selectedSlot: 0,
      folderPage: false,
      reservedSlots: 0,
    });
    expect(shrunk).toEqual({
      ok: true,
      columns: 2,
      rows: 2,
      keys: [keys[0]],
      removed: 1,
      selectedSlot: 0,
      note: 'Layout shrunk: 1 binding outside the new grid were removed.',
    });
    const tooWide = planLayoutChange({
      keys,
      nextColumns: 9,
      nextRows: 1,
      selectedSlot: 0,
      folderPage: false,
      reservedSlots: 0,
    });
    expect(tooWide).toEqual({ ok: false, error: layoutErrorMessage(9, 1) });
    const tooShort = planLayoutChange({
      keys,
      nextColumns: 3,
      nextRows: 0,
      selectedSlot: 0,
      folderPage: false,
      reservedSlots: 0,
    });
    expect(tooShort).toEqual({ ok: false, error: layoutErrorMessage(3, 0) });
    const fullGrid = planLayoutChange({
      keys,
      nextColumns: 8,
      nextRows: 8,
      selectedSlot: 0,
      folderPage: false,
      reservedSlots: 0,
    });
    expect(fullGrid.ok).toBe(true);
    const folderPlan = planLayoutChange({
      keys: [key(0, 'a'), key(6, 'b')],
      nextColumns: 2,
      nextRows: 2,
      selectedSlot: 0,
      folderPage: true,
      reservedSlots: 1,
    });
    expect(folderPlan).toMatchObject({ ok: true, selectedSlot: 1, removed: 1 });
  });

  it('resolves focus/initial slots around folder reservation', () => {
    expect(resolveEditorSlot(0, 9, false, 0)).toBe(0);
    expect(resolveEditorSlot(0, 9, true, 2)).toBe(2);
    expect(resolveEditorSlot(99, 9, false, 0)).toBe(8);
    expect(resolveEditorSlot(5, 0, false, 0)).toBe(0);
    expect(
      initialEditorSlot({
        focusSlot: null,
        keys: [key(3, 'a'), key(1, 'b')],
        total: 9,
        folderPage: false,
        reservedSlots: 0,
      }),
    ).toBe(1);
    expect(
      initialEditorSlot({
        focusSlot: null,
        keys: [],
        total: 9,
        folderPage: true,
        reservedSlots: 2,
      }),
    ).toBe(2);
    expect(
      initialEditorSlot({
        focusSlot: 4,
        keys: [],
        total: 9,
        folderPage: true,
        reservedSlots: 2,
      }),
    ).toBe(4);
  });

  it('translates profiles between editor display slots and stored slots', () => {
    const loaded = profile([key(0, 'a'), key(2, 'b'), key(1, null)], 3, 3);
    const display = displayProfileForEditor(loaded, true, 1);
    expect(display.keys.map((item) => item.slot)).toEqual([1, 3]);
    const stored = storedProfileForSave(display, true, 1);
    expect(stored.keys.map((item) => item.slot)).toEqual([0, 2]);
    expect(storedProfileForSave(loaded, false, 1)).toBe(loaded);
  });

  it('keeps layout-manager controller tiles in the editor draft', () => {
    const loaded = profile(
      [
        key(0, 'a'),
        {
          ...key(2, null, 'Fader 1'),
          icon: 'volume-up',
          role: 'controller',
          placement: { column: 2, row: 0, columnSpan: 1, rowSpan: 1 },
        },
      ],
      3,
      3,
    );
    const display = displayProfileForEditor(loaded, false, 0);
    expect(display.keys.map((item) => item.slot)).toEqual([0, 2]);
    expect(display.keys.find((item) => item.slot === 2)?.role).toBe('controller');
    expect(storedProfileForSave(display, false, 0).keys).toHaveLength(2);
  });

  it('merges custom/draft actions and overlays them on catalog actions', () => {
    const catalog = [
      {
        id: 'server.a',
        name: 'A',
        description: 'desc',
        icon: 'zap',
        color: null,
        feedback: 'momentary',
        enabled: true,
      },
      {
        id: 'custom.1',
        name: 'Old',
        description: null,
        icon: 'x',
        color: null,
        feedback: 'momentary',
        enabled: true,
      },
    ] as unknown as Parameters<typeof buildResolvedActionMap>[0];
    const customMap = buildCustomActionMap([custom], {
      'custom.2': { ...custom, id: 'custom.2', name: 'Draft' },
    });
    expect([...customMap.keys()].sort()).toEqual(['custom.1', 'custom.2']);
    expect(sortedCustomActions(customMap).map((entry) => entry.name)).toEqual([
      'Draft',
      'My Script',
    ]);
    const resolved = buildResolvedActionMap(catalog, customMap);
    expect(resolved.get('server.a')?.name).toBe('A');
    expect(resolved.get('custom.1')?.name).toBe('My Script');
    expect(resolved.get('custom.1')?.enabled).toBe(true);
    expect(serverActionsFor(catalog, customMap).map((entry) => entry.id)).toEqual(['server.a']);
  });

  it('parses, toggles and serializes collapsed chooser sections', () => {
    expect([...parseCollapsedSections(null)]).toEqual([]);
    expect([...parseCollapsedSections('not json')]).toEqual([]);
    expect([...parseCollapsedSections('["apps",3,"os"]')]).toEqual(['apps', 'os']);
    const toggled = toggleCollapsedSection(new Set(['apps']), 'apps');
    expect([...toggled]).toEqual([]);
    const added = toggleCollapsedSection(toggled, 'users');
    expect([...added]).toEqual(['users']);
    expect(serializeCollapsedSections(added)).toBe('["users"]');
  });

  it('selects referenced dirty actions and folder work for save/delete', () => {
    const draft = { ...custom, id: 'custom.draft' };
    const actions = selectDirtyActionsToSave(
      ['custom.1', 'custom.draft', 'custom.missing'],
      { 'custom.1': custom, 'custom.draft': draft },
      [key(0, 'custom.1'), key(1, 'server.a')],
    );
    expect(actions.map((entry) => entry.id)).toEqual(['custom.1']);
    expect([...referencedActionIds([key(0, 'a'), key(1, null)])]).toEqual(['a']);

    const folderAction = {
      ...custom,
      id: 'folder.action',
      name: 'Tools',
      steps: [{ type: 'folder', profileId: 'folder-1' }],
    } as unknown as CustomAction;
    const current = profile([], 3, 5);
    const created = folderProfileToCreate(folderAction, current, new Set(['main']));
    expect(created).toMatchObject({
      id: 'folder-1',
      name: 'Tools',
      layout: { columns: 3, rows: 5 },
      keys: [],
    });
    expect(folderProfileToCreate(folderAction, current, new Set(['folder-1']))).toBeNull();
    expect(folderProfileId(folderAction)).toBe('folder-1');
    expect(folderProfileReferenced([folderAction], 'folder-1')).toBe(true);
    expect(folderProfileReferenced([folderAction], 'folder-2')).toBe(false);

    const cleared = clearLabelsForAction(
      profile([key(0, 'custom.1', 'Mine'), key(1, 'other', 'Other')]),
      'custom.1',
    );
    expect(cleared.keys[0]?.label).toBeNull();
    expect(cleared.keys[1]?.label).toBe('Other');
  });

  it('filters installed applications with search and icon lookup', () => {
    const apps: ApplicationDto[] = [
      { name: 'Calculator', path: 'explorer.exe', args: ['shell:AppsFolder\\calc'] },
      { name: 'Notepad', path: 'C:\\notepad.exe', args: [] },
    ] as unknown as ApplicationDto[];
    const all = buildVisibleApplications(apps, '', (app) =>
      app.name === 'Calculator' ? 'data:image/png;base64,abc' : null,
    );
    expect(all).toHaveLength(2);
    expect(all[0]?.icon).toBe('data:image/png;base64,abc');
    expect(all[0]?.initials).toBe('CA');
    expect(all[1]?.icon).toBeNull();
    const filtered = buildVisibleApplications(apps, 'notepad', () => null);
    expect(filtered.map((entry) => entry.application.name)).toEqual(['Notepad']);
    expect(applicationInitials('My Script Tool')).toBe('MS');
    expect(applicationInitials('')).toBe('?');
    expect(applicationHue('same')).toBe(applicationHue('same'));
  });

  it('matches chooser search tokens across names, descriptions and paths', () => {
    expect(chooserSearchMatches('', 'anything')).toBe(true);
    expect(chooserSearchMatches('   ', 'anything')).toBe(true);
    expect(chooserSearchMatches('volume up', 'Volume Up')).toBe(true);
    expect(chooserSearchMatches('up volume', 'Volume Up')).toBe(true);
    expect(chooserSearchMatches('volume sleep', 'Volume Up')).toBe(false);
    expect(chooserSearchMatches('DEV', 'devtips')).toBe(true);
    expect(chooserSearchMatches('notepad', 'Calculator', 'C:\\Windows\\notepad.exe')).toBe(true);
    expect(chooserSearchMatches('edge', 'Notepad', null, undefined)).toBe(false);
  });
});
