// Background + typography controls for one key. The editor preview and the
// live deck consume the same serialized KeyAppearanceDto from this component.

import { ChangeDetectionStrategy, Component, computed, input, output } from '@angular/core';
import { Icon } from '../../core/ui/icon';
import { StyledSelect, type SelectOption } from '../../core/ui/styled-select';
import { KeyColorPicker } from './key-color-picker';
import {
  KEY_BACKGROUND_ANIMATIONS,
  KEY_BACKGROUND_IMAGES,
  KEY_POSITIONS,
  KEY_TEXT_FONTS,
  KEY_TEXT_SIZES,
  type KeyAppearance,
  type KeyBackgroundAnimation,
  type KeyBackgroundImage,
  type KeyTextAlign,
  type KeyTextFont,
  type KeyTextSize,
  type KeyTextVAlign,
} from './key-style';

@Component({
  selector: 'app-key-style-editor',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [StyledSelect, Icon, KeyColorPicker],
  template: `
    <div class="key-style-editor" data-testid="key-style-editor">
      <section class="style-section" aria-labelledby="key-background-heading">
        <div class="style-section-head">
          <h3 id="key-background-heading">Background</h3>
        </div>

        <div class="style-field">
          <span class="style-label">Background color</span>
          <app-key-color-picker
            [selected]="appearance().backgroundColor"
            [compact]="true"
            ariaLabel="Key background color"
            defaultName="Theme default"
            (colorChange)="setBackgroundColor($event)"
          />
        </div>

        <div class="style-field">
          <div class="style-label-row">
            <span class="style-label">Background art</span>
            <span class="style-value">{{ artLabel() }}</span>
          </div>
          <div class="art-grid" role="group" aria-label="Background artwork">
            <button
              type="button"
              class="art-choice art-default"
              [class.selected]="appearance().backgroundImage === null"
              [attr.aria-pressed]="appearance().backgroundImage === null"
              aria-label="No background artwork"
              title="Default background"
              data-testid="key-bg-art-none"
              (click)="setBackgroundImage(null)"
            >
              <span aria-hidden="true">Aa</span>
            </button>
            @for (art of backgroundImages; track art.value) {
              <button
                type="button"
                class="art-choice"
                [class.selected]="appearance().backgroundImage === art.value"
                [style.background-image]="art.css"
                [style.background-size]="art.size"
                [attr.aria-pressed]="appearance().backgroundImage === art.value"
                [attr.aria-label]="art.label + ' background'"
                [attr.data-testid]="'key-bg-art-' + art.value"
                [title]="art.label"
                (click)="setBackgroundImage(art.value)"
              >
                @if (appearance().backgroundImage === art.value) {
                  <span class="art-check" aria-hidden="true">
                    <app-icon name="check" [size]="12" [strokeWidth]="3" />
                  </span>
                }
              </button>
            }
          </div>
        </div>

        <div class="style-field">
          <span class="style-label">Background animation</span>
          <app-styled-select
            [options]="backgroundAnimationOptions"
            [value]="backgroundAnimationValue()"
            ariaLabel="Background animation"
            testId="key-bg-animation"
            (valueChange)="setBackgroundAnimation($event)"
          />
        </div>
      </section>

      <section class="style-section" aria-labelledby="key-text-heading">
        <div class="style-section-head">
          <h3 id="key-text-heading">Text</h3>
        </div>

        <div class="style-field">
          <span class="style-label">Text color</span>
          <app-key-color-picker
            [selected]="appearance().textColor"
            [compact]="true"
            ariaLabel="Key text color"
            defaultName="Theme default"
            (colorChange)="setTextColor($event)"
          />
        </div>

        <div class="style-inline">
          <label class="style-field">
            <span class="style-label">Font</span>
            <app-styled-select
              [options]="fontOptions"
              [value]="textFontValue()"
              ariaLabel="Text font"
              testId="key-text-font"
              (valueChange)="setTextFont($event)"
            />
          </label>

          <div class="style-field">
            <span class="style-label">Size</span>
            <div class="size-options" role="group" aria-label="Text size">
              @for (size of textSizes; track size.value) {
                <button
                  type="button"
                  class="size-option"
                  [class.selected]="textSizeValue() === size.value"
                  [attr.aria-pressed]="textSizeValue() === size.value"
                  [attr.aria-label]="size.label + ' text size'"
                  [attr.data-testid]="'key-text-size-' + size.value"
                  [title]="size.label"
                  (click)="setTextSize(size.value)"
                >
                  <span [class]="'size-mark size-' + size.value" aria-hidden="true">Aa</span>
                </button>
              }
            </div>
          </div>
        </div>

        <div class="style-field">
          <div class="style-label-row">
            <span class="style-label">Text position</span>
            <span class="style-value">{{ positionLabel() }}</span>
          </div>
          <div class="position-grid" role="group" aria-label="Text position">
            @for (position of positions; track position.label) {
              <button
                type="button"
                class="position-option"
                [class.selected]="isPositionSelected(position.align, position.valign)"
                [attr.aria-pressed]="isPositionSelected(position.align, position.valign)"
                [attr.aria-label]="position.label"
                [attr.data-testid]="'key-text-position-' + position.align + '-' + position.valign"
                [title]="position.label"
                (click)="setPosition(position.align, position.valign)"
              >
                {{ position.glyph }}
              </button>
            }
          </div>
        </div>
      </section>
    </div>
  `,
  styles: `
    :host {
      display: block;
    }

    .key-style-editor {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(270px, 1fr));
      gap: 14px;
      margin-top: 14px;
      padding-top: 14px;
      border-top: 1px solid color-mix(in srgb, var(--muted) 14%, transparent);
    }

    .style-section {
      display: flex;
      flex-direction: column;
      gap: 13px;
      min-width: 0;
      padding: 13px;
      border: 1px solid color-mix(in srgb, var(--muted) 14%, transparent);
      border-radius: 14px;
      background: color-mix(in srgb, var(--panel) 42%, transparent);
    }

    .style-section-head {
      display: flex;
      flex-direction: column;
      gap: 2px;
    }

    .style-section-head h3 {
      margin: 0;
      color: var(--text);
      font-size: 0.9rem;
      font-weight: 700;
    }

    .style-section-head p {
      margin: 0;
      color: var(--muted);
      font-size: 0.78rem;
      line-height: 1.4;
    }

    .style-field {
      display: flex;
      flex-direction: column;
      gap: 6px;
      min-width: 0;
    }

    .style-label-row {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
    }

    .style-label {
      color: var(--muted);
      font-size: 0.7rem;
      font-weight: 700;
      letter-spacing: 0.08em;
      text-transform: uppercase;
    }

    .style-value {
      color: var(--accent);
      font-size: 0.75rem;
      font-weight: 600;
    }

    .style-inline {
      display: grid;
      grid-template-columns: minmax(0, 1fr) auto;
      align-items: end;
      gap: 10px;
    }

    .art-grid {
      display: grid;
      grid-template-columns: repeat(auto-fill, minmax(46px, 1fr));
      gap: 7px;
    }

    .art-choice {
      position: relative;
      display: inline-flex;
      align-items: center;
      justify-content: center;
      aspect-ratio: 1;
      width: 100%;
      min-width: 42px;
      padding: 0;
      overflow: hidden;
      border: 2px solid transparent;
      border-radius: 12px;
      background-color: color-mix(in srgb, var(--field) 90%, transparent);
      box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.14);
      color: var(--muted);
      font: inherit;
      font-size: 0.7rem;
      font-weight: 700;
      cursor: pointer;
      transition:
        transform 0.12s ease,
        border-color 0.14s ease,
        box-shadow 0.14s ease;
    }

    .art-choice:hover {
      transform: translateY(-1px);
      border-color: color-mix(in srgb, var(--accent-text-soft) 60%, transparent);
    }

    .art-choice.selected {
      border-color: #f8fafc;
      box-shadow:
        0 0 0 2px color-mix(in srgb, var(--accent) 66%, transparent),
        inset 0 0 0 1px rgba(255, 255, 255, 0.24);
    }

    .art-default {
      border-style: dashed;
      border-color: var(--border-strong);
      background: color-mix(in srgb, var(--muted) 8%, transparent);
    }

    .art-default.selected {
      border-style: solid;
      border-color: var(--accent);
      background: color-mix(in srgb, var(--accent) 14%, transparent);
      color: var(--text);
    }

    .art-check {
      position: absolute;
      inset: 0;
      display: inline-flex;
      align-items: center;
      justify-content: center;
      background: rgba(2, 6, 16, 0.42);
      color: #f8fafc;
      filter: drop-shadow(0 1px 2px rgba(0, 0, 0, 0.8));
    }

    .size-options {
      display: inline-flex;
      align-items: center;
      gap: 2px;
      height: 40px;
      padding: 3px;
      border: 1px solid var(--border);
      border-radius: 12px;
      background: color-mix(in srgb, var(--well) 50%, transparent);
    }

    .size-option {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      width: 40px;
      height: 32px;
      padding: 0;
      border: 0;
      border-radius: 9px;
      background: transparent;
      color: var(--muted);
      font: inherit;
      cursor: pointer;
    }

    .size-option:hover {
      background: color-mix(in srgb, var(--muted) 12%, transparent);
      color: var(--text);
    }

    .size-option.selected {
      background: color-mix(in srgb, var(--accent) 18%, transparent);
      color: var(--accent-text);
      box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 42%, transparent);
    }

    .size-mark {
      font-weight: 700;
      line-height: 1;
    }

    @media (pointer: coarse) {
      .size-options {
        height: auto;
        min-height: 48px;
      }

      .size-option {
        width: 44px;
        height: 44px;
      }

      .position-option {
        height: 44px;
      }
    }

    .size-mark.size-small {
      font-size: 0.65rem;
    }

    .size-mark.size-medium {
      font-size: 0.8rem;
    }

    .size-mark.size-large {
      font-size: 0.98rem;
    }

    .position-grid {
      display: grid;
      grid-template-columns: repeat(3, 1fr);
      gap: 5px;
      width: 100%;
      max-width: 230px;
      padding: 5px;
      border: 1px solid var(--border);
      border-radius: 13px;
      background: color-mix(in srgb, var(--well) 50%, transparent);
    }

    .position-option {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      height: 34px;
      padding: 0;
      border: 1px solid transparent;
      border-radius: 9px;
      background: transparent;
      color: var(--muted);
      font: inherit;
      font-size: 0.96rem;
      line-height: 1;
      cursor: pointer;
      transition:
        background 0.12s ease,
        color 0.12s ease,
        border-color 0.12s ease;
    }

    .position-option:hover {
      background: color-mix(in srgb, var(--muted) 12%, transparent);
      color: var(--text);
    }

    .position-option.selected {
      border-color: color-mix(in srgb, var(--accent) 55%, transparent);
      background: color-mix(in srgb, var(--accent) 18%, transparent);
      color: var(--accent-text);
      box-shadow: 0 0 16px -8px color-mix(in srgb, var(--accent) 80%, transparent);
    }

    @media (pointer: coarse) {
      .position-option {
        height: 44px;
      }

      .style-label {
        font-size: 0.75rem;
      }

      .art-choice,
      .size-mark.size-small {
        font-size: 0.75rem;
      }
    }
  `,
})
export class KeyStyleEditor {
  readonly appearance = input.required<KeyAppearance>();
  readonly appearanceChange = output<KeyAppearance>();

  protected readonly backgroundImages = KEY_BACKGROUND_IMAGES;
  protected readonly textSizes = KEY_TEXT_SIZES;
  protected readonly positions = KEY_POSITIONS;
  protected readonly backgroundAnimationOptions: readonly SelectOption[] =
    KEY_BACKGROUND_ANIMATIONS.map((option) => ({
      value: option.value,
      label: option.label,
      description: option.description,
      icon: option.icon,
    }));
  protected readonly fontOptions: readonly SelectOption[] = KEY_TEXT_FONTS.map((option) => ({
    value: option.value,
    label: option.label,
    description: option.description,
    icon: option.icon,
  }));

  protected readonly backgroundAnimationValue = computed(
    () => this.appearance().backgroundAnimation ?? 'none',
  );
  protected readonly textFontValue = computed(() => this.appearance().textFont ?? 'system');
  protected readonly textSizeValue = computed<KeyTextSize>(
    () => this.appearance().textSize ?? 'medium',
  );
  protected readonly artLabel = computed(
    () =>
      this.backgroundImages.find((art) => art.value === this.appearance().backgroundImage)?.label ??
      'No artwork',
  );
  protected readonly positionLabel = computed(() => {
    const align = this.appearance().textAlign ?? 'center';
    const valign = this.appearance().textValign ?? 'middle';
    return (
      this.positions.find((position) => position.align === align && position.valign === valign)
        ?.label ?? 'Center'
    );
  });

  private emit(patch: Partial<KeyAppearance>): void {
    this.appearanceChange.emit({ ...this.appearance(), ...patch });
  }

  protected setBackgroundColor(color: string | null): void {
    this.emit({ backgroundColor: color });
  }

  protected setBackgroundImage(image: KeyBackgroundImage | null): void {
    this.emit({ backgroundImage: image });
  }

  protected setBackgroundAnimation(value: string): void {
    this.emit({
      backgroundAnimation: value === 'none' ? null : (value as KeyBackgroundAnimation),
    });
  }

  protected setTextColor(color: string | null): void {
    this.emit({ textColor: color });
  }

  protected setTextFont(value: string): void {
    this.emit({ textFont: value === 'system' ? null : (value as KeyTextFont) });
  }

  protected setTextSize(value: string): void {
    this.emit({ textSize: value === 'medium' ? null : (value as KeyTextSize) });
  }

  protected setPosition(align: KeyTextAlign, valign: KeyTextVAlign): void {
    this.emit({
      textAlign: align === 'center' ? null : align,
      textValign: valign === 'middle' ? null : valign,
    });
  }

  protected isPositionSelected(align: KeyTextAlign, valign: KeyTextVAlign): boolean {
    return (
      (this.appearance().textAlign ?? 'center') === align &&
      (this.appearance().textValign ?? 'middle') === valign
    );
  }
}
