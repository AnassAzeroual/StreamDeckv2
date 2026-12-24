import { describe, expect, it } from 'vitest';
import {
  chordFromEvent,
  heldLabel,
  isModifierEvent,
  keyLabel,
  modifiersFor,
  prettyChord,
} from './hotkey-capture';

function keyEvent(init: KeyboardEventInit): KeyboardEvent {
  return new KeyboardEvent('keydown', init);
}

describe('hotkey capture helpers', () => {
  it('formats stored chords for display', () => {
    expect(prettyChord('ctrl+shift+s')).toBe('Ctrl + Shift + S');
    expect(prettyChord('f5')).toBe('F5');
    expect(prettyChord('numpad7')).toBe('Num 7');
    expect(prettyChord('')).toBe('');
    expect(keyLabel('volumeup')).toBe('Volume Up');
    expect(prettyChord('meta+w', 'macos')).toBe('Cmd + W');
    expect(prettyChord('meta+w', 'windows')).toBe('Win + W');
  });

  it('maps letters, digits, function keys and arrows with modifiers', () => {
    expect(chordFromEvent(keyEvent({ code: 'KeyS', key: 's', ctrlKey: true, shiftKey: true }))).toEqual({
      chord: 'ctrl+shift+s',
      label: 'Ctrl + Shift + S',
    });
    expect(chordFromEvent(keyEvent({ code: 'Digit3', key: '3', altKey: true }))).toEqual({
      chord: 'alt+3',
      label: 'Alt + 3',
    });
    expect(chordFromEvent(keyEvent({ code: 'F5', key: 'F5' }))).toEqual({
      chord: 'f5',
      label: 'F5',
    });
    expect(chordFromEvent(keyEvent({ code: 'ArrowUp', key: 'ArrowUp', metaKey: true }))).toEqual({
      chord: 'meta+up',
      label: 'Win + Up',
    });
    expect(
      chordFromEvent(keyEvent({ code: 'KeyW', key: 'w', metaKey: true }), 'macos'),
    ).toEqual({
      chord: 'meta+w',
      label: 'Cmd + W',
    });
    expect(chordFromEvent(keyEvent({ code: 'NumpadAdd', key: '+' }))).toEqual({
      chord: 'numpadadd',
      label: 'Num +',
    });
  });

  it('reports unsupported keys with guidance', () => {
    const result = chordFromEvent(keyEvent({ code: 'IntlBackslash', key: 'IntlBackslash' }));
    expect('error' in result && result.error).toContain('not supported in key chords');
  });

  it('tracks modifier state and held previews', () => {
    expect(modifiersFor(keyEvent({ ctrlKey: true, altKey: true }))).toEqual(['ctrl', 'alt']);
    expect(isModifierEvent(keyEvent({ key: 'Control', code: 'ControlLeft' }))).toBe(true);
    expect(isModifierEvent(keyEvent({ key: 'a', code: 'KeyA' }))).toBe(false);
    expect(heldLabel(['ctrl', 'shift'], false)).toBe('Ctrl + Shift + …');
    expect(heldLabel(['ctrl'], true)).toBe('Ctrl');
    expect(heldLabel(['meta'], false, 'macos')).toBe('Cmd + …');
  });
});
