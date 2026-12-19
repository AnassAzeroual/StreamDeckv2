// Tauri event bridge. The Rust forwarder emits every typed snapshot slice for
// each core event; one canonical invalidation listener + feedback is enough.
// (Listening to all six slice events caused six full snapshot fetches per event.)

import { Injectable } from '@angular/core';
import { events } from './bindings';
import type { FeedbackPayload } from './client-api';

export type Unlisten = () => void;

@Injectable({ providedIn: 'root' })
export class ClientEvents {
  async subscribe(
    onChange: () => void,
    onFeedback: (feedback: FeedbackPayload) => void,
  ): Promise<Unlisten> {
    const stops = await Promise.all([
      events.profilesChangedEvent.listen(() => onChange()),
      events.actionFeedbackEvent.listen(({ payload }) => onFeedback(payload)),
    ]);
    return () => {
      for (const stop of stops) {
        stop();
      }
    };
  }
}
