// Action-step and create-template model shared by the Profile Editor, the
// Action Builder and the key chooser. Kept pure so templates/defaults are unit
// testable and new action kinds can be added in one place.

import type {
  ApplicationDto,
  ConcurrencyDto,
  CustomActionDto_Serialize as CustomAction,
  CustomActionStepDto_Serialize as CustomActionStep,
  FeedbackModeDto,
  KeyAnimationDto,
  ProfileKeyDto_Serialize as ProfileKey,
  ProfileSummaryDto,
  ScriptLanguageDto,
  ServerPlatformDto,
  SystemActionDto,
  UserAccountDto,
} from '../../core/api/bindings';

/** Default interval for a newly enabled repeating action (60 seconds). */
export const DEFAULT_REPEAT_AFTER_MS = 60_000;
/** Server-side minimum repeat interval. */
export const MIN_REPEAT_AFTER_MS = 100;

/** Default key animation when an action has no explicit preset. */
export const DEFAULT_KEY_ANIMATION: KeyAnimationDto = 'classic';

/** Key animation presets offered next to Feedback in the Action Builder. */
export const KEY_ANIMATIONS: readonly {
  value: KeyAnimationDto;
  label: string;
  description: string;
  icon: string;
}[] = [
  {
    value: 'none',
    label: 'None',
    description: 'No press or completion animation.',
    icon: 'circle',
  },
  {
    value: 'classic',
    label: '3D Classic',
    description: 'Signature tilt with an accent flash.',
    icon: 'zap',
  },
  {
    value: 'bounce',
    label: 'Bounce',
    description: 'A springy 3D hop with a soft landing.',
    icon: 'play',
  },
  {
    value: 'flip',
    label: 'Flip',
    description: 'A full 3D card flip on every press.',
    icon: 'refresh-cw',
  },
  {
    value: 'pulse',
    label: 'Pulse',
    description: 'A neon heartbeat that swells and glows.',
    icon: 'radio',
  },
  {
    value: 'shine',
    label: 'Shine',
    description: 'A glossy sweep of light across the key.',
    icon: 'star',
  },
  {
    value: 'ripple',
    label: 'Ripple',
    description: 'Expanding rings ripple out from the key.',
    icon: 'signal',
  },
];

/** Metadata for one animation value, defaulting to Classic. */
export function keyAnimationMeta(value: KeyAnimationDto | null | undefined) {
  return KEY_ANIMATIONS.find((option) => option.value === (value ?? DEFAULT_KEY_ANIMATION))!;
}

export const COLOR_OPTIONS = [
  { value: '#38bdf8', label: 'Sky' },
  { value: '#22d3ee', label: 'Cyan' },
  { value: '#2dd4bf', label: 'Teal' },
  { value: '#22c55e', label: 'Green' },
  { value: '#84cc16', label: 'Lime' },
  { value: '#facc15', label: 'Yellow' },
  { value: '#f59e0b', label: 'Amber' },
  { value: '#f97316', label: 'Orange' },
  { value: '#ef4444', label: 'Red' },
  { value: '#f43f5e', label: 'Rose' },
  { value: '#ec4899', label: 'Pink' },
  { value: '#d946ef', label: 'Fuchsia' },
  { value: '#a855f7', label: 'Purple' },
  { value: '#6366f1', label: 'Indigo' },
  { value: '#64748b', label: 'Slate' },
  { value: '#94a3b8', label: 'Steel' },
] as const;

export const COLOR_SWATCHES = COLOR_OPTIONS.map((option) => option.value);

export function emptyKey(slot: number): ProfileKey {
  return { slot, actionId: null, label: null, icon: null, color: null };
}

/** Auto-generated duration suffix at the end of an action name. */
const DELAY_NAME_SUFFIX = /\s+\d+\s*(?:s|sec|secs|min|mins)(?:\s+\d+\s*s)?$/i;

/** Sum every delay in an action: Wait-before on any step plus Wait steps. */
export function totalDelayMs(steps: readonly CustomActionStep[]): number {
  let total = 0;
  for (const step of steps) {
    if (step.type === 'wait') total += Math.max(0, step.ms);
    else if ('delayMs' in step) total += Math.max(0, step.delayMs);
  }
  return total;
}

/** Human-readable duration: "30 s", "20 min", "1 min 30 s" (seconds rounded up). */
export function formatDelayDuration(ms: number): string {
  const seconds = Math.ceil(Math.max(0, ms) / 1000);
  if (seconds <= 0) return '';
  if (seconds < 60) return `${seconds} s`;
  const minutes = Math.floor(seconds / 60);
  const rest = seconds % 60;
  return rest === 0 ? `${minutes} min` : `${minutes} min ${rest} s`;
}

/**
 * Keep the action name (and therefore the key label) in sync with its waits:
 * "Shutdown" + 1,200,000 ms → "Shutdown 20 min". An existing duration suffix is
 * replaced, so repeated edits do not stack "20 min 20 min".
 */
export function withAutoDelayName(action: CustomAction): CustomAction {
  const suffix = formatDelayDuration(totalDelayMs(action.steps));
  const stripped = action.name.replace(DELAY_NAME_SUFFIX, '').trimEnd();
  const base = stripped.length > 0 ? stripped : action.name.trimEnd();
  const maxBase = suffix.length > 0 ? Math.max(0, 48 - suffix.length - 1) : 48;
  const trimmed = base.slice(0, maxBase).trimEnd();
  const name = (suffix.length > 0 ? `${trimmed} ${suffix}` : trimmed).slice(0, 48);
  return name === action.name ? action : { ...action, name };
}

export const DELAY_NAME_FORMAT = {
  suffix: DELAY_NAME_SUFFIX,
};

export const STEP_TYPES = [
  { value: 'script', label: 'Script (inline code)' },
  { value: 'hotkey', label: 'Hotkey' },
  { value: 'text', label: 'Text' },
  { value: 'open_url', label: 'Open website' },
  { value: 'launch', label: 'Open application' },
  { value: 'wait', label: 'Wait' },
  { value: 'switch_profile', label: 'Switch profile' },
] as const;

export type StepType = (typeof STEP_TYPES)[number]['value'] | 'folder';

export const LANGUAGES: readonly { value: ScriptLanguageDto; label: string }[] = [
  { value: 'python', label: 'Python' },
  { value: 'powershell', label: 'PowerShell' },
  { value: 'sh', label: 'sh' },
  { value: 'bash', label: 'bash' },
  { value: 'pwsh', label: 'PowerShell 7 (pwsh)' },
];

export const MEDIA_KEYS = [
  { value: 'mediaplaypause', label: 'Play / pause' },
  { value: 'medianext', label: 'Next track' },
  { value: 'mediaprev', label: 'Previous track' },
  { value: 'mediastop', label: 'Stop' },
  { value: 'volumeup', label: 'Volume up' },
  { value: 'volumedown', label: 'Volume down' },
  { value: 'mute', label: 'Mute' },
] as const;

export type CreateKind =
  | 'script'
  | 'multi'
  | 'hotkey'
  | 'text'
  | 'open_url'
  | 'launch'
  | 'wait'
  | 'close'
  | 'switch_profile'
  | 'media_playpause'
  | 'media_next'
  | 'media_prev'
  | 'volume_up'
  | 'volume_down'
  | 'mute'
  | 'folder';

export const CREATE_GROUPS: readonly {
  label: string;
  options: readonly { kind: CreateKind; label: string; icon: string }[];
}[] = [
  {
    label: 'Automation',
    options: [
      { kind: 'script', label: 'Script', icon: 'terminal' },
      { kind: 'multi', label: 'Multi-action', icon: 'zap' },
      { kind: 'wait', label: 'Wait', icon: 'refresh' },
    ],
  },
  {
    label: 'Input',
    options: [
      { kind: 'hotkey', label: 'Hotkey', icon: 'keyboard' },
      { kind: 'text', label: 'Text', icon: 'file-text' },
      { kind: 'close', label: 'Close window', icon: 'power' },
    ],
  },
  {
    label: 'Web & apps',
    options: [
      { kind: 'open_url', label: 'Open website', icon: 'globe' },
      { kind: 'launch', label: 'Open application', icon: 'monitor' },
    ],
  },
  {
    label: 'Media',
    options: [
      { kind: 'media_playpause', label: 'Play / Pause', icon: 'play' },
      { kind: 'media_next', label: 'Next track', icon: 'skip-forward' },
      { kind: 'media_prev', label: 'Previous track', icon: 'skip-back' },
      { kind: 'volume_up', label: 'Volume up', icon: 'volume-up' },
      { kind: 'volume_down', label: 'Volume down', icon: 'volume-down' },
      { kind: 'mute', label: 'Mute', icon: 'volume-mute' },
    ],
  },
  {
    label: 'Deck',
    options: [
      { kind: 'folder', label: 'Folder', icon: 'folder' },
      { kind: 'switch_profile', label: 'Switch profile', icon: 'layout-grid' },
    ],
  },
];

export function newCustomActionId(): string {
  const random =
    typeof crypto !== 'undefined' && 'randomUUID' in crypto
      ? crypto.randomUUID().replace(/-/g, '')
      : Math.random().toString(16).slice(2) + Date.now().toString(16);
  return `custom.${random.slice(0, 16)}`;
}

export function newProfileId(): string {
  if (typeof crypto !== 'undefined' && 'randomUUID' in crypto) {
    return crypto.randomUUID();
  }
  const hex = () =>
    Math.floor(Math.random() * 0x10000)
      .toString(16)
      .padStart(4, '0');
  return `${hex()}${hex()}-${hex()}-4${hex().slice(1)}-a${hex().slice(1)}-${hex()}${hex()}${hex()}`;
}

export function parseNumber(value: string): number {
  const parsed = Number(value);
  return Number.isFinite(parsed) ? Math.max(0, Math.round(parsed)) : 0;
}

const SCRIPT_LANGUAGE_ORDER: readonly ScriptLanguageDto[] = [
  'python',
  'powershell',
  'pwsh',
  'sh',
  'bash',
];

const MACOS_SCRIPT_LANGUAGE_ORDER: readonly ScriptLanguageDto[] = [
  'sh',
  'bash',
  'python',
  'pwsh',
  'powershell',
];

/** Whether a script language can be used on the connected server. */
export function scriptLanguageAvailable(
  language: ScriptLanguageDto,
  available: readonly ScriptLanguageDto[] | null,
): boolean {
  return available === null || available.includes(language);
}

/**
 * Pick the default language for a new script step.
 *
 * An older server omits availability: keep the legacy platform default.
 * A current server sends the interpreter list, so choose from that list only.
 */
export function defaultScriptLanguage(
  platform: ServerPlatformDto | null,
  available: readonly ScriptLanguageDto[] | null = null,
): ScriptLanguageDto {
  const preferred = platform === 'macos' ? MACOS_SCRIPT_LANGUAGE_ORDER : SCRIPT_LANGUAGE_ORDER;
  if (available === null) return preferred[0] ?? 'python';
  return (
    preferred.find((language) => available.includes(language)) ??
    available[0] ??
    preferred[0] ??
    'python'
  );
}

function defaultScriptCode(language: ScriptLanguageDto): string {
  switch (language) {
    case 'python':
      return 'print("Hello from StreamDeck")';
    case 'powershell':
    case 'pwsh':
      return 'Write-Output "Hello from StreamDeck"';
    case 'sh':
    case 'bash':
      return 'echo "Hello from StreamDeck"';
  }
}

/** Build a sensible starting step for a type (also used by templates). */
export function defaultStep(
  type: StepType,
  profiles: readonly ProfileSummaryDto[],
  platform: ServerPlatformDto | null = null,
  availableScriptLanguages: readonly ScriptLanguageDto[] | null = null,
): CustomActionStep {
  const macos = platform === 'macos';
  switch (type) {
    case 'script': {
      const language = defaultScriptLanguage(platform, availableScriptLanguages);
      return {
        type: 'script',
        language,
        code: defaultScriptCode(language),
        timeoutMs: 15000,
        delayMs: 0,
      };
    }
    case 'hotkey':
      return { type: 'hotkey', key: macos ? 'meta+shift+s' : 'ctrl+shift+s', delayMs: 0 };
    case 'text':
      return { type: 'text', text: 'Hello from StreamDeck', delayMs: 0 };
    case 'open_url':
      return { type: 'open_url', url: 'https://example.com', delayMs: 0 };
    case 'launch':
      return {
        type: 'launch',
        target: macos ? '/System/Applications/Calculator.app' : 'notepad.exe',
        args: [],
        delayMs: 0,
      };
    case 'wait':
      return { type: 'wait', ms: 500 };
    case 'switch_profile':
      return {
        type: 'switch_profile',
        profileId: profiles[0]?.id ?? '00000000-0000-0000-0000-000000000000',
        delayMs: 0,
      };
    case 'folder':
      // Folder steps are created by the Folder template (which allocates a new
      // folder profile ID); this fallback is not offered in the step-type list.
      return { type: 'folder', profileId: '00000000-0000-0000-0000-000000000000' };
  }
}

/**
 * Build a ready-to-save Launch action for an application reported by the PC.
 * Used by the key chooser's "Installed apps" category: the OS-specific app scan
 * (Windows Start Menu/UWP, macOS /Applications + /System/Applications, Linux
 * .desktop entries) runs on the server, so the client receives one normalized
 * list regardless of the server OS.
 */
export function createApplicationTemplate(application: ApplicationDto): CustomAction {
  return {
    id: newCustomActionId(),
    name: (application.name.trim() || 'Application').slice(0, 48),
    description: null,
    icon: 'monitor',
    color: null,
    feedback: 'momentary',
    initialActive: false,
    concurrency: 'drop',
    steps: [
      {
        type: 'launch',
        target: application.path,
        args: [...application.args],
        delayMs: 0,
      },
    ],
  };
}

/**
 * Build a Launch action for an OS-level action advertised by the server
 * (shutdown, sleep, lock, ...). The server owns the OS-specific list and
 * target/args; the client only turns the chosen descriptor into an editable
 * custom action. Nothing executes until the bound key is pressed.
 */
export function createSystemActionTemplate(action: SystemActionDto): CustomAction {
  return {
    id: newCustomActionId(),
    name: action.name.trim().slice(0, 48) || 'System action',
    description: action.description?.trim() || null,
    icon: action.icon,
    color: null,
    feedback: 'momentary',
    initialActive: false,
    concurrency: 'drop',
    steps: [
      {
        type: 'launch',
        target: action.target,
        args: [...action.args],
        delayMs: 0,
      },
    ],
  };
}

/** PowerShell helper request script installed on the Windows server. */
export const USER_SWITCH_HELPER = 'C:\\ProgramData\\StreamDeckSwitch\\request.ps1';

/** Shared PowerShell launch arguments for the switch helper. */
function userSwitchArgs(action: string, user?: string): string[] {
  const args = [
    '-NoProfile',
    '-NonInteractive',
    '-WindowStyle',
    'Hidden',
    '-ExecutionPolicy',
    'Bypass',
    '-File',
    USER_SWITCH_HELPER,
    '-Action',
    action,
  ];
  if (user) args.push('-User', user);
  return args;
}

/**
 * Build a switch key for an account that is already signed in to Windows.
 * Switching uses `tscon` between signed-in sessions; no password is involved.
 */
export function createUserActionTemplate(account: UserAccountDto): CustomAction {
  const name = account.name.trim().slice(0, 48) || 'User';
  return {
    id: newCustomActionId(),
    name: `Switch to ${name}`.slice(0, 48),
    description: `Switch to ${name}'s signed-in session without signing out`,
    icon: 'unlock',
    color: null,
    feedback: 'momentary',
    initialActive: false,
    concurrency: 'drop',
    steps: [
      {
        type: 'launch',
        target: 'powershell.exe',
        args: userSwitchArgs('switch_session', name),
        delayMs: 0,
      },
    ],
  };
}

/**
 * Build the one-key toggle: switches to the other signed-in Windows account,
 * whichever account is currently on the console, and back on the next press.
 */
export function createUserToggleTemplate(): CustomAction {
  return {
    id: newCustomActionId(),
    name: 'Switch user',
    description: 'Switch to the other signed-in account while both are signed in',
    icon: 'unlock',
    color: null,
    feedback: 'momentary',
    initialActive: false,
    concurrency: 'drop',
    steps: [
      {
        type: 'launch',
        target: 'powershell.exe',
        args: userSwitchArgs('toggle_session'),
        delayMs: 0,
      },
    ],
  };
}

export function createTemplate(
  kind: CreateKind,
  profiles: readonly ProfileSummaryDto[],
  platform: ServerPlatformDto | null = null,
  availableScriptLanguages: readonly ScriptLanguageDto[] | null = null,
): CustomAction | null {
  const base = {
    id: newCustomActionId(),
    description: null,
    color: null,
    feedback: 'momentary' as FeedbackModeDto,
    initialActive: false,
    concurrency: 'drop' as ConcurrencyDto,
  };
  const hotkey = (key: string): CustomActionStep => ({ type: 'hotkey', key, delayMs: 0 });
  switch (kind) {
    case 'script':
      return {
        ...base,
        name: 'My Script',
        icon: 'terminal',
        steps: [defaultStep('script', profiles, platform, availableScriptLanguages)],
      };
    case 'multi':
      return {
        ...base,
        name: 'Multi-action',
        icon: 'zap',
        steps: [defaultStep('hotkey', profiles, platform), { type: 'wait', ms: 200 }],
      };
    case 'hotkey':
      return {
        ...base,
        name: 'Hotkey',
        icon: 'keyboard',
        steps: [defaultStep('hotkey', profiles, platform)],
      };
    case 'text':
      return {
        ...base,
        name: 'Text',
        icon: 'file-text',
        steps: [defaultStep('text', profiles, platform)],
      };
    case 'open_url':
      return {
        ...base,
        name: 'Open website',
        icon: 'globe',
        steps: [defaultStep('open_url', profiles, platform)],
      };
    case 'launch':
      return {
        ...base,
        name: 'Open application',
        icon: 'monitor',
        steps: [defaultStep('launch', profiles, platform)],
      };
    case 'wait':
      return { ...base, name: 'Wait', icon: 'refresh', steps: [defaultStep('wait', profiles)] };
    case 'close':
      return {
        ...base,
        name: 'Close window',
        icon: 'power',
        steps: [hotkey(platform === 'macos' ? 'meta+w' : 'alt+f4')],
      };
    case 'folder':
      return {
        ...base,
        name: 'Folder',
        icon: 'folder',
        steps: [{ type: 'folder', profileId: newProfileId() }],
      };
    case 'switch_profile': {
      if (profiles.length === 0) return null;
      return {
        ...base,
        name: 'Switch profile',
        icon: 'layout-grid',
        steps: [defaultStep('switch_profile', profiles, platform)],
      };
    }
    case 'media_playpause':
      return { ...base, name: 'Play / Pause', icon: 'play', steps: [hotkey('mediaplaypause')] };
    case 'media_next':
      return { ...base, name: 'Next track', icon: 'skip-forward', steps: [hotkey('medianext')] };
    case 'media_prev':
      return {
        ...base,
        name: 'Previous track',
        icon: 'skip-back',
        steps: [hotkey('mediaprev')],
      };
    case 'volume_up':
      return { ...base, name: 'Volume up', icon: 'volume-up', steps: [hotkey('volumeup')] };
    case 'volume_down':
      return { ...base, name: 'Volume down', icon: 'volume-down', steps: [hotkey('volumedown')] };
    case 'mute':
      return { ...base, name: 'Mute', icon: 'volume-mute', steps: [hotkey('mute')] };
  }
}

/** Default duration of the Stream Deck-style Timer action (editable Wait step). */
export const DEFAULT_TIMER_MS = 5 * 60 * 1000;

/** Built-in countdown timer: one edit-free Wait step; the key shows the countdown. */
export function createTimerTemplate(): CustomAction {
  return {
    id: newCustomActionId(),
    name: 'Timer',
    description: 'Countdown timer — press to start; edit the Wait step to change the duration.',
    icon: 'bell',
    color: null,
    feedback: 'momentary',
    initialActive: false,
    concurrency: 'drop',
    steps: [{ type: 'wait', ms: DEFAULT_TIMER_MS, style: 'ring' }],
  };
}
