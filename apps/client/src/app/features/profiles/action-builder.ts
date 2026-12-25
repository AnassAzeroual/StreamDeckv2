// Editor for app-authored actions: inline scripts, hotkeys, text, websites,
// applications, waits, profile switches, and multi-action sequences. Emits
// immutable updated actions; the parent draft owns persistence.

import { NgTemplateOutlet } from '@angular/common';
import { ChangeDetectionStrategy, Component, computed, input, output, signal } from '@angular/core';
import type {
  ApplicationDto,
  ConcurrencyDto,
  CustomActionDto_Serialize as CustomAction,
  CustomActionStepDto_Serialize as CustomActionStep,
  FeedbackModeDto,
  ProfileSummaryDto,
  ScriptLanguageDto,
  ServerPlatformDto,
  WaitStyleDto,
} from '../../core/api/bindings';
import { ApplicationPicker } from './application-picker';
import { HotkeyRecorder } from './hotkey-recorder';
import { prettyChord } from './hotkey-capture';
import {
  DEFAULT_REPEAT_AFTER_MS,
  LANGUAGES,
  MEDIA_KEYS,
  MIN_REPEAT_AFTER_MS,
  STEP_TYPES,
  defaultStep,
  parseNumber,
  scriptLanguageAvailable,
  withAutoDelayName,
  type StepType,
} from './action-model';
import { Icon } from '../../core/ui/icon';

type ScriptStep = Extract<CustomActionStep, { type: 'script' }>;
type HotkeyStep = Extract<CustomActionStep, { type: 'hotkey' }>;
type TextStep = Extract<CustomActionStep, { type: 'text' }>;
type UrlStep = Extract<CustomActionStep, { type: 'open_url' }>;
type LaunchStep = Extract<CustomActionStep, { type: 'launch' }>;
type WaitStep = Extract<CustomActionStep, { type: 'wait' }>;
type SwitchStep = Extract<CustomActionStep, { type: 'switch_profile' }>;
type FolderStep = Extract<CustomActionStep, { type: 'folder' }>;

@Component({
  selector: 'app-action-builder',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Icon, ApplicationPicker, HotkeyRecorder, NgTemplateOutlet],
  templateUrl: './action-builder.html',
  styleUrl: './action-builder.css',
})
export class ActionBuilder {
  readonly action = input.required<CustomAction>();
  readonly profiles = input.required<readonly ProfileSummaryDto[]>();
  readonly applications = input.required<readonly ApplicationDto[]>();
  readonly platform = input<ServerPlatformDto | null>(null);
  readonly availableLanguages = input<readonly ScriptLanguageDto[] | null>(null);
  readonly showDelete = input(false);

  readonly changed = output<CustomAction>();
  readonly deleteRequested = output<void>();
  readonly applicationPicked = output<CustomAction>();

  protected readonly stepTypes = STEP_TYPES;
  protected readonly languages = LANGUAGES;
  protected readonly mediaKeys = MEDIA_KEYS;
  protected readonly minRepeatAfterMs = MIN_REPEAT_AFTER_MS;
  protected readonly addType = signal<StepType>('hotkey');
  protected readonly recorderStep = signal<number | null>(null);
  protected readonly pickerStep = signal<number | null>(null);

  protected readonly isMacos = computed(() => this.platform() === 'macos');
  protected readonly isRepeating = computed(() => this.action().repeatAfterMs != null);
  protected readonly hasAvailableScriptLanguage = computed(() => {
    const available = this.availableLanguages();
    return available === null || available.length > 0;
  });
  protected readonly launchTargetPlaceholder = computed(() =>
    this.isMacos()
      ? '/System/Applications/Calculator.app or /Applications/MyApp.app'
      : 'notepad.exe or C:\\Tools\\app.exe',
  );

  protected readonly isFolderAction = computed(
    () => this.action().steps.length === 1 && this.action().steps[0]?.type === 'folder',
  );

  protected readonly recorderCurrent = computed(() => {
    const index = this.recorderStep();
    if (index === null) return '';
    const step = this.action().steps[index];
    return step?.type === 'hotkey' ? step.key : '';
  });

  protected readonly pickerTarget = computed(() => {
    const index = this.pickerStep();
    if (index === null) return null;
    const step = this.action().steps[index];
    return step?.type === 'launch' ? step.target : null;
  });

  protected readonly pickerArgs = computed<readonly string[]>(() => {
    const index = this.pickerStep();
    if (index === null) return [];
    const step = this.action().steps[index];
    return step?.type === 'launch' ? step.args : [];
  });

  protected readonly waitPresets = [
    { label: '10 s', ms: 10_000 },
    { label: '30 s', ms: 30_000 },
    { label: '1 min', ms: 60_000 },
    { label: '5 min', ms: 300_000 },
    { label: '10 min', ms: 600_000 },
  ] as const;

  // Typed accessors for the template's @switch branches (explicit narrows).
  protected asScript(step: CustomActionStep): ScriptStep {
    return step as ScriptStep;
  }
  protected asHotkey(step: CustomActionStep): HotkeyStep {
    return step as HotkeyStep;
  }
  protected asText(step: CustomActionStep): TextStep {
    return step as TextStep;
  }
  protected asUrl(step: CustomActionStep): UrlStep {
    return step as UrlStep;
  }
  protected asLaunch(step: CustomActionStep): LaunchStep {
    return step as LaunchStep;
  }
  protected asWait(step: CustomActionStep): WaitStep {
    return step as WaitStep;
  }
  protected asSwitch(step: CustomActionStep): SwitchStep {
    return step as SwitchStep;
  }
  protected asFolder(step: CustomActionStep): FolderStep {
    return step as FolderStep;
  }

  protected isLanguageAvailable(language: ScriptLanguageDto): boolean {
    return scriptLanguageAvailable(language, this.availableLanguages());
  }

  protected languageLabel(language: { value: ScriptLanguageDto; label: string }): string {
    return this.isLanguageAvailable(language.value)
      ? language.label
      : `${language.label} (not installed)`;
  }

  protected isStepTypeAvailable(type: StepType): boolean {
    return type !== 'script' || this.hasAvailableScriptLanguage();
  }

  protected prettyChord(chord: string): string {
    return prettyChord(chord, this.platform());
  }

  protected scriptPlaceholder(language: ScriptLanguageDto): string {
    return language === 'sh' || language === 'bash'
      ? 'echo "Hello from StreamDeck"'
      : 'print("Hello from StreamDeck")';
  }

  protected profileKnown(profileId: string): boolean {
    return this.profiles().some((profile) => profile.id === profileId);
  }

  protected folderProfileName(profileId: string): string | undefined {
    return this.profiles().find((profile) => profile.id === profileId)?.name;
  }

  private emit(next: CustomAction): void {
    // Every delay (Wait-before or Wait step) is reflected in the action/key
    // name automatically, e.g. "Shutdown" + 1,200,000 ms → "Shutdown 20 min".
    this.changed.emit(withAutoDelayName(next));
  }

  protected setName(event: Event): void {
    this.emit({ ...this.action(), name: valueOf(event) });
  }

  protected setFeedback(event: Event): void {
    if (this.isRepeating()) return;
    const feedback = valueOf(event) as FeedbackModeDto;
    const action = this.action();
    this.emit({
      ...action,
      feedback,
      initialActive: feedback === 'toggle' ? action.initialActive : false,
      concurrency:
        feedback === 'toggle' && action.concurrency === 'parallel' ? 'drop' : action.concurrency,
    });
  }

  protected setConcurrency(event: Event): void {
    if (this.isRepeating()) return;
    this.emit({ ...this.action(), concurrency: valueOf(event) as ConcurrencyDto });
  }

  protected setInitialActive(event: Event): void {
    const checked = (event.target as HTMLInputElement | null)?.checked ?? false;
    this.emit({ ...this.action(), initialActive: checked });
  }

  protected setRepeatEnabled(event: Event): void {
    const enabled = (event.target as HTMLInputElement | null)?.checked ?? false;
    const action = this.action();
    if (enabled) {
      this.emit({
        ...action,
        repeatAfterMs: DEFAULT_REPEAT_AFTER_MS,
        feedback: 'momentary',
        initialActive: false,
        concurrency: 'drop',
      });
    } else {
      const next = { ...action };
      delete next.repeatAfterMs;
      this.emit(next);
    }
  }

  protected setRepeatAfter(event: Event): void {
    this.emit({
      ...this.action(),
      repeatAfterMs: parseNumber(valueOf(event)),
    });
  }

  protected normalizeRepeatAfter(): void {
    const action = this.action();
    if (action.repeatAfterMs == null) return;
    const repeatAfterMs = Math.max(MIN_REPEAT_AFTER_MS, action.repeatAfterMs);
    if (repeatAfterMs !== action.repeatAfterMs) {
      this.emit({ ...action, repeatAfterMs });
    }
  }

  protected changeStepType(index: number, event: Event): void {
    const type = valueOf(event) as StepType;
    if (!this.isStepTypeAvailable(type)) return;
    this.updateStep(
      index,
      defaultStep(type, this.profiles(), this.platform(), this.availableLanguages()),
    );
  }

  protected removeStep(index: number): void {
    this.emit({ ...this.action(), steps: this.action().steps.filter((_, i) => i !== index) });
  }

  protected addStep(): void {
    const type = this.addType();
    if (!this.isStepTypeAvailable(type)) return;
    this.emit({
      ...this.action(),
      steps: [
        ...this.action().steps,
        defaultStep(type, this.profiles(), this.platform(), this.availableLanguages()),
      ],
    });
  }

  protected setAddType(event: Event): void {
    this.addType.set(valueOf(event) as StepType);
  }

  private updateStep(index: number, next: CustomActionStep): void {
    this.emit({
      ...this.action(),
      steps: this.action().steps.map((step, i) => (i === index ? next : step)),
    });
  }

  protected setDelay(index: number, step: CustomActionStep, event: Event): void {
    this.updateStep(index, { ...step, delayMs: parseNumber(valueOf(event)) } as CustomActionStep);
  }

  protected setScriptLanguage(index: number, step: ScriptStep, event: Event): void {
    const language = valueOf(event) as ScriptLanguageDto;
    if (!this.isLanguageAvailable(language)) return;
    this.updateStep(index, { ...step, language });
  }

  protected setScriptTimeout(index: number, step: ScriptStep, event: Event): void {
    const raw = valueOf(event).trim();
    this.updateStep(index, {
      ...step,
      timeoutMs: raw === '' ? undefined : parseNumber(raw),
    });
  }

  protected setScriptCode(index: number, step: ScriptStep, event: Event): void {
    this.updateStep(index, { ...step, code: valueOf(event) });
  }

  protected setText(index: number, step: TextStep, event: Event): void {
    this.updateStep(index, { ...step, text: valueOf(event) });
  }

  protected setUrl(index: number, step: UrlStep, event: Event): void {
    this.updateStep(index, { ...step, url: valueOf(event) });
  }

  protected setLaunchTarget(index: number, step: LaunchStep, event: Event): void {
    this.updateStep(index, { ...step, target: valueOf(event) });
  }

  protected setLaunchArgs(index: number, step: LaunchStep, event: Event): void {
    this.updateStep(index, {
      ...step,
      args: valueOf(event)
        .split(',')
        .map((arg) => arg.trim())
        .filter((arg) => arg.length > 0),
    });
  }

  protected setWaitMs(index: number, step: WaitStep, event: Event): void {
    this.updateStep(index, { ...step, ms: parseNumber(valueOf(event)) });
  }

  protected applyWaitPreset(index: number, step: WaitStep, ms: number): void {
    this.updateStep(index, { ...step, ms });
  }

  protected setWaitStyle(index: number, step: WaitStep, event: Event): void {
    const style = valueOf(event) as WaitStyleDto;
    this.updateStep(index, {
      ...step,
      style: style === 'number' ? undefined : style,
    });
  }

  protected setSwitchProfile(index: number, step: SwitchStep, event: Event): void {
    this.updateStep(index, { ...step, profileId: valueOf(event) });
  }

  protected insertMediaKey(index: number, step: HotkeyStep, event: Event): void {
    const key = valueOf(event);
    if (key) {
      this.updateStep(index, { ...step, key });
      // Reset the one-shot select so the same media key can be picked again.
      const select = event.target as HTMLSelectElement | null;
      if (select) select.value = '';
    }
  }

  protected onRecorderSave(chord: string): void {
    const index = this.recorderStep();
    if (index === null) return;
    const step = this.action().steps[index];
    if (step?.type === 'hotkey') {
      this.updateStep(index, { ...step, key: chord });
    }
    this.recorderStep.set(null);
  }

  protected onPickApplication(application: ApplicationDto): void {
    const index = this.pickerStep();
    this.pickerStep.set(null);
    if (index === null) return;
    const action = this.action();
    const next: CustomAction = {
      ...action,
      name: application.name.trim().slice(0, 48) || action.name,
      steps: action.steps.map((step, i) =>
        i === index && step.type === 'launch'
          ? { ...step, target: application.path, args: application.args }
          : step,
      ),
    };
    this.applicationPicked.emit(next);
  }
}

function valueOf(event: Event): string {
  return (
    (event.target as HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement | null)?.value ?? ''
  );
}
