import { describe, expect, it } from 'vitest';
import { statusDotClass } from './status-dot';

describe('statusDotClass', () => {
  it('is online whenever connected, regardless of phase', () => {
    expect(statusDotClass(true, 'connected')).toBe('dot-online');
    expect(statusDotClass(true, 'reconnecting')).toBe('dot-online');
  });

  it('warns while reconnecting', () => {
    expect(statusDotClass(false, 'reconnecting')).toBe('dot-warn');
  });

  it('is offline for every other phase', () => {
    for (const phase of [
      'disconnected',
      'connecting',
      'authenticating',
      'pairing',
      'syncing',
      'error',
    ] as const) {
      expect(statusDotClass(false, phase)).toBe('dot-offline');
    }
  });
});
