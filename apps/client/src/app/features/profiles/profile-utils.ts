// Shared profile-list helpers (root decks exclude folder pages) and layout
// presets used by the Profiles and Profile Editor pages.

import type {
  CustomActionDto_Serialize as CustomAction,
  ProfileSummaryDto,
} from '../../core/api/bindings';
import { folderProfileIds } from '../../core/state/folders';

export const PROFILE_PRESETS = [
  { label: '15 keys · 3×5', columns: 3, rows: 5 },
  { label: '32 keys · 4×8', columns: 4, rows: 8 },
  { label: '40 keys · 5×8', columns: 5, rows: 8 },
] as const;

export const MIN_GRID = 1;
export const MAX_GRID = 8;
export const MAX_KEYS = 64;
export const PROFILE_NAME_MAX = 48;

/** Top-level decks only; folder pages are edited from inside their folder. */
export function rootProfiles(
  profiles: readonly ProfileSummaryDto[],
  customActions: readonly CustomAction[],
): ProfileSummaryDto[] {
  const folderIds = folderProfileIds(customActions);
  return profiles.filter((profile) => !folderIds.has(profile.id));
}

/** Human-readable validation error for a grid layout, or null when valid. */
export function layoutErrorMessage(columns: number, rows: number): string | null {
  if (!Number.isInteger(columns) || !Number.isInteger(rows)) {
    return 'Grid dimensions must be whole numbers.';
  }
  if (columns < MIN_GRID || rows < MIN_GRID) {
    return `Grid dimensions must be at least ${MIN_GRID}×${MIN_GRID}.`;
  }
  if (columns > MAX_GRID || rows > MAX_GRID) {
    return `Grid dimensions can be at most ${MAX_GRID}×${MAX_GRID}.`;
  }
  if (columns * rows > MAX_KEYS) {
    return `A profile can hold at most ${MAX_KEYS} keys.`;
  }
  return null;
}

export function layoutIsValid(columns: number, rows: number): boolean {
  return layoutErrorMessage(columns, rows) === null;
}

export function presetMatches(
  columns: number,
  rows: number,
  presetColumns: number,
  presetRows: number,
): boolean {
  return columns === presetColumns && rows === presetRows;
}

export function isPresetLayout(columns: number, rows: number): boolean {
  return PROFILE_PRESETS.some((preset) =>
    presetMatches(columns, rows, preset.columns, preset.rows),
  );
}

export function editProfileUrl(profileId: string): string {
  return `/profiles/${encodeURIComponent(profileId)}/edit`;
}

export function deleteProfileUrl(profileId: string): string {
  return `/profiles/${encodeURIComponent(profileId)}/delete`;
}
