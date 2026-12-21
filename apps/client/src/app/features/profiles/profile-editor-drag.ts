// Explicit pointer-drag state machine for the profile-editor key grid.
// Replaces the previous ad-hoc `dragSession` object + boolean fields with a
// discriminated union so transitions (pending → dragging → dropped) are pure
// and unit-testable.

export interface PointerSample {
  readonly pointerId: number;
  readonly clientX: number;
  readonly clientY: number;
}

export type DragState =
  | { readonly phase: 'idle' }
  | {
      readonly phase: 'pending';
      readonly from: number;
      readonly pointerId: number;
      readonly startX: number;
      readonly startY: number;
    }
  | { readonly phase: 'dragging'; readonly from: number; readonly pointerId: number };

export const IDLE_DRAG: DragState = { phase: 'idle' };
export const DRAG_THRESHOLD_PX = 6;

/** Begin a pointer interaction on a bound cell. */
export function startPointerDrag(from: number, sample: PointerSample): DragState {
  return {
    phase: 'pending',
    from,
    pointerId: sample.pointerId,
    startX: sample.clientX,
    startY: sample.clientY,
  };
}

export interface DragMoveOutcome {
  readonly state: DragState;
  /** Slot under the pointer while dragging; null otherwise. */
  readonly over: number | null;
  /** True once the pointer has moved past the drag threshold. */
  readonly dragging: boolean;
}

/** Advance the drag state for a pointer move and resolve the hovered slot. */
export function movePointerDrag(
  state: DragState,
  sample: PointerSample,
  slotAt: (x: number, y: number) => number | null,
  thresholdPx = DRAG_THRESHOLD_PX,
): DragMoveOutcome {
  if (state.phase === 'idle' || state.pointerId !== sample.pointerId) {
    return { state, over: null, dragging: state.phase === 'dragging' };
  }
  const draggingState =
    state.phase === 'pending' ? moveFromPending(state, sample, thresholdPx) : state;
  if (draggingState.phase !== 'dragging') {
    return { state: draggingState, over: null, dragging: false };
  }
  return {
    state: draggingState,
    over: slotAt(sample.clientX, sample.clientY),
    dragging: true,
  };
}

function moveFromPending(
  state: Extract<DragState, { phase: 'pending' }>,
  sample: PointerSample,
  thresholdPx: number,
): DragState {
  const distance = Math.hypot(sample.clientX - state.startX, sample.clientY - state.startY);
  if (distance <= thresholdPx) return state;
  return { phase: 'dragging', from: state.from, pointerId: state.pointerId };
}

export interface DragDrop {
  readonly from: number;
  readonly to: number;
}

export interface DragEndOutcome {
  readonly state: DragState;
  /** Move/swap to apply on release, or null when the drag did not drop on a new slot. */
  readonly dropped: DragDrop | null;
  /** True when the interaction had crossed into the dragging phase. */
  readonly wasDragging: boolean;
  /** False when the event belonged to another pointer or no drag was active. */
  readonly handled: boolean;
}

/** Complete a pointer interaction, resolving the slot under the release point. */
export function endPointerDrag(
  state: DragState,
  sample: PointerSample,
  slotAt: (x: number, y: number) => number | null,
): DragEndOutcome {
  if (state.phase === 'idle' || state.pointerId !== sample.pointerId) {
    return { state, dropped: null, wasDragging: false, handled: false };
  }
  if (state.phase === 'pending') {
    return { state: IDLE_DRAG, dropped: null, wasDragging: false, handled: true };
  }
  const to = slotAt(sample.clientX, sample.clientY);
  return {
    state: IDLE_DRAG,
    dropped: to !== null && to !== state.from ? { from: state.from, to } : null,
    wasDragging: true,
    handled: true,
  };
}

/** Cancel an in-flight drag (pointer cancel / lost capture). */
export function cancelPointerDrag(state: DragState, pointerId: number): DragState {
  if (state.phase === 'idle' || state.pointerId !== pointerId) return state;
  return IDLE_DRAG;
}
