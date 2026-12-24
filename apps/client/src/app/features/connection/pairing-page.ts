// Pairing page (route `/pair`): 6-digit PIN entry, awaiting-approval steps and
// cancel. Uses a typed reactive FormControl for the PIN.

import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  computed,
  effect,
  inject,
  signal,
  viewChild,
} from '@angular/core';
import { FormControl, ReactiveFormsModule, Validators } from '@angular/forms';
import { toSignal } from '@angular/core/rxjs-interop';
import { ClientApi } from '../../core/api/client-api';
import { errorMessage } from '../../core/api/api-error';
import { ClientStore } from '../../core/state/client-store';
import { Icon } from '../../core/ui/icon';
import { Spinner } from '../../core/ui/spinner';
import { StatusScreen } from '../../core/ui/status-screen';
import { parsePairingQr } from './pairing-qr';

@Component({
  selector: 'app-pairing-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [StatusScreen, ReactiveFormsModule, Icon, Spinner],
  template: `
    <app-status-screen
      [title]="awaiting() ? 'Waiting for approval on the PC' : 'Pair this phone'"
      [detail]="detail()"
      [icon]="awaiting() ? null : 'key-round'"
      [loading]="awaiting()"
      tone="accent"
      align="start"
      role="status"
    >
      @if (awaiting()) {
        <p class="pairing-copy">
          Look at the PC and approve the request from
          <strong>{{ serverName() ?? 'StreamDeck' }}</strong>. Keep this screen open — approval
          usually takes a few seconds.
        </p>
        <div class="pairing-steps" aria-label="Pairing progress">
          <span class="step-chip done">1 · PIN sent</span>
          <span class="step-chip active">2 · Approve on PC</span>
          <span class="step-chip">3 · Deck loads</span>
        </div>
      } @else {
        <form class="pin-form" (submit)="submit($event)">
          <label for="pairing-pin" class="pin-label">
            Enter the 6‑digit PIN shown in the StreamDeck server window
          </label>
          <input
            #pinInput
            id="pairing-pin"
            class="pin-input"
            [formControl]="pinForm"
            (input)="onPinInput($event)"
            inputmode="numeric"
            pattern="[0-9]*"
            autocomplete="one-time-code"
            maxlength="6"
            placeholder="••••••"
            [attr.aria-invalid]="errorText() ? 'true' : null"
            [attr.aria-describedby]="errorText() ? 'pairing-error' : null"
          />
          @if (errorText()) {
            <p id="pairing-error" class="form-error" role="alert">
              <app-icon name="circle-alert" [size]="15" /> {{ errorText() }}
            </p>
          }
          <button
            type="submit"
            class="primary-button pin-submit"
            [disabled]="pinValue().length !== 6 || busy()"
          >
            @if (busy()) {
              <app-spinner [size]="16" />
            } @else {
              <app-icon name="shield-check" [size]="17" />
            }
            {{ busy() ? 'Checking…' : 'Submit PIN' }}
          </button>
        </form>
        @if (canScanQr()) {
          <button
            type="button"
            class="ghost-button qr-scan-button"
            [disabled]="busy() || scanning()"
            (click)="scanQr()"
          >
            <app-icon name="camera" [size]="17" />
            {{ scanning() ? 'Opening camera…' : 'Scan QR code instead' }}
          </button>
        }
        <div class="pairing-steps" aria-label="Pairing progress">
          <span class="step-chip active">1 · Enter PIN</span>
          <span class="step-chip">2 · Approve on PC</span>
          <span class="step-chip">3 · Deck loads</span>
        </div>
      }

      <p class="hint pairing-hint">
        <app-icon name="smartphone" [size]="14" />
        <span>
          The PIN is shown on the PC and changes every couple of minutes. The phone never stores
          or displays the pairing token.
        </span>
      </p>
      <button
        type="button"
        class="ghost-button"
        [disabled]="cancelling()"
        (click)="cancel()"
      >
        <app-icon name="x" [size]="17" />
        {{ cancelling() ? 'Cancelling…' : 'Cancel pairing' }}
      </button>
    </app-status-screen>
  `,
  styles: `
    .pairing-copy {
      max-width: 480px;
      color: var(--muted);
      font-size: 0.96rem;
      line-height: 1.55;
    }

    .pin-form {
      display: flex;
      flex-direction: column;
      align-items: stretch;
      gap: 10px;
      width: min(100%, 340px);
      margin-top: 4px;
    }

    .pin-label {
      font-size: 0.88rem;
      color: var(--muted);
    }

    .pin-input {
      width: 100%;
      min-height: 68px;
      text-align: center;
      font-size: 2rem;
      font-weight: 700;
      letter-spacing: 0.42em;
      padding: 12px 8px 12px 20px;
      border-radius: 16px;
      border: 1px solid var(--border-strong);
      background: rgba(4, 9, 18, 0.82);
      font-variant-numeric: tabular-nums;
    }

    .pin-input:focus {
      border-color: var(--accent);
      box-shadow: 0 0 0 4px rgba(56, 189, 248, 0.18);
      outline: none;
    }

    .pin-input:disabled {
      opacity: 0.6;
    }

    .pin-submit {
      min-height: 50px;
    }

    .qr-scan-button {
      justify-content: center;
      min-height: 44px;
      margin-top: 2px;
    }

    .form-error {
      display: flex;
      align-items: center;
      gap: 6px;
      margin: 0;
      color: #fca5a5;
      font-size: 0.84rem;
      text-align: left;
    }

    .pairing-steps {
      display: flex;
      flex-wrap: wrap;
      justify-content: center;
      gap: 6px;
      margin-top: 4px;
    }

    .step-chip {
      font-size: 0.72rem;
      padding: 4px 9px;
      border-radius: 999px;
      border: 1px solid var(--border);
      color: var(--faint);
    }

    .step-chip.active {
      color: #e0f4ff;
      border-color: rgba(56, 189, 248, 0.5);
      background: rgba(56, 189, 248, 0.12);
    }

    .step-chip.done {
      color: #86efac;
      border-color: rgba(34, 197, 94, 0.35);
    }

    .pairing-hint {
      display: flex;
      align-items: flex-start;
      gap: 6px;
      text-align: left;
      max-width: 380px;
      margin: 0;
    }

    .pairing-hint app-icon {
      flex: 0 0 auto;
      margin-top: 2px;
    }

    @media (max-width: 560px) {
      .pin-input {
        font-size: 1.7rem;
        letter-spacing: 0.34em;
      }
    }
  `,
})
export class PairingPage {
  protected readonly store = inject(ClientStore);
  private readonly api = inject(ClientApi);
  private readonly pinInput = viewChild<ElementRef<HTMLInputElement>>('pinInput');

  protected readonly pinForm = new FormControl('', {
    nonNullable: true,
    validators: [Validators.required, Validators.pattern(/^\d{6}$/)],
  });
  protected readonly pinValue = toSignal(this.pinForm.valueChanges, {
    initialValue: this.pinForm.value,
  });

  protected readonly busy = signal(false);
  protected readonly cancelling = signal(false);
  protected readonly scanning = signal(false);
  protected readonly localError = signal<string | null>(null);

  protected readonly canScanQr = computed(() => {
    const platform = this.store.snapshot?.()?.client?.platform ?? '';
    return /android/i.test(platform) || /android/i.test(navigator.userAgent);
  });

  protected readonly awaiting = computed(
    () => this.store.pairing()?.phase === 'awaiting_approval',
  );
  protected readonly failed = computed(() => this.store.pairing()?.phase === 'failed');

  protected readonly serverName = computed(
    () => this.store.connection()?.serverName ?? this.store.pairing()?.serverName ?? null,
  );

  protected readonly detail = computed(() =>
    this.serverName() ? `Pairing with ${this.serverName()}.` : 'Pair with your PC.',
  );

  protected readonly errorText = computed(
    () =>
      this.localError() ??
      (this.failed()
        ? (this.store.pairing()?.message ?? 'Pairing failed. Check the PIN and try again.')
        : null),
  );

  constructor() {
    // Focus the PIN field whenever the form is shown and not submitting.
    effect(() => {
      if (!this.awaiting() && !this.busy()) {
        queueMicrotask(() => this.pinInput()?.nativeElement.focus());
      }
    });
    // A server-reported failure ends the in-flight local state.
    effect(() => {
      if (this.failed()) {
        this.busy.set(false);
      }
    });
    // Reactive forms are disabled through the control, not the DOM attribute.
    effect(() => {
      if (this.busy()) {
        this.pinForm.disable({ emitEvent: false });
      } else {
        this.pinForm.enable({ emitEvent: false });
      }
    });
  }

  protected onPinInput(event: Event): void {
    const input = event.target as HTMLInputElement;
    const digits = input.value.replace(/\D+/g, '').slice(0, 6);
    if (input.value !== digits) {
      input.value = digits;
      this.pinForm.setValue(digits);
    }
    this.localError.set(null);
  }

  protected async submit(event: Event): Promise<void> {
    event.preventDefault();
    const pin = this.pinForm.getRawValue();
    if (pin.length !== 6 || this.busy()) return;
    this.busy.set(true);
    this.localError.set(null);
    try {
      await this.api.submitPairingPin(pin);
      this.pinForm.setValue('');
      await this.store.refresh(true);
    } catch (error) {
      this.localError.set(errorMessage(error));
      this.busy.set(false);
    }
  }

  /**
   * Android only: read the current server's QR code with the camera and submit
   * its rotating PIN for the already-selected server. The QR is not trusted as
   * a server identity: it must name the pairing server shown on this page.
   * PC approval remains required exactly as for a typed PIN.
   */
  protected async scanQr(): Promise<void> {
    if (this.busy() || this.scanning() || this.awaiting()) return;
    this.scanning.set(true);
    this.localError.set(null);
    try {
      const scanner = await import('@tauri-apps/plugin-barcode-scanner');
      let permission = await scanner.checkPermissions();
      if (permission !== 'granted') {
        permission = await scanner.requestPermissions();
      }
      if (permission !== 'granted') {
        this.localError.set(
          'Camera permission is required to scan the pairing QR code. Allow it in Android settings and try again.',
        );
        return;
      }
      // Do not pass `formats: [Format.QRCode]` here. In barcode-scanner 2.5.3,
      // mapFormats() keeps a zero entry for QR_CODE (the one format it omits
      // from the extra list), so ML Kit receives FORMAT_UNKNOWN and its
      // success callback throws a NullPointerException. Passing no format
      // list uses the plugin's safe FORMAT_ALL_FORMATS path; we still verify
      // the decoded pairing payload below.
      const result = await scanner.scan({
        windowed: false,
        cameraDirection: 'back',
      });
      const scanned = parsePairingQr(result.content);
      if (scanned === null) {
        this.localError.set('That is not a StreamDeck server pairing QR code.');
        return;
      }
      const selectedServer = (
        this.store.pairing()?.serverId ??
        this.store.connection()?.serverId ??
        ''
      ).toLowerCase();
      if (selectedServer === '' || scanned.serverId !== selectedServer) {
        this.localError.set(
          'That QR code belongs to a different server. Select that PC first, then scan its code.',
        );
        return;
      }
      this.busy.set(true);
      this.pinForm.setValue(scanned.pin);
      await this.api.submitPairingPin(scanned.pin);
      this.pinForm.setValue('');
      await this.store.refresh(true);
    } catch (error) {
      this.busy.set(false);
      const message = errorMessage(error);
      // Closing the native scanner rejects the scan promise; cancellation is
      // not a failed PIN attempt and should leave the form untouched.
      if (!/cancel|abort/i.test(message)) {
        this.localError.set(message);
      }
    } finally {
      this.scanning.set(false);
    }
  }

  protected async cancel(): Promise<void> {
    if (this.cancelling()) return;
    this.cancelling.set(true);
    this.localError.set(null);
    try {
      await this.api.cancelPairing();
      await this.store.refresh(true);
    } catch (error) {
      this.localError.set(errorMessage(error));
    } finally {
      this.cancelling.set(false);
    }
  }
}
