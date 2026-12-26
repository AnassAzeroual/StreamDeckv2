// Full-page hotkey recorder: captures a key combination from KeyboardEvent and
// maps it to the streamdeck-input chord vocabulary. Save/Cancel/Close controls
// are marked `data-recorder-control` so their keys are never captured.

import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  ElementRef,
  computed,
  effect,
  inject,
  input,
  output,
  signal,
  viewChild,
} from '@angular/core';
import type { ServerPlatformDto } from '../../core/api/bindings';
import { Icon } from '../../core/ui/icon';
import { PageFrame } from '../../core/ui/page-frame';
import {
  chordFromEvent,
  heldLabel,
  isModifierEvent,
  modifiersFor,
} from './hotkey-capture';

@Component({
  selector: 'app-hotkey-recorder',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [PageFrame, Icon],
  template: `
    <app-page-frame
      title="Record hotkey"
      subtitle="Press the key combination you want this step to send. The recorder is listening now."
      (close)="cancel.emit()"
    >
      <div class="hotkey-page" data-testid="hotkey-recorder">
        <div
          #listeningArea
          tabindex="-1"
          class="hotkey-listening"
          [class.captured]="captured() !== null"
          [class.active]="captured() === null"
          data-testid="hotkey-listening"
          aria-live="polite"
          (mousedown)="focusArea($event)"
        >
          <div class="hotkey-listening-status">
            <span class="listening-dot" [class.done]="captured() !== null" aria-hidden="true"></span>
            <app-icon name="radio" [size]="16" />
            <span>{{ captured() !== null ? 'Combination captured' : 'Listening for keys…' }}</span>
          </div>
          @if (previewLabel()) {
            <div class="hotkey-preview wrap-anywhere" data-testid="hotkey-preview">
              <app-icon name="keyboard" [size]="18" />
              <span>{{ previewLabel() }}</span>
            </div>
          } @else {
            <div class="hotkey-preview muted wrap-anywhere" data-testid="hotkey-preview">
              <app-icon name="keyboard" [size]="18" />
              <span>Hold modifiers and press a key…</span>
            </div>
          }
          @if (captured(); as value) {
            <code class="hotkey-chord-code" data-testid="hotkey-chord-code">{{ value.chord }}</code>
          } @else if (current()) {
            <div class="hotkey-current">Current: <code>{{ current() }}</code></div>
          }
        </div>

        @if (error(); as message) {
          <p class="form-error">{{ message }}</p>
        }
        <p class="hint">
          Click <strong>Save</strong> when done — the Save click is not recorded as part of the
          combination. Press <kbd>Esc</kbd> to cancel. Click the listening area then press again to
          replace the combination.
          @if (isMacos()) {
            Combinations reserved by macOS (for example Cmd+Tab or Cmd+Space) cannot be captured;
            use a hardware keyboard on Android.
          } @else {
            Combinations reserved by the OS (for example Alt+Tab or Win+L) cannot be captured; use
            a hardware keyboard on Android.
          }
        </p>
        <div class="dialog-actions right">
          <button
            type="button"
            class="ghost-button"
            data-recorder-control
            data-testid="hotkey-cancel"
            (click)="cancel.emit()"
          >
            Cancel
          </button>
          <button
            type="button"
            class="primary-button"
            data-recorder-control
            data-testid="hotkey-save"
            [disabled]="captured() === null"
            (click)="save()"
          >
            Save
          </button>
        </div>
      </div>
    </app-page-frame>
  `,
  styles: `
    .hotkey-page {
      display: flex;
      flex-direction: column;
      gap: 10px;
      width: 100%;
      max-width: 700px;
      margin: 0 auto;
    }

    .hotkey-listening {
      display: flex;
      flex-direction: column;
      align-items: center;
      gap: 10px;
      min-height: 146px;
      padding: 18px 14px;
      border-radius: 14px;
      border: 1px dashed var(--border-strong);
      background:
        radial-gradient(120% 120% at 50% 0%, color-mix(in srgb, var(--accent) 12%, transparent), transparent 65%),
        color-mix(in srgb, var(--bg) 72%, transparent);
      outline: none;
    }

    .hotkey-listening.active {
      border-color: color-mix(in srgb, var(--accent) 65%, transparent);
      box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 18%, transparent);
    }

    .hotkey-listening.captured {
      border-style: solid;
      border-color: color-mix(in srgb, var(--success) 60%, transparent);
    }

    .hotkey-listening-status {
      display: flex;
      align-items: center;
      gap: 7px;
      color: var(--muted);
      font-size: 0.82rem;
      font-weight: 600;
    }

    .hotkey-listening.active .hotkey-listening-status {
      color: var(--accent-text-soft);
    }

    .hotkey-listening.captured .hotkey-listening-status {
      color: var(--success-text-soft);
    }

    .listening-dot {
      width: 8px;
      height: 8px;
      border-radius: 50%;
      background: var(--accent);
      box-shadow: 0 0 0 0 color-mix(in srgb, var(--accent) 70%, transparent);
      animation: listening-pulse 1.25s ease-out infinite;
    }

    .listening-dot.done {
      background: var(--success);
      box-shadow: none;
      animation: none;
    }

    @keyframes listening-pulse {
      0% {
        box-shadow: 0 0 0 0 color-mix(in srgb, var(--accent) 65%, transparent);
      }
      70% {
        box-shadow: 0 0 0 8px color-mix(in srgb, var(--accent) 0%, transparent);
      }
      100% {
        box-shadow: 0 0 0 0 color-mix(in srgb, var(--accent) 0%, transparent);
      }
    }

    .hotkey-preview {
      display: flex;
      align-items: center;
      justify-content: center;
      gap: 9px;
      min-height: 42px;
      max-width: 100%;
      padding: 8px 14px;
      border-radius: 12px;
      background: color-mix(in srgb, var(--accent) 10%, transparent);
      border: 1px solid color-mix(in srgb, var(--accent) 35%, transparent);
      color: var(--accent-text);
      font-size: 1.18rem;
      font-weight: 700;
      letter-spacing: 0.01em;
      text-align: center;
    }

    .hotkey-preview.muted {
      background: transparent;
      border-color: var(--border);
      color: var(--faint);
      font-size: 0.9rem;
      font-weight: 500;
    }

    .hotkey-listening.captured .hotkey-preview {
      border-color: color-mix(in srgb, var(--success) 45%, transparent);
      background: color-mix(in srgb, var(--success) 10%, transparent);
    }

    .hotkey-chord-code {
      padding: 2px 8px;
      border-radius: 7px;
      background: color-mix(in srgb, var(--well) 60%, transparent);
      border: 1px solid var(--border);
      color: var(--muted);
      font-family: 'Cascadia Code', 'JetBrains Mono', Consolas, monospace;
      font-size: 0.78rem;
    }

    .hotkey-current {
      color: var(--faint);
      font-size: 0.76rem;
    }

    .hotkey-current code {
      color: var(--muted);
    }

    .hint kbd {
      padding: 1px 5px;
      border-radius: 5px;
      border: 1px solid var(--border-strong);
      background: color-mix(in srgb, var(--field) 80%, transparent);
      color: var(--text);
      font-family: inherit;
      font-size: 0.75rem;
    }

    .form-error {
      display: flex;
      align-items: center;
      gap: 6px;
      margin: 0;
      color: var(--danger-text);
      font-size: 0.86rem;
    }
  `,
})
export class HotkeyRecorder {
  readonly current = input('');
  readonly platform = input<ServerPlatformDto | null>(null);
  readonly cancel = output<void>();
  readonly saveChord = output<string>();

  protected readonly isMacos = computed(() => this.platform() === 'macos');
  protected readonly captured = signal<{ chord: string; label: string } | null>(null);
  protected readonly held = signal<readonly string[]>([]);
  protected readonly error = signal<string | null>(null);

  private readonly listeningArea = viewChild<ElementRef<HTMLDivElement>>('listeningArea');
  private readonly destroyRef = inject(DestroyRef);

  protected readonly previewLabel = computed(() => {
    const captured = this.captured();
    if (captured) return captured.label;
    const held = this.held();
    return held.length > 0 ? heldLabel(held, false, this.platform()) : '';
  });

  constructor() {
    const isControlTarget = (target: EventTarget | null): boolean =>
      target instanceof HTMLElement && target.closest('[data-recorder-control]') !== null;

    const onKeyDown = (event: KeyboardEvent) => {
      // Escape (without modifiers) cancels the recorder and must not leak to a
      // parent page.
      if (
        event.key === 'Escape' &&
        !event.ctrlKey &&
        !event.altKey &&
        !event.metaKey &&
        !event.shiftKey
      ) {
        event.preventDefault();
        event.stopImmediatePropagation();
        this.cancel.emit();
        return;
      }

      // Let dialog controls (Save / Cancel / Close) receive their own keyboard
      // activation — a Save click/Enter/Space is never folded into the chord.
      if (isControlTarget(event.target)) return;

      // Plain Tab moves focus to the dialog controls for keyboard users.
      if (
        event.code === 'Tab' &&
        !event.ctrlKey &&
        !event.altKey &&
        !event.metaKey &&
        !event.shiftKey
      ) {
        this.held.set([]);
        return;
      }

      // Capture everything else while listening so browser/OS shortcuts inside
      // the WebView (Ctrl+S, Ctrl+P, ...) do not fire.
      event.preventDefault();
      event.stopImmediatePropagation();

      if (isModifierEvent(event)) {
        this.held.set(modifiersFor(event));
        return;
      }
      if (event.repeat) return;

      const result = chordFromEvent(event, this.platform());
      if ('error' in result) {
        this.error.set(result.error);
        return;
      }
      this.captured.set({ chord: result.chord, label: result.label });
      this.held.set(modifiersFor(event));
      this.error.set(null);
    };

    const onKeyUp = (event: KeyboardEvent) => {
      if (isControlTarget(event.target)) return;
      this.held.set(modifiersFor(event));
    };

    window.addEventListener('keydown', onKeyDown, true);
    window.addEventListener('keyup', onKeyUp, true);
    this.destroyRef.onDestroy(() => {
      window.removeEventListener('keydown', onKeyDown, true);
      window.removeEventListener('keyup', onKeyUp, true);
    });

    effect(() => {
      this.listeningArea()?.nativeElement.focus();
    });
  }

  protected focusArea(event: Event): void {
    (event.currentTarget as HTMLElement | null)?.focus();
  }

  protected save(): void {
    const captured = this.captured();
    if (captured) {
      this.saveChord.emit(captured.chord);
    }
  }
}
