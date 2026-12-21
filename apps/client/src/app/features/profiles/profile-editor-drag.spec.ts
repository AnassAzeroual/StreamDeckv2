import { describe, expect, it } from 'vitest';
import {
  IDLE_DRAG,
  cancelPointerDrag,
  endPointerDrag,
  movePointerDrag,
  startPointerDrag,
} from './profile-editor-drag';

describe('profile-editor-drag', () => {
  const p = (x: number, y: number, pointerId = 1) => ({ pointerId, clientX: x, clientY: y });

  it('stays pending below the drag threshold', () => {
    const state = startPointerDrag(2, p(10, 10));
    expect(state.phase).toBe('pending');
    const outcome = movePointerDrag(state, p(13, 13), () => 5);
    expect(outcome.state).toBe(state);
    expect(outcome.dragging).toBe(false);
    expect(outcome.over).toBeNull();
  });

  it('promotes to dragging past the threshold and reports hovered slot', () => {
    const state = startPointerDrag(2, p(10, 10));
    const outcome = movePointerDrag(state, p(30, 10), () => 4);
    expect(outcome.state).toEqual({ phase: 'dragging', from: 2, pointerId: 1 });
    expect(outcome.dragging).toBe(true);
    expect(outcome.over).toBe(4);
    const moved = movePointerDrag(outcome.state, p(40, 20), () => 6);
    expect(moved.over).toBe(6);
    expect(moved.dragging).toBe(true);
  });

  it('ignores events from another pointer id', () => {
    const state = startPointerDrag(1, p(0, 0, 7));
    const outcome = movePointerDrag(state, p(50, 50, 8), () => 3);
    expect(outcome.state).toBe(state);
    expect(outcome.dragging).toBe(false);
    const ended = endPointerDrag(state, p(50, 50, 8), () => 3);
    expect(ended.handled).toBe(false);
    expect(ended.state).toBe(state);
    expect(cancelPointerDrag(state, 8)).toBe(state);
  });

  it('drops on a different slot and resets on pending release', () => {
    const dragging = movePointerDrag(startPointerDrag(2, p(0, 0)), p(20, 0), () => 3).state;
    const dropped = endPointerDrag(dragging, p(20, 0), () => 5);
    expect(dropped).toEqual({
      state: IDLE_DRAG,
      dropped: { from: 2, to: 5 },
      wasDragging: true,
      handled: true,
    });
    const sameSlot = endPointerDrag(dragging, p(20, 0), () => 2);
    expect(sameSlot.dropped).toBeNull();
    const outside = endPointerDrag(dragging, p(20, 0), () => null);
    expect(outside.dropped).toBeNull();
    const pendingRelease = endPointerDrag(startPointerDrag(2, p(0, 0)), p(2, 2), () => 4);
    expect(pendingRelease).toEqual({
      state: IDLE_DRAG,
      dropped: null,
      wasDragging: false,
      handled: true,
    });
  });

  it('cancels an active drag for the matching pointer', () => {
    const dragging = movePointerDrag(startPointerDrag(2, p(0, 0)), p(20, 0), () => 3).state;
    expect(cancelPointerDrag(dragging, 1)).toBe(IDLE_DRAG);
    expect(cancelPointerDrag(IDLE_DRAG, 1)).toBe(IDLE_DRAG);
  });
});
