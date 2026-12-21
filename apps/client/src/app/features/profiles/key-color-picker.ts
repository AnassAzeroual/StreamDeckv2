// Key accent-color swatch picker shared by the profile editor's focus key
// editor and inspector panels.

import { ChangeDetectionStrategy, Component, input, output } from '@angular/core';
import { COLOR_SWATCHES } from './action-model';

@Component({
  selector: 'app-key-color-picker',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div class="swatch-row" role="group" aria-label="Key accent color">
      <button
        type="button"
        class="swatch swatch-default"
        [class.selected]="selected() === null"
        [attr.aria-pressed]="selected() === null"
        aria-label="Default color"
        (click)="colorChange.emit(null)"
      >
        Aa
      </button>
      @for (color of swatches; track color) {
        <button
          type="button"
          class="swatch"
          [class.selected]="selected() === color"
          [style.background-color]="color"
          [attr.aria-pressed]="selected() === color"
          [attr.aria-label]="'Color ' + color"
          (click)="colorChange.emit(color)"
        ></button>
      }
    </div>
  `,
  styles: `
    .swatch-row {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 6px;
    }

    .swatch {
      width: 32px;
      height: 32px;
      border-radius: 9px;
      border: 2px solid transparent;
      padding: 0;
      display: grid;
      place-items: center;
      font-size: 0.68rem;
      font-weight: 700;
      color: #cbd5e1;
      background: rgba(148, 163, 184, 0.14);
      box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.12);
    }

    .swatch.selected {
      border-color: #f8fafc;
      box-shadow: 0 0 0 2px rgba(56, 189, 248, 0.55);
    }

    .swatch-default {
      background: transparent;
      border: 1px dashed var(--border-strong);
    }
  `,
})
export class KeyColorPicker {
  readonly selected = input<string | null>(null);
  readonly colorChange = output<string | null>();
  protected readonly swatches = COLOR_SWATCHES;
}
