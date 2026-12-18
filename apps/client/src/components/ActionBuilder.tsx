// Editor for app-authored Stream Deck-style actions: inline scripts, hotkeys,
// text, websites, applications, waits, profile switches, and multi-action
// sequences built from these steps. The action (including script source) is
// saved to the server and exported inside the single profile JSON file.

import { useState } from "react";
import { AppWindow, Keyboard, Plus, Trash2 } from "lucide-react";
import type {
  ApplicationDto,
  ConcurrencyDto,
  CustomActionDto_Serialize as CustomAction,
  CustomActionStepDto_Serialize as CustomActionStep,
  FeedbackModeDto,
  ProfileSummaryDto,
  ScriptLanguageDto,
} from "../bindings";
import { ApplicationPicker } from "./ApplicationPicker";
import { HotkeyRecorder, prettyChord } from "./HotkeyRecorder";

const STEP_TYPES = [
  { value: "script", label: "Script (inline code)" },
  { value: "hotkey", label: "Hotkey" },
  { value: "text", label: "Text" },
  { value: "open_url", label: "Open website" },
  { value: "launch", label: "Open application" },
  { value: "wait", label: "Wait" },
  { value: "switch_profile", label: "Switch profile" },
] as const;

type StepType = (typeof STEP_TYPES)[number]["value"] | "folder";

const LANGUAGES: { value: ScriptLanguageDto; label: string }[] = [
  { value: "python", label: "Python" },
  { value: "powershell", label: "PowerShell" },
  { value: "sh", label: "sh" },
  { value: "bash", label: "bash" },
  { value: "pwsh", label: "PowerShell 7 (pwsh)" },
];

const MEDIA_KEYS = [
  { value: "mediaplaypause", label: "Play / pause" },
  { value: "medianext", label: "Next track" },
  { value: "mediaprev", label: "Previous track" },
  { value: "mediastop", label: "Stop" },
  { value: "volumeup", label: "Volume up" },
  { value: "volumedown", label: "Volume down" },
  { value: "mute", label: "Mute" },
] as const;

/** Build a sensible starting step for a type (also used by templates). */
export function defaultStep(type: StepType, profiles: ProfileSummaryDto[]): CustomActionStep {
  switch (type) {
    case "script":
      return {
        type: "script",
        language: "python",
        code: 'print("Hello from StreamDeck")',
        timeoutMs: 15000,
        delayMs: 0,
      };
    case "hotkey":
      return { type: "hotkey", key: "ctrl+shift+s", delayMs: 0 };
    case "text":
      return { type: "text", text: "Hello from StreamDeck", delayMs: 0 };
    case "open_url":
      return { type: "open_url", url: "https://example.com", delayMs: 0 };
    case "launch":
      return { type: "launch", target: "notepad.exe", args: [], delayMs: 0 };
    case "wait":
      return { type: "wait", ms: 500 };
    case "switch_profile":
      return {
        type: "switch_profile",
        profileId: profiles[0]?.id ?? "00000000-0000-0000-0000-000000000000",
        delayMs: 0,
      };
    case "folder":
      // Folder steps are created by the Folder template (which allocates a new
      // folder profile ID); this fallback is not offered in the step-type list.
      return { type: "folder", profileId: "00000000-0000-0000-0000-000000000000" };
  }
}

function stepType(step: CustomActionStep): StepType {
  return step.type;
}

function parseNumber(value: string): number {
  const parsed = Number(value);
  return Number.isFinite(parsed) ? Math.max(0, Math.round(parsed)) : 0;
}

function StepFields({
  index,
  step,
  profiles,
  applications,
  onChange,
  onPickApplication,
}: {
  index: number;
  step: CustomActionStep;
  profiles: ProfileSummaryDto[];
  applications: ApplicationDto[];
  onChange: (next: CustomActionStep) => void;
  onPickApplication: (application: ApplicationDto) => void;
}) {
  const [recording, setRecording] = useState(false);
  const [pickingApp, setPickingApp] = useState(false);
  const delayInput = (value: number) => (
    <label className="field narrow">
      <span>Wait before (ms)</span>
      <input
        type="number"
        min={0}
        max={60000}
        value={value}
        data-testid={`step-${index}-delay`}
        title="Wait this long before running this step. Add a separate Wait step to pause after an action."
        onChange={(event) => onChange({ ...step, delayMs: parseNumber(event.target.value) } as CustomActionStep)}
      />
    </label>
  );

  switch (step.type) {
    case "script":
      return (
        <div className="step-fields">
          <div className="inline-fields">
            <label className="field">
              <span>Language</span>
              <select
                value={step.language}
                data-testid={`step-${index}-language`}
                onChange={(event) =>
                  onChange({ ...step, language: event.target.value as ScriptLanguageDto })
                }
              >
                {LANGUAGES.map((language) => (
                  <option key={language.value} value={language.value}>
                    {language.label}
                  </option>
                ))}
              </select>
            </label>
            <label className="field narrow">
              <span>Timeout (ms)</span>
              <input
                type="number"
                min={1}
                max={120000}
                placeholder="default"
                value={step.timeoutMs ?? ""}
                data-testid={`step-${index}-timeout`}
                onChange={(event) =>
                  onChange({
                    ...step,
                    timeoutMs:
                      event.target.value.trim() === "" ? undefined : parseNumber(event.target.value),
                  })
                }
              />
            </label>
            {delayInput(step.delayMs)}
          </div>
          <label className="field">
            <span>Script code</span>
            <textarea
              className="code-editor"
              rows={8}
              spellCheck={false}
              value={step.code}
              data-testid={`step-${index}-code`}
              placeholder='print("Hello from StreamDeck")'
              onChange={(event) => onChange({ ...step, code: event.target.value })}
            />
          </label>
          <p className="hint">
            Stored on the PC and exported inside the profile JSON — no external script file needed.
            {step.language === "python" ? " Runs with Python 3." : " Runs with your selected interpreter."}
          </p>
          {step.language === "sh" || step.language === "bash" ? (
            <p className="hint hint-warning">
              <strong>Windows note:</strong> sh/bash use Git Bash (auto-detected) or WSL. Running
              a bash action opens a console window showing its output and exit code. If neither
              Git Bash nor WSL is installed, use Python or PowerShell instead. Make sure the code
              matches the selected language.
            </p>
          ) : null}
        </div>
      );
    case "hotkey":
      return (
        <>
          <div className="step-fields">
            <div className="inline-fields">
              <div className="field grow">
                <span>Key chord</span>
                <button
                  type="button"
                  className="hotkey-trigger"
                  aria-label={`Record hotkey for step ${index + 1}`}
                  aria-haspopup="dialog"
                  data-testid={`step-${index}-key`}
                  onClick={() => setRecording(true)}
                >
                  <Keyboard size={16} aria-hidden="true" />
                  <span className="hotkey-trigger-text">
                    {step.key ? prettyChord(step.key) : "Record hotkey…"}
                  </span>
                  <span className="hotkey-trigger-action">Listen</span>
                </button>
                <span className="hotkey-trigger-hint">
                  Click to open the listening modal, then press your keys. Clicking Save does not
                  add the click to the combination.
                </span>
              </div>
              <label className="field">
                <span>Multimedia key</span>
                <select
                  value=""
                  aria-label="Insert multimedia key"
                  onChange={(event) => {
                    if (event.target.value) {
                      onChange({ ...step, key: event.target.value });
                    }
                  }}
                >
                  <option value="">Choose…</option>
                  {MEDIA_KEYS.map((key) => (
                    <option key={key.value} value={key.value}>
                      {key.label}
                    </option>
                  ))}
                </select>
              </label>
              {delayInput(step.delayMs)}
            </div>
            <p className="hint">
              Current chord: <code>{step.key || "(none)"}</code>. Letter, digit, F-key, arrow,
              punctuation, media, and volume keys can be recorded. OS-reserved combinations such
              as Alt+Tab or Win+L are intercepted before the app sees them.
            </p>
          </div>
          {recording ? (
            <HotkeyRecorder
              current={step.key}
              onCancel={() => setRecording(false)}
              onSave={(chord) => {
                onChange({ ...step, key: chord });
                setRecording(false);
              }}
            />
          ) : null}
        </>
      );
    case "text":
      return (
        <div className="step-fields">
          <label className="field">
            <span>Text to type</span>
            <textarea
              rows={2}
              value={step.text}
              data-testid={`step-${index}-text`}
              onChange={(event) => onChange({ ...step, text: event.target.value })}
            />
          </label>
          {delayInput(step.delayMs)}
        </div>
      );
    case "open_url":
      return (
        <div className="step-fields">
          <div className="inline-fields">
            <label className="field grow">
              <span>Website URL</span>
              <input
                type="url"
                value={step.url}
                placeholder="https://example.com"
                data-testid={`step-${index}-url`}
                onChange={(event) => onChange({ ...step, url: event.target.value })}
              />
            </label>
            {delayInput(step.delayMs)}
          </div>
          <p className="hint">Opens in the PC&apos;s default browser. Only http:// and https:// URLs are allowed.</p>
        </div>
      );
    case "launch":
      return (
        <div className="step-fields">
          <div className="app-launch-tools">
            <button
              type="button"
              className="ghost-button small"
              data-testid={`step-${index}-pick-app`}
              onClick={() => setPickingApp(true)}
            >
              <AppWindow size={15} /> Choose from installed applications…
            </button>
            <span className="hint">
              {applications.length > 0
                ? `${applications.length} application${applications.length === 1 ? "" : "s"} reported by the PC`
                : "No application list received from the PC yet — you can type a path manually."}
            </span>
          </div>
          <div className="inline-fields">
            <label className="field grow">
              <span>Application / file</span>
              <input
                type="text"
                value={step.target}
                placeholder="notepad.exe or C:\Tools\app.exe"
                data-testid={`step-${index}-target`}
                onChange={(event) => onChange({ ...step, target: event.target.value })}
              />
            </label>
            {delayInput(step.delayMs)}
          </div>
          <label className="field">
            <span>Arguments (comma-separated, optional)</span>
            <input
              type="text"
              value={step.args.join(", ")}
              placeholder="--profile, gaming"
              data-testid={`step-${index}-args`}
              onChange={(event) =>
                onChange({
                  ...step,
                  args: event.target.value
                    .split(",")
                    .map((arg) => arg.trim())
                    .filter((arg) => arg.length > 0),
                })
              }
            />
          </label>
          <p className="hint">Launched directly on the PC (no shell). The application keeps running independently.</p>
          {pickingApp ? (
            <ApplicationPicker
              applications={applications}
              currentTarget={step.target}
              onPick={(application) => {
                onPickApplication(application);
                setPickingApp(false);
              }}
              onClose={() => setPickingApp(false)}
            />
          ) : null}
        </div>
      );
    case "wait":
      return (
        <div className="step-fields">
          <label className="field narrow">
            <span>Wait (ms)</span>
            <input
              type="number"
              min={0}
              max={600000}
              value={step.ms}
              data-testid={`step-${index}-ms`}
              onChange={(event) => onChange({ type: "wait", ms: parseNumber(event.target.value) })}
            />
          </label>
        </div>
      );
    case "folder": {
      const target = profiles.find((profile) => profile.id === step.profileId);
      return (
        <div className="step-fields">
          <p className="hint">
            Folder page: <strong>{target?.name ?? "New folder page"}</strong>{" "}
            <code>{step.profileId}</code>
          </p>
          <p className="hint">
            Opens a clean folder page with a <strong>Back</strong> button that is always added —
            even when the folder has no keys. Use <strong>Edit folder</strong> while inside it to add
            keys; they sync to every client just like the main deck.
          </p>
        </div>
      );
    }
    case "switch_profile": {
      const known = profiles.some((profile) => profile.id === step.profileId);
      return (
        <div className="step-fields">
          <div className="inline-fields">
            <label className="field grow">
              <span>Switch to profile</span>
              <select
                value={step.profileId}
                data-testid={`step-${index}-profile`}
                onChange={(event) =>
                  onChange({ ...step, profileId: event.target.value })
                }
              >
                {!known ? <option value={step.profileId}>Missing profile ({step.profileId})</option> : null}
                {profiles.map((profile) => (
                  <option key={profile.id} value={profile.id}>
                    {profile.name}
                  </option>
                ))}
              </select>
            </label>
            {delayInput(step.delayMs)}
          </div>
          <p className="hint">Switches the shared active profile on every connected client.</p>
        </div>
      );
    }
  }
}

export function ActionBuilder({
  action,
  profiles,
  applications,
  onChange,
  onDelete,
  onPickApplication,
}: {
  action: CustomAction;
  profiles: ProfileSummaryDto[];
  applications: ApplicationDto[];
  onChange: (next: CustomAction) => void;
  onDelete?: () => void;
  onPickApplication?: (next: CustomAction) => void;
}) {
  const [addType, setAddType] = useState<StepType>("hotkey");

  // Choosing an installed application fills the Launch target/args and renames
  // the action after the app, so the key (whose label falls back to the action
  // name) shows the selected application's name.
  function applyApplication(index: number, application: ApplicationDto) {
    const steps = action.steps.map((step, position) =>
      position === index && step.type === "launch"
        ? { ...step, target: application.path, args: application.args }
        : step,
    );
    const name = application.name.trim().slice(0, 48) || action.name;
    const next: CustomAction = { ...action, name, steps };
    if (onPickApplication) {
      onPickApplication(next);
    } else {
      onChange(next);
    }
  }

  function updateStep(index: number, next: CustomActionStep) {
    const steps = action.steps.map((step, position) => (position === index ? next : step));
    onChange({ ...action, steps });
  }

  function removeStep(index: number) {
    onChange({ ...action, steps: action.steps.filter((_, position) => position !== index) });
  }

  function addStep() {
    onChange({ ...action, steps: [...action.steps, defaultStep(addType, profiles)] });
  }

  const toggle = action.feedback === "toggle";
  const isFolderAction = action.steps.length === 1 && action.steps[0]?.type === "folder";

  return (
    <div className="action-builder" data-testid="action-builder">
      <div className="action-builder-head">
        <span className="chip chip-active">Custom action</span>
        {onDelete ? (
          <button type="button" className="ghost-button danger-text small" onClick={onDelete}>
            <Trash2 size={13} /> Delete action
          </button>
        ) : null}
      </div>
      <p className="hint">
        Saved with the profile and synced live to every client. Editing this action updates every
        key bound to it.
      </p>
      <label className="field">
        <span>Action name</span>
        <input
          type="text"
          value={action.name}
          maxLength={48}
          data-testid="action-name"
          onChange={(event) => onChange({ ...action, name: event.target.value })}
        />
      </label>
      {!isFolderAction ? (
        <>
      <div className="inline-fields">
        <label className="field">
          <span>Feedback</span>
          <select
            value={action.feedback}
            data-testid="action-feedback"
            onChange={(event) => {
              const feedback = event.target.value as FeedbackModeDto;
              onChange({
                ...action,
                feedback,
                initialActive: feedback === "toggle" ? action.initialActive : false,
                concurrency:
                  feedback === "toggle" && action.concurrency === "parallel"
                    ? "drop"
                    : action.concurrency,
              });
            }}
          >
            <option value="momentary">Momentary (flash only)</option>
            <option value="toggle">Toggle (stays lit)</option>
          </select>
        </label>
        <label className="field">
          <span>If pressed while running</span>
          <select
            value={action.concurrency}
            data-testid="action-concurrency"
            onChange={(event) =>
              onChange({ ...action, concurrency: event.target.value as ConcurrencyDto })
            }
          >
            <option value="drop">Ignore (drop)</option>
            <option value="queue">Queue one</option>
            <option value="cancel_previous">Cancel previous</option>
            {!toggle ? <option value="parallel">Run in parallel</option> : null}
          </select>
        </label>
      </div>
      {toggle ? (
        <label className="checkbox-row">
          <input
            type="checkbox"
            checked={action.initialActive}
            data-testid="action-initial-active"
            onChange={(event) => onChange({ ...action, initialActive: event.target.checked })}
          />
          <span>Start lit when the server starts</span>
        </label>
      ) : null}
        </>
      ) : null}

      <div className="step-list" data-testid="step-list">
        {action.steps.map((step, index) => (
          <div className="step-card" key={index} data-testid={`step-${index}`}>
            <div className="step-head">
              <span className="step-number">{isFolderAction ? "Folder" : `Step ${index + 1}`}</span>
              {isFolderAction ? (
                <span className="chip chip-active">Opens a folder page</span>
              ) : (
                <select
                  value={stepType(step)}
                  data-testid={`step-${index}-type`}
                  onChange={(event) =>
                    updateStep(index, defaultStep(event.target.value as StepType, profiles))
                  }
                >
                  {STEP_TYPES.map((type) => (
                    <option key={type.value} value={type.value}>
                      {type.label}
                    </option>
                  ))}
                </select>
              )}
              {!isFolderAction && action.steps.length > 1 ? (
                <button
                  type="button"
                  className="icon-button danger"
                  aria-label={`Remove step ${index + 1}`}
                  title="Remove step"
                  data-testid={`step-${index}-remove`}
                  onClick={() => removeStep(index)}
                >
                  <Trash2 size={14} />
                </button>
              ) : null}
            </div>
            <StepFields
              index={index}
              step={step}
              profiles={profiles}
              applications={applications}
              onChange={(next) => updateStep(index, next)}
              onPickApplication={(application) => applyApplication(index, application)}
            />
          </div>
        ))}
      </div>
      {!isFolderAction ? (
        <div className="add-step-row">
          <select
            value={addType}
            aria-label="Step type to add"
            data-testid="add-step-type"
            onChange={(event) => setAddType(event.target.value as StepType)}
          >
            {STEP_TYPES.map((type) => (
              <option key={type.value} value={type.value}>
                {type.label}
              </option>
            ))}
          </select>
          <button
            type="button"
            className="ghost-button"
            data-testid="add-step"
            onClick={addStep}
          >
            <Plus size={15} /> Add step
          </button>
        </div>
      ) : null}
      <p className="hint">
        {isFolderAction ? (
          <>
            Folder actions are navigation only. Saving creates the folder page; open it to see the
            Back button, then use <strong>Edit folder</strong> to add keys inside.
          </>
        ) : (
          <>
            Steps run top to bottom. <strong>Wait before</strong> delays that step (for example,
            5000 ms on Mute waits 5 seconds, then mutes). A failed step stops the action and shows
            an error flash. Create multiple steps for a multi-action; add a Wait step to pause
            after a step.
          </>
        )}
      </p>
    </div>
  );
}
