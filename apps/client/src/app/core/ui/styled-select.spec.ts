import { TestBed } from '@angular/core/testing';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { StyledSelect, type SelectOption } from './styled-select';

const options: SelectOption[] = [
  { value: 'alpha', label: 'Alpha', description: 'First option', icon: 'star' },
  { value: 'beta', label: 'Beta', description: 'Unavailable option', icon: 'zap', disabled: true },
  { value: 'gamma', label: 'Gamma', description: 'Third option', icon: 'terminal' },
];

describe('StyledSelect', () => {
  beforeEach(async () => {
    await TestBed.configureTestingModule({ imports: [StyledSelect] }).compileComponents();
  });

  afterEach(() => {
    TestBed.resetTestingModule();
  });

  function create(value: string | null = 'alpha') {
    const fixture = TestBed.createComponent(StyledSelect);
    fixture.componentRef.setInput('options', options);
    fixture.componentRef.setInput('value', value);
    fixture.componentRef.setInput('testId', 'test-select');
    fixture.componentRef.setInput('ariaLabel', 'Test select');
    fixture.detectChanges();
    const emitted: string[] = [];
    fixture.componentInstance.valueChange.subscribe((next) => emitted.push(next));
    return { fixture, emitted };
  }

  it('renders rich options, a selected check, and disables unavailable choices', () => {
    const { fixture, emitted } = create('alpha');
    const root = fixture.nativeElement as HTMLElement;
    const trigger = root.querySelector<HTMLButtonElement>('[data-testid="test-select"]')!;

    expect(trigger.textContent).toContain('Alpha');
    expect(trigger.getAttribute('aria-expanded')).toBe('false');
    trigger.click();
    fixture.detectChanges();

    expect(trigger.getAttribute('aria-expanded')).toBe('true');
    const rows = root.querySelectorAll<HTMLButtonElement>('.select-option');
    expect(rows).toHaveLength(3);
    expect(rows[0]?.textContent).toContain('Alpha');
    expect(rows[0]?.textContent).toContain('First option');
    expect(rows[0]?.getAttribute('aria-selected')).toBe('true');
    expect(rows[0]?.querySelector('app-icon')).not.toBeNull();
    expect(rows[1]?.disabled).toBe(true);

    rows[1]?.click();
    expect(emitted).toEqual([]);
    rows[2]?.click();
    fixture.detectChanges();
    expect(emitted).toEqual(['gamma']);
    expect(trigger.getAttribute('aria-expanded')).toBe('false');
  });

  it('supports keyboard navigation, skips disabled options, and closes on Escape', () => {
    const { fixture, emitted } = create('alpha');
    const root = fixture.nativeElement as HTMLElement;
    const trigger = root.querySelector<HTMLButtonElement>('[data-testid="test-select"]')!;
    trigger.focus();

    trigger.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }));
    fixture.detectChanges();
    expect(trigger.getAttribute('aria-expanded')).toBe('true');
    expect(root.querySelector('.select-option.active')?.textContent).toContain('Alpha');

    trigger.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }));
    fixture.detectChanges();
    expect(root.querySelector('.select-option.active')?.textContent).toContain('Gamma');

    trigger.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    fixture.detectChanges();
    expect(emitted).toEqual(['gamma']);
    expect(trigger.getAttribute('aria-expanded')).toBe('false');

    trigger.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true }));
    fixture.detectChanges();
    expect(trigger.getAttribute('aria-expanded')).toBe('true');
    let leakedEscape = false;
    const documentListener = () => {
      leakedEscape = true;
    };
    document.addEventListener('keydown', documentListener);
    const escape = new KeyboardEvent('keydown', {
      key: 'Escape',
      bubbles: true,
      cancelable: true,
    });
    trigger.dispatchEvent(escape);
    document.removeEventListener('keydown', documentListener);
    fixture.detectChanges();
    expect(trigger.getAttribute('aria-expanded')).toBe('false');
    expect(escape.defaultPrevented).toBe(true);
    expect(leakedEscape).toBe(false);
    expect(document.activeElement).toBe(trigger);
  });

  it('closes when clicking outside the control', () => {
    const { fixture } = create('alpha');
    const root = fixture.nativeElement as HTMLElement;
    const trigger = root.querySelector<HTMLButtonElement>('[data-testid="test-select"]')!;
    trigger.click();
    fixture.detectChanges();
    expect(trigger.getAttribute('aria-expanded')).toBe('true');

    document.body.click();
    fixture.detectChanges();
    expect(trigger.getAttribute('aria-expanded')).toBe('false');
  });
});
