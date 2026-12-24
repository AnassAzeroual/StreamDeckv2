import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { PairingDto_Serialize as PairingDto } from '../../core/api/bindings';
import { ClientApi } from '../../core/api/client-api';
import { ClientStore } from '../../core/state/client-store';
import { PairingPage } from './pairing-page';

const scanMock = vi.hoisted(() => vi.fn());
vi.mock('@tauri-apps/plugin-barcode-scanner', () => ({
  checkPermissions: vi.fn().mockResolvedValue('granted'),
  requestPermissions: vi.fn().mockResolvedValue('granted'),
  scan: scanMock,
}));

describe('PairingPage', () => {
  let api: {
    submitPairingPin: ReturnType<typeof vi.fn>;
    cancelPairing: ReturnType<typeof vi.fn>;
  };
  let pairing: ReturnType<typeof signal<PairingDto | null>>;
  let connection: ReturnType<typeof signal<{ serverName: string | null } | null>>;
  let refresh: ReturnType<typeof vi.fn>;

  beforeEach(async () => {
    scanMock.mockReset();
    scanMock.mockResolvedValue({ content: 'not a pairing code' });
    api = {
      submitPairingPin: vi.fn().mockResolvedValue(undefined),
      cancelPairing: vi.fn().mockResolvedValue(undefined),
    };
    pairing = signal<PairingDto | null>({
      phase: 'pin_required',
      message: null,
      serverId: 'srv-1',
      serverName: 'anass PC',
    });
    connection = signal<{ serverName: string | null } | null>({ serverName: 'anass PC' });
    refresh = vi.fn().mockResolvedValue(undefined);
    await TestBed.configureTestingModule({
      imports: [PairingPage],
      providers: [
        { provide: ClientApi, useValue: api },
        {
          provide: ClientStore,
          useValue: { pairing, connection, refresh },
        },
      ],
    }).compileComponents();
  });

  afterEach(() => {
    TestBed.resetTestingModule();
  });

  it('requires six digits and submits the PIN to the API', async () => {
    const fixture = TestBed.createComponent(PairingPage);
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
    const root = fixture.nativeElement as HTMLElement;
    const input = root.querySelector<HTMLInputElement>('#pairing-pin')!;
    const form = root.querySelector<HTMLFormElement>('form')!;
    const submit = root.querySelector<HTMLButtonElement>('button[type="submit"]')!;

    expect(root.textContent).toContain('Pair this phone');
    expect(submit.disabled).toBe(true);

    input.value = '12ab34567';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    fixture.detectChanges();
    expect(input.value).toBe('123456');
    expect(submit.disabled).toBe(false);

    form.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
    await fixture.whenStable();

    expect(api.submitPairingPin).toHaveBeenCalledWith('123456');
    expect(refresh).toHaveBeenCalledWith(true);
  });

  it('shows approval progress and cancel while awaiting the PC', async () => {
    pairing.set({
      phase: 'awaiting_approval',
      message: null,
      serverId: 'srv-1',
      serverName: 'anass PC',
    });
    const fixture = TestBed.createComponent(PairingPage);
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
    const root = fixture.nativeElement as HTMLElement;

    expect(root.textContent).toContain('Waiting for approval on the PC');
    expect(root.textContent).toContain('Approve on PC');
    expect(root.querySelector('form')).toBeNull();

    root.querySelector<HTMLButtonElement>('.ghost-button')!.click();
    await fixture.whenStable();
    expect(api.cancelPairing).toHaveBeenCalled();
  });

  it('opens the QR scanner without an explicit format list to avoid the plugin crash', async () => {
    const ua = vi.spyOn(window.navigator, 'userAgent', 'get').mockReturnValue('Android');
    try {
      const fixture = TestBed.createComponent(PairingPage);
      fixture.detectChanges();
      await fixture.whenStable();
      fixture.detectChanges();
      const root = fixture.nativeElement as HTMLElement;
      const button = root.querySelector<HTMLButtonElement>('.qr-scan-button');
      expect(button).not.toBeNull();

      button!.click();
      await vi.waitFor(() => expect(scanMock).toHaveBeenCalledTimes(1));
      expect(scanMock).toHaveBeenCalledWith({ windowed: false, cameraDirection: 'back' });
      expect(scanMock.mock.calls[0]?.[0]).not.toHaveProperty('formats');
    } finally {
      ua.mockRestore();
    }
  });
});
