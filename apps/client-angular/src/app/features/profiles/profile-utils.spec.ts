import { describe, expect, it } from 'vitest';
import type {
  CustomActionDto_Serialize as CustomAction,
  ProfileSummaryDto,
} from '../../core/api/bindings';
import {
  deleteProfileUrl,
  editProfileUrl,
  isPresetLayout,
  layoutIsValid,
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

  it('validates grid geometry', () => {
    expect(layoutIsValid(5, 8)).toBe(true);
    expect(layoutIsValid(8, 8)).toBe(true);
    expect(layoutIsValid(0, 5)).toBe(false);
    expect(layoutIsValid(9, 1)).toBe(false);
    expect(layoutIsValid(4.5, 2)).toBe(false);
  });

  it('detects presets and builds encoded routes', () => {
    expect(isPresetLayout(3, 5)).toBe(true);
    expect(isPresetLayout(5, 8)).toBe(true);
    expect(isPresetLayout(2, 2)).toBe(false);
    expect(editProfileUrl('a b')).toBe('/profiles/a%20b/edit');
    expect(deleteProfileUrl('main')).toBe('/profiles/main/delete');
  });
});
