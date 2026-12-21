import { describe, expect, it } from 'vitest';
import type {
  CustomActionDto_Serialize as CustomAction,
  ProfileSummaryDto,
} from '../../core/api/bindings';
import {
  PROFILE_PRESETS,
  deleteProfileUrl,
  editProfileUrl,
  isPresetLayout,
  layoutErrorMessage,
  layoutIsValid,
  presetMatches,
  rootProfiles,
} from './profile-utils';

const profiles: ProfileSummaryDto[] = [
  { id: 'main', name: 'Main', layout: { columns: 5, rows: 8 }, keyCount: 5, active: true },
  { id: 'folder-1', name: 'Folder 1', layout: { columns: 5, rows: 8 }, keyCount: 2, active: false },
];

const actions = [
  {
    id: 'folder-action',
    steps: [{ type: 'folder', profileId: 'folder-1' }],
  },
] as unknown as CustomAction[];

describe('profile list helpers', () => {
  it('excludes folder pages from the root profile list', () => {
    expect(rootProfiles(profiles, actions).map((profile) => profile.id)).toEqual(['main']);
    expect(rootProfiles(profiles, []).map((profile) => profile.id)).toEqual(['main', 'folder-1']);
  });

  it('validates grid geometry and reports shared messages', () => {
    expect(layoutIsValid(5, 8)).toBe(true);
    expect(layoutIsValid(8, 8)).toBe(true);
    expect(layoutErrorMessage(8, 8)).toBeNull();
    expect(layoutIsValid(0, 5)).toBe(false);
    expect(layoutErrorMessage(0, 5)).toBe('Grid dimensions must be at least 1×1.');
    expect(layoutIsValid(9, 1)).toBe(false);
    expect(layoutErrorMessage(9, 1)).toBe('Grid dimensions can be at most 8×8.');
    expect(layoutIsValid(4.5, 2)).toBe(false);
    expect(layoutErrorMessage(4.5, 2)).toBe('Grid dimensions must be whole numbers.');
    expect(layoutErrorMessage(1, 0)).toBe('Grid dimensions must be at least 1×1.');
  });

  it('detects presets and builds encoded routes', () => {
    expect(PROFILE_PRESETS.map((preset) => [preset.columns, preset.rows])).toEqual([
      [3, 5],
      [4, 8],
      [5, 8],
    ]);
    expect(PROFILE_PRESETS.every((preset) => preset.label.includes('keys'))).toBe(true);
    expect(presetMatches(3, 5, 3, 5)).toBe(true);
    expect(presetMatches(3, 5, 4, 8)).toBe(false);
    expect(isPresetLayout(3, 5)).toBe(true);
    expect(isPresetLayout(5, 8)).toBe(true);
    expect(isPresetLayout(2, 2)).toBe(false);
    expect(editProfileUrl('a b')).toBe('/profiles/a%20b/edit');
    expect(deleteProfileUrl('main')).toBe('/profiles/main/delete');
  });
});
