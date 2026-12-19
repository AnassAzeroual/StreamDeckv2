// Pure connection-state routing helpers shared by guards and the app shell's
// state -> route synchronization.

import type { AppSnapshotDto_Serialize as AppSnapshot } from '../api/bindings';

export type Snapshot = AppSnapshot;

export function pairingScreenActive(snapshot: Snapshot): boolean {
  const { connection, pairing } = snapshot;
  const pairingActive =
    pairing.phase === 'pin_required' ||
    pairing.phase === 'awaiting_approval' ||
    pairing.phase === 'failed';
  return (
    connection.phase === 'pairing' ||
    (pairingActive &&
      ['connecting', 'authenticating', 'syncing'].includes(connection.phase))
  );
}

export function hasLiveDeck(snapshot: Snapshot): boolean {
  return (
    snapshot.connection.phase === 'connected' ||
    (snapshot.connection.phase === 'reconnecting' &&
      snapshot.deck !== null &&
      snapshot.deck.revision > 0)
  );
}

/**
 * Preferred destination for the current connection state.
 * `/connect` is intentionally not forced while connected: Settings → Switch PC
 * opens the server picker from a connected session.
 */
export function homeRouteFor(snapshot: Snapshot | null): string {
  if (!snapshot) return '/connect';
  if (pairingScreenActive(snapshot)) return '/pair';
  if (hasLiveDeck(snapshot)) return '/deck';
  const phase = snapshot.connection.phase;
  if (['connecting', 'authenticating', 'syncing', 'reconnecting', 'error'].includes(phase)) {
    return '/connecting';
  }
  return '/connect';
}

/** Routes that are never left on Escape/back-to-close. */
export function isRootRoute(url: string): boolean {
  const path = url.split('?')[0] ?? '';
  return ['/deck', '/connect', '/pair', '/connecting'].includes(path);
}

/**
 * State-driven route correction for the app shell. Returns the destination to
 * navigate to when the current path is incompatible with the snapshot, or null
 * to leave the user where they are.
 *
 * `/connect` is allowed while connected (Settings → Switch PC); all other
 * pages close when the live connection goes away, matching the previous UI.
 */
export function syncTargetFor(snapshot: Snapshot, path: string): string | null {
  if (pairingScreenActive(snapshot)) {
    return path === '/pair' ? null : '/pair';
  }
  if (hasLiveDeck(snapshot)) {
    return ['/', '/pair', '/connecting'].includes(path) ? '/deck' : null;
  }
  const phase = snapshot.connection.phase;
  const inFlight = [
    'connecting',
    'authenticating',
    'syncing',
    'reconnecting',
    'error',
  ].includes(phase);
  if (inFlight) {
    return path === '/connecting' ? null : '/connecting';
  }
  return path === '/connect' ? null : '/connect';
}
