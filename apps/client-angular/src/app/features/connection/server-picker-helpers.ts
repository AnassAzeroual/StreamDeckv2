import type { ServerDto_Serialize as ServerDto } from '../../core/api/bindings';

export const PLATFORM_LABEL: Readonly<Record<string, string>> = {
  windows: 'Windows',
  linux: 'Linux',
  macos: 'macOS',
  other: 'PC',
};

export function trustWarning(server: ServerDto): string | null {
  if (server.trust === 'fingerprint_changed') {
    return "This PC's certificate fingerprint changed since you paired. It may be a different machine or a reinstall. Remove the pairing and pair again only if you trust it.";
  }
  if (server.trust === 'conflict') {
    return 'Two devices are advertising this server ID with different fingerprints. Connection is blocked for your safety.';
  }
  return null;
}

export function canConnect(server: ServerDto): boolean {
  return (
    server.online &&
    server.trust !== 'fingerprint_changed' &&
    server.trust !== 'conflict'
  );
}

export function sortServers(servers: readonly ServerDto[]): ServerDto[] {
  return [...servers].sort(
    (a, b) => Number(b.online) - Number(a.online) || a.name.localeCompare(b.name),
  );
}

export function pairingText(server: ServerDto): string {
  if (server.paired) {
    return server.trust === 'paired' ? 'Paired' : 'Pairing check';
  }
  return server.pairing === 'disabled' ? 'No PIN required' : 'Not paired';
}

export function serverAddress(server: ServerDto): string {
  const address = server.addresses[0];
  return address ? `${address}:${server.port}` : 'unknown address';
}

export function serverAriaLabel(server: ServerDto): string {
  const connection = server.online ? 'Connect to' : 'Offline:';
  const pairing = server.paired
    ? 'paired'
    : server.pairing === 'disabled'
      ? 'no PIN required'
      : 'not paired';
  return `${connection} ${server.name}, ${pairing}`;
}

export function ctaText(server: ServerDto): string | null {
  if (!server.online || !canConnect(server)) return null;
  if (server.paired || server.pairing === 'disabled') return 'Connect';
  return 'Pair';
}
