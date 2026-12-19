// Route guards keep direct URL entry/back navigation consistent with the
// connection state. State *changes* (disconnect, reconnect, pairing) are synced
// by the app shell's state->route effect.

import { inject } from '@angular/core';
import {
  type CanActivateFn,
  Router,
  type UrlTree,
} from '@angular/router';
import { ClientStore } from '../state/client-store';
import {
  hasLiveDeck,
  homeRouteFor,
  pairingScreenActive,
} from '../state/navigation';

function redirect(router: Router, store: ClientStore): UrlTree {
  return router.parseUrl(homeRouteFor(store.snapshot()));
}

/** Home redirect: pick the right root screen for the current snapshot. */
export const homeGuard: CanActivateFn = () => redirect(inject(Router), inject(ClientStore));

/** Deck, Settings and Profiles require a live deck (connected or reconnecting with a cached deck). */
export const liveDeckGuard: CanActivateFn = () => {
  const store = inject(ClientStore);
  const snapshot = store.snapshot();
  return snapshot && hasLiveDeck(snapshot)
    ? true
    : redirect(inject(Router), store);
};

/** Pairing page is only valid while the pairing flow is active. */
export const pairingGuard: CanActivateFn = () => {
  const store = inject(ClientStore);
  const snapshot = store.snapshot();
  return snapshot && pairingScreenActive(snapshot)
    ? true
    : redirect(inject(Router), store);
};

/** Connecting page is valid while there is no live deck and a connection attempt is in flight. */
export const connectingGuard: CanActivateFn = () => {
  const store = inject(ClientStore);
  const snapshot = store.snapshot();
  if (!snapshot) return redirect(inject(Router), store);
  if (pairingScreenActive(snapshot) || hasLiveDeck(snapshot)) {
    return redirect(inject(Router), store);
  }
  const phase = snapshot.connection.phase;
  const inFlight = ['connecting', 'authenticating', 'syncing', 'reconnecting', 'error'].includes(
    phase,
  );
  return inFlight ? true : redirect(inject(Router), store);
};
