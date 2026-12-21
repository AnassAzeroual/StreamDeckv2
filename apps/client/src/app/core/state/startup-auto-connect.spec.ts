import { TestBed } from '@angular/core/testing';
import { afterEach, describe, expect, it } from 'vitest';
import { StartupAutoConnect } from './startup-auto-connect';

describe('StartupAutoConnect', () => {
  afterEach(() => {
    TestBed.resetTestingModule();
  });

  it('can be claimed exactly once per app start', () => {
    const startup = TestBed.inject(StartupAutoConnect);
    expect(startup.pending).toBe(true);
    expect(startup.claim()).toBe(true);
    expect(startup.pending).toBe(false);
    expect(startup.claim()).toBe(false);
  });

  it('stays suppressed after an explicit disconnect', () => {
    const startup = TestBed.inject(StartupAutoConnect);
    startup.suppress();
    expect(startup.pending).toBe(false);
    expect(startup.claim()).toBe(false);
  });
});
