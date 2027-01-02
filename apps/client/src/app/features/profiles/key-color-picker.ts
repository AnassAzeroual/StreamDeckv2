// Key accent-color picker shared by the profile editor's focus key
// editor and inspector panels.

import { ChangeDetectionStrategy, Component, computed, input, output } from '@angular/core';
import { Icon } from '../../core/ui/icon';
import { COLOR_OPTIONS } from './action-model';

@Component({
  selector: 'app-key-color-picker',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Icon],
  template: `
    <div class="color-picker" [class.compact]="compact()" data-testid="key-color-picker">
      <div class="color-options" role="group" [attr.aria-label]="ariaLabel()">
        <button
          type="button"
          class="color-option color-option-default"
          [class.selected]="selected() === null"
          [attr.aria-pressed]="selected() === null"
          aria-label="Action default color"
          title="Action default"
          (click)="colorChange.emit(null)"
        >
          Aa
        </button>
        @for (option of options; track option.value) {
          <button
            type="button"
            class="color-option"
            [class.selected]="selectedLower() === option.value"
            [style.--swatch]="option.value"
            [attr.aria-pressed]="selectedLower() === option.value"
            [attr.aria-label]="'Color ' + option.label"
            [title]="option.label"
            (click)="colorChange.emit(option.value)"
          >
            @if (selectedLower() === option.value) {
              <app-icon name="check" [size]="15" [strokeWidth]="3" />
            }
          </button>
        }
      </div>

      <div class="color-picker-footer">
        <span class="color-current">{{ currentLabel() }}</span>
        <div class="color-picker-actions">
          <label
            class="color-custom-button"
            [class.has-custom]="isCustom()"
            [style.--swatch]="isCustom() ? selectedLower() : null"
            title="Pick a custom color"
          >
            <input
              type="color"
              [value]="inputColor()"
              aria-label="Custom color"
              (input)="onCustomColor($event)"
            />
            <span class="color-custom-dot" aria-hidden="true"></span>
            <span>{{ isCustom() ? 'Custom' : 'Custom…' }}</span>
          </label>
          @if (selected() !== null) {
            <button type="button" class="color-reset" (click)="colorChange.emit(null)">
              Use default
            </button>
          }
        </div>
      </div>
    </div>
  `,
  styles: `
    .color-picker {
      display: flex;
      flex-direction: column;
      gap: 10px;
    }

    .color-options {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 8px;
    }

    .color-option {
      position: relative;
      display: inline-flex;
      align-items: center;
      justify-content: center;
      width: 36px;
      height: 36px;
      padding: 0;
      border: 3px solid transparent;
      border-radius: 12px;
      background: var(--swatch);
      color: #fff;
      box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.22);
      cursor: pointer;
      transition:
        transform 0.12s ease,
        box-shadow 0.12s ease,
        border-color 0.12s ease;
    }

    .color-option:hover {
      transform: translateY(-1px);
      box-shadow:
        inset 0 0 0 1px rgba(255, 255, 255, 0.32),
        0 4px 12px -4px rgba(0, 0, 0, 0.7);
    }

    .color-option.selected {
      border-color: #f8fafc;
      box-shadow:
        0 0 0 2px color-mix(in srgb, var(--accent) 62%, transparent),
        inset 0 0 0 1px rgba(255, 255, 255, 0.35);
    }

    .color-option app-icon {
      position: absolute;
      filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.85));
    }

    .color-option-default {
      border-style: dashed;
      border-color: var(--border-strong);
      background: color-mix(in srgb, var(--muted) 10%, transparent);
      color: var(--muted);
      font-size: 0.68rem;
      font-weight: 700;
      box-shadow: none;
    }

    .color-option-default.selected {
      border-style: solid;
      border-color: var(--accent);
      background: color-mix(in srgb, var(--accent) 16%, transparent);
      color: var(--text);
    }

    .color-picker-footer {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: 8px 12px;
      padding-top: 8px;
      border-top: 1px solid color-mix(in srgb, var(--muted) 12%, transparent);
    }

    .color-current {
      color: var(--muted);
      font-size: 0.78rem;
    }

    .color-picker-actions {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 6px;
    }

    .color-custom-button {
      position: relative;
      display: inline-flex;
      align-items: center;
      gap: 6px;
      min-height: 32px;
      padding: 0 10px;
      overflow: hidden;
      border: 1px solid var(--border);
      border-radius: 10px;
      background: color-mix(in srgb, var(--muted) 7%, transparent);
      color: var(--text);
      font-size: 0.76rem;
      font-weight: 600;
      cursor: pointer;
    }

    .color-custom-button:hover {
      border-color: var(--border-strong);
      background: color-mix(in srgb, var(--muted) 14%, transparent);
    }

    .color-custom-button input {
      position: absolute;
      inset: 0;
      width: 100%;
      height: 100%;
      padding: 0;
      border: 0;
      opacity: 0;
      cursor: pointer;
    }

    .color-custom-dot {
      width: 14px;
      height: 14px;
      border-radius: 50%;
      background: conic-gradient(
        from 45deg,
        #38bdf8,
        #22c55e,
        #facc15,
        #f97316,
        #ec4899,
        #a855f7,
        #38bdf8
      );
      box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.28);
    }

    .color-custom-button.has-custom {
      border-color: color-mix(in srgb, var(--accent) 55%, transparent);
      background: color-mix(in srgb, var(--accent) 10%, transparent);
    }

    .color-custom-button.has-custom .color-custom-dot {
      background: var(--swatch);
    }

    .color-reset {
      padding: 4px 2px;
      border: 0;
      background: transparent;
      color: var(--accent);
      font: inherit;
      font-size: 0.76rem;
      font-weight: 600;
      cursor: pointer;
    }

    .color-reset:hover {
      text-decoration: underline;
    }

    .color-picker.compact .color-options {
      gap: 5px;
    }

    .color-picker.compact .color-option {
      width: 29px;
      height: 29px;
      border-width: 2px;
      border-radius: 9px;
    }

    .color-picker.compact .color-option app-icon {
      transform: scale(0.8);
    }

    .color-picker.compact .color-picker-footer {
      padding-top: 6px;
    }

    .color-picker.compact .color-current {
      font-size: 0.73rem;
    }

    @media (pointer: coarse) {
      .color-option,
      .color-picker.compact .color-option {
        width: 44px;
        height: 44px;
      }

      .color-custom-button {
        min-height: 44px;
      }

      .color-option-default {
        font-size: 0.75rem;
      }
    }
  `,
})
export class KeyColorPicker {
  readonly selected = input<string | null>(null);
  readonly compact = input(false);
  readonly ariaLabel = input('Key accent color');
  readonly defaultName = input('Action default');
  readonly colorChange = output<string | null>();

  protected readonly options = COLOR_OPTIONS;
  protected readonly selectedLower = computed(() => this.selected()?.toLowerCase() ?? null);

  protected readonly isCustom = computed(() => {
    const selected = this.selectedLower();
    return selected !== null && !this.options.some((option) => option.value === selected);
  });

  protected readonly currentLabel = computed(() => {
    const selected = this.selectedLower();
    if (selected === null) return this.defaultName();
    return this.options.find((option) => option.value === selected)?.label ?? selected;
  });

  protected readonly inputColor = computed(() => this.selectedLower() ?? '#38bdf8');

  protected onCustomColor(event: Event): void {
    const value = ((event.target as HTMLInputElement | null)?.value ?? '').trim().toLowerCase();
    if (/^#[0-9a-f]{6}$/.test(value)) {
      this.colorChange.emit(value);
    }
  }
}
