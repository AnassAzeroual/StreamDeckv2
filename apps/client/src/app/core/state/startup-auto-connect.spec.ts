import { TestBed } from '@angular/core/testing';
import { afterEach, describe, expect, it } from 'vitest';
import { StartupAutoConnect } from './startup-auto-connect';

describe('StartupAutoConnect', () => {
  afterEach(() => {
    TestBed.resetTestingModule();
  });

  it('can be claimed exactly once per app start', () => {
    const startup = TestBed.inject(StartupAutoConnect);
    expect(startup.status()).toBe('available');
    expect(startup.pending).toBe(true);
    expect(startup.claim()).toBe(true);
    expect(startup.status()).toBe('consumed');
    expect(startup.pending).toBe(false);
    expect(startup.claim()).toBe(false);
  });

  it('stays suppressed after an explicit disconnect', () => {
    const startup = TestBed.inject(StartupAutoConnect);
    startup.suppress();
    expect(startup.status()).toBe('suppressed');
    expect(startup.pending).toBe(false);
    expect(startup.claim()).toBe(false);
    expect(startup.status()).toBe('suppressed');
  });

  it('keeps consumed and suppressed terminal states distinct', () => {
    const consumed = TestBed.inject(StartupAutoConnect);
    expect(consumed.claim()).toBe(true);
    consumed.suppress();
    expect(consumed.status()).toBe('consumed');
    expect(consumed.pending).toBe(false);

    TestBed.resetTestingModule();
    const suppressed = TestBed.inject(StartupAutoConnect);
    suppressed.suppress();
    expect(suppressed.status()).toBe('suppressed');
    expect(suppressed.claim()).toBe(false);
  });
});
