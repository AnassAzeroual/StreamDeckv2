import { afterEach, describe, expect, it, vi } from 'vitest';
import { LongPressGate } from './long-press';

describe('LongPressGate', () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it('fires after the hold delay for touch and swallows the following click', () => {
    vi.useFakeTimers();
    const gate = new LongPressGate(550);
    const fired = vi.fn();
    gate.start('touch', fired);
    vi.advanceTimersByTime(549);
    expect(fired).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(fired).toHaveBeenCalledTimes(1);
    expect(gate.consumeClick()).toBe(true);
    expect(gate.consumeClick()).toBe(false);
  });

  it('ignores mouse pointers and lets normal taps click', () => {
    vi.useFakeTimers();
    const gate = new LongPressGate(550);
    const fired = vi.fn();
    gate.start('mouse', fired);
    vi.advanceTimersByTime(600);
    expect(fired).not.toHaveBeenCalled();
    expect(gate.consumeClick()).toBe(false);

    gate.start('touch', fired);
    vi.advanceTimersByTime(100);
    expect(gate.consumeClick()).toBe(false);
    vi.advanceTimersByTime(600);
    expect(fired).not.toHaveBeenCalled();
  });

  it('resets and cancels pending timers', () => {
    vi.useFakeTimers();
    const gate = new LongPressGate(550);
    const fired = vi.fn();
    gate.start('pen', fired);
    gate.cancel();
    vi.advanceTimersByTime(600);
    expect(fired).not.toHaveBeenCalled();

    gate.start('touch', fired);
    vi.advanceTimersByTime(550);
    expect(fired).toHaveBeenCalledTimes(1);
    gate.reset();
    expect(gate.consumeClick()).toBe(false);
  });
});
