import { TestBed } from '@angular/core/testing';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { NativeBridge } from './native-bridge';

describe('NativeBridge', () => {
  let bridge: { getKeepScreenOn: ReturnType<typeof vi.fn>; setKeepScreenOn: ReturnType<typeof vi.fn> };

  beforeEach(() => {
    bridge = {
      getKeepScreenOn: vi.fn().mockReturnValue(false),
      setKeepScreenOn: vi.fn(),
    };
    Object.defineProperty(window, 'StreamDeckNative', {
      value: bridge,
      configurable: true,
    });
  });

  afterEach(() => {
    TestBed.resetTestingModule();
    Reflect.deleteProperty(window, 'StreamDeckNative');
  });

  it('reads the persisted keep-screen value and writes toggles to the bridge', () => {
    const native = TestBed.inject(NativeBridge);
    expect(bridge.getKeepScreenOn).toHaveBeenCalled();
    expect(native.keepScreenOn()).toBe(false);

    native.setKeepScreenOn(true);
    expect(native.keepScreenOn()).toBe(true);
    expect(bridge.setKeepScreenOn).toHaveBeenCalledWith(true);
  });

  it('degrades safely without the native bridge', () => {
    Reflect.deleteProperty(window, 'StreamDeckNative');
    const native = TestBed.inject(NativeBridge);
    expect(native.keepScreenOn()).toBe(true);
    expect(() => native.setKeepScreenOn(false)).not.toThrow();
    expect(native.keepScreenOn()).toBe(false);
  });

  it('detects Android via client platform or user agent', () => {
    const native = TestBed.inject(NativeBridge);
    expect(native.isAndroid('android')).toBe(true);
    expect(native.isAndroid('windows')).toBe(false);
  });
});
