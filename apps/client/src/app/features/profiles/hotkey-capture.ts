// Pure keyboard-event -> streamdeck-input key chord mapping, used by the
// hotkey recorder and covered by unit tests.

import type { ServerPlatformDto } from '../../core/api/bindings';

export const MODIFIER_LABELS: Readonly<Record<string, string>> = {
  ctrl: 'Ctrl',
  shift: 'Shift',
  alt: 'Alt',
  meta: 'Win',
};

const MACOS_MODIFIER_LABELS: Readonly<Record<string, string>> = {
  ...MODIFIER_LABELS,
  meta: 'Cmd',
};

/** Modifier display names for the target server OS (`meta` is Cmd on macOS). */
export function modifierLabels(
  platform: ServerPlatformDto | null = null,
): Readonly<Record<string, string>> {
  return platform === 'macos' ? MACOS_MODIFIER_LABELS : MODIFIER_LABELS;
}

export const KEY_LABELS: Readonly<Record<string, string>> = {
  enter: 'Enter',
  escape: 'Esc',
  tab: 'Tab',
  capslock: 'Caps Lock',
  space: 'Space',
  backspace: 'Backspace',
  delete: 'Delete',
  home: 'Home',
  end: 'End',
  pageup: 'Page Up',
  pagedown: 'Page Down',
  up: 'Up',
  down: 'Down',
  left: 'Left',
  right: 'Right',
  volumeup: 'Volume Up',
  volumedown: 'Volume Down',
  mute: 'Mute',
  medianext: 'Next Track',
  mediaprev: 'Previous Track',
  mediaplaypause: 'Play / Pause',
  mediastop: 'Stop',
  plus: '+',
  minus: '-',
  equals: '=',
  comma: ',',
  period: '.',
  slash: '/',
  backslash: '\\',
  semicolon: ';',
  apostrophe: "'",
  backtick: '`',
  bracketleft: '[',
  bracketright: ']',
  numpadadd: 'Num +',
  numpadsubtract: 'Num -',
  numpadmultiply: 'Num *',
  numpaddivide: 'Num /',
  numpaddecimal: 'Num .',
};

export function keyLabel(token: string): string {
  if (KEY_LABELS[token]) return KEY_LABELS[token];
  if (/^f\d{1,2}$/.test(token)) return token.toUpperCase();
  if (/^numpad\d$/.test(token)) return `Num ${token.slice(-1)}`;
  if (token.length === 1) return token.toUpperCase();
  return token;
}

/** Human-readable rendering of a stored chord, e.g. `ctrl+shift+s` → `Ctrl + Shift + S`. */
export function prettyChord(chord: string, platform: ServerPlatformDto | null = null): string {
  if (!chord.trim()) return '';
  const labels = modifierLabels(platform);
  return chord
    .split('+')
    .map((part) => labels[part] ?? keyLabel(part))
    .join(' + ');
}

export function modifiersFor(event: KeyboardEvent): string[] {
  const modifiers: string[] = [];
  if (event.ctrlKey) modifiers.push('ctrl');
  if (event.shiftKey) modifiers.push('shift');
  if (event.altKey) modifiers.push('alt');
  if (event.metaKey) modifiers.push('meta');
  return modifiers;
}

export function isModifierEvent(event: KeyboardEvent): boolean {
  if (['Control', 'Shift', 'Alt', 'Meta', 'AltGraph', 'OS'].includes(event.key)) {
    return true;
  }
  return /^(Control|Shift|Alt|Meta|OS)(Left|Right)$/.test(event.code ?? '');
}

export type MainKey =
  | { ok: true; token: string; label: string }
  | { ok: false; label: string };

const BY_CODE: Readonly<Record<string, readonly [string, string]>> = {
  Space: ['space', 'Space'],
  Enter: ['enter', 'Enter'],
  NumpadEnter: ['enter', 'Enter'],
  Escape: ['escape', 'Esc'],
  Tab: ['tab', 'Tab'],
  CapsLock: ['capslock', 'Caps Lock'],
  Backspace: ['backspace', 'Backspace'],
  Delete: ['delete', 'Delete'],
  Home: ['home', 'Home'],
  End: ['end', 'End'],
  PageUp: ['pageup', 'Page Up'],
  PageDown: ['pagedown', 'Page Down'],
  ArrowUp: ['up', 'Up'],
  ArrowDown: ['down', 'Down'],
  ArrowLeft: ['left', 'Left'],
  ArrowRight: ['right', 'Right'],
  Equal: ['equals', '='],
  Minus: ['minus', '-'],
  Comma: ['comma', ','],
  Period: ['period', '.'],
  Slash: ['slash', '/'],
  Backslash: ['backslash', '\\'],
  Semicolon: ['semicolon', ';'],
  Quote: ['apostrophe', "'"],
  Backquote: ['backtick', '`'],
  BracketLeft: ['bracketleft', '['],
  BracketRight: ['bracketright', ']'],
  NumpadAdd: ['numpadadd', 'Num +'],
  NumpadSubtract: ['numpadsubtract', 'Num -'],
  NumpadMultiply: ['numpadmultiply', 'Num *'],
  NumpadDivide: ['numpaddivide', 'Num /'],
  NumpadDecimal: ['numpaddecimal', 'Num .'],
  AudioVolumeUp: ['volumeup', 'Volume Up'],
  VolumeUp: ['volumeup', 'Volume Up'],
  AudioVolumeDown: ['volumedown', 'Volume Down'],
  VolumeDown: ['volumedown', 'Volume Down'],
  AudioVolumeMute: ['mute', 'Mute'],
  VolumeMute: ['mute', 'Mute'],
  MediaPlayPause: ['mediaplaypause', 'Play / Pause'],
  MediaTrackNext: ['medianext', 'Next Track'],
  MediaNextTrack: ['medianext', 'Next Track'],
  MediaTrackPrevious: ['mediaprev', 'Previous Track'],
  MediaPrevTrack: ['mediaprev', 'Previous Track'],
  MediaStop: ['mediastop', 'Stop'],
};

const BY_KEY: Readonly<Record<string, readonly [string, string]>> = {
  ' ': ['space', 'Space'],
  Enter: ['enter', 'Enter'],
  Escape: ['escape', 'Esc'],
  Tab: ['tab', 'Tab'],
  CapsLock: ['capslock', 'Caps Lock'],
  Backspace: ['backspace', 'Backspace'],
  Delete: ['delete', 'Delete'],
  Home: ['home', 'Home'],
  End: ['end', 'End'],
  PageUp: ['pageup', 'Page Up'],
  PageDown: ['pagedown', 'Page Down'],
  ArrowUp: ['up', 'Up'],
  ArrowDown: ['down', 'Down'],
  ArrowLeft: ['left', 'Left'],
  ArrowRight: ['right', 'Right'],
  '+': ['plus', '+'],
  '-': ['minus', '-'],
  '=': ['equals', '='],
  ',': ['comma', ','],
  '.': ['period', '.'],
  '/': ['slash', '/'],
  '\\': ['backslash', '\\'],
  ';': ['semicolon', ';'],
  "'": ['apostrophe', "'"],
  '`': ['backtick', '`'],
  '[': ['bracketleft', '['],
  ']': ['bracketright', ']'],
  MediaPlayPause: ['mediaplaypause', 'Play / Pause'],
  MediaTrackNext: ['medianext', 'Next Track'],
  MediaTrackPrevious: ['mediaprev', 'Previous Track'],
  MediaStop: ['mediastop', 'Stop'],
  AudioVolumeUp: ['volumeup', 'Volume Up'],
  AudioVolumeDown: ['volumedown', 'Volume Down'],
  AudioVolumeMute: ['mute', 'Mute'],
};

/** Map a browser KeyboardEvent to a streamdeck-input key token. */
export function mapMainKey(event: KeyboardEvent): MainKey {
  const code = event.code ?? '';
  const key = event.key ?? '';

  const letter = /^Key([A-Z])$/.exec(code)?.[1];
  if (letter) return { ok: true, token: letter.toLowerCase(), label: letter };
  const digit = /^Digit([0-9])$/.exec(code)?.[1];
  if (digit) return { ok: true, token: digit, label: digit };
  const functionKey = /^F([1-9]|1[0-9]|20)$/.exec(code)?.[1];
  if (functionKey) return { ok: true, token: `f${functionKey}`, label: `F${functionKey}` };
  const numpad = /^Numpad([0-9])$/.exec(code)?.[1];
  if (numpad) return { ok: true, token: `numpad${numpad}`, label: `Num ${numpad}` };

  const byCode = BY_CODE[code];
  if (byCode) return { ok: true, token: byCode[0], label: byCode[1] };

  // Fallback for environments where `code` is absent/unknown: use `key`.
  if (key.length === 1 && /[a-zA-Z0-9]/.test(key)) {
    return { ok: true, token: key.toLowerCase(), label: key.toUpperCase() };
  }
  const byKey = BY_KEY[key];
  if (byKey) return { ok: true, token: byKey[0], label: byKey[1] };

  return { ok: false, label: key || code || 'unknown key' };
}

/** Build the stored chord + display label from a non-modifier keydown. */
export function chordFromEvent(
  event: KeyboardEvent,
  platform: ServerPlatformDto | null = null,
): { chord: string; label: string } | { error: string } {
  const main = mapMainKey(event);
  if (!main.ok) {
    return {
      error: `The key “${main.label}” is not supported in key chords yet. Try letters, digits, F1–F12, arrows, Space, Tab, Enter, Home/End/Page keys, punctuation, or media/volume keys.`,
    };
  }
  const modifiers = modifiersFor(event);
  const labels = modifierLabels(platform);
  return {
    chord: [...modifiers, main.token].join('+'),
    label: [
      ...modifiers.map((part) => labels[part] ?? part),
      main.label,
    ].join(' + '),
  };
}

/** Modifier-only preview label while keys are held. */
export function heldLabel(
  held: readonly string[],
  hasCaptured: boolean,
  platform: ServerPlatformDto | null = null,
): string {
  const labels = modifierLabels(platform);
  return held
    .map((part) => labels[part] ?? part)
    .concat(hasCaptured ? [] : ['…'])
    .join(' + ');
}
