import { TestBed } from '@angular/core/testing';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { HotkeyRecorder } from './hotkey-recorder';

describe('HotkeyRecorder', () => {
  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [HotkeyRecorder],
    }).compileComponents();
  });

  afterEach(() => {
    TestBed.resetTestingModule();
  });

  it('captures a chord and emits it on Save', async () => {
    const fixture = TestBed.createComponent(HotkeyRecorder);
    fixture.componentRef.setInput('current', 'ctrl+o');
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
    const saved: string[] = [];
    fixture.componentInstance.saveChord.subscribe((chord) => saved.push(chord));

    window.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'k', code: 'KeyK', ctrlKey: true, bubbles: true }),
    );
    fixture.detectChanges();
    const root = fixture.nativeElement as HTMLElement;
    expect(root.textContent).toContain('Ctrl + K');
    expect(root.querySelector('[data-testid="hotkey-chord-code"]')?.textContent).toContain('ctrl+k');

    root.querySelector<HTMLButtonElement>('[data-testid="hotkey-save"]')!.click();
    expect(saved).toEqual(['ctrl+k']);
    fixture.destroy();
  });

  it('shows macOS labels and hints when the target server is macOS', async () => {
    const fixture = TestBed.createComponent(HotkeyRecorder);
    fixture.componentRef.setInput('platform', 'macos');
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
    const root = fixture.nativeElement as HTMLElement;

    expect(root.textContent).toContain('Cmd+Tab');
    expect(root.textContent).not.toContain('Win+L');
    window.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'w', code: 'KeyW', metaKey: true, bubbles: true }),
    );
    fixture.detectChanges();
    expect(root.querySelector('[data-testid="hotkey-preview"]')?.textContent).toContain(
      'Cmd + W',
    );
    fixture.destroy();
  });

  it('cancels on plain Escape', async () => {
    const fixture = TestBed.createComponent(HotkeyRecorder);
    fixture.detectChanges();
    await fixture.whenStable();
    let cancelled = 0;
    fixture.componentInstance.cancel.subscribe(() => {
      cancelled += 1;
    });
    window.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'Escape', code: 'Escape', bubbles: true, cancelable: true }),
    );
    expect(cancelled).toBe(1);
    fixture.destroy();
  });
});
