// Folder helpers: folder actions point at a folder page profile. Folder pages
// are shared profiles too, but they are opened from their folder key rather
// than listed as top-level profiles in the root deck/profile manager.

import type {
  CustomActionDto_Serialize as CustomAction,
  CustomActionStepDto_Serialize as CustomActionStep,
} from '../api/bindings';

export function folderTarget(step: CustomActionStep): string | null {
  return step.type === 'folder' ? step.profileId : null;
}

export function folderTargetForAction(
  actions: readonly CustomAction[],
  actionId: string,
): string | null {
  const action = actions.find((entry) => entry.id === actionId);
  if (!action) return null;
  for (const step of action.steps) {
    const target = folderTarget(step);
    if (target) return target;
  }
  return null;
}

export function folderProfileIds(actions: readonly CustomAction[]): Set<string> {
  const ids = new Set<string>();
  for (const action of actions) {
    for (const step of action.steps) {
      const target = folderTarget(step);
      if (target) ids.add(target);
    }
  }
  return ids;
}
