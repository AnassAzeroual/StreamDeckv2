// Editor for app-authored actions: inline scripts, hotkeys, text, websites,
// applications, waits, profile switches, and multi-action sequences. Emits
// immutable updated actions; the parent draft owns persistence.

import {
  ChangeDetectionStrategy,
  Component,
  computed,
  input,
  output,
  signal,
} from '@angular/core';
import type {
  ApplicationDto,
  ConcurrencyDto,
  CustomActionDto_Serialize as CustomAction,
  CustomActionStepDto_Serialize as CustomActionStep,
  FeedbackModeDto,
  ProfileSummaryDto,
  ScriptLanguageDto,
} from '../../core/api/bindings';
import {
  ApplicationPicker,
} from './application-picker';
import { HotkeyRecorder } from './hotkey-recorder';
import { prettyChord } from './hotkey-capture';
import {
  LANGUAGES,
  MEDIA_KEYS,
  STEP_TYPES,
  defaultStep,
  parseNumber,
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
  imports: [Icon, ApplicationPicker, HotkeyRecorder],
  template: `
    <div class="action-builder" data-testid="action-builder">
      @if (showDelete()) {
        <div class="action-builder-head">
          <button
            type="button"
            class="ghost-button danger-text small"
            data-testid="delete-action-builder"
            (click)="deleteRequested.emit()"
          >
            <app-icon name="trash-2" [size]="13" /> Delete action
          </button>
        </div>
      }
      <label class="field">
        <span>Action name</span>
        <input
          type="text"
          [value]="action().name"
          maxlength="48"
          data-testid="action-name"
          (input)="setName($event)"
        />
      </label>

      @if (!isFolderAction()) {
        <div class="inline-fields">
          <label class="field">
            <span>Feedback</span>
            <select [value]="action().feedback" data-testid="action-feedback" (change)="setFeedback($event)">
              <option value="momentary">Momentary (flash only)</option>
              <option value="toggle">Toggle (stays lit)</option>
            </select>
          </label>
          <label class="field">
            <span>If pressed while running</span>
            <select
              [value]="action().concurrency"
              data-testid="action-concurrency"
              (change)="setConcurrency($event)"
            >
              <option value="drop">Ignore (drop)</option>
              <option value="queue">Queue one</option>
              <option value="cancel_previous">Cancel previous</option>
              @if (action().feedback !== 'toggle') {
                <option value="parallel">Run in parallel</option>
              }
            </select>
          </label>
        </div>
        @if (action().feedback === 'toggle') {
          <label class="checkbox-row">
            <input
              type="checkbox"
              [checked]="action().initialActive"
              data-testid="action-initial-active"
              (change)="setInitialActive($event)"
            />
            <span>Start lit when the server starts</span>
          </label>
        }
      }

      <div class="step-list" data-testid="step-list">
        @for (step of action().steps; track $index) {
          <div class="step-card" [attr.data-testid]="'step-' + $index">
            <div class="step-head">
              <span class="step-number">{{ isFolderAction() ? 'Folder' : 'Step ' + ($index + 1) }}</span>
              @if (isFolderAction()) {
                <span class="chip chip-active">Opens a folder page</span>
              } @else {
                <select
                  [attr.data-testid]="'step-' + $index + '-type'"
                  (change)="changeStepType($index, $event)"
                >
                  @for (type of stepTypes; track type.value) {
                    <option [value]="type.value" [selected]="type.value === step.type">
                      {{ type.label }}
                    </option>
                  }
                </select>
              }
              @if (!isFolderAction() && action().steps.length > 1) {
                <button
                  type="button"
                  class="icon-button danger"
                  [attr.aria-label]="'Remove step ' + ($index + 1)"
                  title="Remove step"
                  [attr.data-testid]="'step-' + $index + '-remove'"
                  (click)="removeStep($index)"
                >
                  <app-icon name="trash-2" [size]="14" />
                </button>
              }
            </div>

            @switch (step.type) {
              @case ('script') {
                @let script = asScript(step);
                <div class="step-fields">
                  <div class="inline-fields">
                    <label class="field">
                      <span>Language</span>
                      <select
                        [attr.data-testid]="'step-' + $index + '-language'"
                        (change)="setScriptLanguage($index, script, $event)"
                      >
                        @for (language of languages; track language.value) {
                          <option
                            [value]="language.value"
                            [selected]="language.value === script.language"
                          >
                            {{ language.label }}
                          </option>
                        }
                      </select>
                    </label>
                    <label class="field narrow">
                      <span>Timeout (ms)</span>
                      <input
                        type="number"
                        min="1"
                        max="120000"
                        placeholder="default"
                        [value]="script.timeoutMs ?? ''"
                        [attr.data-testid]="'step-' + $index + '-timeout'"
                        (input)="setScriptTimeout($index, script, $event)"
                      />
                    </label>
                    <label class="field narrow">
                      <span>Wait before (ms)</span>
                      <input
                        type="number"
                        min="0"
                        max="60000"
                        [value]="script.delayMs"
                        [attr.data-testid]="'step-' + $index + '-delay'"
                        title="Wait this long before running this step. Add a separate Wait step to pause after an action."
                        (input)="setDelay($index, script, $event)"
                      />
                    </label>
                  </div>
                  <label class="field">
                    <span>Script code</span>
                    <textarea
                      class="code-editor"
                      rows="8"
                      spellcheck="false"
                      [value]="script.code"
                      [attr.data-testid]="'step-' + $index + '-code'"
                      placeholder='print("Hello from StreamDeck")'
                      (input)="setScriptCode($index, script, $event)"
                    ></textarea>
                  </label>
                  @if (script.language === 'sh' || script.language === 'bash') {
                    <p class="hint hint-warning">
                      <strong>Windows note:</strong> sh/bash use Git Bash (auto-detected) or WSL.
                      Running a bash action opens a console window showing its output and exit code.
                      If neither Git Bash nor WSL is installed, use Python or PowerShell instead. Make
                      sure the code matches the selected language.
                    </p>
                  }
                </div>
              }
              @case ('hotkey') {
                @let hotkey = asHotkey(step);
                <div class="step-fields">
                  <div class="inline-fields">
                    <div class="field grow">
                      <span>Key chord</span>
                      <button
                        type="button"
                        class="hotkey-trigger"
                        [attr.aria-label]="'Record hotkey for step ' + ($index + 1)"
                        aria-haspopup="dialog"
                        [attr.data-testid]="'step-' + $index + '-key'"
                        (click)="recorderStep.set($index)"
                      >
                        <app-icon name="keyboard" [size]="16" />
                        <span class="hotkey-trigger-text">
                          {{ hotkey.key ? prettyChord(hotkey.key) : 'Record hotkey…' }}
                        </span>
                        <span class="hotkey-trigger-action">Listen</span>
                      </button>
                    </div>
                    <label class="field">
                      <span>Multimedia key</span>
                      <select
                        value=""
                        aria-label="Insert multimedia key"
                        (change)="insertMediaKey($index, hotkey, $event)"
                      >
                        <option value="">Choose…</option>
                        @for (media of mediaKeys; track media.value) {
                          <option [value]="media.value">{{ media.label }}</option>
                        }
                      </select>
                    </label>
                    <label class="field narrow">
                      <span>Wait before (ms)</span>
                      <input
                        type="number"
                        min="0"
                        max="60000"
                        [value]="hotkey.delayMs"
                        [attr.data-testid]="'step-' + $index + '-delay'"
                        (input)="setDelay($index, hotkey, $event)"
                      />
                    </label>
                  </div>
                </div>
              }
              @case ('text') {
                @let text = asText(step);
                <div class="step-fields">
                  <label class="field">
                    <span>Text to type</span>
                    <textarea
                      rows="2"
                      [value]="text.text"
                      [attr.data-testid]="'step-' + $index + '-text'"
                      (input)="setText($index, text, $event)"
                    ></textarea>
                  </label>
                  <label class="field narrow">
                    <span>Wait before (ms)</span>
                    <input
                      type="number"
                      min="0"
                      max="60000"
                      [value]="text.delayMs"
                      [attr.data-testid]="'step-' + $index + '-delay'"
                      (input)="setDelay($index, text, $event)"
                    />
                  </label>
                </div>
              }
              @case ('open_url') {
                @let url = asUrl(step);
                <div class="step-fields">
                  <div class="inline-fields">
                    <label class="field grow">
                      <span>Website URL</span>
                      <input
                        type="url"
                        [value]="url.url"
                        placeholder="https://example.com"
                        [attr.data-testid]="'step-' + $index + '-url'"
                        (input)="setUrl($index, url, $event)"
                      />
                    </label>
                    <label class="field narrow">
                      <span>Wait before (ms)</span>
                      <input
                        type="number"
                        min="0"
                        max="60000"
                        [value]="url.delayMs"
                        [attr.data-testid]="'step-' + $index + '-delay'"
                        (input)="setDelay($index, url, $event)"
                      />
                    </label>
                  </div>
                </div>
              }
              @case ('launch') {
                @let launch = asLaunch(step);
                <div class="step-fields">
                  <div class="app-launch-tools">
                    <button
                      type="button"
                      class="ghost-button small"
                      [attr.data-testid]="'step-' + $index + '-pick-app'"
                      (click)="pickerStep.set($index)"
                    >
                      <app-icon name="app-window" [size]="15" /> Choose from installed
                      applications…
                    </button>
                  </div>
                  <div class="inline-fields">
                    <label class="field grow">
                      <span>Application / file</span>
                      <input
                        type="text"
                        [value]="launch.target"
                        placeholder="notepad.exe or C:\\Tools\\app.exe"
                        [attr.data-testid]="'step-' + $index + '-target'"
                        (input)="setLaunchTarget($index, launch, $event)"
                      />
                    </label>
                    <label class="field narrow">
                      <span>Wait before (ms)</span>
                      <input
                        type="number"
                        min="0"
                        max="60000"
                        [value]="launch.delayMs"
                        [attr.data-testid]="'step-' + $index + '-delay'"
                        (input)="setDelay($index, launch, $event)"
                      />
                    </label>
                  </div>
                  <label class="field">
                    <span>Arguments (comma-separated, optional)</span>
                    <input
                      type="text"
                      [value]="launch.args.join(', ')"
                      placeholder="--profile, gaming"
                      [attr.data-testid]="'step-' + $index + '-args'"
                      (input)="setLaunchArgs($index, launch, $event)"
                    />
                  </label>
                </div>
              }
              @case ('wait') {
                @let wait = asWait(step);
                <div class="step-fields">
                  <label class="field narrow">
                    <span>Wait (ms)</span>
                    <input
                      type="number"
                      min="0"
                      max="600000"
                      [value]="wait.ms"
                      [attr.data-testid]="'step-' + $index + '-ms'"
                      (input)="setWaitMs($index, $event)"
                    />
                  </label>
                </div>
              }
              @case ('switch_profile') {
                @let target = asSwitch(step);
                <div class="step-fields">
                  <div class="inline-fields">
                    <label class="field grow">
                      <span>Switch to profile</span>
                      <select
                        [attr.data-testid]="'step-' + $index + '-profile'"
                        (change)="setSwitchProfile($index, target, $event)"
                      >
                        @if (!profileKnown(target.profileId)) {
                          <option [value]="target.profileId" selected>
                            Missing profile ({{ target.profileId }})
                          </option>
                        }
                        @for (profile of profiles(); track profile.id) {
                          <option
                            [value]="profile.id"
                            [selected]="profile.id === target.profileId"
                          >
                            {{ profile.name }}
                          </option>
                        }
                      </select>
                    </label>
                    <label class="field narrow">
                      <span>Wait before (ms)</span>
                      <input
                        type="number"
                        min="0"
                        max="60000"
                        [value]="target.delayMs"
                        [attr.data-testid]="'step-' + $index + '-delay'"
                        (input)="setDelay($index, target, $event)"
                      />
                    </label>
                  </div>
                </div>
              }
              @case ('folder') {
                @let folder = asFolder(step);
                <div class="step-fields">
                  <p class="hint">
                    Folder page:
                    <strong>{{ folderProfileName(folder.profileId) ?? 'New folder page' }}</strong>
                  </p>
                </div>
              }
            }
          </div>
        }
      </div>

      @if (!isFolderAction()) {
        <div class="add-step-row">
          <select
            aria-label="Step type to add"
            data-testid="add-step-type"
            (change)="setAddType($event)"
          >
            @for (type of stepTypes; track type.value) {
              <option [value]="type.value" [selected]="type.value === addType()">
                {{ type.label }}
              </option>
            }
          </select>
          <button type="button" class="ghost-button" data-testid="add-step" (click)="addStep()">
            <app-icon name="plus" [size]="15" /> Add step
          </button>
        </div>
      }
    </div>

    @if (recorderStep() !== null) {
      <app-hotkey-recorder
        [current]="recorderCurrent()"
        (cancel)="recorderStep.set(null)"
        (saveChord)="onRecorderSave($event)"
      />
    }
    @if (pickerStep() !== null) {
      <app-application-picker
        [applications]="applications()"
        [currentTarget]="pickerTarget()"
        (close)="pickerStep.set(null)"
        (pick)="onPickApplication($event)"
      />
    }
  `,
  styles: `
    :host {
      display: block;
    }

    .action-builder {
      display: flex;
      flex-direction: column;
      gap: 9px;
      padding: 10px;
      margin: 2px 0 4px;
      border-radius: 12px;
      border: 1px solid rgba(56, 189, 248, 0.35);
      background: rgba(14, 27, 48, 0.72);
    }

    .action-builder-head {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 8px;
    }

    .danger-text {
      color: #fca5a5;
    }

    .inline-fields {
      display: flex;
      flex-wrap: wrap;
      align-items: flex-end;
      gap: 8px;
    }

    .inline-fields > .field {
      flex: 1 1 120px;
      min-width: 0;
    }

    .inline-fields > .field.narrow {
      flex: 0 1 110px;
    }

    .inline-fields > .field.grow {
      flex: 1 1 180px;
    }

    .checkbox-row {
      display: flex;
      align-items: center;
      gap: 8px;
      font-size: 0.82rem;
      color: var(--muted);
    }

    .checkbox-row input {
      width: 16px;
      height: 16px;
      accent-color: var(--accent);
    }

    .step-list {
      display: flex;
      flex-direction: column;
      gap: 9px;
    }

    .step-card {
      display: flex;
      flex-direction: column;
      gap: 8px;
      padding: 9px;
      border-radius: 11px;
      border: 1px solid var(--border);
      background: rgba(7, 12, 23, 0.62);
    }

    .step-head {
      display: flex;
      align-items: center;
      gap: 7px;
    }

    .step-number {
      font-size: 0.72rem;
      font-weight: 700;
      letter-spacing: 0.06em;
      text-transform: uppercase;
      color: var(--muted);
      white-space: nowrap;
    }

    .step-head select {
      flex: 1 1 auto;
      min-width: 0;
      min-height: 34px;
      padding: 5px 8px;
      border-radius: 9px;
      border: 1px solid var(--border);
      background: var(--panel);
      color: var(--text);
      font: inherit;
      font-size: 0.83rem;
    }

    .step-fields {
      display: flex;
      flex-direction: column;
      gap: 8px;
    }

    .code-editor {
      font-family: 'Cascadia Code', 'JetBrains Mono', 'SFMono-Regular', Consolas, monospace;
      font-size: 0.8rem;
      line-height: 1.5;
      tab-size: 2;
      white-space: pre;
      overflow: auto;
      resize: vertical;
      min-height: 120px;
    }

    .add-step-row {
      display: flex;
      align-items: center;
      gap: 8px;
    }

    .add-step-row select {
      flex: 1 1 auto;
      min-width: 0;
      min-height: 38px;
      padding: 6px 9px;
      border-radius: 10px;
      border: 1px solid var(--border);
      background: var(--panel);
      color: var(--text);
      font: inherit;
      font-size: 0.84rem;
    }

    .hint {
      margin: 0;
    }

    .hint-warning {
      padding: 8px 10px;
      border: 1px solid rgba(245, 158, 11, 0.35);
      border-radius: 8px;
      background: rgba(245, 158, 11, 0.08);
      color: #fcd34d;
    }

    .hint-warning strong {
      color: #fde68a;
    }

    .hotkey-trigger {
      display: flex;
      align-items: center;
      gap: 8px;
      width: 100%;
      min-height: 40px;
      padding: 6px 10px;
      border-radius: 10px;
      border: 1px solid var(--border);
      background: rgba(15, 23, 42, 0.72);
      color: var(--text);
      font: inherit;
      font-size: 0.86rem;
      text-align: left;
    }

    .hotkey-trigger:hover:not(:disabled) {
      border-color: rgba(56, 189, 248, 0.55);
    }

    .hotkey-trigger:focus-visible {
      outline: 2px solid var(--accent);
      outline-offset: 2px;
    }

    .hotkey-trigger-text {
      flex: 1;
      min-width: 0;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }

    .hotkey-trigger-action {
      flex: 0 0 auto;
      color: var(--accent);
      font-size: 0.72rem;
      font-weight: 700;
      letter-spacing: 0.04em;
      text-transform: uppercase;
    }

    .app-launch-tools {
      display: flex;
      flex-wrap: wrap;
      gap: 7px;
    }

    .chip {
      display: inline-flex;
      align-items: center;
      gap: 4px;
      padding: 2px 8px;
      border-radius: 999px;
      border: 1px solid rgba(56, 189, 248, 0.4);
      background: rgba(56, 189, 248, 0.08);
      color: #bae6fd;
      font-size: 0.7rem;
      font-weight: 600;
    }

    @media (max-width: 780px) {
      .inline-fields > .field,
      .inline-fields > .field.narrow {
        flex: 1 1 100%;
      }
    }
  `,
})
export class ActionBuilder {
  readonly action = input.required<CustomAction>();
  readonly profiles = input.required<readonly ProfileSummaryDto[]>();
  readonly applications = input.required<readonly ApplicationDto[]>();
  readonly showDelete = input(false);

  readonly changed = output<CustomAction>();
  readonly deleteRequested = output<void>();
  readonly applicationPicked = output<CustomAction>();

  protected readonly stepTypes = STEP_TYPES;
  protected readonly languages = LANGUAGES;
  protected readonly mediaKeys = MEDIA_KEYS;
  protected readonly addType = signal<StepType>('hotkey');
  protected readonly recorderStep = signal<number | null>(null);
  protected readonly pickerStep = signal<number | null>(null);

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

  protected prettyChord = prettyChord;

  protected profileKnown(profileId: string): boolean {
    return this.profiles().some((profile) => profile.id === profileId);
  }

  protected folderProfileName(profileId: string): string | undefined {
    return this.profiles().find((profile) => profile.id === profileId)?.name;
  }

  private emit(next: CustomAction): void {
    this.changed.emit(next);
  }

  protected setName(event: Event): void {
    this.emit({ ...this.action(), name: valueOf(event) });
  }

  protected setFeedback(event: Event): void {
    const feedback = valueOf(event) as FeedbackModeDto;
    const action = this.action();
    this.emit({
      ...action,
      feedback,
      initialActive: feedback === 'toggle' ? action.initialActive : false,
      concurrency:
        feedback === 'toggle' && action.concurrency === 'parallel'
          ? 'drop'
          : action.concurrency,
    });
  }

  protected setConcurrency(event: Event): void {
    this.emit({ ...this.action(), concurrency: valueOf(event) as ConcurrencyDto });
  }

  protected setInitialActive(event: Event): void {
    const checked = (event.target as HTMLInputElement | null)?.checked ?? false;
    this.emit({ ...this.action(), initialActive: checked });
  }

  protected changeStepType(index: number, event: Event): void {
    this.updateStep(index, defaultStep(valueOf(event) as StepType, this.profiles()));
  }

  protected removeStep(index: number): void {
    this.emit({ ...this.action(), steps: this.action().steps.filter((_, i) => i !== index) });
  }

  protected addStep(): void {
    this.emit({
      ...this.action(),
      steps: [...this.action().steps, defaultStep(this.addType(), this.profiles())],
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
    this.updateStep(index, { ...step, language: valueOf(event) as ScriptLanguageDto });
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

  protected setWaitMs(index: number, event: Event): void {
    this.updateStep(index, { type: 'wait', ms: parseNumber(valueOf(event)) });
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
  return (event.target as HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement | null)?.value ?? '';
}
