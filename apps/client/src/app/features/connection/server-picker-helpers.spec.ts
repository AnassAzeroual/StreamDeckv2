import { describe, expect, it } from 'vitest';
import type { ServerDto_Serialize as ServerDto } from '../../core/api/bindings';
import {
  canConnect,
  ctaText,
  pairingText,
  serverAddress,
  serverAriaLabel,
  sortServers,
  startupAutoConnectChoice,
  startupAutoConnectStep,
  trustWarning,
} from './server-picker-helpers';

function server(partial: Partial<ServerDto> & { id: string; name: string }): ServerDto {
  return {
    online: true,
    paired: false,
    pairing: 'pin',
    trust: 'unpaired',
    platform: 'windows',
    addresses: ['192.168.1.10'],
    port: 35465,
    protocolVersion: 6,
    fingerprintShort: 'aa:bb',
    ...partial,
  } as ServerDto;
}

describe('server picker helpers', () => {
  it('auto-enters only for exactly one connectable PC', () => {
    expect(startupAutoConnectChoice([])).toBe('wait');
    expect(startupAutoConnectChoice([{ connectable: true }])).toBe('auto');
    expect(startupAutoConnectChoice([{ connectable: true }, { connectable: true }])).toBe('none');
    expect(startupAutoConnectChoice([{ connectable: false }])).toBe('none');
    expect(startupAutoConnectChoice([{ connectable: true }, { connectable: false }])).toBe('none');
    expect(startupAutoConnectChoice([{ connectable: true }], 1)).toBe('none');
    expect(startupAutoConnectChoice([], 1)).toBe('none');
  });

  it('derives reactive auto-connect steps from picker state', () => {
    const base = {
      pending: true,
      connected: false,
      phase: 'disconnected',
      rows: [{ connectable: true }],
      incompatibleCount: 0,
    };
    expect(startupAutoConnectStep(base)).toBe('schedule');
    expect(startupAutoConnectStep({ ...base, pending: false })).toBe('off');
    expect(startupAutoConnectStep({ ...base, connected: true })).toBe('suppress');
    expect(startupAutoConnectStep({ ...base, phase: 'connecting' })).toBe('suppress');
    expect(startupAutoConnectStep({ ...base, phase: 'reconnecting' })).toBe('suppress');
    expect(startupAutoConnectStep({ ...base, rows: [] })).toBe('wait');
    expect(
      startupAutoConnectStep({
        ...base,
        rows: [{ connectable: true }, { connectable: true }],
      }),
    ).toBe('suppress');
    expect(startupAutoConnectStep({ ...base, rows: [{ connectable: false }] })).toBe('suppress');
    expect(startupAutoConnectStep({ ...base, incompatibleCount: 1 })).toBe('suppress');
  });

  it('sorts online PCs first, then by name', () => {
    const sorted = sortServers([
      server({ id: '3', name: 'Zeta', online: false }),
      server({ id: '2', name: 'beta' }),
      server({ id: '1', name: 'Alpha' }),
    ]);
    expect(sorted.map((entry) => entry.id)).toEqual(['1', '2', '3']);
  });

  it('blocks connect for fingerprint changes and conflicts with a warning', () => {
    const changed = server({ id: '1', name: 'PC', trust: 'fingerprint_changed' });
    expect(canConnect(changed)).toBe(false);
    expect(trustWarning(changed)).toContain('fingerprint changed');

    const conflict = server({ id: '2', name: 'PC', trust: 'conflict' });
    expect(canConnect(conflict)).toBe(false);
    expect(trustWarning(conflict)).toContain('Two devices');

    expect(canConnect(server({ id: '3', name: 'PC', trust: 'paired', paired: true }))).toBe(true);
    expect(trustWarning(server({ id: '3', name: 'PC' }))).toBeNull();
  });

  it('labels pairing state, address and CTA', () => {
    const paired = server({ id: '1', name: 'PC', paired: true, trust: 'paired' });
    expect(pairingText(paired)).toBe('Paired');
    expect(serverAddress(paired)).toBe('192.168.1.10:35465');
    expect(ctaText(paired)).toBe('Connect');
    expect(serverAriaLabel(paired)).toBe('Connect to PC, paired');

    const pin = server({ id: '2', name: 'PC' });
    expect(pairingText(pin)).toBe('Not paired');
    expect(ctaText(pin)).toBe('Pair');
    expect(serverAriaLabel(pin)).toContain('not paired');

    const disabled = server({ id: '3', name: 'PC', pairing: 'disabled' });
    expect(pairingText(disabled)).toBe('No PIN required');
    expect(ctaText(disabled)).toBe('Connect');

    const offline = server({ id: '4', name: 'PC', online: false, addresses: [] });
    expect(ctaText(offline)).toBeNull();
    expect(serverAddress(offline)).toBe('unknown address');
    expect(serverAriaLabel(offline)).toContain('Offline:');
  });
});
