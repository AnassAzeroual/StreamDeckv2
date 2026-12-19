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
} from '../../core/api/bindings';
import { ClientApi } from '../../core/api/client-api';
import { ClientStore } from '../../core/state/client-store';
import { applicationIconKey } from '../../core/state/application-icons';
import { ProfileEditorPage } from './profile-editor-page';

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
    signedIn: true,
    sessionId: 1,
    sessionState: 'Active',
  },
  {
    name: 'KOCO',
    signedIn: false,
    sessionId: null,
    sessionState: null,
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
    setUserCredential: ReturnType<typeof vi.fn>;
  };
  let refresh: ReturnType<typeof vi.fn>;
  let applicationIcons: ReturnType<typeof signal<ReadonlyMap<string, string>>>;

  beforeEach(async () => {
    localStorage.clear();
    api = {
      getProfile: vi.fn().mockResolvedValue(structuredClone(profile)),
      saveProfile: vi.fn().mockImplementation(async (next: ProfileDto) => next),
      saveCustomAction: vi.fn().mockImplementation(async (next: CustomAction) => next),
      deleteCustomAction: vi.fn().mockResolvedValue(undefined),
      deleteProfile: vi.fn().mockResolvedValue(undefined),
      setUserCredential: vi.fn().mockResolvedValue(undefined),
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
    expect(root.querySelector<HTMLInputElement>('[data-testid="profile-name"]')?.value).toBe('Main');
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
    expect(
      back.mock.calls.length > 0 || navigateByUrl.mock.calls.length > 0,
    ).toBe(true);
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
    expect(navigate).toHaveBeenCalledWith([], expect.objectContaining({ queryParams: { mode: 'edit' } }));

    const discard = [...root.querySelectorAll<HTMLButtonElement>('button')].find((button) =>
      button.textContent?.includes('Discard changes'),
    );
    discard!.click();
    fixture.detectChanges();
    await fixture.whenStable();
    expect(navigate).toHaveBeenCalledWith(['/deck'], expect.objectContaining({ replaceUrl: true }));
  });

  it('lists user accounts with password inputs and creates switch / sign-in keys', async () => {
    const fixture = await create({ slot: '1', mode: 'chooser', depth: '0' });
    const router = TestBed.inject(Router);
    const navigate = vi.spyOn(router, 'navigate').mockResolvedValue(true);
    const root = fixture.nativeElement as HTMLElement;

    const section = root.querySelector('[data-testid="chooser-section-users"]');
    expect(section?.textContent).toContain('User accounts');
    expect(section?.textContent).toContain('devtips');
    expect(section?.textContent).toContain('KOCO');
    expect(section?.textContent).toContain('Signed in');
    expect(section?.textContent).toContain('Not signed in');
    expect(root.querySelector('[data-testid="user-password-devtips"]')).not.toBeNull();
    expect(root.querySelector('[data-testid="user-password-KOCO"]')).not.toBeNull();
    // User accounts is the first chooser category.
    expect(root.querySelector('.action-chooser-toggle')?.getAttribute('data-testid')).toBe(
      'chooser-toggle-users',
    );

    // Signed-in account with empty password: no credential RPC, session switch.
    root.querySelector<HTMLButtonElement>('[data-testid="use-user-account-devtips"]')!.click();
    await fixture.whenStable();
    fixture.detectChanges();
    expect(api.setUserCredential).not.toHaveBeenCalled();
    expect(navigate).toHaveBeenCalledWith([], expect.objectContaining({ queryParams: { mode: 'edit' } }));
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

    // Offline account with a password: credential saved, auto-login action.
    fixture.componentRef.setInput('mode', 'chooser');
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
    const password = root.querySelector<HTMLInputElement>('[data-testid="user-password-KOCO"]')!;
    password.value = 'koco-secret';
    password.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>('[data-testid="use-user-account-KOCO"]')!.click();
    await fixture.whenStable();
    await Promise.resolve();
    fixture.detectChanges();
    expect(api.setUserCredential).toHaveBeenCalledWith('KOCO', 'koco-secret');
    fixture.componentRef.setInput('mode', 'edit');
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
    expect(root.querySelector<HTMLInputElement>('[data-testid="action-name"]')?.value).toBe(
      'Sign in as KOCO',
    );
    expect(root.querySelector<HTMLInputElement>('[data-testid="step-0-args"]')?.value).toContain(
      'auto_login, -User, KOCO',
    );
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

  it('filters installed apps with the chooser search and shows monogram tiles', async () => {
    const fixture = await create({ slot: '1', mode: 'chooser', depth: '0' });
    const root = fixture.nativeElement as HTMLElement;
    const tiles = () =>
      [...root.querySelectorAll('.app-choice-tile')].map((el) => el.textContent?.trim());

    expect(tiles()).toEqual(['CA', 'NO']);
    expect(root.querySelectorAll('[data-testid^="use-app-"]').length).toBe(2);

    const search = root.querySelector<HTMLInputElement>('[data-testid="apps-search"]')!;
    search.value = 'note';
    search.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();

    expect(root.querySelectorAll('[data-testid^="use-app-"]').length).toBe(1);
    expect(root.textContent).toContain('Notepad');
    expect(root.textContent).toContain('Showing 1 of 2 apps');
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
    expect(root.textContent).toContain('No installed apps match');

    root.querySelector<HTMLButtonElement>('[data-testid="apps-search-clear"]')!.click();
    fixture.detectChanges();
    expect(root.querySelectorAll('[data-testid^="use-app-"]').length).toBe(2);
    expect(search.value).toBe('');
  });

  it('collapses and expands chooser categories and remembers the state', async () => {
    const fixture = await create({ slot: '1', mode: 'chooser', depth: '0' });
    const root = fixture.nativeElement as HTMLElement;
    const appsToggle = () => root.querySelector<HTMLButtonElement>('[data-testid="chooser-toggle-apps"]')!;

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

  it('edits a key in the focus key editor and saves it', async () => {
    const fixture = await create({ slot: '0', mode: 'edit', depth: '0' });
    const router = TestBed.inject(Router);
    vi.spyOn(router, 'navigate').mockResolvedValue(true);
    const root = fixture.nativeElement as HTMLElement;
    expect(root.querySelector('[data-testid="key-editor"]')).not.toBeNull();
    expect(root.textContent).toContain('Edit key');
    expect(root.textContent).toContain('Slot 1');

    const label = root.querySelector<HTMLInputElement>('[data-testid="key-label"]')!;
    label.value = 'Launch script';
    label.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();

    root.querySelector<HTMLButtonElement>('[data-testid="save-key"]')!.click();
    await fixture.whenStable();
    await Promise.resolve();
    fixture.detectChanges();

    expect(api.saveProfile).toHaveBeenCalledTimes(1);
    expect(api.saveProfile.mock.calls[0]?.[0].keys[0]).toMatchObject({
      slot: 0,
      actionId: 'custom.1',
      label: 'Launch script',
    });
  });
});
