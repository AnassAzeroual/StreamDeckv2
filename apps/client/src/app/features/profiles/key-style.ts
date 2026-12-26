// Per-key background and typography presets shared by the editor, preview, and
// live deck. Values are persisted on the profile key as KeyAppearanceDto.

import type {
  KeyAppearanceDto_Deserialize,
  KeyAppearanceDto_Serialize,
} from '../../core/api/bindings';

export type KeyBackgroundImage =
  'aurora' | 'nebula' | 'sunset' | 'ocean' | 'forest' | 'grid' | 'ember' | 'stars';

export type KeyBackgroundAnimation = 'drift' | 'breathe' | 'shimmer' | 'orbit';
export type KeyTextFont = 'system' | 'mono' | 'serif' | 'rounded' | 'display' | 'hand';
export type KeyTextSize = 'small' | 'medium' | 'large';
export type KeyTextAlign = 'left' | 'center' | 'right';
export type KeyTextVAlign = 'top' | 'middle' | 'bottom';

export interface KeyAppearance {
  backgroundColor: string | null;
  backgroundImage: KeyBackgroundImage | null;
  backgroundAnimation: KeyBackgroundAnimation | null;
  textColor: string | null;
  textFont: KeyTextFont | null;
  textSize: KeyTextSize | null;
  textAlign: KeyTextAlign | null;
  textValign: KeyTextVAlign | null;
}
export type KeyAppearanceInput =
  KeyAppearanceDto_Deserialize | KeyAppearanceDto_Serialize | null | undefined;

export interface KeyBackgroundImageOption {
  readonly value: KeyBackgroundImage;
  readonly label: string;
  readonly css: string;
  readonly size: string;
}

export const KEY_BACKGROUND_IMAGES: readonly KeyBackgroundImageOption[] = [
  {
    value: 'aurora',
    label: 'Aurora',
    css: 'radial-gradient(ellipse at 12% 15%, rgba(45, 212, 191, 0.86), transparent 55%), radial-gradient(ellipse at 88% 12%, rgba(129, 140, 248, 0.82), transparent 56%), linear-gradient(155deg, #071b24, #0b1025)',
    size: '170% 170%, 170% 170%, 100% 100%',
  },
  {
    value: 'nebula',
    label: 'Nebula',
    css: 'radial-gradient(ellipse at 22% 25%, rgba(192, 132, 252, 0.86), transparent 55%), radial-gradient(ellipse at 82% 70%, rgba(244, 114, 182, 0.72), transparent 52%), linear-gradient(155deg, #120b26, #07101f)',
    size: '170% 170%, 170% 170%, 100% 100%',
  },
  {
    value: 'sunset',
    label: 'Sunset',
    css: 'radial-gradient(ellipse at 80% 15%, rgba(251, 146, 60, 0.88), transparent 58%), radial-gradient(ellipse at 18% 80%, rgba(244, 63, 94, 0.72), transparent 58%), linear-gradient(155deg, #22101b, #1b1024)',
    size: '170% 170%, 170% 170%, 100% 100%',
  },
  {
    value: 'ocean',
    label: 'Ocean',
    css: 'radial-gradient(ellipse at 15% 15%, rgba(56, 189, 248, 0.86), transparent 58%), radial-gradient(ellipse at 85% 85%, rgba(34, 211, 238, 0.58), transparent 55%), linear-gradient(155deg, #061627, #06101e)',
    size: '170% 170%, 170% 170%, 100% 100%',
  },
  {
    value: 'forest',
    label: 'Forest',
    css: 'radial-gradient(ellipse at 20% 20%, rgba(52, 211, 153, 0.8), transparent 58%), radial-gradient(ellipse at 85% 80%, rgba(132, 204, 22, 0.54), transparent 55%), linear-gradient(155deg, #071b16, #07130f)',
    size: '170% 170%, 170% 170%, 100% 100%',
  },
  {
    value: 'grid',
    label: 'Grid',
    css: 'linear-gradient(rgba(56, 189, 248, 0.3) 1px, transparent 1px), linear-gradient(90deg, rgba(56, 189, 248, 0.3) 1px, transparent 1px), radial-gradient(circle at 50% 0%, rgba(56, 189, 248, 0.26), transparent 68%), linear-gradient(160deg, #06111d, #0a1a2c)',
    size: '18px 18px, 18px 18px, 100% 100%, 100% 100%',
  },
  {
    value: 'ember',
    label: 'Ember',
    css: 'radial-gradient(ellipse at 50% 100%, rgba(249, 115, 22, 0.9), transparent 62%), radial-gradient(ellipse at 20% 10%, rgba(239, 68, 68, 0.62), transparent 54%), linear-gradient(160deg, #210d12, #130b12)',
    size: '170% 170%, 170% 170%, 100% 100%',
  },
  {
    value: 'stars',
    label: 'Stars',
    css: 'radial-gradient(circle at 22% 26%, rgba(255, 255, 255, 0.94) 0 1.4px, transparent 2px), radial-gradient(circle at 68% 34%, rgba(191, 219, 254, 0.86) 0 1px, transparent 1.7px), radial-gradient(circle at 38% 72%, rgba(255, 255, 255, 0.76) 0 1.1px, transparent 1.8px), radial-gradient(circle at 84% 82%, rgba(224, 231, 255, 0.8) 0 0.9px, transparent 1.6px), radial-gradient(ellipse at 30% 0%, rgba(99, 102, 241, 0.42), transparent 62%), linear-gradient(160deg, #071021, #0c162c)',
    size: '46px 46px, 58px 58px, 72px 72px, 90px 90px, 170% 170%, 100% 100%',
  },
];

export const KEY_BACKGROUND_ANIMATIONS: readonly {
  value: KeyBackgroundAnimation | 'none';
  label: string;
  description: string;
  icon: string;
}[] = [
  { value: 'none', label: 'Still', description: 'No background motion.', icon: 'pause' },
  {
    value: 'drift',
    label: 'Drift',
    description: 'Slow, gentle pan across the artwork.',
    icon: 'play',
  },
  {
    value: 'breathe',
    label: 'Breathe',
    description: 'A soft glow that swells and settles.',
    icon: 'radio',
  },
  {
    value: 'shimmer',
    label: 'Shimmer',
    description: 'A moving band of light.',
    icon: 'star',
  },
  {
    value: 'orbit',
    label: 'Orbit',
    description: 'Sweeping color that circles the key.',
    icon: 'refresh-cw',
  },
];

export const KEY_TEXT_FONTS: readonly {
  value: KeyTextFont;
  label: string;
  description: string;
  icon: string;
}[] = [
  { value: 'system', label: 'System', description: 'Clean interface sans.', icon: 'monitor' },
  { value: 'mono', label: 'Mono', description: 'Terminal monospace.', icon: 'terminal' },
  { value: 'serif', label: 'Serif', description: 'Editorial serif.', icon: 'file-text' },
  { value: 'rounded', label: 'Rounded', description: 'Soft rounded sans.', icon: 'circle' },
  { value: 'display', label: 'Display', description: 'Bold condensed display.', icon: 'zap' },
  { value: 'hand', label: 'Hand', description: 'Casual handwritten.', icon: 'pencil' },
];

export const KEY_TEXT_SIZES: readonly { value: KeyTextSize; label: string }[] = [
  { value: 'small', label: 'Small' },
  { value: 'medium', label: 'Medium' },
  { value: 'large', label: 'Large' },
];

export const KEY_POSITIONS: readonly {
  readonly label: string;
  readonly align: KeyTextAlign;
  readonly valign: KeyTextVAlign;
  readonly glyph: string;
}[] = [
  { label: 'Top left', align: 'left', valign: 'top', glyph: '↖' },
  { label: 'Top center', align: 'center', valign: 'top', glyph: '↑' },
  { label: 'Top right', align: 'right', valign: 'top', glyph: '↗' },
  { label: 'Middle left', align: 'left', valign: 'middle', glyph: '←' },
  { label: 'Center', align: 'center', valign: 'middle', glyph: '•' },
  { label: 'Middle right', align: 'right', valign: 'middle', glyph: '→' },
  { label: 'Bottom left', align: 'left', valign: 'bottom', glyph: '↙' },
  { label: 'Bottom center', align: 'center', valign: 'bottom', glyph: '↓' },
  { label: 'Bottom right', align: 'right', valign: 'bottom', glyph: '↘' },
];

export const EMPTY_KEY_APPEARANCE: KeyAppearance = {
  backgroundColor: null,
  backgroundImage: null,
  backgroundAnimation: null,
  textColor: null,
  textFont: null,
  textSize: null,
  textAlign: null,
  textValign: null,
};

/** Normalize optional/partial key appearance into a full editable value. */
export function normalizeKeyAppearance(value: KeyAppearanceInput): KeyAppearance {
  return {
    backgroundColor: value?.backgroundColor ?? null,
    backgroundImage: (value?.backgroundImage as KeyBackgroundImage | null | undefined) ?? null,
    backgroundAnimation:
      (value?.backgroundAnimation as KeyBackgroundAnimation | null | undefined) ?? null,
    textColor: value?.textColor ?? null,
    textFont: (value?.textFont as KeyTextFont | null | undefined) ?? null,
    textSize: (value?.textSize as KeyTextSize | null | undefined) ?? null,
    textAlign: (value?.textAlign as KeyTextAlign | null | undefined) ?? null,
    textValign: (value?.textValign as KeyTextVAlign | null | undefined) ?? null,
  };
}

export function keyAppearanceIsEmpty(value: KeyAppearanceInput): boolean {
  const appearance = normalizeKeyAppearance(value);
  return Object.values(appearance).every((entry) => entry === null);
}

export function backgroundArtCss(value: string | null | undefined): string | null {
  return KEY_BACKGROUND_IMAGES.find((option) => option.value === value)?.css ?? null;
}

export function backgroundArtSize(value: string | null | undefined): string | null {
  return KEY_BACKGROUND_IMAGES.find((option) => option.value === value)?.size ?? null;
}

export function backgroundArtRepeat(value: string | null | undefined): string | null {
  if (value === 'grid') return 'repeat, repeat, no-repeat, no-repeat';
  if (value === 'stars') return 'repeat, repeat, repeat, repeat, no-repeat, no-repeat';
  if (KEY_BACKGROUND_IMAGES.some((option) => option.value === value)) {
    return 'no-repeat, no-repeat, no-repeat';
  }
  return null;
}

/** CSS classes consumed by the shared key-appearance stylesheet. */
export function keyStyleClasses(value: KeyAppearanceInput): string {
  const appearance = normalizeKeyAppearance(value);
  const classes: string[] = [];
  if (appearance.backgroundColor) classes.push('key-has-bg');
  if (appearance.backgroundImage) classes.push('key-has-art');
  if (appearance.backgroundAnimation) {
    classes.push('key-has-bg-anim', `key-bg-anim-${appearance.backgroundAnimation}`);
  }
  if (appearance.textColor) classes.push('key-has-text');
  if (appearance.textFont && appearance.textFont !== 'system') {
    classes.push(`key-font-${appearance.textFont}`);
  }
  if (appearance.textSize && appearance.textSize !== 'medium') {
    classes.push(`key-text-${appearance.textSize}`);
  }
  if (appearance.textAlign) classes.push(`key-halign-${appearance.textAlign}`);
  if (appearance.textValign) classes.push(`key-valign-${appearance.textValign}`);
  return classes.join(' ');
}
