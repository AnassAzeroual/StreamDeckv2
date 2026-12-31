// Full-page shell for routed pages (settings, profiles, editor, pickers).
// Navigation is router-driven; the close output is wired by each page to a
// route/back action so hardware and browser back behave consistently.

import { ChangeDetectionStrategy, Component, input, output } from '@angular/core';
import { Icon } from './icon';

@Component({
  selector: 'app-page-frame',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Icon],
  template: `
    <div class="page-screen">
      @if (!headerInline()) {
        <header class="page-header">
          <div class="page-heading">
            <h1 class="wrap-anywhere">{{ title() }}</h1>
            @if (subtitle()) {
              <p class="page-subtitle">{{ subtitle() }}</p>
            }
          </div>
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
      <div class="page-body" [class.page-body-inline]="headerInline()">
        @if (headerInline()) {
          <header class="page-header page-header-inline" [class.has-header-search]="headerSearch()">
            <div class="page-heading">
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
      </div>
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
  readonly close = output<void>();
}
