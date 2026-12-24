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
      background: rgba(56, 189, 248, 0.08);
      color: #cfe9f8;
      font-size: 0.88rem;
      line-height: 1.45;
      margin: 10px 0;
    }

    .banner-flush {
      margin: 0;
    }

    .banner-warning {
      background: rgba(245, 158, 11, 0.1);
      border-color: rgba(245, 158, 11, 0.35);
      color: #fde8b8;
    }

    .banner-error {
      background: rgba(239, 68, 68, 0.12);
      border-color: rgba(239, 68, 68, 0.4);
      color: #fecaca;
    }

    .banner-success {
      background: rgba(34, 197, 94, 0.1);
      border-color: rgba(34, 197, 94, 0.35);
      color: #bbf7d0;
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
