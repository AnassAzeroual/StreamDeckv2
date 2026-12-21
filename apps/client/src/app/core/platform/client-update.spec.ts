import { describe, expect, it } from 'vitest';
import {
  isUpdateActionable,
  parseClientUpdateStatus,
} from './client-update';

const base = {
  phase: 'available',
  currentVersion: '0.4.0',
  latestVersion: '0.4.1',
  releaseName: 'StreamDeck v0.4.1',
  releaseUrl: 'https://github.com/AnassAzeroual/StreamDeckv2/releases/tag/v0.4.1',
  assetName: 'StreamDeck-0.4.1-android.apk',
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
    expect(isUpdateActionable(parseClientUpdateStatus(JSON.stringify(base)))).toBe(
      true,
    );
    expect(
      isUpdateActionable(
        parseClientUpdateStatus(JSON.stringify({ ...base, phase: 'downloading' })),
      ),
    ).toBe(true);
    expect(
      isUpdateActionable(
        parseClientUpdateStatus(JSON.stringify({ ...base, phase: 'up_to_date' })),
      ),
    ).toBe(false);
    expect(
      isUpdateActionable(
        parseClientUpdateStatus(JSON.stringify({ ...base, phase: 'error' })),
      ),
    ).toBe(false);
    expect(isUpdateActionable(null)).toBe(false);
  });
});
