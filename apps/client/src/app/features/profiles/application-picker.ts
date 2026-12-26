// Installed-application picker (full-page overlay used by the Launch step).
// Search is a typed FormControl; emits the picked application or close.

import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  computed,
  effect,
  input,
  output,
  viewChild,
} from '@angular/core';
import { FormControl, ReactiveFormsModule } from '@angular/forms';
import { toSignal } from '@angular/core/rxjs-interop';
import type { ApplicationDto } from '../../core/api/bindings';
import { Icon } from '../../core/ui/icon';
import { PageFrame } from '../../core/ui/page-frame';

@Component({
  selector: 'app-application-picker',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [PageFrame, ReactiveFormsModule, Icon],
  template: `
    <app-page-frame
      title="Choose an application"
      subtitle="Installed on the PC"
      (close)="close.emit()"
    >
      <div class="app-picker-page" data-testid="app-picker">
        <label class="app-picker-search">
          <span class="sr-only">Search applications</span>
          <app-icon name="search" [size]="15" />
          <input
            #searchInput
            type="search"
            [formControl]="searchControl"
            placeholder="Search installed applications…"
            data-testid="app-picker-search"
            autocomplete="off"
          />
        </label>
        <div class="app-picker-meta">
          @if (query().trim()) {
            {{ filtered().length }} of {{ applications().length }} applications
          } @else {
            {{ applications().length }} installed application{{
              applications().length === 1 ? '' : 's'
            }}
          }
        </div>
        <div class="app-picker-list" role="listbox" aria-label="Installed applications">
          @if (filtered().length === 0) {
            <div class="app-picker-empty">
              @if (applications().length === 0) {
                The PC did not report installed applications. Reconnect to refresh, or type the
                application path manually in the Launch step.
              } @else {
                No application matches that search.
              }
            </div>
          } @else {
            @for (
              application of filtered();
              track application.path + '|' + application.args.join('|') + '|' + $index
            ) {
              <button
                type="button"
                role="option"
                class="app-picker-row"
                [class.app-picker-current]="isCurrent(application)"
                [attr.aria-selected]="isCurrent(application)"
                [attr.data-testid]="'app-option-' + $index"
                (click)="pick.emit(application)"
              >
                <span class="app-picker-icon" aria-hidden="true">
                  <app-icon name="app-window" [size]="18" />
                </span>
                <span class="app-picker-text">
                  <span class="app-picker-name">{{ application.name }}</span>
                  <span class="app-picker-path" [title]="application.path">
                    {{ application.path
                    }}{{ application.args.length > 0 ? ' ' + application.args.join(' ') : '' }}
                  </span>
                </span>
                @if (isCurrent(application)) {
                  <span class="chip chip-active">Current</span>
                }
              </button>
            }
          }
        </div>
      </div>
    </app-page-frame>
  `,
  styles: `
    .app-picker-page {
      display: flex;
      flex-direction: column;
      gap: 2px;
      width: 100%;
      max-width: 860px;
      margin: 0 auto;
    }

    .app-picker-search {
      display: flex;
      align-items: center;
      gap: 8px;
      padding: 0 10px;
      border: 1px solid color-mix(in srgb, var(--muted) 25%, transparent);
      border-radius: 10px;
      background: color-mix(in srgb, var(--field) 65%, transparent);
      color: var(--muted);
    }

    .app-picker-search input {
      flex: 1;
      min-height: 42px;
      border: 0;
      background: transparent;
      color: var(--text);
      font: inherit;
      outline: none;
    }

    .app-picker-meta {
      margin: 8px 2px 4px;
      color: var(--muted);
      font-size: 0.74rem;
      font-variant-numeric: tabular-nums;
    }

    .app-picker-list {
      display: flex;
      flex-direction: column;
      gap: 6px;
      overflow-y: auto;
      padding-right: 4px;
    }

    .app-picker-row {
      display: flex;
      align-items: center;
      gap: 10px;
      width: 100%;
      padding: 9px 10px;
      border: 1px solid color-mix(in srgb, var(--muted) 16%, transparent);
      border-radius: 10px;
      background: color-mix(in srgb, var(--field) 55%, transparent);
      color: var(--text);
      text-align: left;
      cursor: pointer;
      transition:
        border-color 130ms ease,
        background 130ms ease;
    }

    .app-picker-row:hover {
      border-color: color-mix(in srgb, var(--accent) 50%, transparent);
      background: color-mix(in srgb, var(--field) 85%, transparent);
    }

    .app-picker-row.app-picker-current {
      border-color: color-mix(in srgb, var(--accent) 65%, transparent);
    }

    .app-picker-icon {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      flex: 0 0 auto;
      width: 32px;
      height: 32px;
      border-radius: 9px;
      background: color-mix(in srgb, var(--accent) 12%, transparent);
      color: var(--accent);
    }

    .app-picker-text {
      display: flex;
      flex-direction: column;
      gap: 2px;
      min-width: 0;
      flex: 1;
    }

    .app-picker-name {
      font-size: 0.88rem;
      font-weight: 600;
    }

    .app-picker-path {
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
      color: var(--muted);
      font-size: 0.72rem;
    }

    .app-picker-empty {
      padding: 22px 14px;
      border: 1px dashed color-mix(in srgb, var(--muted) 25%, transparent);
      border-radius: 10px;
      color: var(--muted);
      font-size: 0.84rem;
      line-height: 1.5;
      text-align: center;
    }
  `,
})
export class ApplicationPicker {
  readonly applications = input.required<readonly ApplicationDto[]>();
  readonly currentTarget = input<string | null>(null);
  readonly currentArgs = input<readonly string[]>([]);
  readonly pick = output<ApplicationDto>();
  readonly close = output<void>();

  protected isCurrent(application: ApplicationDto): boolean {
    const current = this.currentArgs();
    if (
      application.path === this.currentTarget() &&
      application.args.length === current.length &&
      application.args.every((arg, index) => arg === current[index])
    ) {
      return true;
    }

    // v0.4.29 saved Mac apps as `/usr/bin/open -a <bundle>`. New server
    // snapshots advertise the bundle directly, so keep the old saved target
    // highlighted even before it is re-picked.
    const target = this.currentTarget()?.trim();
    return (
      application.args.length === 0 &&
      (target === 'open' || target === '/usr/bin/open') &&
      current.length === 2 &&
      current[0] === '-a' &&
      normalizeApplicationPath(current[1] ?? '') === normalizeApplicationPath(application.path)
    );
  }

  protected readonly searchControl = new FormControl('', { nonNullable: true });
  private readonly queryValue = toSignal(this.searchControl.valueChanges, {
    initialValue: '',
  });
  protected readonly query = computed(() => this.queryValue() ?? '');
  private readonly searchInput = viewChild<ElementRef<HTMLInputElement>>('searchInput');

  protected readonly filtered = computed(() => {
    const needle = this.query().trim().toLowerCase();
    const apps = this.applications();
    if (!needle) return apps;
    return apps.filter(
      (application) =>
        application.name.toLowerCase().includes(needle) ||
        application.path.toLowerCase().includes(needle) ||
        application.args.some((arg) => arg.toLowerCase().includes(needle)),
    );
  });

  constructor() {
    effect(() => {
      this.searchInput()?.nativeElement.focus();
    });
  }
}

function normalizeApplicationPath(path: string): string {
  return path.trim().replace(/\/+$/, '');
}
