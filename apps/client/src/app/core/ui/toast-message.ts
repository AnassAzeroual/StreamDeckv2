// Toast presentation component: bottom-aligned, dismissible, aria-live.

import { ChangeDetectionStrategy, Component, inject } from '@angular/core';
import { ToastService } from './toast';
import { Icon } from './icon';

@Component({
  selector: 'app-toast',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Icon],
  template: `
    @if (toasts.toast(); as toast) {
      <div
        class="toast"
        [class.toast-success]="toast.kind === 'success'"
        [class.toast-error]="toast.kind === 'error'"
        [class.toast-info]="toast.kind === 'info'"
        role="status"
        aria-live="polite"
      >
        <span>{{ toast.text }}</span>
        <button
          type="button"
          class="toast-close"
          (click)="toasts.dismiss()"
          aria-label="Dismiss message"
        >
          <app-icon name="x" [size]="16" />
        </button>
      </div>
    }
  `,
  styles: `
    :host {
      position: fixed;
      left: 50%;
      bottom: calc(18px + var(--safe-bottom));
      transform: translateX(-50%);
      z-index: 200;
      width: min(92vw, 560px);
      pointer-events: none;
    }

    .toast {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
      padding: 11px 12px 11px 16px;
      border-radius: 13px;
      border: 1px solid var(--border-strong);
      background: color-mix(in srgb, var(--bg-elevated) 96%, transparent);
      color: var(--text);
      box-shadow: var(--shadow);
      font-size: 0.9rem;
      pointer-events: auto;
      animation: toast-in 0.18s ease-out;
    }

    .toast-success {
      border-color: color-mix(in srgb, var(--success) 45%, transparent);
    }

    .toast-error {
      border-color: color-mix(in srgb, var(--danger) 55%, transparent);
    }

    .toast-info {
      border-color: color-mix(in srgb, var(--accent) 45%, transparent);
    }

    .toast-close {
      display: grid;
      place-items: center;
      width: 28px;
      height: 28px;
      border: 0;
      border-radius: 8px;
      background: transparent;
      color: var(--muted);
      flex: 0 0 auto;
    }

    .toast-close:hover {
      background: color-mix(in srgb, var(--muted) 12%, transparent);
      color: var(--text);
    }

    @keyframes toast-in {
      from {
        opacity: 0;
        transform: translateY(8px);
      }
      to {
        opacity: 1;
        transform: translateY(0);
      }
    }

    @media (prefers-reduced-motion: reduce) {
      .toast {
        animation: none;
      }
    }
  `,
})
export class ToastMessageView {
  protected readonly toasts = inject(ToastService);
}
