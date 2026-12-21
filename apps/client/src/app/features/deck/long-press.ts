// Reusable touch/pen long-press gate for deck tiles. Tracks the pending press
// timer and remembers when a long-press fired so the subsequent synthetic
// click is swallowed instead of executing the action.

export const LONG_PRESS_MS = 550;

export class LongPressGate {
  private timer: ReturnType<typeof setTimeout> | null = null;
  private fired = false;

  constructor(private readonly timeoutMs = LONG_PRESS_MS) {}

  /**
   * Start a long-press timer for a touch/pen pointer. Mouse pointers are
   * ignored because right-click and desktop hold are handled separately.
   */
  start(pointerType: string, onFire: () => void): void {
    if (pointerType === 'mouse') return;
    this.fired = false;
    this.clear();
    this.timer = setTimeout(() => {
      this.timer = null;
      this.fired = true;
      onFire();
    }, this.timeoutMs);
  }

  /**
   * Consume the click that immediately follows a long-press. Returns true when
   * the click must be ignored, false for a normal tap/click.
   */
  consumeClick(): boolean {
    const wasLongPress = this.fired;
    this.fired = false;
    this.clear();
    return wasLongPress;
  }

  /** Cancel the pending timer and clear the fired flag (context menu). */
  reset(): void {
    this.clear();
    this.fired = false;
  }

  /** Cancel only the pending timer (pointer up/cancel/leave). */
  cancel(): void {
    this.clear();
  }

  private clear(): void {
    if (this.timer !== null) {
      clearTimeout(this.timer);
      this.timer = null;
    }
  }
}
