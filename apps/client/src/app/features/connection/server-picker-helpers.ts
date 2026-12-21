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
  return server.online && server.trust !== 'fingerprint_changed' && server.trust !== 'conflict';
}

/** Delay discovery is given to surface extra PCs before auto-entering. */
export const STARTUP_AUTO_CONNECT_SETTLE_MS = 1200;

/**
 * Startup auto-enter decision for the server picker:
 * - no rows yet: wait for discovery;
 * - exactly one connectable PC: auto-enter after the settle delay;
 * - more than one PC (or a single unusable one): do nothing and stay on the list.
 */
export function startupAutoConnectChoice(
  rows: readonly { connectable: boolean }[],
  incompatibleCount = 0,
): 'wait' | 'auto' | 'none' {
  if (rows.length === 0 && incompatibleCount === 0) return 'wait';
  if (rows.length === 1 && incompatibleCount === 0 && rows[0]!.connectable) {
    return 'auto';
  }
  return 'none';
}

export type StartupAutoConnectStep = 'off' | 'wait' | 'suppress' | 'schedule';

/**
 * Pure decision for the picker's reactive auto-connect effect:
 * - `off`: the one-shot was already consumed/suppressed;
 * - `wait`: discovery has not reported yet (no timer, keep waiting);
 * - `suppress`: left the initial disconnected state or more than one PC;
 * - `schedule`: exactly one connectable PC, arm the settle timer.
 */
export function startupAutoConnectStep(input: {
  readonly pending: boolean;
  readonly connected: boolean;
  readonly phase: string;
  readonly rows: readonly { connectable: boolean }[];
  readonly incompatibleCount: number;
}): StartupAutoConnectStep {
  if (!input.pending) return 'off';
  if (input.connected || input.phase !== 'disconnected') return 'suppress';
  const choice = startupAutoConnectChoice(input.rows, input.incompatibleCount);
  if (choice === 'wait') return 'wait';
  return choice === 'auto' ? 'schedule' : 'suppress';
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
