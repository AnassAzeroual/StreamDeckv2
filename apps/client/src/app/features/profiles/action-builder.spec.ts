import { ComponentFixture, TestBed } from '@angular/core/testing';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type {
  ApplicationDto,
  CustomActionDto_Serialize as CustomAction,
  ProfileSummaryDto,
  ScriptLanguageDto,
} from '../../core/api/bindings';
import { ActionBuilder } from './action-builder';

const profiles: ProfileSummaryDto[] = [
  { id: 'main', name: 'Main', layout: { columns: 2, rows: 2 }, keyCount: 0, active: true },
];

const applications: ApplicationDto[] = [
  { name: 'Calculator', path: 'explorer.exe', args: ['shell:AppsFolder\\calc!App'] },
];

function action(partial: Partial<CustomAction> = {}): CustomAction {
  return {
    id: 'custom.1',
    name: 'Hotkey',
    description: null,
    icon: 'keyboard',
    color: null,
    feedback: 'momentary',
    initialActive: false,
    concurrency: 'drop',
    steps: [{ type: 'hotkey', key: 'ctrl+shift+s', delayMs: 0 }],
    ...partial,
  };
}

describe('ActionBuilder', () => {
  beforeEach(async () => {
    await TestBed.configureTestingModule({ imports: [ActionBuilder] }).compileComponents();
  });

  afterEach(() => {
    TestBed.resetTestingModule();
  });

  async function create(
    initial: CustomAction,
    showDelete = false,
    platform: 'windows' | 'macos' = 'windows',
    availableLanguages: readonly ScriptLanguageDto[] | null = null,
  ) {
    const fixture = TestBed.createComponent(ActionBuilder);
    fixture.componentRef.setInput('action', initial);
    fixture.componentRef.setInput('profiles', profiles);
    fixture.componentRef.setInput('applications', applications);
    fixture.componentRef.setInput('platform', platform);
    fixture.componentRef.setInput('availableLanguages', availableLanguages);
    fixture.componentRef.setInput('showDelete', showDelete);
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
    let latest = initial;
    fixture.componentInstance.changed.subscribe((next) => {
      latest = next;
      fixture.componentRef.setInput('action', next);
      fixture.detectChanges();
    });
    return { fixture, latest: () => latest };
  }

  function openOptions(
    fixture: ComponentFixture<ActionBuilder>,
    root: HTMLElement,
    testId: string,
  ): HTMLButtonElement[] {
    root.querySelector<HTMLButtonElement>(`[data-testid="${testId}"]`)!.click();
    fixture.detectChanges();
    return Array.from(
      root.querySelectorAll<HTMLButtonElement>(`[data-testid="${testId}-menu"] .select-option`),
    );
  }

  function pick(
    fixture: ComponentFixture<ActionBuilder>,
    root: HTMLElement,
    testId: string,
    value: string,
  ): void {
    root.querySelector<HTMLButtonElement>(`[data-testid="${testId}"]`)!.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>(`[data-testid="${testId}-option-${value}"]`)!.click();
    fixture.detectChanges();
  }

  it('renames the action and adds a selected step type', async () => {
    const { fixture, latest } = await create(action());
    const root = fixture.nativeElement as HTMLElement;

    const name = root.querySelector<HTMLInputElement>('[data-testid="action-name"]')!;
    name.value = 'My hotkey';
    name.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();
    expect(latest().name).toBe('My hotkey');

    pick(fixture, root, 'add-step-type', 'wait');
    root.querySelector<HTMLButtonElement>('[data-testid="add-step"]')!.click();
    fixture.detectChanges();
    expect(latest().steps.map((step) => step.type)).toEqual(['hotkey', 'wait']);
    expect(latest().steps[1]).toEqual({ type: 'wait', ms: 500 });
  });

  it('changes the step type and removes extra steps', async () => {
    const { fixture, latest } = await create(
      action({
        steps: [
          { type: 'hotkey', key: 'ctrl+s', delayMs: 0 },
          { type: 'wait', ms: 100 },
        ],
      }),
    );
    const root = fixture.nativeElement as HTMLElement;

    pick(fixture, root, 'step-0-type', 'text');
    expect(latest().steps[0]?.type).toBe('text');

    root.querySelector<HTMLButtonElement>('[data-testid="step-1-remove"]')!.click();
    fixture.detectChanges();
    expect(latest().steps).toHaveLength(1);
  });

  it('edits the wait presentation style and duration presets without losing each other', async () => {
    const { fixture, latest } = await create(action({ steps: [{ type: 'wait', ms: 500 }] }));
    const root = fixture.nativeElement as HTMLElement;

    const styles = openOptions(fixture, root, 'step-0-style');
    expect(styles).toHaveLength(5);
    root.querySelector<HTMLButtonElement>('[data-testid="step-0-style-option-ring"]')!.click();
    fixture.detectChanges();
    expect(latest().steps[0]).toEqual({ type: 'wait', ms: 500, style: 'ring' });

    root.querySelector<HTMLButtonElement>('[data-testid="wait-preset-0-30000"]')!.click();
    fixture.detectChanges();
    expect(latest().steps[0]).toEqual({ type: 'wait', ms: 30_000, style: 'ring' });

    const ms = root.querySelector<HTMLInputElement>('[data-testid="step-0-ms"]')!;
    ms.value = '4000';
    ms.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();
    expect(latest().steps[0]).toEqual({ type: 'wait', ms: 4000, style: 'ring' });
  });

  it('forces toggle-compatible initial state and concurrency', async () => {
    const { fixture, latest } = await create(
      action({ concurrency: 'parallel', feedback: 'momentary', initialActive: true }),
    );
    const root = fixture.nativeElement as HTMLElement;
    pick(fixture, root, 'action-feedback', 'toggle');

    expect(latest().feedback).toBe('toggle');
    expect(latest().concurrency).toBe('drop');
    // Toggle keeps an existing initial-active choice; momentary would reset it.
    expect(latest().initialActive).toBe(true);
    expect(root.querySelector('[data-testid="action-initial-active"]')).not.toBeNull();
    const concurrencyOptions = openOptions(fixture, root, 'action-concurrency');
    expect(concurrencyOptions.length).toBe(3);
    expect(root.querySelector('[data-testid="action-concurrency-option-parallel"]')).toBeNull();
  });

  it('offers seven key animation presets next to feedback and keeps the choice', async () => {
    const { fixture, latest } = await create(action());
    const root = fixture.nativeElement as HTMLElement;
    expect(root.querySelector('[data-testid="action-animation"]')).not.toBeNull();

    const options = openOptions(fixture, root, 'action-animation');
    expect(options.length).toBe(7);
    expect(
      root.querySelector('[data-testid="action-animation-option-bounce"]')?.textContent,
    ).toContain('Bounce');
    root.querySelector<HTMLButtonElement>('[data-testid="action-animation-option-flip"]')!.click();
    fixture.detectChanges();

    expect(latest().animation).toBe('flip');
    expect(root.querySelector('[data-testid="action-animation"]')?.textContent).toContain('Flip');

    pick(fixture, root, 'action-feedback', 'toggle');
    expect(latest().feedback).toBe('toggle');
    expect(latest().animation).toBe('flip');
  });

  it('allows choosing no feedback and no animation', async () => {
    const { fixture, latest } = await create(
      action({ feedback: 'momentary', animation: 'bounce' }),
    );
    const root = fixture.nativeElement as HTMLElement;

    pick(fixture, root, 'action-feedback', 'none');
    expect(latest().feedback).toBe('none');
    expect(latest().initialActive).toBe(false);
    expect(root.querySelector('[data-testid="action-initial-active"]')).toBeNull();

    pick(fixture, root, 'action-animation', 'none');
    expect(latest().animation).toBe('none');
    expect(root.querySelector('[data-testid="action-animation"]')?.textContent).toContain('None');
  });

  it('deletes and records hotkeys through the recorder overlay', async () => {
    const { fixture, latest } = await create(action(), true);
    const root = fixture.nativeElement as HTMLElement;
    let deleted = 0;
    fixture.componentInstance.deleteRequested.subscribe(() => {
      deleted += 1;
    });
    root.querySelector<HTMLButtonElement>('[data-testid="delete-action-builder"]')!.click();
    expect(deleted).toBe(1);

    root.querySelector<HTMLButtonElement>('[data-testid="step-0-key"]')!.click();
    fixture.detectChanges();
    expect(root.querySelector('[data-testid="hotkey-listening"]')).not.toBeNull();

    window.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'k', code: 'KeyK', ctrlKey: true, bubbles: true }),
    );
    fixture.detectChanges();
    (fixture.nativeElement as HTMLElement)
      .querySelector<HTMLButtonElement>('[data-testid="hotkey-save"]')!
      .click();
    fixture.detectChanges();
    expect(latest().steps[0]).toEqual({ type: 'hotkey', key: 'ctrl+k', delayMs: 0 });
  });

  it('uses a macOS launch placeholder and defaults when the server is macOS', async () => {
    const { fixture, latest } = await create(action(), false, 'macos');
    const root = fixture.nativeElement as HTMLElement;

    pick(fixture, root, 'add-step-type', 'launch');
    root.querySelector<HTMLButtonElement>('[data-testid="add-step"]')!.click();
    fixture.detectChanges();

    expect(latest().steps[1]).toEqual({
      type: 'launch',
      target: '/System/Applications/Calculator.app',
      args: [],
      delayMs: 0,
    });
    const target = root.querySelector<HTMLInputElement>('[data-testid="step-1-target"]')!;
    expect(target.placeholder).toContain('.app');
    expect(target.placeholder).not.toContain('notepad');
  });

  it('disables and labels script languages the server does not report', async () => {
    const script = action({
      name: 'My Script',
      steps: [
        { type: 'script', language: 'python', code: 'print("hi")', timeoutMs: 15000, delayMs: 0 },
      ],
    });
    const { fixture } = await create(script, false, 'macos', ['sh', 'bash']);
    const root = fixture.nativeElement as HTMLElement;
    const options = openOptions(fixture, root, 'step-0-language');
    const python = options.find(
      (option) => option.getAttribute('data-testid') === 'step-0-language-option-python',
    )!;
    const sh = options.find(
      (option) => option.getAttribute('data-testid') === 'step-0-language-option-sh',
    )!;

    expect(python.disabled).toBe(true);
    expect(python.textContent).toContain('Python (not installed)');
    expect(python.textContent).toContain('Not installed on this PC.');
    expect(sh.disabled).toBe(false);
    expect(sh.textContent).toContain('sh');

    python.click();
    fixture.detectChanges();
    expect(script.steps[0]).toMatchObject({ type: 'script', language: 'python' });

    root.querySelector<HTMLButtonElement>('[data-testid="step-0-language"]')!.click();
    fixture.detectChanges();
    fixture.componentRef.setInput('availableLanguages', ['python', 'sh']);
    fixture.detectChanges();
    const updated = openOptions(fixture, root, 'step-0-language').find(
      (option) => option.getAttribute('data-testid') === 'step-0-language-option-python',
    )!;
    expect(updated.disabled).toBe(false);
    expect(updated.textContent).toContain('Python');
    expect(updated.textContent).not.toContain('not installed');
  });

  it('uses an installed language for a new script step', async () => {
    const { fixture, latest } = await create(action(), false, 'windows', ['powershell']);
    const root = fixture.nativeElement as HTMLElement;
    pick(fixture, root, 'add-step-type', 'script');
    root.querySelector<HTMLButtonElement>('[data-testid="add-step"]')!.click();
    fixture.detectChanges();

    expect(latest().steps[1]).toMatchObject({
      type: 'script',
      language: 'powershell',
      code: 'Write-Output "Hello from StreamDeck"',
    });
  });

  it('enables repeating with a 60s default and hides conflicting feedback settings', async () => {
    const { fixture, latest } = await create(
      action({ feedback: 'toggle', initialActive: true, concurrency: 'cancel_previous' }),
    );
    let root = fixture.nativeElement as HTMLElement;
    const repeat = root.querySelector<HTMLInputElement>('[data-testid="action-repeat-enabled"]')!;
    expect(repeat.checked).toBe(false);
    expect(root.querySelector('[data-testid="action-feedback"]')).not.toBeNull();

    repeat.checked = true;
    repeat.dispatchEvent(new Event('change', { bubbles: true }));
    fixture.detectChanges();
    expect(latest().repeatAfterMs).toBe(60_000);
    expect(latest().feedback).toBe('momentary');
    expect(latest().initialActive).toBe(false);
    expect(latest().concurrency).toBe('drop');
    expect(root.querySelector('[data-testid="action-feedback"]')).toBeNull();
    expect(root.querySelector('[data-testid="action-concurrency"]')).toBeNull();
    expect(root.querySelector('[data-testid="action-animation"]')).not.toBeNull();

    const after = root.querySelector<HTMLInputElement>('[data-testid="action-repeat-after"]')!;
    expect(after.value).toBe('60000');

    // Typing must not clamp the first digit to 100 and turn 6000 into 100000.
    for (const typed of ['6', '60', '600', '6000']) {
      after.value = typed;
      after.dispatchEvent(new Event('input', { bubbles: true }));
      fixture.detectChanges();
      expect(latest().repeatAfterMs).toBe(Number(typed));
    }

    after.value = '120000';
    after.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();
    expect(latest().repeatAfterMs).toBe(120_000);

    after.value = '1';
    after.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();
    expect(latest().repeatAfterMs).toBe(1);
    after.dispatchEvent(new Event('blur', { bubbles: true }));
    fixture.detectChanges();
    expect(latest().repeatAfterMs).toBe(100);

    root = fixture.nativeElement as HTMLElement;
    const toggle = root.querySelector<HTMLInputElement>('[data-testid="action-repeat-enabled"]')!;
    toggle.checked = false;
    toggle.dispatchEvent(new Event('change', { bubbles: true }));
    fixture.detectChanges();
    expect('repeatAfterMs' in latest()).toBe(false);
    expect(root.querySelector('[data-testid="action-feedback"]')).not.toBeNull();
  });

  it('places the repeat checkbox with the script timing fields and uses the clearer labels', async () => {
    const { fixture } = await create(
      action({
        steps: [
          {
            type: 'script',
            language: 'python',
            code: 'print("hi")',
            timeoutMs: 15000,
            delayMs: 0,
          },
          { type: 'wait', ms: 100 },
        ],
      }),
    );
    const root = fixture.nativeElement as HTMLElement;
    expect(root.textContent).toContain('Max script runtime (ms)');
    expect(root.textContent).toContain('Start delay (ms)');
    expect(root.textContent).not.toContain('Timeout (ms)');
    expect(root.textContent).not.toContain('Wait before (ms)');

    const repeats = root.querySelectorAll<HTMLInputElement>(
      '[data-testid="action-repeat-enabled"]',
    );
    expect(repeats).toHaveLength(1);
    const row = repeats[0]!.closest('.inline-fields');
    expect(row?.querySelector('[data-testid="step-0-timeout"]')).not.toBeNull();
    expect(row?.querySelector('[data-testid="step-0-delay"]')).not.toBeNull();
    expect(row?.closest('.step-card')).not.toBeNull();
  });

  it('blocks adding a script step when the server reports no interpreter', async () => {
    const { fixture, latest } = await create(action(), false, 'windows', []);
    const before = latest().steps.length;
    const root = fixture.nativeElement as HTMLElement;
    const options = openOptions(fixture, root, 'add-step-type');
    const scriptOption = options.find(
      (option) => option.getAttribute('data-testid') === 'add-step-type-option-script',
    )!;
    expect(scriptOption.disabled).toBe(true);

    scriptOption.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="add-step-type"]')!.click();
    fixture.detectChanges();
    (fixture.componentInstance as unknown as { setAddType(value: string): void }).setAddType(
      'script',
    );
    root.querySelector<HTMLButtonElement>('[data-testid="add-step"]')!.click();
    fixture.detectChanges();
    expect(latest().steps).toHaveLength(before);
  });

  it('renders a folder action without step controls and picks a launch application', async () => {
    const folder = await create(
      action({
        name: 'Folder',
        icon: 'folder',
        steps: [{ type: 'folder', profileId: 'new-folder' }],
      }),
    );
    const folderRoot = folder.fixture.nativeElement as HTMLElement;
    expect(folderRoot.textContent).toContain('Folder page');
    expect(folderRoot.textContent).toContain('New folder page');
    expect(folderRoot.querySelector('[data-testid="add-step"]')).toBeNull();
    expect(folderRoot.querySelector('[data-testid="action-feedback"]')).toBeNull();

    const launch = await create(
      action({
        name: 'Launch',
        icon: 'monitor',
        steps: [{ type: 'launch', target: 'notepad.exe', args: [], delayMs: 0 }],
      }),
    );
    let picked: CustomAction | null = null;
    launch.fixture.componentInstance.applicationPicked.subscribe((next) => {
      picked = next;
    });
    const launchRoot = launch.fixture.nativeElement as HTMLElement;
    launchRoot.querySelector<HTMLButtonElement>('[data-testid="step-0-pick-app"]')!.click();
    launch.fixture.detectChanges();
    launchRoot.querySelector<HTMLButtonElement>('[data-testid="app-option-0"]')!.click();
    expect(picked).not.toBeNull();
    expect(picked!.name).toBe('Calculator');
    expect(picked!.steps[0]).toMatchObject({
      type: 'launch',
      target: 'explorer.exe',
      args: ['shell:AppsFolder\\calc!App'],
    });
  });
});
