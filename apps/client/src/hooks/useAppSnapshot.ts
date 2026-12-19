// Coalesced, stale-safe snapshot synchronization for the shell.
//
// Core events are bursts (one core event fans out to several typed Tauri
// events), so event-driven refreshes are debounced into one `getAppSnapshot`
// call. Explicit action refreshes bypass the debounce, and every request gets a
// sequence number so a slow older response can never overwrite newer state.

import { useCallback, useEffect, useRef, useState } from "react";
import type { AppSnapshotDto_Serialize as AppSnapshot } from "../bindings";
import { errorMessage, getAppSnapshot } from "../api";

/** Coalesce rapid event bursts into one snapshot fetch. */
const EVENT_REFRESH_DELAY_MS = 80;

export interface AppSnapshotState {
  snapshot: AppSnapshot | null;
  bootError: string | null;
  /** Refresh now; `silent` suppresses the boot error screen. */
  refresh: (silent?: boolean) => Promise<void>;
  /** Debounced event-driven refresh (coalesces bursts). */
  scheduleRefresh: () => void;
}

export function useAppSnapshot(): AppSnapshotState {
  const [snapshot, setSnapshot] = useState<AppSnapshot | null>(null);
  const [bootError, setBootError] = useState<string | null>(null);
  const requestSeq = useRef(0);
  const timer = useRef<number | null>(null);

  const refresh = useCallback(async (silent = false) => {
    // An explicit refresh supersedes a queued event refresh.
    if (timer.current !== null) {
      window.clearTimeout(timer.current);
      timer.current = null;
    }
    const request = ++requestSeq.current;
    try {
      const next = await getAppSnapshot();
      if (request !== requestSeq.current) return;
      setSnapshot(next);
      setBootError(null);
    } catch (error) {
      if (request !== requestSeq.current) return;
      if (!silent) {
        setBootError(errorMessage(error));
      }
    }
  }, []);

  const scheduleRefresh = useCallback(() => {
    if (timer.current !== null) return;
    timer.current = window.setTimeout(() => {
      timer.current = null;
      void refresh(true);
    }, EVENT_REFRESH_DELAY_MS);
  }, [refresh]);

  useEffect(
    () => () => {
      if (timer.current !== null) {
        window.clearTimeout(timer.current);
        timer.current = null;
      }
      // Ignore any in-flight response after unmount.
      requestSeq.current += 1;
    },
    [],
  );

  return { snapshot, bootError, refresh, scheduleRefresh };
}
