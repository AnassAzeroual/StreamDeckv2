import { TestBed } from '@angular/core/testing';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { ApplicationDto } from '../../core/api/bindings';
import { ApplicationPicker } from './application-picker';

const applications: ApplicationDto[] = [
  { name: 'Notepad', path: 'C:\\Windows\\notepad.exe', args: [] },
  { name: 'Calculator', path: 'explorer.exe', args: ['shell:AppsFolder\\calc!App'] },
  { name: 'Visual Studio Code', path: 'C:\\Code\\Code.exe', args: ['--new-window'] },
];

describe('ApplicationPicker', () => {
  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [ApplicationPicker],
    }).compileComponents();
  });

  afterEach(() => {
    TestBed.resetTestingModule();
  });

  it('filters by name, path and args, and emits the picked application', async () => {
    const fixture = TestBed.createComponent(ApplicationPicker);
    fixture.componentRef.setInput('applications', applications);
    fixture.componentRef.setInput('currentTarget', 'C:\\Windows\\notepad.exe');
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
    const root = fixture.nativeElement as HTMLElement;

    expect(root.querySelectorAll('.app-picker-row').length).toBe(3);
    expect(root.textContent).toContain('Notepad');
    expect(root.textContent).toContain('Current');

    const picked: ApplicationDto[] = [];
    fixture.componentInstance.pick.subscribe((application) => picked.push(application));

    const search = root.querySelector<HTMLInputElement>('[data-testid="app-picker-search"]')!;
    search.value = 'calc';
    search.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();

    const rows = root.querySelectorAll<HTMLButtonElement>('.app-picker-row');
    expect(rows.length).toBe(1);
    expect(root.textContent).toContain('1 of 3 applications');
    rows[0]!.click();
    expect(picked[0]?.name).toBe('Calculator');
  });

  it('shows an empty-state message when no application matches', async () => {
    const fixture = TestBed.createComponent(ApplicationPicker);
    fixture.componentRef.setInput('applications', []);
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
    expect((fixture.nativeElement as HTMLElement).textContent).toContain(
      'The PC did not report installed applications',
    );
  });
});
