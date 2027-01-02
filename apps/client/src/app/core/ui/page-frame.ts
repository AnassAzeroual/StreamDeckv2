// Full-page shell for routed pages (settings, profiles, editor, pickers).
// Navigation is router-driven; the close output is wired by each page to a
// route/back action so hardware and browser back behave consistently.

import { ChangeDetectionStrategy, Component, input, output, signal } from '@angular/core';
import { Icon } from './icon';

@Component({
  selector: 'app-page-frame',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Icon],
  template: `
    <div class="page-screen">
      @if (!headerInline()) {
        <header class="page-header" [class.header-collapsed]="!headerOpen()">
          <div class="page-heading" id="page-header-content">
            <h1 class="wrap-anywhere">{{ title() }}</h1>
            @if (subtitle()) {
              <p class="page-subtitle">{{ subtitle() }}</p>
            }
          </div>
          @if (headerCollapsible()) {
            <button
              type="button"
              class="icon-button page-collapse-toggle"
              data-testid="page-header-toggle"
              data-recorder-control
              aria-controls="page-header-content"
              [attr.aria-expanded]="headerOpen()"
              [attr.aria-label]="headerOpen() ? 'Collapse page header' : 'Expand page header'"
              [attr.title]="headerOpen() ? 'Collapse header' : 'Expand header'"
              (click)="toggleHeader()"
            >
              <app-icon class="page-collapse-chevron" name="chevron-down" [size]="18" />
            </button>
          }
          <button
            type="button"
            class="icon-button page-close"
            data-recorder-control
            (click)="close.emit()"
            aria-label="Close page"
          >
            <app-icon name="x" [size]="20" />
          </button>
        </header>
      }
      <main class="page-body" [class.page-body-inline]="headerInline()">
        @if (headerInline()) {
          <header
            class="page-header page-header-inline"
            [class.has-header-search]="headerSearch()"
            [class.header-collapsed]="!headerOpen()"
          >
            <div class="page-heading" id="page-header-content">
              <h1 class="wrap-anywhere">{{ title() }}</h1>
              @if (subtitle()) {
                <p class="page-subtitle">{{ subtitle() }}</p>
              }
            </div>
            @if (headerSearch()) {
              <div class="page-header-search">
                <ng-content select="[pageHeaderSearch]" />
              </div>
            }
            @if (headerCollapsible()) {
              <button
                type="button"
                class="icon-button page-collapse-toggle"
                data-testid="page-header-toggle"
                data-recorder-control
                aria-controls="page-header-content"
                [attr.aria-expanded]="headerOpen()"
                [attr.aria-label]="headerOpen() ? 'Collapse page header' : 'Expand page header'"
                [attr.title]="headerOpen() ? 'Collapse header' : 'Expand header'"
                (click)="toggleHeader()"
              >
                <app-icon class="page-collapse-chevron" name="chevron-down" [size]="18" />
              </button>
            }
            <button
              type="button"
              class="icon-button page-close"
              data-recorder-control
              (click)="close.emit()"
              aria-label="Close page"
            >
              <app-icon name="x" [size]="20" />
            </button>
          </header>
        }
        <ng-content />
      </main>
    </div>
  `,
  styles: `
    :host {
      display: block;
      height: 100dvh;
      min-height: 0;
    }

    .page-screen {
      height: 100%;
      min-height: 0;
      display: flex;
      flex-direction: column;
      background: var(--bg);
      color: var(--text);
    }

    .page-header {
      display: flex;
      align-items: flex-start;
      justify-content: space-between;
      gap: 14px;
      padding: calc(18px + var(--safe-top)) calc(20px + var(--safe-right)) 14px
        calc(20px + var(--safe-left));
      border-bottom: 1px solid var(--border);
      background: color-mix(in srgb, var(--bg) 94%, transparent);
      flex: 0 0 auto;
    }

    .page-heading {
      min-width: 0;
    }

    h1 {
      font-size: clamp(1.25rem, 4vw, 1.6rem);
      font-weight: 700;
      letter-spacing: -0.01em;
    }

    .page-subtitle {
      margin-top: 3px;
      color: var(--muted);
      font-size: 0.9rem;
    }

    .page-close {
      flex: 0 0 auto;
    }

    .page-collapse-toggle {
      display: none;
      align-self: center;
    }

    .page-collapse-chevron {
      transition: transform 0.16s ease;
    }

    .page-header.header-collapsed .page-collapse-chevron {
      transform: rotate(-90deg);
    }

    .page-body {
      flex: 1 1 auto;
      min-height: 0;
      overflow-y: auto;
      padding: var(--page-body-pad-top) calc(20px + var(--safe-right))
        calc(24px + var(--safe-bottom)) calc(20px + var(--safe-left));
      -webkit-overflow-scrolling: touch;
    }

    .page-body-inline {
      padding-top: 0;
    }

    .page-header-inline {
      padding-top: calc(14px + var(--safe-top));
      padding-bottom: 14px;
      background: transparent;
      border-bottom: 0;
    }

    .page-header-search {
      flex: 1 1 320px;
      min-width: 0;
      align-self: center;
      display: flex;
      justify-content: center;
    }

    .page-header.has-header-search {
      align-items: center;
      flex-wrap: wrap;
      row-gap: 10px;
    }

    .page-header.has-header-search .page-close {
      align-self: center;
      width: 48px;
      height: 48px;
      min-height: 48px;
    }

    @media (max-width: 640px) {
      .page-header.has-header-search .page-header-search {
        order: 3;
        flex: 1 0 100%;
      }

      .page-header.has-header-search .page-close {
        order: 2;
      }

      .page-header.has-header-search .page-collapse-toggle {
        order: 1;
      }
    }

    @media (max-width: 900px), (pointer: coarse) {
      .page-collapse-toggle {
        display: inline-flex;
        margin-left: auto;
      }

      .page-header.header-collapsed {
        align-items: center;
        gap: 8px;
        padding-top: calc(8px + var(--safe-top));
        padding-bottom: 8px;
      }

      .page-header.header-collapsed .page-subtitle,
      .page-header.header-collapsed .page-header-search {
        display: none;
      }
    }

    @media (max-width: 560px) {
      .page-header {
        padding-top: calc(10px + var(--safe-top));
        padding-bottom: 10px;
        padding-left: calc(14px + var(--safe-left));
        padding-right: calc(14px + var(--safe-right));
        gap: 10px;
      }

      h1 {
        font-size: 1.22rem;
      }

      .page-subtitle {
        margin-top: 2px;
        font-size: 0.82rem;
      }

      .page-body {
        padding-left: calc(14px + var(--safe-left));
        padding-right: calc(14px + var(--safe-right));
      }
    }
  `,
})
export class PageFrame {
  readonly title = input.required<string>();
  readonly subtitle = input<string | null>(null);
  readonly headerInline = input(false);
  readonly headerSearch = input(false);
  readonly headerCollapsible = input(true);
  readonly close = output<void>();

  protected readonly headerOpen = signal(true);

  protected toggleHeader(): void {
    this.headerOpen.update((open) => !open);
  }
}
