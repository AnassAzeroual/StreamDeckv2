import { TestBed } from '@angular/core/testing';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { KeyColorPicker } from './key-color-picker';

describe('KeyColorPicker', () => {
  beforeEach(async () => {
    await TestBed.configureTestingModule({ imports: [KeyColorPicker] }).compileComponents();
  });

  afterEach(() => {
    TestBed.resetTestingModule();
  });

  function create() {
    const fixture = TestBed.createComponent(KeyColorPicker);
    fixture.componentRef.setInput('selected', null);
    fixture.detectChanges();
    let emitted: string | null | undefined;
    fixture.componentInstance.colorChange.subscribe((value) => {
      emitted = value;
      fixture.componentRef.setInput('selected', value);
      fixture.detectChanges();
    });
    return { fixture, emitted: () => emitted };
  }

  it('offers the named palette and emits a selected preset with reset', () => {
    const { fixture, emitted } = create();
    const root = fixture.nativeElement as HTMLElement;

    expect(root.querySelectorAll('.color-option:not(.color-option-default)')).toHaveLength(16);
    expect(root.querySelector('.color-current')?.textContent).toBe('Action default');
    expect(root.querySelector('.color-reset')).toBeNull();

    root.querySelector<HTMLButtonElement>('button[title="Teal"]')!.click();
    fixture.detectChanges();

    expect(emitted()).toBe('#2dd4bf');
    expect(root.querySelector('.color-option.selected[title="Teal"]')).not.toBeNull();
    expect(root.querySelector('.color-current')?.textContent).toBe('Teal');

    root.querySelector<HTMLButtonElement>('.color-reset')!.click();
    fixture.detectChanges();
    expect(emitted()).toBeNull();
    expect(root.querySelector('.color-current')?.textContent).toBe('Action default');
  });

  it('supports a custom hex color and shows when it is in use', () => {
    const { fixture, emitted } = create();
    const root = fixture.nativeElement as HTMLElement;

    const input = root.querySelector<HTMLInputElement>('input[type="color"]')!;
    input.value = '#a1b2c3';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();

    expect(emitted()).toBe('#a1b2c3');
    expect(root.querySelector('.color-custom-button')?.classList.contains('has-custom')).toBe(true);
    expect(root.querySelector('.color-current')?.textContent).toBe('#a1b2c3');
    expect(root.textContent).toContain('Custom');
  });
});
