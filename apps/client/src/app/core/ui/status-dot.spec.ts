import { describe, expect, it } from 'vitest';
import { statusDotClass } from './status-dot';

describe('statusDotClass', () => {
  it('shows online when connected', () => {
    expect(statusDotClass(true, 'connected')).toBe('dot-online');
  });

  it('shows warning while reconnecting', () => {
    expect(statusDotClass(false, 'reconnecting')).toBe('dot-warn');
  });

  it('shows offline for every other disconnected phase', () => {
    expect(statusDotClass(false, 'disconnected')).toBe('dot-offline');
    expect(statusDotClass(false, 'connecting')).toBe('dot-offline');
    expect(statusDotClass(false, 'authenticating')).toBe('dot-offline');
    expect(statusDotClass(false, 'pairing')).toBe('dot-offline');
    expect(statusDotClass(false, 'syncing')).toBe('dot-offline');
    expect(statusDotClass(false, 'error')).toBe('dot-offline');
  });
});
