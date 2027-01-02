// Visual icon picker shared by the profile editor's focus key editor and
// inspector panels. Mirrors the protocol icon vocabulary in a searchable grid.

import { ChangeDetectionStrategy, Component, computed, input, output, signal } from '@angular/core';
import { Icon } from '../../core/ui/icon';
import { ICON_LABELS, ICON_NAMES, type ProtocolIconName } from '../../core/ui/icons';

@Component({
  selector: 'app-key-icon-picker',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Icon],
  template: `
    <div class="icon-picker" data-testid="key-icon-picker">
      <div class="icon-picker-toolbar">
        <input
          type="search"
          class="icon-search"
          placeholder="Search icons…"
          autocomplete="off"
          spellcheck="false"
          aria-label="Search key icons"
          [value]="query()"
          (input)="setQuery($event)"
        />
        <button
          type="button"
          class="icon-default-choice"
          [class.selected]="selected() === null"
          [attr.aria-pressed]="selected() === null"
          [attr.aria-label]="defaultButtonLabel()"
          [title]="defaultButtonLabel()"
          (click)="choose(null)"
        >
          <app-icon [name]="defaultIcon() ?? 'command'" [size]="17" [strokeWidth]="1.8" />
          <span>Default{{ defaultLabel() ? ' · ' + defaultLabel() : '' }}</span>
        </button>
      </div>

      @if (query()) {
        <span class="icon-picker-count" aria-live="polite">
          {{ filtered().length }} of {{ iconNames.length }} icons
        </span>
      }

      <div class="icon-grid" role="group" aria-label="Choose a key icon">
        @for (name of filtered(); track name) {
          <button
            type="button"
            class="icon-choice"
            [class.selected]="selected() === name"
            [attr.aria-pressed]="selected() === name"
            [attr.aria-label]="'Use ' + iconLabel(name) + ' icon'"
            [title]="iconLabel(name)"
            (click)="choose(name)"
          >
            <app-icon [name]="name" [size]="22" [strokeWidth]="1.8" />
          </button>
        }
      </div>

      @if (filtered().length === 0) {
        <p class="icon-picker-empty">No icons match “{{ query().trim() }}”.</p>
      }
    </div>
  `,
  styles: `
    .icon-picker {
      display: flex;
      flex-direction: column;
      gap: 9px;
    }

    .icon-picker-toolbar {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 8px;
    }

    .icon-search {
      flex: 1 1 160px;
      min-width: 0;
      min-height: 38px;
      padding: 8px 12px;
      border: 1px solid var(--border);
      border-radius: 11px;
      background: color-mix(in srgb, var(--well) 58%, transparent);
      color: var(--text);
      font: inherit;
      font-size: 0.86rem;
    }

    .icon-search::placeholder {
      color: var(--faint);
    }

    .icon-search:focus {
      border-color: var(--accent);
      box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 16%, transparent);
      outline: none;
    }

    .icon-default-choice {
      display: inline-flex;
      align-items: center;
      gap: 7px;
      min-height: 38px;
      padding: 0 11px;
      border: 1px solid var(--border);
      border-radius: 11px;
      background: color-mix(in srgb, var(--muted) 7%, transparent);
      color: var(--muted);
      font: inherit;
      font-size: 0.78rem;
      font-weight: 600;
      white-space: nowrap;
      cursor: pointer;
      transition:
        color 0.12s ease,
        border-color 0.12s ease,
        background 0.12s ease;
    }

    .icon-default-choice:hover {
      border-color: var(--border-strong);
      background: color-mix(in srgb, var(--muted) 14%, transparent);
      color: var(--text);
    }

    .icon-default-choice.selected {
      border-color: color-mix(in srgb, var(--accent) 80%, transparent);
      background: color-mix(in srgb, var(--accent) 16%, transparent);
      color: var(--accent-text);
      box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 15%, transparent);
    }

    @media (pointer: coarse) {
      .icon-search,
      .icon-default-choice {
        min-height: 44px;
      }
    }

    .icon-picker-count {
      align-self: flex-end;
      color: var(--faint);
      font-size: 0.74rem;
    }

    .icon-grid {
      display: grid;
      grid-template-columns: repeat(auto-fill, minmax(44px, 1fr));
      gap: 7px;
    }

    .icon-choice {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      min-height: 44px;
      padding: 0;
      border: 1px solid var(--border);
      border-radius: 11px;
      background: color-mix(in srgb, var(--well) 42%, transparent);
      color: var(--muted);
      cursor: pointer;
      transition:
        color 0.12s ease,
        border-color 0.12s ease,
        background 0.12s ease,
        transform 0.12s ease;
    }

    .icon-choice:hover {
      color: var(--text);
      border-color: var(--border-strong);
      background: color-mix(in srgb, var(--muted) 12%, transparent);
      transform: translateY(-1px);
    }

    .icon-choice.selected {
      color: var(--accent-text);
      border-color: color-mix(in srgb, var(--accent) 80%, transparent);
      background: color-mix(in srgb, var(--accent) 16%, transparent);
      box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 15%, transparent);
    }

    .icon-picker-empty {
      margin: 0;
      color: var(--muted);
      font-size: 0.82rem;
    }
  `,
})
export class KeyIconPicker {
  readonly selected = input<string | null>(null);
  readonly defaultIcon = input<string | null>(null);
  readonly iconChange = output<string | null>();

  protected readonly iconNames = ICON_NAMES;
  protected readonly query = signal('');

  protected readonly filtered = computed<readonly ProtocolIconName[]>(() => {
    const query = this.query().trim().toLowerCase();
    if (!query) return ICON_NAMES;
    return ICON_NAMES.filter((name) =>
      `${name} ${this.iconLabel(name)}`.toLowerCase().includes(query),
    );
  });

  protected readonly defaultLabel = computed(() => {
    const name = this.defaultIcon();
    return name ? this.iconLabel(name) : null;
  });

  protected iconLabel(name: string): string {
    return (ICON_LABELS as Readonly<Record<string, string>>)[name] ?? name;
  }

  protected defaultButtonLabel(): string {
    const label = this.defaultLabel();
    return label ? `Use action default icon (${label})` : 'Use action default icon';
  }

  protected setQuery(event: Event): void {
    this.query.set((event.target as HTMLInputElement | null)?.value ?? '');
  }

  protected choose(name: ProtocolIconName | null): void {
    this.iconChange.emit(name);
  }
}
