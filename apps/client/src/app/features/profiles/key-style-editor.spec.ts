import { ComponentFixture, TestBed } from '@angular/core/testing';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { KeyStyleEditor } from './key-style-editor';
import { EMPTY_KEY_APPEARANCE, type KeyAppearance } from './key-style';

describe('KeyStyleEditor', () => {
  beforeEach(async () => {
    await TestBed.configureTestingModule({ imports: [KeyStyleEditor] }).compileComponents();
  });

  afterEach(() => {
    TestBed.resetTestingModule();
  });

  async function create() {
    const fixture = TestBed.createComponent(KeyStyleEditor);
    fixture.componentRef.setInput('appearance', { ...EMPTY_KEY_APPEARANCE });
    fixture.detectChanges();
    let latest: KeyAppearance = { ...EMPTY_KEY_APPEARANCE };
    fixture.componentInstance.appearanceChange.subscribe((next) => {
      latest = next;
      fixture.componentRef.setInput('appearance', next);
      fixture.detectChanges();
    });
    return { fixture, latest: () => latest };
  }

  function pick(
    fixture: ComponentFixture<KeyStyleEditor>,
    root: HTMLElement,
    testId: string,
    value: string,
  ): void {
    root.querySelector<HTMLButtonElement>(`[data-testid="${testId}"]`)!.click();
    fixture.detectChanges();
    root.querySelector<HTMLButtonElement>(`[data-testid="${testId}-option-${value}"]`)!.click();
    fixture.detectChanges();
  }

  it('exposes background, font, size, and 3x3 text-position controls', async () => {
    const { fixture } = await create();
    const root = fixture.nativeElement as HTMLElement;

    expect(root.querySelectorAll('.art-choice')).toHaveLength(9);
    expect(root.querySelectorAll('.position-option')).toHaveLength(9);
    expect(root.querySelector('[data-testid="key-bg-animation"]')).not.toBeNull();
    expect(root.querySelector('[data-testid="key-text-font"]')).not.toBeNull();
    expect(root.querySelectorAll('.size-option')).toHaveLength(3);
    expect(root.querySelectorAll('app-key-color-picker')).toHaveLength(2);
    expect(root.querySelector('.position-option.selected')?.getAttribute('aria-label')).toBe(
      'Center',
    );
  });

  it('emits background art, motion, color, typography, and position choices', async () => {
    const { fixture, latest } = await create();
    const root = fixture.nativeElement as HTMLElement;

    root.querySelector<HTMLButtonElement>('[data-testid="key-bg-art-aurora"]')!.click();
    fixture.detectChanges();
    expect(latest().backgroundImage).toBe('aurora');

    pick(fixture, root, 'key-bg-animation', 'drift');
    expect(latest().backgroundAnimation).toBe('drift');

    pick(fixture, root, 'key-text-font', 'mono');
    expect(latest().textFont).toBe('mono');

    root.querySelector<HTMLButtonElement>('[data-testid="key-text-size-large"]')!.click();
    fixture.detectChanges();
    expect(latest().textSize).toBe('large');

    root.querySelector<HTMLButtonElement>('[data-testid="key-text-position-left-top"]')!.click();
    fixture.detectChanges();
    expect(latest().textAlign).toBe('left');
    expect(latest().textValign).toBe('top');

    const pickers = root.querySelectorAll<HTMLElement>('app-key-color-picker');
    pickers[0]!.querySelector<HTMLButtonElement>('button[title="Sky"]')!.click();
    fixture.detectChanges();
    expect(latest().backgroundColor).toBe('#38bdf8');
    pickers[1]!.querySelector<HTMLButtonElement>('button[title="Amber"]')!.click();
    fixture.detectChanges();
    expect(latest().textColor).toBe('#f59e0b');
  });
});
