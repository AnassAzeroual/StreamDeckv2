import { signal } from '@angular/core';
import { Location } from '@angular/common';
import { TestBed } from '@angular/core/testing';
import { ActivatedRoute, provideRouter, Router } from '@angular/router';
import { of } from 'rxjs';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type {
  AppSnapshotDto_Serialize as AppSnapshot,
  CustomActionDto_Serialize as CustomAction,
  ProfileDto_Serialize as ProfileDto,
  ScriptLanguageDto,
} from '../../core/api/bindings';
import { ClientApi } from '../../core/api/client-api';
import { ClientStore } from '../../core/state/client-store';
import { applicationIconKey } from '../../core/state/application-icons';
import { ProfileEditorPage } from './profile-editor-page';
import { layoutErrorMessage } from './profile-utils';

const action: CustomAction = {
  id: 'custom.1',
  name: 'My Script',
  description: null,
  icon: 'terminal',
  color: null,
  feedback: 'momentary',
  initialActive: false,
  concurrency: 'drop',
  steps: [
    {
      type: 'script',
      language: 'python',
      code: 'print("hi")',
      timeoutMs: 15000,
      delayMs: 0,
    },
  ],
};

const profile: ProfileDto = {
  id: 'main',
  name: 'Main',
  layout: { columns: 2, rows: 2 },
  keys: [{ slot: 0, actionId: 'custom.1', label: null, icon: null, color: null }],
  appearance: { theme: 'dark', accent: null },
} as unknown as ProfileDto;

const installedApps = [
  { name: 'Calculator', path: 'explorer.exe', args: ['shell:AppsFolder\\calc!App'] },
  { name: 'Notepad', path: 'C:\\Windows\\notepad.exe', args: [] },
];

const userAccounts = [
  {
    name: 'devtips',
    sessionId: 1,
    sessionState: 'Active',
  },
  {
    name: 'KOCO',
    sessionId: 2,
    sessionState: 'Disc',
  },
];

const systemActions = [
  {
    id: 'os.lock',
    name: 'Lock',
    description: 'Lock this PC',
    icon: 'lock',
    target: 'rundll32.exe',
    args: ['user32.dll,LockWorkStation'],
  },
  {
    id: 'os.sleep',
    name: 'Sleep',
    description: 'Put this PC to sleep',
    icon: 'pause',
    target: 'rundll32.exe',
    args: ['powrprof.dll,SetSuspendState', '0,1,0'],
  },
  {
    id: 'os.shutdown',
    name: 'Shut down',
    description: 'Shut down this PC',
    icon: 'power',
    target: 'shutdown.exe',
    args: ['/s', '/t', '0'],
  },
];

describe('ProfileEditorPage', () => {
  let api: {
    getProfile: ReturnType<typeof vi.fn>;
    saveProfile: ReturnType<typeof vi.fn>;
    saveCustomAction: ReturnType<typeof vi.fn>;
    deleteCustomAction: ReturnType<typeof vi.fn>;
    deleteProfile: ReturnType<typeof vi.fn>;
  };
  let refresh: ReturnType<typeof vi.fn>;
  let applicationIcons: ReturnType<typeof signal<ReadonlyMap<string, string>>>;
  let serverPlatform: ReturnType<typeof signal<'windows' | 'macos'>>;
  let serverScriptLanguages: ReturnType<typeof signal<readonly ScriptLanguageDto[] | null>>;

  beforeEach(async () => {
    localStorage.clear();
    serverPlatform = signal<'windows' | 'macos'>('windows');
    serverScriptLanguages = signal<readonly ScriptLanguageDto[] | null>([
      'python',
      'powershell',
      'sh',
      'bash',
      'pwsh',
    ]);
    api = {
      getProfile: vi.fn().mockResolvedValue(structuredClone(profile)),
      saveProfile: vi.fn().mockImplementation(async (next: ProfileDto) => next),
      saveCustomAction: vi.fn().mockImplementation(async (next: CustomAction) => next),
      deleteCustomAction: vi.fn().mockResolvedValue(undefined),
      deleteProfile: vi.fn().mockResolvedValue(undefined),
    };
    refresh = vi.fn().mockResolvedValue(undefined);
    applicationIcons = signal<ReadonlyMap<string, string>>(new Map());
    await TestBed.configureTestingModule({
      imports: [ProfileEditorPage],
      providers: [
        provideRouter([]),
        { provide: ActivatedRoute, useValue: { queryParamMap: of({}) } },
        { provide: ClientApi, useValue: api },
        {
          provide: ClientStore,
          useValue: {
            snapshot: signal({
              catalog: { actions: [] },
              profiles: [],
            } as unknown as AppSnapshot),
            profiles: signal([
              {
                id: 'main',
                name: 'Main',
                layout: { columns: 2, rows: 2 },
                keyCount: 1,
                active: true,
              },
            ]),
            applications: signal(installedApps),
            applicationIcons,
            systemActions: signal(systemActions),
            serverPlatform,
            serverScriptLanguages,
            userAccounts: signal(userAccounts),
            customActions: signal([action]),
            refresh,
          },
        },
      ],
    }).compileComponents();
  });

  afterEach(() => {
    TestBed.resetTestingModule();
  });

  async function create(inputs: Record<string, string | null> = {}) {
    const fixture = TestBed.createComponent(ProfileEditorPage);
    fixture.componentRef.setInput('profileId', 'main');
    fixture.componentRef.setInput('slot', inputs['slot'] ?? null);
    fixture.componentRef.setInput('mode', inputs['mode'] ?? null);
    fixture.componentRef.setInput('depth', inputs['depth'] ?? null);
    fixture.componentRef.setInput('confirm', inputs['confirm'] ?? null);
    fixture.componentRef.setInput('actionId', inputs['actionId'] ?? null);
    fixture.componentRef.setInput('from', inputs['from'] ?? null);
    fixture.detectChanges();
    await fixture.whenStable();
    await Promise.resolve();
    await Promise.resolve();
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
    return fixture;
  }

  it('loads the profile, renders the key grid and inspector action builder', async () => {
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;

    expect(root.querySelector('[data-testid="profile-editor"]')).not.toBeNull();
    expect(root.textContent).toContain('Main');
    expect(root.querySelectorAll('.editor-grid .editor-cell').length).toBe(4);
    expect(root.querySelector('.editor-cell-label')?.textContent).toContain('My Script');
    expect(root.querySelector('[data-testid="action-builder"]')).not.toBeNull();
    expect(root.querySelector('[data-testid="key-label"]')).toBeNull();
    expect(root.querySelector<HTMLInputElement>('[data-testid="profile-name"]')?.value).toBe(
      'Main',
    );
  });

  it('passes the connected Mac platform to the profile inspector action builder', async () => {
    serverPlatform.set('macos');
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;

    root.querySelector<HTMLButtonElement>('[data-testid="add-step-type"]')!.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="add-step-type-option-launch"]')!.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="add-step"]')!.click();
    fixture.detectChanges();

    const target = root.querySelector<HTMLInputElement>('[data-testid="step-1-target"]')!;
    expect(target.value).toBe('/System/Applications/Calculator.app');
    expect(target.placeholder).toContain('.app');
  });

  it('applies shared grid presets and rejects out-of-range dimensions with the shared message', async () => {
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;
    const presets = [...root.querySelectorAll<HTMLButtonElement>('.preset-button')];
    const preset = presets.find((button) => button.textContent?.includes('4×8'))!;
    expect(preset.textContent).toContain('32 keys');
    preset.click();
    fixture.detectChanges();

    expect(preset.getAttribute('aria-pressed')).toBe('true');
    expect(root.querySelectorAll('.editor-grid .editor-cell').length).toBe(32);

    const columns = root.querySelector<HTMLInputElement>('[data-testid="profile-columns"]')!;
    columns.value = '9';
    columns.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();

    expect(root.textContent).toContain(layoutErrorMessage(9, 8)!);
    expect(root.querySelectorAll('.editor-grid .editor-cell').length).toBe(32);
  });

  it('saves the edited profile after renaming', async () => {
    const fixture = await create();
    const router = TestBed.inject(Router);
    const navigateByUrl = vi.spyOn(router, 'navigateByUrl').mockResolvedValue(true);
    const root = fixture.nativeElement as HTMLElement;

    const name = root.querySelector<HTMLInputElement>('[data-testid="profile-name"]')!;
    name.value = 'Main updated';
    name.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();
    expect(root.textContent).toContain('unsaved changes');

    root.querySelector<HTMLButtonElement>('[data-testid="save-profile"]')!.click();
    await fixture.whenStable();
    await Promise.resolve();
    fixture.detectChanges();

    expect(api.saveProfile).toHaveBeenCalledTimes(1);
    expect(api.saveProfile.mock.calls[0]?.[0]).toMatchObject({
      id: 'main',
      name: 'Main updated',
      layout: { columns: 2, rows: 2 },
    });
    expect(refresh).toHaveBeenCalledWith(true);
    expect(navigateByUrl).toHaveBeenCalledWith('/profiles');
  });

  it('blocks leaving dirty drafts behind the discard confirmation', async () => {
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;
    const name = root.querySelector<HTMLInputElement>('[data-testid="profile-name"]')!;
    name.value = 'Dirty name';
    name.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();

    expect(fixture.componentInstance.canDeactivate()).toBe(false);
    fixture.detectChanges();
    expect(root.textContent).toContain('Discard unsaved changes?');

    const keep = [...root.querySelectorAll<HTMLButtonElement>('button')].find((button) =>
      button.textContent?.includes('Keep editing'),
    );
    keep!.click();
    fixture.detectChanges();
    expect(root.querySelector('[data-testid="profile-editor"]')).not.toBeNull();

    expect(fixture.componentInstance.canDeactivate()).toBe(false);
    fixture.detectChanges();
    const discard = [...root.querySelectorAll<HTMLButtonElement>('button')].find((button) =>
      button.textContent?.includes('Discard changes'),
    );
    const router = TestBed.inject(Router);
    const back = vi.spyOn(TestBed.inject(Location), 'back');
    const navigateByUrl = vi.spyOn(router, 'navigateByUrl').mockResolvedValue(true);
    discard!.click();
    expect(back.mock.calls.length > 0 || navigateByUrl.mock.calls.length > 0).toBe(true);
  });

  it('prompts before closing a dirty key editor and navigates explicitly on discard', async () => {
    const fixture = await create({ slot: '1', mode: 'chooser', depth: '0' });
    const root = fixture.nativeElement as HTMLElement;
    const router = TestBed.inject(Router);
    const navigate = vi.spyOn(router, 'navigate').mockResolvedValue(true);

    // Choosing an app binds a new key + draft action, making the editor dirty.
    root.querySelector<HTMLButtonElement>('[data-testid="use-app-0"]')!.click();
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();

    // Cancel/close must prompt without consuming a history pop first.
    root.querySelector<HTMLButtonElement>('[aria-label="Close page"]')!.click();
    fixture.detectChanges();
    expect(root.textContent).toContain('Discard unsaved changes?');
    expect(root.querySelector('[data-testid="key-editor"]')).toBeNull();
    expect(navigate).toHaveBeenCalledWith(
      [],
      expect.objectContaining({ queryParams: { mode: 'edit' } }),
    );

    const discard = [...root.querySelectorAll<HTMLButtonElement>('button')].find((button) =>
      button.textContent?.includes('Discard changes'),
    );
    discard!.click();
    fixture.detectChanges();
    await fixture.whenStable();
    expect(navigate).toHaveBeenCalledWith(['/deck'], expect.objectContaining({ replaceUrl: true }));
  });

  it('lists signed-in user accounts and creates switch / toggle keys without passwords', async () => {
    const fixture = await create({ slot: '1', mode: 'chooser', depth: '0' });
    const router = TestBed.inject(Router);
    const navigate = vi.spyOn(router, 'navigate').mockResolvedValue(true);
    const root = fixture.nativeElement as HTMLElement;

    const section = root.querySelector('[data-testid="chooser-section-users"]');
    expect(section?.textContent).toContain('User accounts');
    expect(section?.textContent).toContain('devtips');
    expect(section?.textContent).toContain('KOCO');
    expect(section?.textContent).toContain('Signed in · Active');
    expect(section?.textContent).toContain('Signed in · Disc');
    expect(section?.textContent).not.toContain('Not signed in');
    // No password inputs and no auto-login copy.
    expect(root.querySelector('input[type="password"]')).toBeNull();
    expect(section?.textContent).not.toContain('auto-login with');
    // User accounts is the first chooser category.
    expect(root.querySelector('.action-chooser-toggle')?.getAttribute('data-testid')).toBe(
      'chooser-toggle-users',
    );

    // Signed-in account: password-less session switch.
    root.querySelector<HTMLButtonElement>('[data-testid="use-user-account-devtips"]')!.click();
    await fixture.whenStable();
    fixture.detectChanges();
    expect(navigate).toHaveBeenCalledWith(
      [],
      expect.objectContaining({ queryParams: { mode: 'edit' } }),
    );
    fixture.componentRef.setInput('mode', 'edit');
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
    expect(root.querySelector<HTMLInputElement>('[data-testid="action-name"]')?.value).toBe(
      'Switch to devtips',
    );
    expect(root.querySelector<HTMLInputElement>('[data-testid="step-0-target"]')?.value).toBe(
      'powershell.exe',
    );
    expect(root.querySelector<HTMLInputElement>('[data-testid="step-0-args"]')?.value).toContain(
      'switch_session, -User, devtips',
    );
    expect(
      root.querySelector<HTMLInputElement>('[data-testid="step-0-args"]')?.value,
    ).not.toContain('auto_login');

    // One-key toggle for the other signed-in account.
    fixture.componentRef.setInput('mode', 'chooser');
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="use-user-toggle"]')!.click();
    await fixture.whenStable();
    fixture.detectChanges();
    fixture.componentRef.setInput('mode', 'edit');
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
    expect(root.querySelector<HTMLInputElement>('[data-testid="action-name"]')?.value).toBe(
      'Switch user',
    );
    const toggleArgs = root.querySelector<HTMLInputElement>('[data-testid="step-0-args"]')!.value;
    expect(toggleArgs).toContain('toggle_session');
    expect(toggleArgs).not.toContain('auto_login');
    expect(toggleArgs).not.toContain('-User');
  });

  it('lists OS actions sent by the server and creates a bound Launch action', async () => {
    const fixture = await create({ slot: '1', mode: 'chooser', depth: '0' });
    const router = TestBed.inject(Router);
    const navigate = vi.spyOn(router, 'navigate').mockResolvedValue(true);
    const root = fixture.nativeElement as HTMLElement;

    const section = root.querySelector('[data-testid="chooser-section-os"]');
    expect(section?.textContent).toContain('OS actions');
    expect(section?.textContent).toContain('Lock');
    expect(section?.textContent).toContain('Sleep');
    expect(section?.textContent).toContain('Shut down');
    expect(section?.textContent).toContain('3');
    expect(root.querySelector('.action-chooser-toggle')?.getAttribute('data-testid')).toBe(
      'chooser-toggle-users',
    );

    root.querySelector<HTMLButtonElement>('[data-testid="use-system-action-os.shutdown"]')!.click();
    await fixture.whenStable();
    fixture.detectChanges();

    const lastCall = navigate.mock.calls.at(-1);
    expect(lastCall?.[1]).toMatchObject({ queryParams: { mode: 'edit' } });

    fixture.componentRef.setInput('mode', 'edit');
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();

    expect(root.querySelector<HTMLInputElement>('[data-testid="action-name"]')?.value).toBe(
      'Shut down',
    );
    expect(root.querySelector<HTMLInputElement>('[data-testid="step-0-target"]')?.value).toBe(
      'shutdown.exe',
    );
    expect(root.querySelector<HTMLInputElement>('[data-testid="step-0-args"]')?.value).toBe(
      '/s, /t, 0',
    );
  });

  it('offers the Stream Deck group and binds a five-minute timer action', async () => {
    const fixture = await create({ slot: '1', mode: 'chooser', depth: '0' });
    const router = TestBed.inject(Router);
    vi.spyOn(router, 'navigate').mockResolvedValue(true);
    const root = fixture.nativeElement as HTMLElement;
    const section = root.querySelector('[data-testid="chooser-section-streamdeck"]');
    expect(section?.textContent).toContain('Stream Deck');
    expect(section?.textContent).toContain('Timer');
    expect(section?.textContent).toContain('Sleep');
    const timer = root.querySelector<HTMLButtonElement>('[data-testid="use-builtin-timer"]');
    expect(timer).not.toBeNull();
    timer!.click();
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.componentRef.setInput('mode', 'edit');
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
    expect(root.querySelector<HTMLInputElement>('[data-testid="action-name"]')?.value).toBe(
      'Timer',
    );
    expect(root.querySelector<HTMLInputElement>('[data-testid="step-0-ms"]')?.value).toBe('300000');
  });

  it('lists installed apps in the chooser and creates a bound Launch action', async () => {
    const fixture = await create({ slot: '1', mode: 'chooser', depth: '0' });
    const router = TestBed.inject(Router);
    const navigate = vi.spyOn(router, 'navigate').mockResolvedValue(true);
    const root = fixture.nativeElement as HTMLElement;

    const appsSection = root.querySelector('[data-testid="chooser-section-apps"]');
    expect(appsSection?.textContent).toContain('Installed apps');
    expect(appsSection?.textContent).toContain('2');
    expect(root.textContent).toContain('Calculator');
    expect(root.textContent).toContain('Notepad');

    root.querySelector<HTMLButtonElement>('[data-testid="use-app-0"]')!.click();
    await fixture.whenStable();
    fixture.detectChanges();

    const lastCall = navigate.mock.calls.at(-1);
    expect(lastCall?.[0]).toEqual([]);
    expect(lastCall?.[1]).toMatchObject({
      queryParams: { mode: 'edit' },
      queryParamsHandling: 'merge',
    });

    fixture.componentRef.setInput('mode', 'edit');
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();

    expect(root.querySelector<HTMLInputElement>('[data-testid="action-name"]')?.value).toBe(
      'Calculator',
    );
    expect(root.querySelector<HTMLInputElement>('[data-testid="step-0-target"]')?.value).toBe(
      'explorer.exe',
    );
    expect(root.querySelector<HTMLInputElement>('[data-testid="step-0-args"]')?.value).toBe(
      'shell:AppsFolder\\calc!App',
    );
  });

  it('shows server-extracted app icons and falls back to monograms per app', async () => {
    applicationIcons.set(
      new Map([[applicationIconKey(installedApps[0]!), 'data:image/png;base64,AAA']]),
    );
    const fixture = await create({ slot: '1', mode: 'chooser', depth: '0' });
    const root = fixture.nativeElement as HTMLElement;

    const first = root.querySelector('[data-testid="use-app-0"]')!;
    expect(first.querySelector('img')?.getAttribute('src')).toBe('data:image/png;base64,AAA');
    expect(first.querySelector('.app-choice-tile-icon')).not.toBeNull();

    const second = root.querySelector('[data-testid="use-app-1"]')!;
    expect(second.querySelector('img')).toBeNull();
    expect(second.querySelector('.app-choice-tile')?.textContent?.trim()).toBe('NO');
  });

  it('filters installed apps from the header chooser search and shows monogram tiles', async () => {
    const fixture = await create({ slot: '1', mode: 'chooser', depth: '0' });
    const root = fixture.nativeElement as HTMLElement;
    const tiles = () =>
      [...root.querySelectorAll('.app-choice-tile')].map((el) => el.textContent?.trim());

    expect(tiles()).toEqual(['CA', 'NO']);
    expect(root.querySelectorAll('[data-testid^="use-app-"]').length).toBe(2);

    const search = root.querySelector<HTMLInputElement>('[data-testid="chooser-search"]')!;
    search.value = 'note';
    search.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();

    expect(root.querySelectorAll('[data-testid^="use-app-"]').length).toBe(1);
    expect(root.textContent).toContain('Notepad');
    expect(root.textContent).toContain('Showing 1 of 2 apps');
    expect(root.querySelector('[data-testid="chooser-search-count"]')?.textContent).toContain(
      '1 match',
    );
    expect(tiles()).toEqual(['NO']);

    // Matches the launch target too, not only the display name.
    search.value = 'explorer.exe';
    search.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();
    expect(root.querySelectorAll('[data-testid^="use-app-"]').length).toBe(1);
    expect(root.textContent).toContain('Calculator');

    search.value = 'no-such-app';
    search.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();
    expect(root.querySelectorAll('[data-testid^="use-app-"]').length).toBe(0);
    expect(root.querySelector('[data-testid="chooser-section-apps"]')).toBeNull();
    expect(root.querySelector('[data-testid="chooser-search-empty"]')?.textContent).toContain(
      'No actions, apps, or tile types match',
    );

    root.querySelector<HTMLButtonElement>('[data-testid="chooser-search-empty-clear"]')!.click();
    fixture.detectChanges();
    expect(root.querySelectorAll('[data-testid^="use-app-"]').length).toBe(2);
    expect(search.value).toBe('');
  });

  it('puts a large search field in the New key header between the title and close button', async () => {
    const fixture = await create({ slot: '0', mode: 'chooser', depth: '0' });
    const root = fixture.nativeElement as HTMLElement;
    const header = root.querySelector<HTMLElement>('.page-header-inline')!;
    const title = header.querySelector('h1')!;
    const search = header.querySelector<HTMLInputElement>('[data-testid="chooser-search"]')!;
    const close = header.querySelector<HTMLButtonElement>('[aria-label="Close page"]')!;

    expect(title.textContent).toContain('New key');
    expect(search).not.toBeNull();
    expect(search.getAttribute('placeholder')).toContain('Search actions, apps, and more');
    expect(title.compareDocumentPosition(search) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(search.compareDocumentPosition(close) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();

    fixture.componentRef.setInput('mode', 'edit');
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
    expect(root.querySelector('[data-testid="chooser-search"]')).toBeNull();
  });

  it('searches actions, accounts and tile types from the header and auto-expands matches', async () => {
    const fixture = await create({ slot: '1', mode: 'chooser', depth: '0' });
    const root = fixture.nativeElement as HTMLElement;
    const search = root.querySelector<HTMLInputElement>('[data-testid="chooser-search"]')!;
    const type = (value: string) => {
      search.value = value;
      search.dispatchEvent(new Event('input', { bubbles: true }));
      fixture.detectChanges();
    };

    // Collapse installed apps first; search must still reveal matching apps.
    root.querySelector<HTMLButtonElement>('[data-testid="chooser-toggle-apps"]')!.click();
    fixture.detectChanges();
    expect(root.querySelector('[data-testid="use-app-0"]')).toBeNull();

    type('note');
    expect(root.querySelector('[data-testid="use-app-0"]')?.textContent).toContain('Notepad');
    expect(
      root.querySelector('[data-testid="chooser-toggle-apps"]')?.getAttribute('aria-expanded'),
    ).toBe('true');
    expect(root.querySelector('[data-testid="chooser-section-os"]')).toBeNull();

    // Search a Stream Deck built-in and an OS action.
    type('lock');
    expect(root.querySelector('[data-testid="use-system-action-os.lock"]')).not.toBeNull();
    expect(root.querySelector('[data-testid="chooser-section-streamdeck"]')).toBeNull();
    expect(root.querySelector('[data-testid="chooser-section-users"]')).toBeNull();
    expect(root.querySelector('[data-testid="chooser-search-count"]')?.textContent).toContain(
      '1 match',
    );

    type('timer');
    expect(root.querySelector('[data-testid="use-builtin-timer"]')).not.toBeNull();
    expect(root.querySelector('[data-testid="use-system-action-os.lock"]')).toBeNull();

    // Search tile types (create options).
    type('volume');
    expect(root.querySelector('[data-testid="create-action-volume_up"]')).not.toBeNull();
    expect(root.querySelector('[data-testid="create-action-volume_down"]')).not.toBeNull();
    expect(root.querySelector('[data-testid="create-action-hotkey"]')).toBeNull();
    expect(root.querySelector('[data-testid="chooser-search-count"]')?.textContent).toContain(
      '2 matches',
    );

    // Search a signed-in Windows account.
    type('devtips');
    expect(root.querySelector('[data-testid="use-user-account-devtips"]')).not.toBeNull();
    expect(root.querySelector('[data-testid="use-user-account-KOCO"]')).toBeNull();

    type('zzz-no-results');
    expect(root.querySelector('[data-testid="chooser-search-empty"]')).not.toBeNull();
    expect(root.querySelectorAll('.action-chooser-section').length).toBe(0);
    expect(root.querySelector('[data-testid="chooser-search-count"]')?.textContent).toContain(
      '0 matches',
    );

    // Escape clears the query and restores the user's prior collapsed state.
    search.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    fixture.detectChanges();
    expect(search.value).toBe('');
    expect(root.querySelector('[data-testid="chooser-search-empty"]')).toBeNull();
    expect(root.querySelector('[data-testid="chooser-section-apps"]')).not.toBeNull();
    expect(root.querySelector('[data-testid="use-app-0"]')).toBeNull();
    expect(root.querySelector('[data-testid="use-builtin-timer"]')).not.toBeNull();

    // The clear button also restores the full chooser.
    type('note');
    root.querySelector<HTMLButtonElement>('[data-testid="chooser-search-clear"]')!.click();
    fixture.detectChanges();
    expect(search.value).toBe('');
    expect(root.querySelector('[data-testid="chooser-section-apps"]')).not.toBeNull();
    expect(root.querySelector('[data-testid="use-app-0"]')).toBeNull();
    expect(root.querySelector('[data-testid="use-builtin-timer"]')).not.toBeNull();
  });

  it('collapses and expands chooser categories and remembers the state', async () => {
    const fixture = await create({ slot: '1', mode: 'chooser', depth: '0' });
    const root = fixture.nativeElement as HTMLElement;
    const appsToggle = () =>
      root.querySelector<HTMLButtonElement>('[data-testid="chooser-toggle-apps"]')!;

    expect(appsToggle().getAttribute('aria-expanded')).toBe('true');
    expect(root.querySelector('[data-testid="use-app-0"]')).not.toBeNull();
    expect(appsToggle().classList.contains('action-chooser-toggle')).toBe(true);

    appsToggle().click();
    fixture.detectChanges();
    expect(appsToggle().getAttribute('aria-expanded')).toBe('false');
    expect(root.querySelector('[data-testid="use-app-0"]')).toBeNull();
    expect(
      JSON.parse(localStorage.getItem('streamdeck.keyChooser.collapsedSections') ?? '[]'),
    ).toContain('apps');

    const inputToggle = root.querySelector<HTMLButtonElement>(
      '[data-testid="chooser-toggle-create-1"]',
    )!;
    inputToggle.click();
    fixture.detectChanges();
    expect(root.querySelector('[data-testid="create-action-hotkey"]')).toBeNull();
    // Other categories stay open.
    expect(root.querySelector('[data-testid="create-action-script"]')).not.toBeNull();
    expect(root.querySelector('[data-testid="create-action-media_playpause"]')).not.toBeNull();

    appsToggle().click();
    fixture.detectChanges();
    expect(appsToggle().getAttribute('aria-expanded')).toBe('true');
    expect(root.querySelector('[data-testid="use-app-0"]')).not.toBeNull();
  });

  it('edits a key in the focus key editor and saves it without a duplicate label field', async () => {
    const fixture = await create({ slot: '0', mode: 'edit', depth: '0' });
    const router = TestBed.inject(Router);
    vi.spyOn(router, 'navigate').mockResolvedValue(true);
    const root = fixture.nativeElement as HTMLElement;
    expect(root.querySelector('[data-testid="key-editor"]')).not.toBeNull();
    expect(root.textContent).toContain('Edit key');
    expect(root.textContent).toContain('Slot 1');
    expect(root.querySelector('[data-testid="key-preview"]')?.textContent).toContain('My Script');
    expect(root.textContent).toContain('Live key preview');
    expect(root.textContent).toContain('Key appearance');
    expect(root.textContent).toContain('Remove or delete');
    expect(root.querySelector('[data-testid="key-label"]')).toBeNull();

    const actionName = root.querySelector<HTMLInputElement>('[data-testid="action-name"]')!;
    actionName.value = 'My Script 2';
    actionName.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();
    expect(root.querySelector('[data-testid="key-preview"]')?.textContent).toContain('My Script 2');

    root.querySelector<HTMLButtonElement>('.icon-choice[title="Star"]')!.click();
    root.querySelector<HTMLButtonElement>('button[title="Teal"]')!.click();
    fixture.detectChanges();
    expect(
      root
        .querySelector<HTMLElement>('[data-testid="key-preview"]')
        ?.style.getPropertyValue('--key-accent'),
    ).toBe('#2dd4bf');
    expect(root.querySelector('[data-testid="reset-key-appearance"]')).not.toBeNull();

    root.querySelector<HTMLButtonElement>('[data-testid="save-key"]')!.click();
    await fixture.whenStable();
    await Promise.resolve();
    fixture.detectChanges();

    expect(api.saveProfile).toHaveBeenCalledTimes(1);
    expect(api.saveProfile.mock.calls[0]?.[0].keys[0]).toMatchObject({
      slot: 0,
      actionId: 'custom.1',
      label: null,
      icon: 'star',
      color: '#2dd4bf',
    });
  });

  it('returns to the Layout manager page after saving a key opened from it', async () => {
    const fixture = await create({ slot: '0', mode: 'edit', depth: '0', from: 'layout' });
    const router = TestBed.inject(Router);
    const navigate = vi.spyOn(router, 'navigate').mockResolvedValue(true);
    const back = vi.spyOn(TestBed.inject(Location), 'back');
    const root = fixture.nativeElement as HTMLElement;

    root.querySelector<HTMLButtonElement>('[data-testid="save-key"]')!.click();
    await fixture.whenStable();
    await Promise.resolve();
    fixture.detectChanges();

    const returnedToLayout =
      back.mock.calls.length > 0 ||
      navigate.mock.calls.some(
        ([commands]) => Array.isArray(commands) && commands.join('/') === '/profiles/main/layout',
      );
    expect(returnedToLayout).toBe(true);
  });

  it('resets overridden icon and color from the appearance card', async () => {
    const fixture = await create({ slot: '0', mode: 'edit', depth: '0' });
    const root = fixture.nativeElement as HTMLElement;

    root.querySelector<HTMLButtonElement>('.icon-choice[title="Star"]')!.click();
    root.querySelector<HTMLButtonElement>('button[title="Teal"]')!.click();
    fixture.detectChanges();

    root.querySelector<HTMLButtonElement>('[data-testid="reset-key-appearance"]')!.click();
    fixture.detectChanges();

    expect(root.querySelector('[data-testid="reset-key-appearance"]')).toBeNull();
    expect(
      root
        .querySelector<HTMLElement>('[data-testid="key-preview"]')
        ?.style.getPropertyValue('--key-accent'),
    ).toBe('');
  });

  it('shows Toggle lit state and replays the Momentary flash when Feedback changes', async () => {
    const fixture = await create({ slot: '0', mode: 'edit', depth: '0' });
    const root = fixture.nativeElement as HTMLElement;
    const preview = root.querySelector<HTMLButtonElement>('[data-testid="key-preview"]')!;

    expect(preview.classList.contains('is-lit')).toBe(false);
    expect(preview.getAttribute('aria-label')).toContain('Momentary feedback');
    expect(root.textContent).toContain('Momentary (flash only) is selected');

    root.querySelector<HTMLButtonElement>('[data-testid="action-feedback"]')!.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="action-feedback-option-toggle"]')!.click();
    fixture.detectChanges();

    expect(preview.classList.contains('is-lit')).toBe(true);
    expect(preview.classList.contains('is-flashing')).toBe(true);
    expect(preview.textContent).toContain('LIT');
    expect(preview.getAttribute('aria-label')).toContain('Toggle feedback');
    expect(root.textContent).toContain('Toggle (stays lit) is selected');

    preview.click();
    fixture.detectChanges();
    expect(preview.classList.contains('is-lit')).toBe(false);
    expect(preview.textContent).toContain('OFF');

    preview.click();
    fixture.detectChanges();
    expect(preview.classList.contains('is-lit')).toBe(true);

    root.querySelector<HTMLButtonElement>('[data-testid="action-feedback"]')!.click();
    fixture.detectChanges();
    root
      .querySelector<HTMLButtonElement>('[data-testid="action-feedback-option-momentary"]')!
      .click();
    fixture.detectChanges();

    expect(preview.classList.contains('is-lit')).toBe(false);
    expect(preview.classList.contains('is-flashing')).toBe(true);
    expect(preview.getAttribute('aria-label')).toContain('Momentary feedback');
  });

  it('previews the selected Animation preset in the key preview', async () => {
    const fixture = await create({ slot: '0', mode: 'edit', depth: '0' });
    const root = fixture.nativeElement as HTMLElement;
    const preview = root.querySelector<HTMLButtonElement>('[data-testid="key-preview"]')!;

    expect(preview.getAttribute('data-animation')).toBe('classic');
    expect(preview.getAttribute('aria-label')).toContain('3D Classic animation');
    expect(root.textContent).toContain('3D Classic animation');

    root.querySelector<HTMLButtonElement>('[data-testid="action-animation"]')!.click();
    fixture.detectChanges();
    root
      .querySelector<HTMLButtonElement>('[data-testid="action-animation-option-bounce"]')!
      .click();
    fixture.detectChanges();

    expect(preview.getAttribute('data-animation')).toBe('bounce');
    expect(preview.classList.contains('is-flashing')).toBe(true);
    expect(preview.getAttribute('aria-label')).toContain('Bounce animation');
    expect(root.textContent).toContain('Bounce animation');
  });

  it('shows no feedback or animation when both None options are selected', async () => {
    const fixture = await create({ slot: '0', mode: 'edit', depth: '0' });
    const root = fixture.nativeElement as HTMLElement;
    const preview = root.querySelector<HTMLButtonElement>('[data-testid="key-preview"]')!;

    root.querySelector<HTMLButtonElement>('[data-testid="action-feedback"]')!.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="action-feedback-option-none"]')!.click();
    fixture.detectChanges();

    expect(preview.textContent).toContain('NONE');
    expect(preview.classList.contains('is-lit')).toBe(false);
    expect(preview.classList.contains('is-flashing')).toBe(false);
    expect(preview.getAttribute('aria-label')).toContain('no feedback');
    expect(root.textContent).toContain('No feedback is selected');
    expect(root.querySelector('.chip-active')?.textContent).toContain('No feedback');

    preview.click();
    fixture.detectChanges();
    expect(preview.classList.contains('is-lit')).toBe(false);
    expect(preview.classList.contains('is-flashing')).toBe(false);

    root.querySelector<HTMLButtonElement>('[data-testid="action-animation"]')!.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="action-animation-option-none"]')!.click();
    fixture.detectChanges();
    expect(preview.getAttribute('data-animation')).toBe('none');
  });

  it('applies background and typography controls to the preview and resets them', async () => {
    const fixture = await create({ slot: '0', mode: 'edit', depth: '0' });
    const root = fixture.nativeElement as HTMLElement;
    const preview = root.querySelector<HTMLButtonElement>('[data-testid="key-preview"]')!;

    expect(preview.classList.contains('key-has-art')).toBe(false);
    expect(preview.classList.contains('key-valign-top')).toBe(false);

    root.querySelector<HTMLButtonElement>('[data-testid="key-bg-art-aurora"]')!.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="key-bg-animation"]')!.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="key-bg-animation-option-drift"]')!.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="key-text-font"]')!.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="key-text-font-option-mono"]')!.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="key-text-size-large"]')!.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="key-text-position-left-top"]')!.click();
    fixture.detectChanges();

    expect(preview.classList.contains('key-has-art')).toBe(true);
    expect(preview.classList.contains('key-bg-anim-drift')).toBe(true);
    expect(preview.classList.contains('key-font-mono')).toBe(true);
    expect(preview.classList.contains('key-text-large')).toBe(true);
    expect(preview.classList.contains('key-halign-left')).toBe(true);
    expect(preview.classList.contains('key-valign-top')).toBe(true);
    expect(preview.style.getPropertyValue('--key-art')).toContain('radial-gradient');

    root.querySelector<HTMLButtonElement>('[data-testid="reset-key-appearance"]')!.click();
    fixture.detectChanges();
    expect(preview.classList.contains('key-has-art')).toBe(false);
    expect(preview.classList.contains('key-font-mono')).toBe(false);
    expect(preview.classList.contains('key-valign-top')).toBe(false);
    expect(preview.style.getPropertyValue('--key-art')).toBe('');
    expect(root.querySelector('[data-testid="reset-key-appearance"]')).toBeNull();
  });
});
