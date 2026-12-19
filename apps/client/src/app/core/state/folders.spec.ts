import { describe, expect, it } from 'vitest';
import type { CustomActionDto_Serialize as CustomAction } from '../api/bindings';
import { folderProfileIds, folderTargetForAction } from './folders';

const actions = [
  {
    id: 'folder-action',
    name: 'Tools',
    description: null,
    icon: 'folder',
    color: null,
    feedback: 'momentary',
    concurrency: 'drop',
    initialActive: false,
    steps: [{ type: 'folder', profileId: 'folder-profile' }],
  },
  {
    id: 'script-action',
    name: 'Script',
    description: null,
    icon: 'terminal',
    color: null,
    feedback: 'momentary',
    concurrency: 'drop',
    initialActive: false,
    steps: [{ type: 'script', language: 'python', code: 'print(1)', timeoutMs: 1000, delayMs: 0 }],
  },
] as unknown as CustomAction[];

describe('folder helpers', () => {
  it('finds the target profile for a folder action', () => {
    expect(folderTargetForAction(actions, 'folder-action')).toBe('folder-profile');
    expect(folderTargetForAction(actions, 'script-action')).toBeNull();
    expect(folderTargetForAction(actions, 'missing')).toBeNull();
  });

  it('collects all folder profile ids', () => {
    expect([...folderProfileIds(actions)]).toEqual(['folder-profile']);
  });
});
