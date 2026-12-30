import { TestBed } from '@angular/core/testing';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { KeyIconPicker } from './key-icon-picker';

describe('KeyIconPicker', () => {
  beforeEach(async () => {
    await TestBed.configureTestingModule({ imports: [KeyIconPicker] }).compileComponents();
  });

  afterEach(() => {
    TestBed.resetTestingModule();
  });

  async function create(selected: string | null = null, defaultIcon: string | null = 'terminal') {
    const fixture = TestBed.createComponent(KeyIconPicker);
    fixture.componentRef.setInput('selected', selected);
    fixture.componentRef.setInput('defaultIcon', defaultIcon);
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
    return fixture;
  }

  it('renders the full visual icon grid with a live action-default choice', async () => {
    const fixture = await create();
    const root = fixture.nativeElement as HTMLElement;

    expect(root.querySelectorAll('.icon-choice')).toHaveLength(41);
    expect(root.querySelector('.icon-default-choice')?.getAttribute('aria-pressed')).toBe('true');
    expect(root.querySelector('.icon-default-choice')?.textContent).toContain('Default · Terminal');
    expect(root.querySelector('.icon-choice[title="Terminal"]')).not.toBeNull();
    expect(root.querySelector('.icon-choice[title="Fader"]')).not.toBeNull();
    expect(root.querySelector('.icon-choice[title="Star"]')?.getAttribute('aria-label')).toBe(
      'Use Star icon',
    );
  });

  it('filters icons and emits either a chosen icon or the default', async () => {
    const fixture = await create('star');
    const root = fixture.nativeElement as HTMLElement;
    const emitted: (string | null)[] = [];
    fixture.componentInstance.iconChange.subscribe((value) => emitted.push(value));

    expect(root.querySelector('.icon-choice.selected')?.getAttribute('title')).toBe('Star');

    const search = root.querySelector<HTMLInputElement>('.icon-search')!;
    search.value = 'mic';
    search.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();

    expect(
      [...root.querySelectorAll('.icon-choice')].map((button) => button.getAttribute('title')),
    ).toEqual(['Microphone', 'Muted mic']);
    expect(root.textContent).toContain('2 of 41 icons');

    root.querySelector<HTMLButtonElement>('.icon-choice[title="Muted mic"]')!.click();
    root.querySelector<HTMLButtonElement>('.icon-default-choice')!.click();
    expect(emitted).toEqual(['mic-off', null]);

    search.value = 'zzzz';
    search.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();
    expect(root.textContent).toContain('No icons match “zzzz”.');
  });
});
