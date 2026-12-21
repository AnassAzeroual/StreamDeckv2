// Shared connection status indicator (colored dot) used by the deck header and
// the settings connection row. The dot styles live globally in styles/base.css.

import { ChangeDetectionStrategy, Component, computed, input } from '@angular/core';
import type { ConnectionPhaseDto } from '../api/bindings';

export type StatusDotClass = 'dot-online' | 'dot-warn' | 'dot-offline';

/** Online when connected, warning while reconnecting, offline otherwise. */
export function statusDotClass(
  connected: boolean,
  phase: ConnectionPhaseDto,
): StatusDotClass {
  if (connected) return 'dot-online';
  return phase === 'reconnecting' ? 'dot-warn' : 'dot-offline';
}

@Component({
  selector: 'app-status-dot',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `<span [class]="'status-dot ' + dotClass()" aria-hidden="true"></span>`,
})
export class StatusDot {
  readonly connected = input.required<boolean>();
  readonly phase = input.required<ConnectionPhaseDto>();

  protected readonly dotClass = computed(() => statusDotClass(this.connected(), this.phase()));
}
