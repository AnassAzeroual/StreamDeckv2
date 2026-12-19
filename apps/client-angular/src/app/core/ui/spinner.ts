import { ChangeDetectionStrategy, Component, input } from '@angular/core';
import { Icon } from './icon';

@Component({
  selector: 'app-spinner',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Icon],
  template: `
    <span
      class="spinner"
      [attr.role]="label() ? 'status' : null"
      [attr.aria-label]="label() ?? null"
    >
      <app-icon name="loader-circle" [size]="size()" class="spin" />
    </span>
  `,
  styles: `
    .spinner {
      display: inline-flex;
      align-items: center;
      justify-content: center;
    }

    .spin {
      animation: spin 0.9s linear infinite;
    }

    @keyframes spin {
      to {
        transform: rotate(360deg);
      }
    }
  `,
})
export class Spinner {
  readonly size = input(18);
  readonly label = input<string | undefined>(undefined);
}
