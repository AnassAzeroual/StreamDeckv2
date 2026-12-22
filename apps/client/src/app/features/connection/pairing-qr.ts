// QR pairing payload shown by the server app:
//   streamdeck://pair?v=1&server=<server-uuid>&pin=<six digits>
// The PIN is the current rotating legacy PIN. Scanning only autofills/submits
// it for the server that is already selected; normal approval still applies.

export interface PairingQrPayload {
  serverId: string;
  pin: string;
}

const MAX_QR_CONTENT_LENGTH = 256;
const UUID_PATTERN =
  /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;

export function parsePairingQr(content: string): PairingQrPayload | null {
  const trimmed = content.trim();
  if (trimmed.length === 0 || trimmed.length > MAX_QR_CONTENT_LENGTH) return null;
  let url: URL;
  try {
    url = new URL(trimmed);
  } catch {
    return null;
  }
  if (url.protocol !== 'streamdeck:' || url.hostname !== 'pair') return null;
  if (url.searchParams.get('v') !== '1') return null;
  const serverId = url.searchParams.get('server')?.toLowerCase() ?? '';
  const pin = url.searchParams.get('pin') ?? '';
  if (!UUID_PATTERN.test(serverId) || !/^\d{6}$/.test(pin)) return null;
  return { serverId, pin };
}

