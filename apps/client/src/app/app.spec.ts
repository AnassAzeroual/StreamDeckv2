import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { App } from './app';
import { ClientStore } from './core/state/client-store';
import { UiErrorService } from './core/ui/ui-error';
import type { AppSnapshotDto_Serialize as AppSnapshot } from './core/api/bindings';

function fakeStore(snapshot: AppSnapshot | null, bootError: string | null = null) {
  return {
    snapshot: signal(snapshot),
    bootError: signal(bootError),
    syncError: signal<string | null>(null),
    liveUpdatesError: signal<string | null>(null),
    refresh: vi.fn().mockResolvedValue(undefined),
  };
}

describe('App shell', () => {
  afterEach(() => {
    TestBed.resetTestingModule();
  });

  async function create(store: ReturnType<typeof fakeStore>) {
    await TestBed.configureTestingModule({
      imports: [App],
      providers: [
        provideRouter([]),
        { provide: ClientStore, useValue: store },
      ],
    }).compileComponents();
    return TestBed.createComponent(App);
  }

  it('shows a recoverable boot error with retry', async () => {
    const store = fakeStore(null, 'storage unavailable');
    const fixture = await create(store);
    await fixture.whenStable();
    fixture.detectChanges();

    const text = (fixture.nativeElement as HTMLElement).textContent ?? '';
    expect(text).toContain('StreamDeck could not start');
    expect(text).toContain('storage unavailable');

    const retry = (fixture.nativeElement as HTMLElement).querySelector('button.primary-button');
    retry?.dispatchEvent(new Event('click'));
    expect(store.refresh).toHaveBeenCalledWith(false);
  });

  it('shows the recoverable UI error screen from UiErrorService', async () => {
    const fixture = await create(fakeStore(null));
    await fixture.whenStable();
    fixture.detectChanges();
    TestBed.inject(UiErrorService).report(new Error('render failed'));
    fixture.detectChanges();

    const text = (fixture.nativeElement as HTMLElement).textContent ?? '';
    expect(text).toContain('StreamDeck hit a UI error');
    expect(text).toContain('render failed');
  });

  it('shows the starting state before the first snapshot', async () => {
    const fixture = await create(fakeStore(null));
    await fixture.whenStable();
    fixture.detectChanges();
    const text = (fixture.nativeElement as HTMLElement).textContent ?? '';
    expect(text).toContain('Starting StreamDeck');
  });
});
