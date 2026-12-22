import { TestBed } from '@angular/core/testing';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { NativeBridge } from './native-bridge';

describe('NativeBridge', () => {
  let bridge: {
    getKeepScreenOn: ReturnType<typeof vi.fn>;
    setKeepScreenOn: ReturnType<typeof vi.fn>;
    keyFeedback: ReturnType<typeof vi.fn>;
  };

  beforeEach(() => {
    bridge = {
      getKeepScreenOn: vi.fn().mockReturnValue(false),
      setKeepScreenOn: vi.fn(),
      keyFeedback: vi.fn().mockReturnValue('sound'),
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

  it('maps native key feedback modes and defaults to sound', () => {
    const native = TestBed.inject(NativeBridge);
    expect(native.keyFeedbackMode()).toBe('sound');
    bridge.keyFeedback.mockReturnValue('vibrate');
    expect(native.keyFeedbackMode()).toBe('vibrate');
    bridge.keyFeedback.mockReturnValue('silent');
    expect(native.keyFeedbackMode()).toBe('silent');
    bridge.keyFeedback.mockImplementation(() => {
      throw new Error('bridge failed');
    });
    expect(native.keyFeedbackMode()).toBe('sound');

    Reflect.deleteProperty(window, 'StreamDeckNative');
    expect(native.keyFeedbackMode()).toBe('sound');
  });

  it('invokes applyUpdateHint on the Java bridge object, not as a detached function', () => {
    let called = false;
    const sensitiveBridge = {
      getKeepScreenOn: () => false,
      getUpdateStatus: () => '{}',
      checkForUpdate: () => undefined,
      downloadAndInstallUpdate: () => undefined,
      applyUpdateHint(
        this: unknown,
        version: string,
        releaseName: string,
        releaseUrl: string,
      ): string {
        if (this !== sensitiveBridge) {
          throw new Error('Java bridge method can\'t be invoked on a non-injected object');
        }
        called = true;
        expect(version).toBe('0.4.23');
        expect(releaseName).toBe('release');
        expect(releaseUrl).toBe('https://example.test/release');
        return 'ok';
      },
    };
    Object.defineProperty(window, 'StreamDeckNative', {
      value: sensitiveBridge,
      configurable: true,
    });

    const native = TestBed.inject(NativeBridge);
    expect(native.applyServerUpdateHint('0.4.23', 'release', 'https://example.test/release')).toBe(
      true,
    );
    expect(called).toBe(true);
  });
});
