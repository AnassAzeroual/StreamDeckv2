import { ChangeDetectionStrategy, Component, input } from '@angular/core';
import { Icon } from './icon';
import { Spinner } from './spinner';

export type StatusTone = 'default' | 'accent' | 'error';

@Component({
  selector: 'app-status-screen',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Icon, Spinner],
  template: `
    <div
      class="status-screen"
      [class.align-start]="align() === 'start'"
      [attr.role]="role()"
      [attr.aria-busy]="loading() ? 'true' : null"
    >
      <div
        class="status-icon"
        [class.status-icon-accent]="tone() === 'accent'"
        [class.status-icon-error]="tone() === 'error'"
        aria-hidden="true"
      >
        @if (loading()) {
          <app-spinner [size]="34" />
        } @else if (icon()) {
          <app-icon [name]="icon()!" [size]="34" />
        }
      </div>
      <h1>{{ title() }}</h1>
      @if (detail()) {
        <p class="status-detail">{{ detail() }}</p>
      }
      <ng-content />
    </div>
  `,
  styles: `
    :host {
      display: block;
    }

    .status-screen {
      min-height: 100dvh;
      overflow-y: auto;
      display: flex;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      gap: 13px;
      text-align: center;
      padding: calc(28px + var(--safe-top)) calc(22px + var(--safe-right))
        calc(28px + var(--safe-bottom)) calc(22px + var(--safe-left));
      max-width: 620px;
      margin: 0 auto;
    }

    h1 {
      font-size: clamp(1.35rem, 4.4vw, 1.8rem);
      font-weight: 700;
      letter-spacing: -0.01em;
    }

    .status-detail {
      color: var(--muted);
      font-size: 0.96rem;
      line-height: 1.55;
      max-width: 480px;
    }

    .align-start {
      justify-content: flex-start;
      padding-top: calc(40px + var(--safe-top));
    }

    .status-icon {
      width: 74px;
      height: 74px;
      border-radius: 24px;
      display: grid;
      place-items: center;
      background: color-mix(in srgb, var(--muted) 8%, transparent);
      border: 1px solid var(--border);
      color: var(--accent);
      box-shadow: var(--shadow);
    }

    .status-icon-accent {
      background: radial-gradient(circle at 30% 25%, color-mix(in srgb, var(--accent) 32%, transparent), color-mix(in srgb, var(--accent-strong) 8%, transparent));
      border-color: color-mix(in srgb, var(--accent) 40%, transparent);
    }

    .status-icon-error {
      color: var(--danger-text);
      background: color-mix(in srgb, var(--danger) 12%, transparent);
      border-color: color-mix(in srgb, var(--danger) 40%, transparent);
    }

  `,
})
export class StatusScreen {
  readonly title = input.required<string>();
  readonly detail = input<string | null>(null);
  readonly icon = input<string | null>(null);
  readonly tone = input<StatusTone>('default');
  readonly loading = input(false);
  readonly align = input<'center' | 'start'>('center');
  readonly role = input<'status' | 'alert' | null>('status');
}
