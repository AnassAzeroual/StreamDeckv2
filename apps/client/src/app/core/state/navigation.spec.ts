import { describe, expect, it } from 'vitest';
import type { AppSnapshotDto_Serialize as AppSnapshot } from '../api/bindings';
import {
  hasLiveDeck,
  homeRouteFor,
  isRootRoute,
  pairingScreenActive,
  syncTargetFor,
} from './navigation';

function makeSnapshot(options: {
  phase: AppSnapshot['connection']['phase'];
  pairing?: AppSnapshot['pairing']['phase'];
  deck?: { revision: number } | null;
}): AppSnapshot {
  return {
    connection: {
      phase: options.phase,
      serverId: options.phase === 'disconnected' ? null : 'srv-1',
      serverName: options.phase === 'disconnected' ? null : 'PC',
      message: null,
      attempt: 0,
      reconnectInMs: null,
      rttMs: null,
    },
    pairing: {
      phase: options.pairing ?? 'idle',
      message: null,
      serverId: null,
      serverName: null,
    },
    deck: options.deck
      ? {
          serverId: 'srv-1',
          profileId: 'p1',
          profileName: 'Main',
          layout: { columns: 5, rows: 3 },
          keys: [],
          revision: options.deck.revision,
          connected: true,
        }
      : null,
  } as unknown as AppSnapshot;
}

describe('connection navigation', () => {
  it('routes a disconnected client to the server picker and closes pages', () => {
    const snapshot = makeSnapshot({ phase: 'disconnected' });
    expect(homeRouteFor(snapshot)).toBe('/connect');
    expect(syncTargetFor(snapshot, '/connect')).toBeNull();
    expect(syncTargetFor(snapshot, '/settings')).toBe('/connect');
    expect(syncTargetFor(snapshot, '/profiles')).toBe('/connect');
  });

  it('keeps the deck for connected clients and allows Switch PC', () => {
    const snapshot = makeSnapshot({ phase: 'connected', deck: { revision: 1 } });
    expect(hasLiveDeck(snapshot)).toBe(true);
    expect(homeRouteFor(snapshot)).toBe('/deck');
    expect(syncTargetFor(snapshot, '/deck')).toBeNull();
    expect(syncTargetFor(snapshot, '/connect')).toBeNull();
    expect(syncTargetFor(snapshot, '/settings')).toBeNull();
    expect(syncTargetFor(snapshot, '/pair')).toBe('/deck');
    expect(syncTargetFor(snapshot, '/connecting')).toBe('/deck');
  });

  it('prioritizes an active pairing flow over connecting state', () => {
    const snapshot = makeSnapshot({
      phase: 'connecting',
      pairing: 'pin_required',
    });
    expect(pairingScreenActive(snapshot)).toBe(true);
    expect(homeRouteFor(snapshot)).toBe('/pair');
    expect(syncTargetFor(snapshot, '/connecting')).toBe('/pair');
    expect(syncTargetFor(snapshot, '/pair')).toBeNull();
  });

  it('shows the connecting screen while reconnecting without a cached deck', () => {
    const snapshot = makeSnapshot({ phase: 'reconnecting', deck: null });
    expect(hasLiveDeck(snapshot)).toBe(false);
    expect(homeRouteFor(snapshot)).toBe('/connecting');
    expect(syncTargetFor(snapshot, '/settings')).toBe('/connecting');
    expect(syncTargetFor(snapshot, '/connect')).toBe('/connecting');
    expect(syncTargetFor(snapshot, '/connecting')).toBeNull();
  });

  it('keeps a live deck while reconnecting', () => {
    const snapshot = makeSnapshot({ phase: 'reconnecting', deck: { revision: 2 } });
    expect(hasLiveDeck(snapshot)).toBe(true);
    expect(homeRouteFor(snapshot)).toBe('/deck');
    expect(syncTargetFor(snapshot, '/deck')).toBeNull();
  });

  it('treats error as a connecting-state screen when no deck exists', () => {
    const snapshot = makeSnapshot({ phase: 'error', deck: null });
    expect(homeRouteFor(snapshot)).toBe('/connecting');
    expect(syncTargetFor(snapshot, '/connect')).toBe('/connecting');
  });

  it('recognizes root routes for Escape handling', () => {
    expect(isRootRoute('/deck')).toBe(true);
    expect(isRootRoute('/settings')).toBe(false);
    expect(isRootRoute('/profiles?x=1')).toBe(false);
  });
});
