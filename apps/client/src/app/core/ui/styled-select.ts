// Styled single-choice dropdown used by the action builder. Native <option>
// rows cannot be styled consistently across WebKit/Windows, so this exposes an
// accessible listbox with icon and description metadata per option.

import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  HostListener,
  computed,
  inject,
  input,
  output,
  signal,
  viewChild,
} from '@angular/core';
import { Icon } from './icon';

export interface SelectOption {
  readonly value: string;
  readonly label: string;
  readonly description?: string | null;
  readonly icon?: string | null;
  readonly disabled?: boolean;
  readonly title?: string | null;
}

let nextSelectId = 0;

@Component({
  selector: 'app-styled-select',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Icon],
  template: `
    <div class="select-root" [class.compact]="compact()" (keydown)="onKeydown($event)">
      <button
        #trigger
        type="button"
        class="select-trigger"
        role="combobox"
        aria-haspopup="listbox"
        [attr.aria-label]="ariaLabel()"
        [attr.aria-expanded]="open()"
        [attr.aria-controls]="menuId"
        [attr.aria-activedescendant]="activeOptionId()"
        [attr.aria-disabled]="disabled() || null"
        [attr.data-testid]="testId()"
        [attr.title]="selectedOption()?.title ?? null"
        [disabled]="disabled()"
        (click)="toggle()"
      >
        @if (selectedOption()?.icon; as icon) {
          <span class="select-trigger-icon" aria-hidden="true">
            <app-icon [name]="icon" [size]="16" [strokeWidth]="1.9" />
          </span>
        }
        <span class="select-trigger-text">{{ selectedOption()?.label ?? placeholder() }}</span>
        <app-icon class="select-chevron" name="chevron-down" [size]="16" />
      </button>

      @if (open()) {
        <div
          class="select-menu"
          [class.upward]="menuUp()"
          role="listbox"
          [attr.id]="menuId"
          [attr.aria-label]="ariaLabel()"
          [attr.data-testid]="testId() ? testId() + '-menu' : null"
          [style.max-height.px]="menuMaxHeight()"
        >
          @for (option of options(); track option.value; let index = $index) {
            <button
              type="button"
              role="option"
              class="select-option"
              [class.active]="activeIndex() === index"
              [class.selected]="option.value === value()"
              [attr.id]="optionId(index)"
              [attr.data-testid]="testId() ? testId() + '-option-' + option.value : null"
              [attr.aria-selected]="option.value === value()"
              [disabled]="option.disabled === true"
              [title]="option.title ?? option.description ?? option.label"
              (mouseenter)="activeIndex.set(index)"
              (click)="choose(option)"
            >
              @if (option.icon; as icon) {
                <span class="select-option-icon" aria-hidden="true">
                  <app-icon [name]="icon" [size]="18" [strokeWidth]="1.8" />
                </span>
              }
              <span class="select-option-text">
                <span class="select-option-label">{{ option.label }}</span>
                @if (option.description) {
                  <span class="select-option-description">{{ option.description }}</span>
                }
              </span>
              @if (option.value === value()) {
                <app-icon
                  class="select-option-check"
                  name="check"
                  [size]="16"
                  [strokeWidth]="2.6"
                />
              }
            </button>
          }
        </div>
      }
    </div>
  `,
  styles: `
    :host {
      display: block;
      width: 100%;
    }

    .select-root {
      position: relative;
      width: 100%;
    }

    .select-trigger {
      display: flex;
      align-items: center;
      gap: 8px;
      width: 100%;
      min-height: 44px;
      padding: 9px 12px;
      border: 1px solid var(--border);
      border-radius: 11px;
      background: color-mix(in srgb, var(--well) 72%, transparent);
      color: var(--text);
      font: inherit;
      font-size: 0.94rem;
      text-align: left;
      cursor: pointer;
      transition:
        border-color 0.14s ease,
        box-shadow 0.14s ease,
        background 0.14s ease;
    }

    .select-trigger:hover:not(:disabled) {
      border-color: color-mix(in srgb, var(--accent) 45%, transparent);
      background: color-mix(in srgb, var(--bg-elevated) 86%, transparent);
    }

    .select-trigger:focus-visible,
    .select-trigger[aria-expanded='true'] {
      border-color: var(--accent);
      box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 16%, transparent);
      outline: none;
    }

    .select-trigger:disabled {
      cursor: not-allowed;
      opacity: 0.5;
    }

    .select-trigger-icon {
      display: inline-flex;
      flex: 0 0 auto;
      color: var(--accent);
    }

    .select-trigger-text {
      flex: 1 1 auto;
      min-width: 0;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }

    .select-chevron {
      flex: 0 0 auto;
      color: var(--muted);
      transition: transform 0.16s ease;
    }

    .select-trigger[aria-expanded='true'] .select-chevron {
      color: var(--accent);
      transform: rotate(180deg);
    }

    .select-root.compact .select-trigger {
      min-height: 36px;
      padding: 6px 9px;
      border-radius: 9px;
      font-size: 0.84rem;
    }

    @media (pointer: coarse) {
      .select-root.compact .select-trigger {
        min-height: 44px;
      }
    }

    .select-menu {
      position: absolute;
      z-index: 100;
      top: calc(100% + 7px);
      left: 0;
      display: flex;
      flex-direction: column;
      gap: 3px;
      width: max(100%, 290px);
      max-width: min(390px, calc(100vw - 24px));
      max-height: min(390px, 58vh);
      padding: 6px;
      overflow-y: auto;
      border: 1px solid var(--border-strong);
      border-radius: 14px;
      background: color-mix(in srgb, var(--bg) 98.5%, transparent);
      box-shadow:
        0 24px 56px -18px rgba(0, 0, 0, 0.9),
        0 0 0 1px rgba(255, 255, 255, 0.035) inset;
      animation: select-menu-in 0.14s ease-out;
    }

    .select-menu.upward {
      top: auto;
      bottom: calc(100% + 7px);
      animation-name: select-menu-in-up;
    }

    @keyframes select-menu-in {
      from {
        opacity: 0;
        transform: translateY(-4px) scale(0.985);
      }
      to {
        opacity: 1;
        transform: translateY(0) scale(1);
      }
    }

    @keyframes select-menu-in-up {
      from {
        opacity: 0;
        transform: translateY(4px) scale(0.985);
      }
      to {
        opacity: 1;
        transform: translateY(0) scale(1);
      }
    }

    .select-option {
      display: flex;
      align-items: center;
      gap: 9px;
      width: 100%;
      min-height: 42px;
      padding: 6px 8px;
      border: 1px solid transparent;
      border-radius: 10px;
      background: transparent;
      color: var(--text);
      font: inherit;
      text-align: left;
      cursor: pointer;
      transition:
        background 0.12s ease,
        border-color 0.12s ease;
    }

    .select-option.active:not(:disabled),
    .select-option:hover:not(:disabled) {
      border-color: color-mix(in srgb, var(--accent) 24%, transparent);
      background: color-mix(in srgb, var(--accent) 10%, transparent);
    }

    .select-option.selected {
      border-color: color-mix(in srgb, var(--accent) 45%, transparent);
      background: color-mix(in srgb, var(--accent) 13%, transparent);
    }

    .select-option:disabled {
      cursor: not-allowed;
      opacity: 0.45;
    }

    .select-option-icon {
      display: inline-flex;
      flex: 0 0 auto;
      align-items: center;
      justify-content: center;
      width: 30px;
      height: 30px;
      border-radius: 8px;
      background: color-mix(in srgb, var(--muted) 12%, transparent);
      color: var(--muted);
    }

    .select-option.selected .select-option-icon,
    .select-option.active:not(:disabled) .select-option-icon {
      background: color-mix(in srgb, var(--accent) 14%, transparent);
      color: var(--accent);
    }

    .select-option-text {
      display: flex;
      flex: 1 1 auto;
      flex-direction: column;
      gap: 1px;
      min-width: 0;
    }

    .select-option-label {
      color: var(--text);
      font-size: 0.86rem;
      font-weight: 600;
      line-height: 1.3;
    }

    .select-option-description {
      color: var(--muted);
      font-size: 0.73rem;
      line-height: 1.35;
    }

    .select-option-check {
      flex: 0 0 auto;
      color: var(--accent);
    }
  `,
})
export class StyledSelect {
  readonly options = input.required<readonly SelectOption[]>();
  readonly value = input<string | null>(null);
  readonly placeholder = input('Select an option');
  readonly ariaLabel = input<string | null>(null);
  readonly testId = input<string | null>(null);
  readonly disabled = input(false);
  readonly compact = input(false);
  readonly valueChange = output<string>();

  protected readonly open = signal(false);
  protected readonly activeIndex = signal(-1);
  protected readonly menuUp = signal(false);
  protected readonly menuMaxHeight = signal(390);

  protected readonly selectedOption = computed(
    () => this.options().find((option) => option.value === this.value()) ?? null,
  );

  protected readonly menuId = `styled-select-menu-${++nextSelectId}`;
  protected readonly activeOptionId = computed(() =>
    this.open() && this.activeIndex() >= 0 ? this.optionId(this.activeIndex()) : null,
  );

  private readonly host = inject<ElementRef<HTMLElement>>(ElementRef);
  private readonly trigger = viewChild<ElementRef<HTMLButtonElement>>('trigger');

  @HostListener('document:click', ['$event'])
  protected onDocumentClick(event: MouseEvent): void {
    if (this.open() && !this.host.nativeElement.contains(event.target as Node)) {
      this.close(false);
    }
  }

  protected optionId(index: number): string {
    return `${this.menuId}-option-${index}`;
  }

  protected toggle(): void {
    if (this.disabled()) return;
    if (this.open()) {
      this.close(false);
    } else {
      this.openMenu();
    }
  }

  private openMenu(): void {
    const options = this.options();
    const selected = options.findIndex((option) => option.value === this.value());
    const firstEnabled = options.findIndex((option) => option.disabled !== true);
    this.activeIndex.set(
      selected >= 0 ? selected : firstEnabled >= 0 ? firstEnabled : options.length > 0 ? 0 : -1,
    );
    const trigger = this.trigger()?.nativeElement;
    if (trigger) {
      const rect = trigger.getBoundingClientRect();
      const scroller = this.scrollContainer();
      const bounds = scroller?.getBoundingClientRect();
      const top = bounds?.top ?? 0;
      const bottom = bounds?.bottom ?? window.innerHeight;
      const gap = 12;
      const below = Math.max(0, bottom - rect.bottom - gap);
      const above = Math.max(0, rect.top - top - gap);
      const upward = below < 320 && above > below;
      this.menuUp.set(upward);
      this.menuMaxHeight.set(Math.max(160, Math.min(390, Math.floor(upward ? above : below))));
    }
    // WebKit does not focus buttons on mouse click. Focus the trigger so
    // Escape/arrow handling stays inside the dropdown instead of leaking to
    // the app's route-level Escape navigation.
    trigger?.focus({ preventScroll: true });
    this.open.set(true);
  }

  private scrollContainer(): HTMLElement | null {
    let element = this.host.nativeElement.parentElement;
    while (element) {
      const overflowY = window.getComputedStyle(element).overflowY;
      if (overflowY === 'auto' || overflowY === 'scroll') return element;
      element = element.parentElement;
    }
    return null;
  }

  private close(refocus: boolean): void {
    this.open.set(false);
    this.activeIndex.set(-1);
    if (refocus) {
      this.trigger()?.nativeElement.focus();
    }
  }

  protected choose(option: SelectOption): void {
    if (option.disabled === true) return;
    this.valueChange.emit(option.value);
    this.close(true);
  }

  protected onKeydown(event: KeyboardEvent): void {
    if (this.disabled()) return;
    const isOpen = this.open();
    switch (event.key) {
      case 'ArrowDown':
      case 'ArrowUp':
        event.preventDefault();
        if (isOpen) {
          this.moveActive(event.key === 'ArrowDown' ? 1 : -1);
        } else {
          this.openMenu();
        }
        break;
      case 'Enter':
      case ' ': {
        if (!isOpen) {
          if (event.target === this.trigger()?.nativeElement) {
            event.preventDefault();
            this.openMenu();
          }
          break;
        }
        event.preventDefault();
        const selected = this.options()[this.activeIndex()];
        if (selected) this.choose(selected);
        break;
      }
      case 'Escape':
        if (isOpen) {
          event.preventDefault();
          event.stopPropagation();
          this.close(true);
        }
        break;
      case 'Home':
        if (isOpen) {
          event.preventDefault();
          this.jumpActive(false);
        }
        break;
      case 'End':
        if (isOpen) {
          event.preventDefault();
          this.jumpActive(true);
        }
        break;
      case 'Tab':
        if (isOpen) this.close(false);
        break;
      default:
        break;
    }
  }

  private moveActive(direction: 1 | -1): void {
    const options = this.options();
    if (options.length === 0) return;
    let index = this.activeIndex();
    for (let step = 0; step < options.length; step += 1) {
      index = (index + direction + options.length) % options.length;
      if (options[index]?.disabled !== true) {
        this.activeIndex.set(index);
        return;
      }
    }
  }

  private jumpActive(toEnd: boolean): void {
    const options = this.options();
    const indices = options.map((_, index) => index);
    if (toEnd) indices.reverse();
    const target = indices.find((index) => options[index]?.disabled !== true);
    if (target !== undefined) this.activeIndex.set(target);
  }
}
