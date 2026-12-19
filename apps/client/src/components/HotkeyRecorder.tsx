// Hotkey recorder modal: listens for a key combination instead of asking the
// user to type a chord string. Keys are captured from KeyboardEvent and mapped
// to the streamdeck-input key-chord vocabulary. Clicking Save is intentionally
// never part of the captured combination: mouse clicks produce no keydown and
// key events whose target is a dialog control are ignored.

import { useEffect, useRef, useState } from "react";
import { Keyboard, Radio, X } from "lucide-react";

const MODIFIER_LABELS: Record<string, string> = {
  ctrl: "Ctrl",
  shift: "Shift",
  alt: "Alt",
  meta: "Win",
};

const KEY_LABELS: Record<string, string> = {
  enter: "Enter",
  escape: "Esc",
  tab: "Tab",
  capslock: "Caps Lock",
  space: "Space",
  backspace: "Backspace",
  delete: "Delete",
  home: "Home",
  end: "End",
  pageup: "Page Up",
  pagedown: "Page Down",
  up: "Up",
  down: "Down",
  left: "Left",
  right: "Right",
  volumeup: "Volume Up",
  volumedown: "Volume Down",
  mute: "Mute",
  medianext: "Next Track",
  mediaprev: "Previous Track",
  mediaplaypause: "Play / Pause",
  mediastop: "Stop",
  plus: "+",
  minus: "-",
  equals: "=",
  comma: ",",
  period: ".",
  slash: "/",
  backslash: "\\",
  semicolon: ";",
  apostrophe: "'",
  backtick: "`",
  bracketleft: "[",
  bracketright: "]",
  numpadadd: "Num +",
  numpadsubtract: "Num -",
  numpadmultiply: "Num *",
  numpaddivide: "Num /",
  numpaddecimal: "Num .",
};

function keyLabel(token: string): string {
  if (KEY_LABELS[token]) return KEY_LABELS[token];
  if (/^f\d{1,2}$/.test(token)) return token.toUpperCase();
  if (/^numpad\d$/.test(token)) return `Num ${token.slice(-1)}`;
  if (token.length === 1) return token.toUpperCase();
  return token;
}

/** Human-readable rendering of a stored chord, e.g. `ctrl+shift+s` → `Ctrl + Shift + S`. */
export function prettyChord(chord: string): string {
  if (!chord.trim()) return "";
  return chord
    .split("+")
    .map((part) => MODIFIER_LABELS[part] ?? keyLabel(part))
    .join(" + ");
}

function modifiersFor(event: KeyboardEvent): string[] {
  const modifiers: string[] = [];
  if (event.ctrlKey) modifiers.push("ctrl");
  if (event.shiftKey) modifiers.push("shift");
  if (event.altKey) modifiers.push("alt");
  if (event.metaKey) modifiers.push("meta");
  return modifiers;
}

function isModifierEvent(event: KeyboardEvent): boolean {
  if (["Control", "Shift", "Alt", "Meta", "AltGraph", "OS"].includes(event.key)) {
    return true;
  }
  return /^(Control|Shift|Alt|Meta|OS)(Left|Right)$/.test(event.code ?? "");
}

type MainKey =
  | { ok: true; token: string; label: string }
  | { ok: false; label: string };

/** Map a browser KeyboardEvent to a streamdeck-input key token. */
function mapMainKey(event: KeyboardEvent): MainKey {
  const code = event.code ?? "";
  const key = event.key ?? "";

  const letter = /^Key([A-Z])$/.exec(code)?.[1];
  if (letter) return { ok: true, token: letter.toLowerCase(), label: letter };
  const digit = /^Digit([0-9])$/.exec(code)?.[1];
  if (digit) return { ok: true, token: digit, label: digit };
  const functionKey = /^F([1-9]|1[0-9]|20)$/.exec(code)?.[1];
  if (functionKey) return { ok: true, token: `f${functionKey}`, label: `F${functionKey}` };
  const numpad = /^Numpad([0-9])$/.exec(code)?.[1];
  if (numpad) return { ok: true, token: `numpad${numpad}`, label: `Num ${numpad}` };

  const byCode: Record<string, [string, string]> = {
    Space: ["space", "Space"],
    Enter: ["enter", "Enter"],
    NumpadEnter: ["enter", "Enter"],
    Escape: ["escape", "Esc"],
    Tab: ["tab", "Tab"],
    CapsLock: ["capslock", "Caps Lock"],
    Backspace: ["backspace", "Backspace"],
    Delete: ["delete", "Delete"],
    Home: ["home", "Home"],
    End: ["end", "End"],
    PageUp: ["pageup", "Page Up"],
    PageDown: ["pagedown", "Page Down"],
    ArrowUp: ["up", "Up"],
    ArrowDown: ["down", "Down"],
    ArrowLeft: ["left", "Left"],
    ArrowRight: ["right", "Right"],
    Equal: ["equals", "="],
    Minus: ["minus", "-"],
    Comma: ["comma", ","],
    Period: ["period", "."],
    Slash: ["slash", "/"],
    Backslash: ["backslash", "\\"],
    Semicolon: ["semicolon", ";"],
    Quote: ["apostrophe", "'"],
    Backquote: ["backtick", "`"],
    BracketLeft: ["bracketleft", "["],
    BracketRight: ["bracketright", "]"],
    NumpadAdd: ["numpadadd", "Num +"],
    NumpadSubtract: ["numpadsubtract", "Num -"],
    NumpadMultiply: ["numpadmultiply", "Num *"],
    NumpadDivide: ["numpaddivide", "Num /"],
    NumpadDecimal: ["numpaddecimal", "Num ."],
    AudioVolumeUp: ["volumeup", "Volume Up"],
    VolumeUp: ["volumeup", "Volume Up"],
    AudioVolumeDown: ["volumedown", "Volume Down"],
    VolumeDown: ["volumedown", "Volume Down"],
    AudioVolumeMute: ["mute", "Mute"],
    VolumeMute: ["mute", "Mute"],
    MediaPlayPause: ["mediaplaypause", "Play / Pause"],
    MediaTrackNext: ["medianext", "Next Track"],
    MediaNextTrack: ["medianext", "Next Track"],
    MediaTrackPrevious: ["mediaprev", "Previous Track"],
    MediaPrevTrack: ["mediaprev", "Previous Track"],
    MediaStop: ["mediastop", "Stop"],
  };
  if (byCode[code]) return { ok: true, token: byCode[code][0], label: byCode[code][1] };

  // Fallback for environments where `code` is absent/unknown: use `key`.
  if (key.length === 1 && /[a-zA-Z0-9]/.test(key)) {
    return { ok: true, token: key.toLowerCase(), label: key.toUpperCase() };
  }
  const byKey: Record<string, [string, string]> = {
    " ": ["space", "Space"],
    Enter: ["enter", "Enter"],
    Escape: ["escape", "Esc"],
    Tab: ["tab", "Tab"],
    CapsLock: ["capslock", "Caps Lock"],
    Backspace: ["backspace", "Backspace"],
    Delete: ["delete", "Delete"],
    Home: ["home", "Home"],
    End: ["end", "End"],
    PageUp: ["pageup", "Page Up"],
    PageDown: ["pagedown", "Page Down"],
    ArrowUp: ["up", "Up"],
    ArrowDown: ["down", "Down"],
    ArrowLeft: ["left", "Left"],
    ArrowRight: ["right", "Right"],
    "+": ["plus", "+"],
    "-": ["minus", "-"],
    "=": ["equals", "="],
    ",": ["comma", ","],
    ".": ["period", "."],
    "/": ["slash", "/"],
    "\\": ["backslash", "\\"],
    ";": ["semicolon", ";"],
    "'": ["apostrophe", "'"],
    "`": ["backtick", "`"],
    "[": ["bracketleft", "["],
    "]": ["bracketright", "]"],
    MediaPlayPause: ["mediaplaypause", "Play / Pause"],
    MediaTrackNext: ["medianext", "Next Track"],
    MediaTrackPrevious: ["mediaprev", "Previous Track"],
    MediaStop: ["mediastop", "Stop"],
    AudioVolumeUp: ["volumeup", "Volume Up"],
    AudioVolumeDown: ["volumedown", "Volume Down"],
    AudioVolumeMute: ["mute", "Mute"],
  };
  if (byKey[key]) return { ok: true, token: byKey[key][0], label: byKey[key][1] };

  return { ok: false, label: key || code || "unknown key" };
}

export function HotkeyRecorder({
  current,
  onCancel,
  onSave,
}: {
  current: string;
  onCancel: () => void;
  onSave: (chord: string) => void;
}) {
  const [captured, setCaptured] = useState<{ chord: string; label: string } | null>(null);
  const [held, setHeld] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const areaRef = useRef<HTMLDivElement>(null);
  const cancelRef = useRef(onCancel);
  cancelRef.current = onCancel;

  useEffect(() => {
    areaRef.current?.focus();
  }, []);

  useEffect(() => {
    const isControlTarget = (target: EventTarget | null) =>
      target instanceof HTMLElement && Boolean(target.closest("[data-recorder-control]"));

    const onKeyDown = (event: KeyboardEvent) => {
      // Escape (without modifiers) cancels the recorder and must not leak to the
      // parent editor modal.
      if (
        event.key === "Escape" &&
        !event.ctrlKey &&
        !event.altKey &&
        !event.metaKey &&
        !event.shiftKey
      ) {
        event.preventDefault();
        event.stopImmediatePropagation();
        cancelRef.current();
        return;
      }

      // Let dialog controls (Save / Cancel / Close) receive their own keyboard
      // activation — a Save click/Enter/Space is never folded into the chord.
      if (isControlTarget(event.target)) return;

      // Plain Tab moves focus to the dialog controls for keyboard users.
      if (
        event.code === "Tab" &&
        !event.ctrlKey &&
        !event.altKey &&
        !event.metaKey &&
        !event.shiftKey
      ) {
        setHeld([]);
        return;
      }

      // Capture everything else while listening so browser/OS shortcuts inside
      // the WebView (Ctrl+S, Ctrl+P, ...) do not fire.
      event.preventDefault();
      event.stopImmediatePropagation();

      if (isModifierEvent(event)) {
        setHeld(modifiersFor(event));
        return;
      }
      if (event.repeat) return;

      const main = mapMainKey(event);
      if (!main.ok) {
        setError(
          `The key “${main.label}” is not supported in key chords yet. Try letters, digits, F1–F12, arrows, Space, Tab, Enter, Home/End/Page keys, punctuation, or media/volume keys.`,
        );
        return;
      }
      const modifiers = modifiersFor(event);
      const chord = [...modifiers, main.token].join("+");
      const label = [...modifiers.map((part) => MODIFIER_LABELS[part] ?? part), main.label].join(
        " + ",
      );
      setCaptured({ chord, label });
      setHeld(modifiers);
      setError(null);
    };

    const onKeyUp = (event: KeyboardEvent) => {
      if (isControlTarget(event.target)) return;
      setHeld(modifiersFor(event));
    };

    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("keyup", onKeyUp, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("keyup", onKeyUp, true);
    };
  }, []);

  const pendingLabel = held
    .map((part) => MODIFIER_LABELS[part] ?? part)
    .concat(captured ? [] : ["…"])
    .join(" + ");
  const previewLabel = captured?.label ?? (held.length > 0 ? pendingLabel : "");
  const save = () => {
    if (!captured) return;
    onSave(captured.chord);
  };

  return (
    <div
      className="modal-backdrop modal-backdrop-full hotkey-recorder-backdrop"
      role="presentation"
      data-testid="hotkey-recorder"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onCancel();
      }}
    >
      <div
        className="modal modal-md modal-full hotkey-recorder"
        role="dialog"
        aria-modal="true"
        aria-label="Record hotkey"
      >
        <header className="modal-header">
          <div>
            <h2>Record hotkey</h2>
            <p className="modal-subtitle">
              Press the key combination you want this step to send. The recorder is listening now.
            </p>
          </div>
          <button
            type="button"
            className="icon-button"
            onClick={onCancel}
            aria-label="Close recorder"
            data-recorder-control
          >
            <X size={20} />
          </button>
        </header>
        <div className="modal-body">
          <div
            ref={areaRef}
            tabIndex={-1}
            className={`hotkey-listening ${captured ? "captured" : "active"}`}
            data-testid="hotkey-listening"
            aria-live="polite"
            onMouseDown={() => areaRef.current?.focus()}
          >
            <div className="hotkey-listening-status">
              <span className={`listening-dot ${captured ? "done" : ""}`} aria-hidden="true" />
              <Radio size={16} />
              <span>{captured ? "Combination captured" : "Listening for keys…"}</span>
            </div>
            {previewLabel ? (
              <div className="hotkey-preview" data-testid="hotkey-preview">
                <Keyboard size={18} />
                <span>{previewLabel}</span>
              </div>
            ) : (
              <div className="hotkey-preview muted" data-testid="hotkey-preview">
                <Keyboard size={18} />
                <span>Hold modifiers and press a key…</span>
              </div>
            )}
            {captured ? (
              <code className="hotkey-chord-code" data-testid="hotkey-chord-code">
                {captured.chord}
              </code>
            ) : current ? (
              <div className="hotkey-current">
                Current: <code>{current}</code>
              </div>
            ) : null}
          </div>
          {error ? <p className="form-error">{error}</p> : null}
          <p className="hint">
            Click <strong>Save</strong> when done — the Save click is not recorded as part of the
            combination. Press <kbd>Esc</kbd> to cancel. Click the listening area then press again
            to replace the combination. Combinations reserved by the OS (for example Alt+Tab or
            Win+L) cannot be captured; use a hardware keyboard on Android.
          </p>
          <div className="dialog-actions right">
            <button
              type="button"
              className="ghost-button"
              onClick={onCancel}
              data-recorder-control
              data-testid="hotkey-cancel"
            >
              Cancel
            </button>
            <button
              type="button"
              className="primary-button"
              onClick={save}
              disabled={!captured}
              data-recorder-control
              data-testid="hotkey-save"
            >
              Save
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
