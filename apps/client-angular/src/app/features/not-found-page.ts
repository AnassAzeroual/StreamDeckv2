import { ChangeDetectionStrategy, Component } from '@angular/core';
import { RouterLink } from '@angular/router';
import { StatusScreen } from '../core/ui/status-screen';
import { Icon } from '../core/ui/icon';

@Component({
  selector: 'app-not-found-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [StatusScreen, RouterLink, Icon],
  template: `
    <app-status-screen
      title="Page not found"
      detail="That page does not exist or is no longer available."
      icon="circle-alert"
      tone="error"
      role="alert"
    >
      <a class="primary-button" routerLink="/">
        <app-icon name="home" [size]="16" /> Back to StreamDeck
      </a>
    </app-status-screen>
  `,
})
export class NotFoundPage {}
