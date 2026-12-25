import { describe, expect, it } from 'vitest';
import type { ProfileSummaryDto } from '../../core/api/bindings';
import {
  CREATE_GROUPS,
  STEP_TYPES,
  createApplicationTemplate,
  createSystemActionTemplate,
  createTemplate,
  createTimerTemplate,
  DEFAULT_TIMER_MS,
  createUserActionTemplate,
  createUserToggleTemplate,
  defaultStep,
  defaultScriptLanguage,
  emptyKey,
  formatDelayDuration,
  parseNumber,
  scriptLanguageAvailable,
  totalDelayMs,
  withAutoDelayName,
} from './action-model';

const profiles: ProfileSummaryDto[] = [
  { id: 'main', name: 'Main', layout: { columns: 5, rows: 8 }, keyCount: 1, active: true },
];

describe('action model', () => {
  it('offers the seven step types plus templates', () => {
    expect(STEP_TYPES.map((type) => type.value)).toEqual([
      'script',
      'hotkey',
      'text',
      'open_url',
      'launch',
      'wait',
      'switch_profile',
    ]);
    expect(CREATE_GROUPS.flatMap((group) => group.options.map((option) => option.kind))).toContain(
      'folder',
    );
    expect(CREATE_GROUPS.flatMap((group) => group.options.map((option) => option.kind))).toContain(
      'media_playpause',
    );
  });

  it('builds sensible default steps', () => {
    expect(defaultStep('script', profiles)).toMatchObject({
      type: 'script',
      language: 'python',
      timeoutMs: 15000,
    });
    expect(defaultStep('hotkey', profiles)).toEqual({
      type: 'hotkey',
      key: 'ctrl+shift+s',
      delayMs: 0,
    });
    expect(defaultStep('launch', profiles)).toEqual({
      type: 'launch',
      target: 'notepad.exe',
      args: [],
      delayMs: 0,
    });
    expect(defaultStep('switch_profile', profiles)).toMatchObject({ profileId: 'main' });
    expect(defaultStep('wait', profiles)).toEqual({ type: 'wait', ms: 500 });
  });

  it('creates templates for each create kind', () => {
    const script = createTemplate('script', profiles);
    expect(script).toMatchObject({ name: 'My Script', icon: 'terminal' });
    expect(script?.steps[0]?.type).toBe('script');
    expect(script?.id).toMatch(/^custom\.[0-9a-f]{16}$/);

    const multi = createTemplate('multi', profiles);
    expect(multi?.steps.map((step) => step.type)).toEqual(['hotkey', 'wait']);

    const close = createTemplate('close', profiles);
    expect(close?.steps).toEqual([{ type: 'hotkey', key: 'alt+f4', delayMs: 0 }]);

    const folder = createTemplate('folder', profiles);
    expect(folder?.steps[0]?.type).toBe('folder');
    expect(folder?.name).toBe('Folder');

    expect(createTemplate('switch_profile', [])).toBeNull();
    expect(createTemplate('mute', profiles)?.steps[0]).toEqual({
      type: 'hotkey',
      key: 'mute',
      delayMs: 0,
    });
  });

  it('uses macOS-appropriate defaults and templates while leaving other platforms unchanged', () => {
    expect(defaultStep('script', profiles, 'macos')).toEqual({
      type: 'script',
      language: 'sh',
      code: 'echo "Hello from StreamDeck"',
      timeoutMs: 15000,
      delayMs: 0,
    });
    expect(defaultStep('hotkey', profiles, 'macos')).toEqual({
      type: 'hotkey',
      key: 'meta+shift+s',
      delayMs: 0,
    });
    expect(defaultStep('launch', profiles, 'macos')).toEqual({
      type: 'launch',
      target: '/System/Applications/Calculator.app',
      args: [],
      delayMs: 0,
    });
    expect(createTemplate('close', profiles, 'macos')?.steps).toEqual([
      { type: 'hotkey', key: 'meta+w', delayMs: 0 },
    ]);
    expect(createTemplate('close', profiles, 'linux')?.steps).toEqual([
      { type: 'hotkey', key: 'alt+f4', delayMs: 0 },
    ]);
    expect(createTemplate('script', profiles, 'macos')?.steps[0]).toMatchObject({
      type: 'script',
      language: 'sh',
    });
    expect(createTemplate('multi', profiles, 'macos')?.steps[0]).toMatchObject({
      type: 'hotkey',
      key: 'meta+shift+s',
    });
    expect(createTemplate('launch', profiles, 'macos')?.steps[0]).toEqual({
      type: 'launch',
      target: '/System/Applications/Calculator.app',
      args: [],
      delayMs: 0,
    });
  });

  it('chooses only interpreter languages reported by the server', () => {
    expect(defaultScriptLanguage('windows', ['powershell', 'sh'])).toBe('powershell');
    expect(defaultScriptLanguage('macos', ['python', 'sh'])).toBe('sh');
    expect(defaultScriptLanguage('windows', ['bash'])).toBe('bash');
    expect(defaultScriptLanguage('windows', [])).toBe('python');
    expect(defaultScriptLanguage('macos', null)).toBe('sh');
    expect(defaultStep('script', profiles, 'windows', ['powershell'])).toMatchObject({
      type: 'script',
      language: 'powershell',
      code: 'Write-Output "Hello from StreamDeck"',
    });
    expect(defaultStep('script', profiles, 'macos', ['python'])).toMatchObject({
      type: 'script',
      language: 'python',
      code: 'print("Hello from StreamDeck")',
    });
    expect(createTemplate('script', profiles, 'windows', ['powershell'])?.steps[0]).toMatchObject({
      type: 'script',
      language: 'powershell',
    });
    expect(scriptLanguageAvailable('python', ['sh'])).toBe(false);
    expect(scriptLanguageAvailable('python', ['python', 'sh'])).toBe(true);
    expect(scriptLanguageAvailable('python', null)).toBe(true);
  });

  it('creates the Stream Deck timer as an editable five-minute countdown', () => {
    const timer = createTimerTemplate();
    expect(timer.name).toBe('Timer');
    expect(timer.icon).toBe('bell');
    expect(timer.steps).toEqual([{ type: 'wait', ms: DEFAULT_TIMER_MS, style: 'ring' }]);
    expect(DEFAULT_TIMER_MS).toBe(300_000);
  });

  it('builds a ready-to-save launch action from an installed application', () => {
    const windowsApp = createApplicationTemplate({
      name: 'Visual Studio Code',
      path: 'C:\\Program Files\\Microsoft VS Code\\Code.exe',
      args: [],
    });
    expect(windowsApp.id).toMatch(/^custom\.[0-9a-f]{16}$/);
    expect(windowsApp.name).toBe('Visual Studio Code');
    expect(windowsApp.icon).toBe('monitor');
    expect(windowsApp.steps).toEqual([
      {
        type: 'launch',
        target: 'C:\\Program Files\\Microsoft VS Code\\Code.exe',
        args: [],
        delayMs: 0,
      },
    ]);

    const macApp = createApplicationTemplate({
      name: 'Safari',
      path: '/usr/bin/open',
      args: ['-a', '/Applications/Safari.app'],
    });
    expect(macApp.steps[0]).toEqual({
      type: 'launch',
      target: '/usr/bin/open',
      args: ['-a', '/Applications/Safari.app'],
      delayMs: 0,
    });

    // Unnamed entries still produce a saveable action; names are capped.
    const longName = createApplicationTemplate({
      name: 'x'.repeat(80),
      path: 'app.exe',
      args: [],
    });
    expect(longName.name).toHaveLength(48);
  });

  it('builds a Launch action from an OS action descriptor', () => {
    const action = createSystemActionTemplate({
      id: 'os.sleep',
      name: 'Sleep',
      description: 'Put this PC to sleep',
      icon: 'pause',
      target: 'rundll32.exe',
      args: ['powrprof.dll,SetSuspendState', '0,1,0'],
    });
    expect(action.id).toMatch(/^custom\.[0-9a-f]{16}$/);
    expect(action.name).toBe('Sleep');
    expect(action.description).toBe('Put this PC to sleep');
    expect(action.icon).toBe('pause');
    expect(action.feedback).toBe('momentary');
    expect(action.steps).toEqual([
      {
        type: 'launch',
        target: 'rundll32.exe',
        args: ['powrprof.dll,SetSuspendState', '0,1,0'],
        delayMs: 0,
      },
    ]);
  });

  it('builds password-less session-switch and toggle keys for signed-in accounts', () => {
    const switching = createUserActionTemplate({
      name: 'devtips',
      sessionId: 1,
      sessionState: 'Active',
    });
    expect(switching.name).toBe('Switch to devtips');
    expect(switching.icon).toBe('unlock');
    expect(switching.steps[0]).toMatchObject({
      type: 'launch',
      target: 'powershell.exe',
    });
    const sessionArgs = switching.steps[0]?.type === 'launch' ? switching.steps[0].args : [];
    expect(sessionArgs.slice(-4)).toEqual(['-Action', 'switch_session', '-User', 'devtips']);
    expect(sessionArgs.join(' ')).not.toContain('auto_login');
    expect(sessionArgs.join(' ')).not.toContain('password');

    const toggle = createUserToggleTemplate();
    expect(toggle.name).toBe('Switch user');
    const toggleArgs = toggle.steps[0]?.type === 'launch' ? toggle.steps[0].args : [];
    expect(toggleArgs.slice(-2)).toEqual(['-Action', 'toggle_session']);
    expect(toggleArgs).not.toContain('-User');
    expect(toggleArgs.join(' ')).not.toContain('auto_login');
  });

  it('formats waits and keeps the action name in sync with any delay', () => {
    expect(formatDelayDuration(30_000)).toBe('30 s');
    expect(formatDelayDuration(90_000)).toBe('1 min 30 s');
    expect(formatDelayDuration(1_200_000)).toBe('20 min');
    expect(formatDelayDuration(3_600_000)).toBe('60 min');
    expect(formatDelayDuration(750)).toBe('1 s');

    const withWaitBefore = {
      id: 'custom.1',
      name: 'Shutdown',
      icon: 'terminal',
      feedback: 'momentary',
      concurrency: 'drop',
      initialActive: false,
      steps: [
        {
          type: 'script',
          language: 'powershell',
          code: 'shutdown.exe /s /f /t 0',
          timeoutMs: 30_000,
          delayMs: 1_200_000,
        },
      ],
    } as unknown as Parameters<typeof withAutoDelayName>[0];
    expect(totalDelayMs(withWaitBefore.steps)).toBe(1_200_000);
    expect(withAutoDelayName(withWaitBefore).name).toBe('Shutdown 20 min');

    // An existing suffix is replaced, never stacked; Wait steps count too.
    const renamed = { ...withWaitBefore, name: 'Shutdown 20 min' } as typeof withWaitBefore;
    expect(withAutoDelayName(renamed).name).toBe('Shutdown 20 min');
    const waits = {
      ...withWaitBefore,
      name: 'Turn off PC 20 min',
      steps: [
        { type: 'wait', ms: 30_000 },
        { type: 'script', language: 'powershell', code: 'exit', timeoutMs: null, delayMs: 60_000 },
      ],
    } as unknown as typeof withWaitBefore;
    expect(withAutoDelayName(waits).name).toBe('Turn off PC 1 min 30 s');

    // Removing all waits removes the suffix.
    const noDelay = {
      ...withWaitBefore,
      name: 'Shutdown 20 min',
      steps: [
        { type: 'script', language: 'powershell', code: 'exit', timeoutMs: null, delayMs: 0 },
      ],
    } as unknown as typeof withWaitBefore;
    expect(withAutoDelayName(noDelay).name).toBe('Shutdown');
  });

  it('parses numeric step fields safely', () => {
    expect(parseNumber('250')).toBe(250);
    expect(parseNumber('-5')).toBe(0);
    expect(parseNumber('abc')).toBe(0);
    expect(parseNumber('12.6')).toBe(13);
    expect(emptyKey(3)).toEqual({ slot: 3, actionId: null, label: null, icon: null, color: null });
  });
});
