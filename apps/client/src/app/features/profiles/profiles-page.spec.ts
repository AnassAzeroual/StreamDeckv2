import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { provideRouter, Router } from '@angular/router';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type {
  CustomActionDto_Serialize as CustomAction,
  ProfileSummaryDto,
} from '../../core/api/bindings';
import { ClientApi } from '../../core/api/client-api';
import { ClientStore } from '../../core/state/client-store';
import { ProfilesPage } from './profiles-page';
import { layoutErrorMessage } from './profile-utils';

const profiles: ProfileSummaryDto[] = [
  { id: 'main', name: 'Main', layout: { columns: 5, rows: 8 }, keyCount: 5, active: true },
  { id: 'second', name: 'Second', layout: { columns: 4, rows: 8 }, keyCount: 2, active: false },
  { id: 'folder', name: 'Folder', layout: { columns: 5, rows: 8 }, keyCount: 1, active: false },
];

const actions = [
  { id: 'folder-action', steps: [{ type: 'folder', profileId: 'folder' }] },
] as unknown as CustomAction[];

describe('ProfilesPage', () => {
  let api: {
    createProfile: ReturnType<typeof vi.fn>;
    activateProfile: ReturnType<typeof vi.fn>;
  };
  let refresh: ReturnType<typeof vi.fn>;

  beforeEach(async () => {
    api = {
      createProfile: vi
        .fn()
        .mockImplementation(async (name: string, columns: number, rows: number) => ({
          id: 'created-1',
          name,
          layout: { columns, rows },
          keys: [],
          customActions: [],
        })),
      activateProfile: vi.fn().mockResolvedValue(undefined),
    };
    refresh = vi.fn().mockResolvedValue(undefined);
    await TestBed.configureTestingModule({
      imports: [ProfilesPage],
      providers: [
        provideRouter([]),
        { provide: ClientApi, useValue: api },
        {
          provide: ClientStore,
          useValue: {
            profiles: signal(profiles),
            customActions: signal(actions),
            selectedServerId: signal('srv-1'),
            refresh,
          },
        },
      ],
    }).compileComponents();
  });

  afterEach(() => {
    TestBed.resetTestingModule();
  });

  it('lists root profiles (excluding folder pages) and hides Active action for the active one', async () => {
    const fixture = TestBed.createComponent(ProfilesPage);
    fixture.detectChanges();
    await fixture.whenStable();
    const root = fixture.nativeElement as HTMLElement;

    expect(root.querySelectorAll('.profile-row').length).toBe(2);
    expect(root.textContent).toContain('Main');
    expect(root.textContent).toContain('Second');
    expect(root.textContent).not.toContain('Folder');
    expect(root.querySelector('.profile-active')?.textContent).toContain('Active');
  });

  it('activates another profile via Use', async () => {
    const fixture = TestBed.createComponent(ProfilesPage);
    fixture.detectChanges();
    await fixture.whenStable();
    const root = fixture.nativeElement as HTMLElement;
    const rows = [...root.querySelectorAll('.profile-row')];
    const use = [...rows[1]!.querySelectorAll('button')].find((button) =>
      button.textContent?.includes('Use'),
    );
    use!.click();
    await fixture.whenStable();
    expect(api.activateProfile).toHaveBeenCalledWith('second', 'srv-1');
    expect(refresh).toHaveBeenCalledWith(true);
  });

  it('creates a profile with the chosen preset and navigates to its editor', async () => {
    const fixture = TestBed.createComponent(ProfilesPage);
    fixture.detectChanges();
    await fixture.whenStable();
    const router = TestBed.inject(Router);
    const navigate = vi.spyOn(router, 'navigateByUrl').mockResolvedValue(true);
    const root = fixture.nativeElement as HTMLElement;
    const nameInput = root.querySelector<HTMLInputElement>('input[formcontrolname="name"]')!;
    nameInput.value = 'Editing 32';
    nameInput.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();

    const preset = [...root.querySelectorAll<HTMLButtonElement>('.preset-button')].find((button) =>
      button.textContent?.includes('4×8'),
    )!;
    preset.click();
    fixture.detectChanges();
    expect(preset.getAttribute('aria-pressed')).toBe('true');

    const form = root.querySelector<HTMLFormElement>('form')!;
    form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await fixture.whenStable();

    expect(api.createProfile).toHaveBeenCalledWith('Editing 32', 4, 8);
    expect(refresh).toHaveBeenCalledWith(true);
    expect(navigate).toHaveBeenCalledWith('/profiles/created-1/edit');
  });

  it('surfaces the shared grid validation message and disables create for invalid grids', async () => {
    const fixture = TestBed.createComponent(ProfilesPage);
    fixture.detectChanges();
    await fixture.whenStable();
    const root = fixture.nativeElement as HTMLElement;
    const nameInput = root.querySelector<HTMLInputElement>('input[formcontrolname="name"]')!;
    nameInput.value = 'Bad grid';
    nameInput.dispatchEvent(new Event('input', { bubbles: true }));
    const columnsInput = root.querySelector<HTMLInputElement>('input[formcontrolname="columns"]')!;
    columnsInput.value = '9';
    columnsInput.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();

    expect(root.querySelector('[data-testid="grid-error"]')?.textContent).toContain(
      layoutErrorMessage(9, 5)!,
    );
    expect(root.querySelector<HTMLButtonElement>('.create-submit')?.disabled).toBe(true);
  });

  it('navigates to the full-page delete confirmation and editor', async () => {
    const fixture = TestBed.createComponent(ProfilesPage);
    fixture.detectChanges();
    await fixture.whenStable();
    const router = TestBed.inject(Router);
    const navigate = vi.spyOn(router, 'navigateByUrl').mockResolvedValue(true);
    const root = fixture.nativeElement as HTMLElement;
    const rows = [...root.querySelectorAll('.profile-row')];

    const edit = [...rows[1]!.querySelectorAll('button')].find((button) =>
      button.textContent?.includes('Edit'),
    );
    edit!.click();
    expect(navigate).toHaveBeenCalledWith('/profiles/second/edit');

    const del = [...rows[1]!.querySelectorAll('button')].find(
      (button) => button.getAttribute('aria-label') === 'Delete Second',
    );
    del!.click();
    expect(navigate).toHaveBeenCalledWith('/profiles/second/delete');
  });
});
