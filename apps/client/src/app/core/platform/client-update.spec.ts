import { TestBed } from '@angular/core/testing';
import { describe, expect, it, vi } from 'vitest';
import { ClientApi } from '../api/client-api';
import { NativeBridge } from './native-bridge';
import {
  ClientUpdate,
  isNewerVersion,
  isUpdateActionable,
  isDesktopUpdatePlatform,
  parseClientUpdateStatus,
} from './client-update';

const base = {
  phase: 'available',
  currentVersion: '0.4.0',
  latestVersion: '0.4.1',
  releaseName: 'StreamDeck v0.4.1',
  releaseUrl: 'https://github.com/AnassAzeroual/StreamDeckv2/releases/tag/v0.4.1',
  assetName: 'streamDeckv2-android-0.4.1.apk',
  bytesDownloaded: 1024,
  totalBytes: 4096,
  error: null,
  message: null,
};

describe('client update status', () => {
  it('parses a native status snapshot', () => {
    const parsed = parseClientUpdateStatus(JSON.stringify(base));
    expect(parsed?.phase).toBe('available');
    expect(parsed?.latestVersion).toBe('0.4.1');
    expect(parsed?.bytesDownloaded).toBe(1024);
    expect(parsed?.totalBytes).toBe(4096);
    expect(parsed?.error).toBeNull();
  });

  it('rejects missing, malformed and unknown-phase snapshots', () => {
    expect(parseClientUpdateStatus(null)).toBeNull();
    expect(parseClientUpdateStatus('not json')).toBeNull();
    expect(parseClientUpdateStatus(JSON.stringify({ phase: 'weird' }))).toBeNull();
  });

  it('shows the download button only for actionable phases', () => {
    expect(isUpdateActionable(parseClientUpdateStatus(JSON.stringify(base)))).toBe(true);
    expect(
      isUpdateActionable(
        parseClientUpdateStatus(JSON.stringify({ ...base, phase: 'downloading' })),
      ),
    ).toBe(true);
    expect(
      isUpdateActionable(parseClientUpdateStatus(JSON.stringify({ ...base, phase: 'up_to_date' }))),
    ).toBe(false);
    expect(
      isUpdateActionable(parseClientUpdateStatus(JSON.stringify({ ...base, phase: 'error' }))),
    ).toBe(false);
    expect(isUpdateActionable(null)).toBe(false);
  });
});

describe('version comparison and server update hints', () => {
  it('enables desktop update checks for Windows and macOS', () => {
    expect(isDesktopUpdatePlatform('windows')).toBe(true);
    expect(isDesktopUpdatePlatform(' Windows ')).toBe(true);
    expect(isDesktopUpdatePlatform('macos')).toBe(true);
    expect(isDesktopUpdatePlatform('android')).toBe(false);
    expect(isDesktopUpdatePlatform(null)).toBe(false);
  });

  it('compares dotted versions numerically', () => {
    expect(isNewerVersion('0.4.14', '0.4.13')).toBe(true);
    expect(isNewerVersion('v0.5.0', '0.4.99')).toBe(true);
    expect(isNewerVersion('0.4.13', '0.4.13')).toBe(false);
    expect(isNewerVersion('0.4.9', '0.4.13')).toBe(false);
    expect(isNewerVersion('not-a-version', '0.4.13')).toBe(false);
  });

  it('offers a newer server-reported version when the local check gave no update', () => {
    TestBed.configureTestingModule({
      providers: [
        {
          provide: NativeBridge,
          useValue: { updateSupported: () => false },
        },
        { provide: ClientApi, useValue: {} },
      ],
    });
    const service = TestBed.inject(ClientUpdate);
    expect(service.status()).toBeNull();
    service.observeServerVersion('0.4.13', '0.4.13', 'windows');
    expect(service.status()).toBeNull();
    service.observeServerVersion('0.4.14', '0.4.13', 'windows');
    const status = service.status();
    expect(status?.phase).toBe('available');
    expect(status?.latestVersion).toBe('0.4.14');
    expect(status?.currentVersion).toBe('0.4.13');
    expect(isUpdateActionable(status)).toBe(true);
    TestBed.resetTestingModule();
    vi.restoreAllMocks();
  });

  it('surfaces server update hints for the macOS desktop client', () => {
    TestBed.configureTestingModule({
      providers: [
        {
          provide: NativeBridge,
          useValue: { updateSupported: () => false },
        },
        { provide: ClientApi, useValue: {} },
      ],
    });
    const service = TestBed.inject(ClientUpdate);
    service.observeServerVersion('0.4.99', '0.4.13', 'macos');
    const status = service.status();
    expect(status?.phase).toBe('available');
    expect(status?.latestVersion).toBe('0.4.99');
    TestBed.resetTestingModule();
  });

  it('can retry a failed native update check on demand', () => {
    const native = {
      updateSupported: () => true,
      checkForUpdate: vi.fn(() => true),
      updateStatusJson: () =>
        JSON.stringify({ phase: 'error', currentVersion: '0.4.31', error: 'offline' }),
      downloadAndInstallUpdate: vi.fn(),
    };
    TestBed.configureTestingModule({
      providers: [
        { provide: NativeBridge, useValue: native },
        { provide: ClientApi, useValue: {} },
      ],
    });
    const service = TestBed.inject(ClientUpdate);
    service.start('android');
    expect(service.status()?.phase).toBe('error');
    expect(native.checkForUpdate).toHaveBeenCalledTimes(1);
    service.retry('android');
    expect(service.status()?.phase).toBe('error');
    expect(native.checkForUpdate).toHaveBeenCalledTimes(2);
    TestBed.resetTestingModule();
  });
});
