import { describe, expect, it } from 'vitest';
import { parsePairingQr } from './pairing-qr';

const SERVER = '81eddeed-8fca-4122-aef9-11a18b14b78b';

describe('parsePairingQr', () => {
  it('parses the v1 server QR payload', () => {
    expect(
      parsePairingQr(`streamdeck://pair?v=1&server=${SERVER}&pin=042731`),
    ).toEqual({ serverId: SERVER, pin: '042731' });
  });

  it('rejects other schemes, versions, malformed ids and malformed PINs', () => {
    expect(parsePairingQr(`https://example.test/?server=${SERVER}&pin=042731`)).toBeNull();
    expect(parsePairingQr(`streamdeck://pair?v=2&server=${SERVER}&pin=042731`)).toBeNull();
    expect(parsePairingQr('streamdeck://pair?v=1&server=srv-1&pin=042731')).toBeNull();
    expect(parsePairingQr(`streamdeck://pair?v=1&server=${SERVER}&pin=12345`)).toBeNull();
    expect(parsePairingQr(`streamdeck://pair?v=1&server=${SERVER}&pin=1234567`)).toBeNull();
    expect(parsePairingQr('not a QR code')).toBeNull();
  });
});

