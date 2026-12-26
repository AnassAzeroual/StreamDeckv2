import { ChangeDetectionStrategy, Component, computed, input } from '@angular/core';
import { Icon } from './icon';

export type BannerKind = 'info' | 'warning' | 'error' | 'success';

@Component({
  selector: 'app-banner',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Icon],
  template: `
    <div
      class="banner"
      [class.banner-flush]="flush()"
      [class.banner-warning]="kind() === 'warning'"
      [class.banner-error]="kind() === 'error'"
      [class.banner-success]="kind() === 'success'"
      [attr.role]="kind() === 'error' ? 'alert' : 'status'"
    >
      <span class="banner-icon" aria-hidden="true">
        <app-icon [name]="iconName()" [size]="17" />
      </span>
      <div class="banner-text"><ng-content /></div>
      <div class="banner-action"><ng-content select="[bannerAction]" /></div>
    </div>
  `,
  styles: `
    :host {
      display: block;
    }

    .banner {
      display: flex;
      align-items: flex-start;
      flex-wrap: wrap;
      gap: 10px;
      padding: 11px 13px;
      border-radius: 12px;
      border: 1px solid var(--border);
      background: color-mix(in srgb, var(--accent) 8%, transparent);
      color: var(--accent-text);
      font-size: 0.88rem;
      line-height: 1.45;
      margin: 10px 0;
    }

    .banner-flush {
      margin: 0;
    }

    .banner-warning {
      background: color-mix(in srgb, var(--warning) 10%, transparent);
      border-color: color-mix(in srgb, var(--warning) 35%, transparent);
      color: var(--warning-text-soft);
    }

    .banner-error {
      background: color-mix(in srgb, var(--danger) 12%, transparent);
      border-color: color-mix(in srgb, var(--danger) 40%, transparent);
      color: var(--danger-text-soft);
    }

    .banner-success {
      background: color-mix(in srgb, var(--success) 10%, transparent);
      border-color: color-mix(in srgb, var(--success) 35%, transparent);
      color: var(--success-text-soft);
    }

    .banner-icon {
      display: inline-flex;
      flex: 0 0 auto;
      margin-top: 1px;
    }

    .banner-text {
      flex: 1 1 180px;
      min-width: 0;
    }

    .banner-action {
      flex: 0 0 auto;
      max-width: 100%;
    }

    .banner-action:empty {
      display: none;
    }

    @media (max-width: 560px) {
      .banner-action {
        flex: 1 1 100%;
      }
    }
  `,
})
export class Banner {
  readonly kind = input<BannerKind>('info');
  readonly flush = input(false);
  protected readonly iconName = computed(() =>
    this.kind() === 'info' ? 'info' : 'circle-alert',
  );
}
