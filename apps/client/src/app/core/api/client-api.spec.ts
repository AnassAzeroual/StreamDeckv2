import { describe, expect, it, vi } from 'vitest';
import {
  commands,
  type CustomActionDto_Deserialize,
  type CustomActionDto_Serialize,
  type ProfileDto_Deserialize,
  type ProfileDto_Serialize,
} from './bindings';
import { ClientApi, customActionSaveInput, profileSaveInput } from './client-api';

const profile: ProfileDto_Serialize = {
  id: 'main',
  name: 'Main',
  layout: { columns: 3, rows: 5 },
  keys: [{ slot: 0, actionId: 'custom.1', label: null, icon: null, color: '#38bdf8' }],
  appearance: { theme: 'midnight', accent: null },
};

const action: CustomActionDto_Serialize = {
  id: 'custom.1',
  name: 'Launch',
  description: null,
  icon: 'terminal',
  color: null,
  feedback: 'momentary',
  initialActive: false,
  concurrency: 'drop',
  steps: [
    { type: 'script', language: 'python', code: 'print(1)', timeoutMs: 1000, delayMs: 25 },
    { type: 'hotkey', key: 'Ctrl+C', delayMs: 0 },
    { type: 'text', text: 'hello', delayMs: 0 },
    { type: 'open_url', url: 'https://example.com', delayMs: 0 },
    { type: 'launch', target: 'notepad.exe', args: ['a'], delayMs: 0 },
    { type: 'wait', ms: 500 },
    { type: 'switch_profile', profileId: 'p2', delayMs: 0 },
    { type: 'folder', profileId: 'folder-1' },
  ],
};

describe('ClientApi save mappings', () => {
  it('maps a serialized profile into the command input shape unchanged', () => {
    expect(profileSaveInput(profile)).toEqual(profile);
  });

  it('preserves per-key appearance overrides when saving a profile', () => {
    const styled: ProfileDto_Serialize = {
      ...profile,
      keys: [
        {
          ...profile.keys[0]!,
          appearance: {
            backgroundColor: '#102030',
            backgroundImage: 'stars',
            backgroundAnimation: 'drift',
            textColor: '#f8fafc',
            textFont: 'mono',
            textSize: 'large',
            textAlign: 'left',
            textValign: 'top',
          },
        },
      ],
    };
    expect(profileSaveInput(styled)).toEqual(styled);
  });

  it('preserves placement, controller role, and row/column sizing when saving', () => {
    const custom: ProfileDto_Serialize = {
      ...profile,
      layoutOptions: {
        rowHeights: [2, 1, 1],
        columnWidths: [1, 2, 1, 1, 1],
        gap: 10,
      },
      keys: [
        {
          ...profile.keys[0]!,
          placement: { column: 0, row: 0, columnSpan: 2, rowSpan: 1 },
          role: 'controller',
        },
      ],
    };
    expect(profileSaveInput(custom)).toEqual(custom);
  });

  it('preserves swiper target and drag axis when saving', () => {
    const custom: ProfileDto_Serialize = {
      ...profile,
      keys: [
        {
          ...profile.keys[0]!,
          actionId: null,
          label: 'Brightness',
          icon: 'lightbulb',
          role: 'swiper',
          swiper: { target: 'brightness', axis: 'horizontal' },
        },
      ],
    };
    expect(profileSaveInput(custom)).toEqual(custom);
  });

  it('fills omitted optional profile fields from a sparse input', () => {
    const sparse: ProfileDto_Deserialize = {
      id: 'sparse',
      name: 'Sparse',
      layout: { columns: 2, rows: 2 },
      keys: [{ slot: 3 }],
      appearance: { theme: 'daylight' },
    };

    expect(profileSaveInput(sparse)).toEqual({
      id: 'sparse',
      name: 'Sparse',
      layout: { columns: 2, rows: 2 },
      keys: [{ slot: 3, actionId: null, label: null, icon: null, color: null }],
      appearance: { theme: 'daylight', accent: null },
    });
  });

  it('maps a serialized custom action into the command input shape unchanged', () => {
    expect(customActionSaveInput(action)).toEqual(action);
  });

  it('fills defaults for sparse custom-action steps', () => {
    const sparse: CustomActionDto_Deserialize = {
      id: 'custom.2',
      name: 'Sparse',
      icon: 'zap',
      feedback: 'toggle',
      initialActive: true,
      concurrency: 'queue',
      steps: [
        { type: 'script', language: 'bash', code: 'echo hi' },
        { type: 'hotkey', key: 'Ctrl+C' },
        { type: 'text', text: 'hi' },
        { type: 'open_url', url: 'https://example.com' },
        { type: 'launch', target: 'notepad.exe' },
        { type: 'wait', ms: 10 },
        { type: 'switch_profile', profileId: 'p2' },
        { type: 'folder', profileId: 'folder-1' },
      ],
    };

    expect(customActionSaveInput(sparse)).toEqual({
      id: 'custom.2',
      name: 'Sparse',
      description: null,
      icon: 'zap',
      color: null,
      feedback: 'toggle',
      initialActive: true,
      concurrency: 'queue',
      steps: [
        {
          type: 'script',
          language: 'bash',
          code: 'echo hi',
          timeoutMs: null,
          delayMs: 0,
        },
        { type: 'hotkey', key: 'Ctrl+C', delayMs: 0 },
        { type: 'text', text: 'hi', delayMs: 0 },
        { type: 'open_url', url: 'https://example.com', delayMs: 0 },
        { type: 'launch', target: 'notepad.exe', args: [], delayMs: 0 },
        { type: 'wait', ms: 10 },
        { type: 'switch_profile', profileId: 'p2', delayMs: 0 },
        { type: 'folder', profileId: 'folder-1' },
      ],
    });
  });

  it('preserves the selected wait presentation style when saving a custom action', () => {
    const styled: CustomActionDto_Serialize = {
      ...action,
      steps: [{ type: 'wait', ms: 30_000, style: 'ring' }],
    };

    expect(customActionSaveInput(styled)).toEqual({
      ...styled,
      steps: [{ type: 'wait', ms: 30_000, style: 'ring' }],
    });
  });

  it('preserves the repeat interval when saving a repeating custom action', () => {
    const repeating: CustomActionDto_Serialize = {
      ...action,
      repeatAfterMs: 6000,
    };

    expect(customActionSaveInput(repeating)).toEqual(repeating);
  });

  it('preserves the animation preset when saving a custom action', () => {
    const animated: CustomActionDto_Serialize = { ...action, animation: 'flip' };
    expect(customActionSaveInput(animated)).toEqual(animated);
  });

  it('omits repeatAfterMs when repeating is disabled', () => {
    expect(customActionSaveInput(action)).not.toHaveProperty('repeatAfterMs');
  });

  it('forwards mapped payloads to the IPC commands and unwraps results', async () => {
    const saveProfile = vi
      .spyOn(commands, 'saveProfile')
      .mockResolvedValue({ status: 'ok', data: profile });
    const saveCustomAction = vi
      .spyOn(commands, 'saveCustomAction')
      .mockResolvedValue({ status: 'ok', data: action });
    const api = new ClientApi();
    try {
      await expect(api.saveProfile(profile)).resolves.toEqual(profile);
      expect(saveProfile).toHaveBeenCalledWith(profileSaveInput(profile));

      await expect(api.saveCustomAction(action)).resolves.toEqual(action);
      expect(saveCustomAction).toHaveBeenCalledWith(customActionSaveInput(action));
    } finally {
      saveProfile.mockRestore();
      saveCustomAction.mockRestore();
    }
  });
});
