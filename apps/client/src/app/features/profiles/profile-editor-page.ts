// Profile editor page: full profile grid + inspector + focus key editor (query
// `slot`/`mode`), action templates/ActionBuilder, app picker/hotkey recorder,
// drag/drop key swapping, folder-page slot reservation, save sequencing,
// delete-action confirmation (query `confirm`) and a CanDeactivate dirty guard.

import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  OnDestroy,
  computed,
  effect,
  inject,
  input,
  signal,
  viewChild,
} from '@angular/core';
import { Location } from '@angular/common';
import { ActivatedRoute, Router } from '@angular/router';
import type {
  ApplicationDto,
  CatalogDto_Serialize as Catalog,
  CustomActionDto_Serialize as CustomAction,
  KeyAnimationDto,
  ProfileDto_Serialize as ProfileDto,
  ProfileKeyDto_Serialize as ProfileKey,
  SystemActionDto,
  UserAccountDto,
} from '../../core/api/bindings';
import { ClientApi } from '../../core/api/client-api';
import { errorMessage } from '../../core/api/api-error';
import { ClientStore } from '../../core/state/client-store';
import { applicationIconKey } from '../../core/state/application-icons';
import { folderProfileIds } from '../../core/state/folders';
import { Banner } from '../../core/ui/banner';
import { Icon } from '../../core/ui/icon';
import { PageFrame } from '../../core/ui/page-frame';
import { Spinner } from '../../core/ui/spinner';
import { ToastService } from '../../core/ui/toast';
import { ICON_LABELS } from '../../core/ui/icons';
import { ActionBuilder } from './action-builder';
import {
  CREATE_GROUPS,
  DEFAULT_KEY_ANIMATION,
  createApplicationTemplate,
  createSystemActionTemplate,
  createTemplate,
  createTimerTemplate,
  createUserActionTemplate,
  createUserToggleTemplate,
  emptyKey,
  keyAnimationMeta,
  type CreateKind,
} from './action-model';
import {
  MAX_GRID,
  MIN_GRID,
  PROFILE_NAME_MAX,
  PROFILE_PRESETS,
  presetMatches,
} from './profile-utils';
import { DeleteActionConfirm } from './delete-action-confirm';
import { DiscardChangesConfirm } from './discard-changes-confirm';
import { KeyColorPicker } from './key-color-picker';
import { KeyIconPicker } from './key-icon-picker';
import { KeyStyleEditor } from './key-style-editor';
import {
  backgroundArtCss,
  backgroundArtRepeat,
  backgroundArtSize,
  keyAppearanceIsEmpty,
  keyStyleClasses,
  normalizeKeyAppearance,
  type KeyAppearance,
} from './key-style';
import {
  IDLE_DRAG,
  cancelPointerDrag,
  endPointerDrag,
  movePointerDrag,
  startPointerDrag,
  type DragState,
} from './profile-editor-drag';
import {
  DELETE_CONFIRM,
  buildCustomActionMap,
  buildEditorCells,
  buildResolvedActionMap,
  buildVisibleApplications,
  chooserSearchMatches,
  clearLabelsForAction,
  displayProfileForEditor,
  folderProfileId,
  folderProfileReferenced,
  folderProfileToCreate,
  initialEditorSlot,
  keyMapFor,
  parseCollapsedSections,
  planLayoutChange,
  resolveEditorSlot,
  selectDirtyActionsToSave,
  serializeCollapsedSections,
  serverActionsFor,
  sortedCustomActions,
  storedProfileForSave,
  toggleCollapsedSection,
  type AppChoiceView,
  type EditorCellView,
  type ResolvedAction,
} from './profile-editor-view';

type PreviewEffect = 'flash' | 'toggle';

const PREVIEW_REST_TRANSFORM = 'perspective(900px) rotateX(6deg) rotateY(-8deg)';
const PREVIEW_EASING = 'cubic-bezier(0.22, 0.9, 0.3, 1)';

/** Keyframe sets for the preview card, matching the six live-deck presets. */
function previewEffectFrames(
  animation: KeyAnimationDto,
  kind: PreviewEffect,
): { frames: Keyframe[]; duration: number } {
  if (animation === 'bounce') {
    return {
      frames: [
        { transform: PREVIEW_REST_TRANSFORM, filter: 'brightness(1)', offset: 0 },
        {
          transform: 'perspective(900px) rotateX(4deg) translateY(3px) scale(1.04, 0.95)',
          filter: 'brightness(1.08)',
          offset: 0.18,
        },
        {
          transform: 'perspective(900px) rotateX(-5deg) translateY(-16px) scale(0.97, 1.07)',
          filter: 'brightness(1.28)',
          offset: 0.44,
        },
        {
          transform: 'perspective(900px) rotateX(3deg) translateY(3px) scale(1.04, 0.95)',
          filter: 'brightness(1.1)',
          offset: 0.72,
        },
        {
          transform: 'perspective(900px) rotateX(1deg) translateY(-4px) scale(0.995, 1.015)',
          offset: 0.87,
        },
        { transform: PREVIEW_REST_TRANSFORM, filter: 'brightness(1)', offset: 1 },
      ],
      duration: 760,
    };
  }
  if (animation === 'flip') {
    return {
      frames: [
        { transform: 'perspective(900px) rotateX(6deg) rotateY(-8deg)', offset: 0 },
        {
          transform: 'perspective(900px) rotateX(1deg) rotateY(95deg) scale(1.04)',
          filter: 'brightness(1.25)',
          offset: 0.26,
        },
        {
          transform: 'perspective(900px) rotateX(-2deg) rotateY(180deg) scale(1.07)',
          filter: 'brightness(1.1)',
          offset: 0.48,
        },
        {
          transform: 'perspective(900px) rotateX(4deg) rotateY(275deg) scale(1.03)',
          filter: 'brightness(1.2)',
          offset: 0.72,
        },
        { transform: PREVIEW_REST_TRANSFORM, offset: 1 },
      ],
      duration: 760,
    };
  }
  if (animation === 'pulse') {
    return {
      frames: [
        { transform: PREVIEW_REST_TRANSFORM, filter: 'brightness(1) saturate(1)', offset: 0 },
        {
          transform: 'perspective(900px) rotateX(6deg) rotateY(-8deg) scale(1.11)',
          filter: 'brightness(1.35) saturate(1.25)',
          offset: 0.22,
        },
        {
          transform: 'perspective(900px) rotateX(6deg) rotateY(-8deg) scale(0.95)',
          filter: 'brightness(0.98)',
          offset: 0.42,
        },
        {
          transform: 'perspective(900px) rotateX(5deg) rotateY(-7deg) scale(1.085)',
          filter: 'brightness(1.3) saturate(1.2)',
          offset: 0.62,
        },
        {
          transform: 'perspective(900px) rotateX(6deg) rotateY(-8deg) scale(0.985)',
          filter: 'brightness(1.04)',
          offset: 0.82,
        },
        { transform: PREVIEW_REST_TRANSFORM, filter: 'brightness(1) saturate(1)', offset: 1 },
      ],
      duration: 760,
    };
  }
  if (animation === 'shine') {
    return {
      frames: [
        { transform: PREVIEW_REST_TRANSFORM, filter: 'brightness(1)', offset: 0 },
        {
          transform: 'perspective(900px) rotateX(4deg) rotateY(3deg) translateY(-3px) scale(1.035)',
          filter: 'brightness(1.5) saturate(1.2)',
          offset: 0.32,
        },
        {
          transform: 'perspective(900px) rotateX(6deg) rotateY(-8deg) scale(0.995)',
          filter: 'brightness(1.14)',
          offset: 0.68,
        },
        { transform: PREVIEW_REST_TRANSFORM, filter: 'brightness(1)', offset: 1 },
      ],
      duration: 700,
    };
  }
  if (animation === 'ripple') {
    return {
      frames: [
        { transform: PREVIEW_REST_TRANSFORM, filter: 'brightness(1)', offset: 0 },
        {
          transform: 'perspective(900px) rotateX(6deg) rotateY(-8deg) scale(0.96)',
          filter: 'brightness(1.25)',
          offset: 0.16,
        },
        {
          transform: 'perspective(900px) rotateX(6deg) rotateY(-8deg) scale(1.1)',
          filter: 'brightness(1.38)',
          offset: 0.42,
        },
        {
          transform: 'perspective(900px) rotateX(6deg) rotateY(-8deg) scale(1.025)',
          filter: 'brightness(1.1)',
          offset: 0.7,
        },
        { transform: PREVIEW_REST_TRANSFORM, filter: 'brightness(1)', offset: 1 },
      ],
      duration: 760,
    };
  }
  if (kind === 'toggle') {
    return {
      frames: [
        { transform: PREVIEW_REST_TRANSFORM, offset: 0 },
        {
          transform: 'perspective(900px) rotateX(-8deg) rotateY(8deg) translateY(-5px) scale(1.08)',
          offset: 0.35,
        },
        {
          transform: 'perspective(900px) rotateX(8deg) rotateY(-8deg) translateY(1px) scale(0.98)',
          offset: 0.7,
        },
        { transform: PREVIEW_REST_TRANSFORM, offset: 1 },
      ],
      duration: 680,
    };
  }
  return {
    frames: [
      { transform: PREVIEW_REST_TRANSFORM, filter: 'brightness(1)', offset: 0 },
      {
        transform: 'perspective(900px) rotateX(-4deg) rotateY(4deg) translateY(-6px) scale(1.1)',
        filter: 'brightness(1.45) saturate(1.25)',
        offset: 0.28,
      },
      {
        transform: 'perspective(900px) rotateX(8deg) rotateY(-8deg) translateY(2px) scale(0.97)',
        filter: 'brightness(1.08)',
        offset: 0.58,
      },
      { transform: PREVIEW_REST_TRANSFORM, filter: 'brightness(1)', offset: 1 },
    ],
    duration: 620,
  };
}

@Component({
  selector: 'app-profile-editor-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [
    PageFrame,
    ActionBuilder,
    Banner,
    Icon,
    Spinner,
    DeleteActionConfirm,
    DiscardChangesConfirm,
    KeyColorPicker,
    KeyIconPicker,
    KeyStyleEditor,
  ],
  templateUrl: './profile-editor-page.html',
  styleUrl: './profile-editor-page.css',
})
export class ProfileEditorPage implements OnDestroy {
  readonly profileId = input.required<string>();
  // Query parameters are absent (undefined) when not present in the URL; type
  // them as nullable/undefined so optional checks are safe.
  readonly slot = input<string | null | undefined>(null);
  readonly mode = input<string | null | undefined>(null);
  readonly depth = input<string | null | undefined>(null);
  readonly confirm = input<string | null | undefined>(null);
  readonly actionId = input<string | null | undefined>(null);
  /** Set to `layout` when opened from the Layout manager page. */
  readonly from = input<string | null | undefined>(null);

  protected readonly store = inject(ClientStore);
  protected readonly api = inject(ClientApi);
  protected readonly toasts = inject(ToastService);
  private readonly router = inject(Router);
  private readonly route = inject(ActivatedRoute);
  protected readonly location = inject(Location);

  protected readonly presets = PROFILE_PRESETS;
  protected readonly minGrid = MIN_GRID;
  protected readonly maxGrid = MAX_GRID;
  protected readonly nameMax = PROFILE_NAME_MAX;
  protected readonly createGroups = CREATE_GROUPS;

  protected readonly draft = signal<ProfileDto | null>(null);
  protected readonly draftActions = signal<Record<string, CustomAction>>({});
  protected readonly dirtyActionIds = signal<string[]>([]);
  protected readonly selectedSlot = signal(0);
  protected readonly drag = signal<{ from: number; over: number | null } | null>(null);

  protected readonly loading = signal(true);
  protected readonly loadError = signal<string | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly note = signal<string | null>(null);
  protected readonly busy = signal(false);
  protected readonly dirty = signal(false);
  protected readonly pendingDiscard = signal(false);
  protected readonly collapsedSections = signal<ReadonlySet<string>>(new Set());
  protected readonly chooserSearch = signal('');
  protected readonly chooserSearchActive = computed(() => this.chooserSearch().trim().length > 0);
  private readonly chooserMatches = (...values: readonly (string | null | undefined)[]): boolean =>
    chooserSearchMatches(this.chooserSearch(), ...values);
  private readonly collapsedStorageKey = 'streamdeck.keyChooser.collapsedSections';

  /** Installed apps filtered by the chooser search, with monogram + tone data. */
  protected readonly visibleApplications = computed<AppChoiceView[]>(() =>
    buildVisibleApplications(
      this.applications(),
      this.chooserSearch(),
      (application) => this.store.applicationIcons().get(applicationIconKey(application)) ?? null,
    ),
  );

  protected readonly catalog = computed<Catalog | null>(
    () => this.store.snapshot()?.catalog ?? null,
  );
  protected readonly profiles = this.store.profiles;
  protected readonly applications = this.store.applications;
  protected readonly systemActions = this.store.systemActions;
  protected readonly serverPlatform = this.store.serverPlatform;
  protected readonly serverScriptLanguages = this.store.serverScriptLanguages;
  protected readonly streamDeckSleep = computed(
    () => this.systemActions().find((action) => action.id === 'os.sleep') ?? null,
  );
  protected readonly streamDeckBrightnessUp = computed(
    () => this.systemActions().find((action) => action.id === 'os.brightness_up') ?? null,
  );
  protected readonly streamDeckBrightnessDown = computed(
    () => this.systemActions().find((action) => action.id === 'os.brightness_down') ?? null,
  );
  protected readonly visibleStreamDeckTimer = computed(() =>
    this.chooserMatches('Timer', 'Countdown timer', '5 minutes', 'Wait step'),
  );
  protected readonly visibleStreamDeckBrightnessUp = computed(() =>
    this.matchingStreamDeckAction(this.streamDeckBrightnessUp(), 'brightness up'),
  );
  protected readonly visibleStreamDeckBrightnessDown = computed(() =>
    this.matchingStreamDeckAction(this.streamDeckBrightnessDown(), 'brightness down'),
  );
  protected readonly visibleStreamDeckSleep = computed(() =>
    this.matchingStreamDeckAction(this.streamDeckSleep(), 'sleep'),
  );
  protected readonly streamDeckChoiceCount = computed(
    () =>
      (this.visibleStreamDeckTimer() ? 1 : 0) +
      (this.visibleStreamDeckBrightnessUp() ? 1 : 0) +
      (this.visibleStreamDeckBrightnessDown() ? 1 : 0) +
      (this.visibleStreamDeckSleep() ? 1 : 0),
  );
  protected readonly userAccounts = this.store.userAccounts;
  protected readonly visibleUserAccounts = computed(() =>
    this.userAccounts().filter((account) =>
      this.chooserMatches(account.name, account.sessionState, 'user account', 'signed in'),
    ),
  );
  protected readonly visibleSwitchUserToggle = computed(
    () =>
      this.userAccounts().length >= 2 &&
      this.chooserMatches(
        'Switch user',
        'One key — switches to the other signed-in account and back',
        'toggle',
      ),
  );

  protected readonly isFolderPage = computed(() =>
    folderProfileIds(this.store.customActions()).has(this.profileId()),
  );

  protected readonly folderDepth = computed(() => {
    const raw = this.depth();
    const parsed = raw == null ? 0 : Number(raw);
    return Number.isFinite(parsed) ? Math.max(0, parsed) : 0;
  });

  protected readonly reservedSlots = computed(() =>
    this.isFolderPage() ? 1 + (this.folderDepth() > 1 ? 1 : 0) : 0,
  );

  protected readonly customActionById = computed(() =>
    buildCustomActionMap(this.store.customActions(), this.draftActions()),
  );

  protected readonly actionById = computed(() =>
    buildResolvedActionMap(this.catalog()?.actions ?? [], this.customActionById()),
  );

  protected readonly selectedCustomAction = computed(() => {
    const key = this.selectedKey();
    return key?.actionId ? (this.customActionById().get(key.actionId) ?? null) : null;
  });

  protected readonly serverActions = computed(() =>
    serverActionsFor(this.catalog()?.actions ?? [], this.customActionById()),
  );

  protected readonly customList = computed(() => sortedCustomActions(this.customActionById()));

  protected readonly visibleSystemActions = computed(() =>
    this.systemActions().filter((action) =>
      this.chooserMatches(action.name, action.description, action.id),
    ),
  );
  protected readonly visibleCustomActions = computed(() =>
    this.customList().filter((action) =>
      this.chooserMatches(action.name, action.description, action.id),
    ),
  );
  protected readonly visibleServerActions = computed(() =>
    this.serverActions().filter((action) =>
      this.chooserMatches(action.name, action.description, action.id),
    ),
  );
  protected readonly visibleCreateGroups = computed(() =>
    CREATE_GROUPS.map((group) => ({
      label: group.label,
      options: group.options.filter((option) =>
        this.chooserMatches(group.label, option.label, option.kind),
      ),
    })).filter((group) => group.options.length > 0),
  );
  protected readonly chooserSearchResultCount = computed(() => {
    if (!this.chooserSearchActive()) return 0;
    return (
      this.visibleUserAccounts().length +
      (this.visibleSwitchUserToggle() ? 1 : 0) +
      this.streamDeckChoiceCount() +
      this.visibleSystemActions().length +
      this.visibleApplications().length +
      this.visibleCreateGroups().reduce((sum, group) => sum + group.options.length, 0) +
      this.visibleCustomActions().length +
      this.visibleServerActions().length
    );
  });
  protected readonly chooserSearchCountLabel = computed(() => {
    const count = this.chooserSearchResultCount();
    return `${count} ${count === 1 ? 'match' : 'matches'}`;
  });

  private matchingStreamDeckAction<T extends { name: string; description?: string | null }>(
    action: T | null,
    ...extra: readonly string[]
  ): T | null {
    if (!action) return null;
    return this.chooserMatches(action.name, action.description, ...extra) ? action : null;
  }

  protected iconLabel(name: string | null | undefined): string {
    if (!name) return '';
    return (ICON_LABELS as Readonly<Record<string, string>>)[name] ?? name;
  }

  protected readonly columns = computed(() => this.draft()?.layout.columns ?? 0);
  protected readonly rows = computed(() => this.draft()?.layout.rows ?? 0);
  protected readonly total = computed(() => this.columns() * this.rows());

  protected readonly keyMap = computed(() => keyMapFor(this.draft()?.keys));

  protected readonly selectedKey = computed(() => this.keyMap().get(this.selectedSlot()) ?? null);
  protected readonly selectedAppearance = computed(() =>
    normalizeKeyAppearance(this.selectedKey()?.appearance),
  );

  protected readonly selectedAction = computed<ResolvedAction | null>(() => {
    const key = this.selectedKey();
    return key?.actionId ? (this.actionById().get(key.actionId) ?? null) : null;
  });

  protected readonly selectedActionMissingId = computed<string | null>(() => {
    const id = this.selectedKey()?.actionId ?? null;
    if (!id) return null;
    return this.actionById().has(id) ? null : id;
  });

  protected readonly selectedInvariant = computed(() => ({
    slot: this.selectedSlot(),
    row: this.columns() > 0 ? Math.floor(this.selectedSlot() / this.columns()) + 1 : 1,
    col: this.columns() > 0 ? (this.selectedSlot() % this.columns()) + 1 : 1,
  }));

  // --- Focus key editor (query `slot`/`mode`) ------------------------------

  protected readonly focusSlotRaw = computed(() => {
    const raw = this.slot();
    if (raw == null || raw.trim() === '') return null;
    const value = Number(raw);
    return Number.isFinite(value) ? Math.max(0, Math.floor(value)) : null;
  });

  protected readonly keyEditorOpen = computed(() => this.focusSlotRaw() !== null);

  protected readonly effectiveFocusSlot = computed(() => {
    const raw = this.focusSlotRaw() ?? this.selectedSlot();
    const slots = this.total();
    if (slots <= 0) return 0;
    return resolveEditorSlot(raw, slots, this.isFolderPage(), this.reservedSlots());
  });

  protected readonly focusKey = computed(
    () => this.keyMap().get(this.effectiveFocusSlot()) ?? null,
  );

  protected readonly focusAction = computed<ResolvedAction | null>(() => {
    const key = this.focusKey();
    return key?.actionId ? (this.actionById().get(key.actionId) ?? null) : null;
  });

  protected readonly focusCustomAction = computed(() => {
    const key = this.focusKey();
    return key?.actionId ? (this.customActionById().get(key.actionId) ?? null) : null;
  });

  protected readonly keyEditorSubtitle = computed(() => {
    const profileName = this.draft()?.name;
    return `Slot ${this.effectiveFocusSlot() + 1}${profileName ? ` · ${profileName}` : ''}`;
  });

  protected readonly keyPreview = computed(() => {
    const key = this.focusKey();
    const action = this.focusAction();
    return {
      label: key?.label ?? action?.name ?? 'No action',
      icon: key?.icon ?? action?.icon ?? 'plus',
      color: key?.color ?? action?.color ?? null,
    };
  });

  protected readonly previewFeedback = computed(() => this.focusAction()?.feedback ?? 'momentary');
  protected readonly focusAppearance = computed(() =>
    normalizeKeyAppearance(this.focusKey()?.appearance),
  );
  protected readonly previewAnimation = computed<KeyAnimationDto>(
    () => this.focusCustomAction()?.animation ?? DEFAULT_KEY_ANIMATION,
  );
  protected readonly previewAnimationMeta = computed(() =>
    keyAnimationMeta(this.previewAnimation()),
  );
  protected readonly previewLit = signal(false);
  protected readonly previewFlashing = signal(false);
  protected readonly previewHint = computed(() => {
    if (!this.focusAction()) return 'This is how the key will look on your deck.';
    if (this.previewFeedback() === 'none') {
      return 'No feedback is selected — the key will not flash, show a badge, or stay lit.';
    }
    return this.previewFeedback() === 'toggle'
      ? 'Toggle (stays lit) is selected — press the preview to switch its lit state.'
      : 'Momentary (flash only) is selected — press the preview to replay the flash.';
  });
  protected readonly previewAriaLabel = computed(() => {
    const name = this.focusAction()?.name ?? 'Unassigned key';
    const animation = this.previewAnimationMeta().label;
    if (this.previewFeedback() === 'toggle') {
      return `Preview ${name} with Toggle feedback and ${animation} animation. It is currently ${
        this.previewLit() ? 'lit' : 'unlit'
      }. Press to switch.`;
    }
    if (this.previewFeedback() === 'none') {
      return `Preview ${name} with no feedback and ${animation} animation. Press to replay it.`;
    }
    return `Preview ${name} with Momentary feedback and ${animation} animation. Press to replay it.`;
  });
  protected readonly previewClasses = computed(() =>
    [
      'key-editor-preview',
      this.previewFeedback() === 'toggle' ? 'is-toggle' : '',
      this.previewFeedback() === 'toggle' && this.previewLit() ? 'is-lit' : '',
      this.previewFlashing() ? 'is-flashing' : '',
      keyStyleClasses(this.focusAppearance()),
    ]
      .filter(Boolean)
      .join(' '),
  );
  protected readonly previewArtCss = computed(() =>
    backgroundArtCss(this.focusAppearance().backgroundImage),
  );
  protected readonly previewArtSize = computed(() =>
    backgroundArtSize(this.focusAppearance().backgroundImage),
  );
  protected readonly previewArtRepeat = computed(() =>
    backgroundArtRepeat(this.focusAppearance().backgroundImage),
  );
  protected readonly focusKeyHasAppearance = computed(() => {
    const key = this.focusKey();
    return (
      key !== null &&
      (key.icon !== null || key.color !== null || !keyAppearanceIsEmpty(key.appearance))
    );
  });

  protected readonly effectiveKeyMode = computed<'chooser' | 'edit'>(() =>
    this.mode() !== 'chooser' && this.focusKey() ? 'edit' : 'chooser',
  );

  protected readonly deleteConfirmOpen = computed(() => this.confirm() === DELETE_CONFIRM);

  protected readonly pendingDeleteAction = computed(() => {
    const id = this.actionId();
    return id ? (this.customActionById().get(id) ?? null) : null;
  });

  protected readonly grid = viewChild<ElementRef<HTMLDivElement>>('editorGrid');
  private readonly previewKey = viewChild<ElementRef<HTMLButtonElement>>('previewKey');
  private readonly chooserSearchInput =
    viewChild<ElementRef<HTMLInputElement>>('chooserSearchInput');

  protected readonly cells = computed<readonly EditorCellView[]>(() =>
    buildEditorCells({
      profile: this.draft(),
      folderPage: this.isFolderPage(),
      folderDepth: this.folderDepth(),
      reservedSlots: this.reservedSlots(),
      selectedSlot: this.selectedSlot(),
      drag: this.drag(),
      keyMap: this.keyMap(),
      actionById: this.actionById(),
      hasCatalog: Boolean(this.catalog()),
    }),
  );

  private dragState: DragState = IDLE_DRAG;
  /** Swallow the click synthesized right after a completed drag. */
  private clickGate: 'open' | 'swallow-next' = 'open';
  /** Dirty-guard navigation state (`blocked-by-guard` records a canceled popstate). */
  private leaveState: 'editing' | 'allow-leave' | 'blocked-by-guard' = 'editing';
  private loadedProfileId: string | null = null;
  private previewActionId: string | null = null;
  private previewFlashTimer: ReturnType<typeof setTimeout> | null = null;

  constructor() {
    this.collapsedSections.set(this.loadCollapsedSections());
    // Load once per profileId; query-param changes (focus key/confirm) do not
    // reload the draft.
    effect(() => {
      const id = this.profileId();
      if (id === this.loadedProfileId) return;
      this.loadedProfileId = id;
      void this.load(id);
    });

    // Keep the selected slot in sync when the focus slot query changes.
    effect(() => {
      const raw = this.focusSlotRaw();
      if (raw === null) return;
      const slots = this.total();
      if (slots <= 0) return;
      const wanted = resolveEditorSlot(raw, slots, this.isFolderPage(), this.reservedSlots());
      if (wanted !== this.selectedSlot()) this.selectedSlot.set(wanted);
    });

    // A fresh chooser starts with an empty search and the full option list.
    effect(() => {
      if (this.effectiveKeyMode() !== 'chooser' || !this.keyEditorOpen()) {
        this.chooserSearch.set('');
      }
    });

    // On desktop, start typing in the header search as soon as New key opens.
    // Touch devices skip this so the on-screen keyboard does not pop up.
    effect((onCleanup) => {
      if (this.effectiveKeyMode() !== 'chooser' || !this.keyEditorOpen()) return;
      if (typeof window === 'undefined' || typeof window.matchMedia !== 'function') return;
      if (!window.matchMedia('(pointer: fine)').matches) return;
      const timer = setTimeout(() => {
        const input = this.chooserSearchInput()?.nativeElement;
        if (input && document.activeElement !== input) input.focus();
      }, 60);
      onCleanup(() => clearTimeout(timer));
    });

    // A newly opened key starts from its effective feedback state. Feedback
    // changes while editing are handled in updateDraftAction so the preview
    // animation can play immediately.
    effect(() => {
      const action = this.focusAction();
      if (!this.keyEditorOpen() || !action) {
        this.previewActionId = null;
        this.previewLit.set(false);
        return;
      }
      if (action.id !== this.previewActionId) {
        this.previewActionId = action.id;
        this.previewLit.set(
          action.feedback === 'toggle' && (this.focusCustomAction()?.initialActive ?? false),
        );
      }
    });
  }

  private async load(id: string): Promise<void> {
    this.loading.set(true);
    this.loadError.set(null);
    this.error.set(null);
    this.note.set(null);
    this.dirty.set(false);
    this.pendingDiscard.set(false);
    this.draftActions.set({});
    this.dirtyActionIds.set([]);
    this.draft.set(null);
    try {
      const loaded = await this.api.getProfile(id);
      if (id !== this.profileId()) return;
      const folderPage = this.isFolderPage();
      const reserved = this.reservedSlots();
      const display = displayProfileForEditor(loaded, folderPage, reserved);
      this.draft.set(display);
      this.selectedSlot.set(
        initialEditorSlot({
          focusSlot: this.focusSlotRaw(),
          keys: display.keys,
          total: display.layout.columns * display.layout.rows,
          folderPage,
          reservedSlots: reserved,
        }),
      );
    } catch (error) {
      if (id === this.profileId()) {
        this.loadError.set(errorMessage(error));
      }
    } finally {
      if (id === this.profileId()) this.loading.set(false);
    }
  }

  // --- Draft mutation -------------------------------------------------------

  private updateDraft(patch: Partial<ProfileDto>): void {
    this.draft.update((current) => (current ? { ...current, ...patch } : current));
    this.dirty.set(true);
    this.error.set(null);
  }

  protected updateName(event: Event): void {
    this.updateDraft({ name: valueOf(event) });
  }

  private toStoredProfile(next: ProfileDto): ProfileDto {
    return storedProfileForSave(next, this.isFolderPage(), this.reservedSlots());
  }

  private putKey(slot: number, key: ProfileKey | null): void {
    if (this.isFolderPage() && slot < this.reservedSlots()) return;
    this.draft.update((current) => {
      if (!current) return current;
      const keys = current.keys.filter((item) => item.slot !== slot);
      if (key) keys.push({ ...key, slot });
      keys.sort((a, b) => a.slot - b.slot);
      return { ...current, keys };
    });
    this.dirty.set(true);
    this.error.set(null);
  }

  private patchKey(slot: number, patch: Partial<ProfileKey>): void {
    const existing = this.keyMap().get(slot) ?? emptyKey(slot);
    const next: ProfileKey = { ...existing, ...patch, slot };
    if (next.actionId === null && next.label === null) {
      this.putKey(slot, null);
    } else {
      this.putKey(slot, next);
    }
  }

  protected setKeyIcon(slot: number, icon: string | null): void {
    this.patchKey(slot, { icon });
  }

  protected setKeyColor(slot: number, color: string | null): void {
    this.patchKey(slot, { color });
  }

  protected setKeyAppearance(slot: number, appearance: KeyAppearance): void {
    this.patchKey(slot, {
      appearance: keyAppearanceIsEmpty(appearance) ? undefined : appearance,
    });
  }

  protected resetKeyAppearance(slot: number): void {
    this.patchKey(slot, { icon: null, color: null, appearance: undefined });
  }

  protected setAction(slot: number, event: Event): void {
    const value = valueOf(event);
    if (value === '__empty__') {
      this.putKey(slot, null);
      return;
    }
    const existing = this.keyMap().get(slot) ?? emptyKey(slot);
    if (value.startsWith('__new_') && value.endsWith('__')) {
      const kind = value.slice('__new_'.length, -'__'.length) as CreateKind;
      this.bindNewAction(slot, kind, existing);
      return;
    }
    this.putKey(slot, { ...existing, actionId: value });
  }

  private bindNewAction(
    slot: number,
    kind: CreateKind,
    existing: ProfileKey = emptyKey(slot),
  ): void {
    if (!this.catalog()) {
      this.error.set('Connect to a PC to create custom actions.');
      return;
    }
    const template = createTemplate(
      kind,
      this.profiles(),
      this.serverPlatform(),
      this.serverScriptLanguages(),
    );
    if (!template) {
      this.error.set('Create at least one profile before adding a switch-profile action.');
      return;
    }
    this.addDraftAction(template);
    this.putKey(slot, { ...existing, actionId: template.id });
  }

  protected chooseCreate(kind: CreateKind): void {
    const slot = this.effectiveFocusSlot();
    if (!this.catalog()) {
      this.error.set('Connect to a PC to create actions.');
      return;
    }
    const template = createTemplate(
      kind,
      this.profiles(),
      this.serverPlatform(),
      this.serverScriptLanguages(),
    );
    if (!template) {
      this.error.set('Create at least one profile before adding a switch-profile action.');
      return;
    }
    this.addDraftAction(template);
    this.putKey(slot, { slot, actionId: template.id, label: null, icon: null, color: null });
    this.setKeyEditorMode('edit');
    this.error.set(null);
  }

  protected chooseExisting(actionId: string): void {
    const slot = this.effectiveFocusSlot();
    this.putKey(slot, { slot, actionId, label: null, icon: null, color: null });
    this.setKeyEditorMode('edit');
    this.error.set(null);
  }

  /** Create a Launch action for an application reported by the server's OS scan. */
  protected chooseApplication(application: ApplicationDto): void {
    if (!this.catalog()) {
      this.error.set('Connect to a PC to create application actions.');
      return;
    }
    const slot = this.effectiveFocusSlot();
    const template = createApplicationTemplate(application);
    this.addDraftAction(template);
    this.putKey(slot, {
      slot,
      actionId: template.id,
      label: null,
      icon: null,
      color: null,
    });
    this.setKeyEditorMode('edit');
    this.error.set(null);
  }

  /**
   * Create a password-less session-switch key for an account that is already
   * signed in to Windows. Switching never signs out the current user.
   */
  protected useUserAccount(account: UserAccountDto): void {
    if (this.busy() || !this.catalog()) {
      if (!this.catalog()) this.error.set('Connect to a PC to create account actions.');
      return;
    }
    const slot = this.effectiveFocusSlot();
    const template = createUserActionTemplate(account);
    this.addDraftAction(template);
    this.putKey(slot, {
      slot,
      actionId: template.id,
      label: null,
      icon: null,
      color: null,
    });
    this.setKeyEditorMode('edit');
    this.error.set(null);
  }

  /** Create a one-key toggle that switches to the other signed-in account. */
  protected useUserToggle(): void {
    if (this.busy() || !this.catalog()) {
      if (!this.catalog()) this.error.set('Connect to a PC to create account actions.');
      return;
    }
    const slot = this.effectiveFocusSlot();
    const template = createUserToggleTemplate();
    this.addDraftAction(template);
    this.putKey(slot, {
      slot,
      actionId: template.id,
      label: null,
      icon: null,
      color: null,
    });
    this.setKeyEditorMode('edit');
    this.error.set(null);
  }

  /** Create a Launch action from an OS-level descriptor sent by the server. */
  protected chooseSystemAction(action: SystemActionDto): void {
    if (!this.catalog()) {
      this.error.set('Connect to a PC to create OS actions.');
      return;
    }
    const slot = this.effectiveFocusSlot();
    const template = createSystemActionTemplate(action);
    this.addDraftAction(template);
    this.putKey(slot, {
      slot,
      actionId: template.id,
      label: null,
      icon: null,
      color: null,
    });
    this.setKeyEditorMode('edit');
    this.error.set(null);
  }

  /** Built-in Stream Deck-style countdown timer using the existing Wait step. */
  protected chooseStreamDeckTimer(): void {
    if (this.busy() || !this.catalog()) {
      if (!this.catalog()) this.error.set('Connect to a PC to create a timer.');
      return;
    }
    const slot = this.effectiveFocusSlot();
    const template = createTimerTemplate();
    this.addDraftAction(template);
    this.putKey(slot, {
      slot,
      actionId: template.id,
      label: null,
      icon: null,
      color: null,
    });
    this.setKeyEditorMode('edit');
    this.error.set(null);
  }

  /** Visual hint: shutdown/restart/sign-out read as destructive. */
  protected systemActionColor(action: SystemActionDto): string | null {
    return action.id === 'os.shutdown' ||
      action.id === 'os.restart' ||
      action.id === 'os.sign_out' ||
      action.id === 'os.log_out'
      ? 'var(--danger-text)'
      : null;
  }

  protected onChooserSearch(event: Event): void {
    this.chooserSearch.set((event.target as HTMLInputElement).value);
  }

  protected clearChooserSearch(): void {
    this.chooserSearch.set('');
  }

  protected onChooserSearchKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape' && this.chooserSearch()) {
      event.preventDefault();
      event.stopPropagation();
      this.clearChooserSearch();
    }
  }

  protected isCollapsed(sectionId: string): boolean {
    return this.collapsedSections().has(sectionId);
  }

  protected isChooserSectionOpen(sectionId: string): boolean {
    return this.chooserSearchActive() || !this.isCollapsed(sectionId);
  }

  protected toggleSection(sectionId: string): void {
    if (this.chooserSearchActive()) return;
    this.collapsedSections.update((current) => {
      const next = toggleCollapsedSection(current, sectionId);
      this.persistCollapsedSections(next);
      return next;
    });
  }

  private loadCollapsedSections(): ReadonlySet<string> {
    try {
      return parseCollapsedSections(localStorage.getItem(this.collapsedStorageKey));
    } catch {
      // Private mode / storage unavailable: start with all categories open.
      return new Set();
    }
  }

  private persistCollapsedSections(sections: ReadonlySet<string>): void {
    try {
      localStorage.setItem(this.collapsedStorageKey, serializeCollapsedSections(sections));
    } catch {
      // Storage may be unavailable; collapse state is a convenience only.
    }
  }

  private addDraftAction(action: CustomAction): void {
    this.draftActions.update((current) => ({ ...current, [action.id]: action }));
    this.dirtyActionIds.update((ids) => (ids.includes(action.id) ? ids : [...ids, action.id]));
    this.dirty.set(true);
    this.error.set(null);
  }

  protected updateDraftAction(next: CustomAction): void {
    const previous = this.keyEditorOpen() ? this.focusCustomAction() : null;
    const previousAnimation = previous?.animation ?? 'classic';
    const nextAnimation = next.animation ?? 'classic';
    this.draftActions.update((current) => ({ ...current, [next.id]: next }));
    this.dirtyActionIds.update((ids) => (ids.includes(next.id) ? ids : [...ids, next.id]));
    this.dirty.set(true);
    this.error.set(null);

    if (previous?.id === next.id) {
      if (previous.feedback !== next.feedback) {
        this.previewLit.set(next.feedback === 'toggle');
        if (next.feedback === 'none') {
          this.previewFlashing.set(false);
          if (this.previewFlashTimer !== null) {
            clearTimeout(this.previewFlashTimer);
            this.previewFlashTimer = null;
          }
        } else {
          this.playPreviewEffect(next.feedback === 'toggle' ? 'toggle' : 'flash');
        }
      } else if (previousAnimation !== nextAnimation) {
        if (next.feedback === 'toggle') this.previewLit.set(true);
        this.playPreviewEffect(next.feedback === 'toggle' ? 'toggle' : 'flash');
      } else if (next.feedback === 'toggle' && previous.initialActive !== next.initialActive) {
        this.previewLit.set(next.initialActive);
        this.playPreviewEffect('toggle');
      }
    }
  }

  protected previewFeedbackClicked(): void {
    if (this.previewFeedback() === 'toggle') {
      this.previewLit.update((lit) => !lit);
      this.playPreviewEffect('toggle');
      return;
    }
    if (this.previewFeedback() === 'none') this.previewLit.set(false);
    this.playPreviewEffect('flash');
  }

  private playPreviewEffect(kind: 'flash' | 'toggle'): void {
    if (this.previewAnimation() === 'none') {
      this.previewFlashing.set(false);
      if (this.previewFlashTimer !== null) {
        clearTimeout(this.previewFlashTimer);
        this.previewFlashTimer = null;
      }
      return;
    }
    if (this.previewFeedback() === 'none') {
      this.previewFlashing.set(false);
      if (this.previewFlashTimer !== null) {
        clearTimeout(this.previewFlashTimer);
        this.previewFlashTimer = null;
      }
    } else {
      this.previewFlashing.set(true);
      if (this.previewFlashTimer !== null) clearTimeout(this.previewFlashTimer);
      this.previewFlashTimer = setTimeout(() => {
        this.previewFlashing.set(false);
        this.previewFlashTimer = null;
      }, 800);
    }

    const element = this.previewKey()?.nativeElement;
    if (
      !element ||
      typeof element.animate !== 'function' ||
      (typeof window.matchMedia === 'function' &&
        window.matchMedia('(prefers-reduced-motion: reduce)').matches)
    ) {
      return;
    }
    const effect = previewEffectFrames(this.previewAnimation(), kind);
    element.animate(effect.frames, { duration: effect.duration, easing: PREVIEW_EASING });
  }

  ngOnDestroy(): void {
    if (this.previewFlashTimer !== null) clearTimeout(this.previewFlashTimer);
  }

  protected applyPickedApplication(next: CustomAction): void {
    this.updateDraftAction(next);
    this.clearLabelsFor(next.id);
    this.dirty.set(true);
  }

  private clearLabelsFor(actionId: string): void {
    this.draft.update((current) => (current ? clearLabelsForAction(current, actionId) : current));
  }

  // --- Layout ---------------------------------------------------------------

  protected applyLayout(nextColumns: number, nextRows: number): void {
    const plan = planLayoutChange({
      keys: this.draft()?.keys ?? [],
      nextColumns,
      nextRows,
      selectedSlot: this.selectedSlot(),
      folderPage: this.isFolderPage(),
      reservedSlots: this.reservedSlots(),
    });
    if (!plan.ok) {
      this.error.set(plan.error);
      return;
    }
    const current = this.draft();
    if (!current) return;
    this.updateDraft({
      layout: { columns: plan.columns, rows: plan.rows },
      keys: plan.keys,
    });
    this.error.set(null);
    this.note.set(plan.note);
    this.selectedSlot.set(plan.selectedSlot);
  }

  protected presetSelected(columns: number, rows: number): boolean {
    return presetMatches(this.columns(), this.rows(), columns, rows);
  }

  protected onColumnsInput(event: Event): void {
    this.applyLayout(Number(valueOf(event)) || 1, this.rows());
  }

  protected onRowsInput(event: Event): void {
    this.applyLayout(this.columns(), Number(valueOf(event)) || 1);
  }

  // --- Drag and drop --------------------------------------------------------

  private slotAtPoint(x: number, y: number): number | null {
    const grid = this.grid()?.nativeElement;
    if (!grid) return null;
    const cells = grid.querySelectorAll<HTMLElement>('button.editor-cell[data-slot]');
    for (const cell of cells) {
      if (cell.dataset['reserved'] === 'true') continue;
      const rect = cell.getBoundingClientRect();
      if (x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom) {
        return Number(cell.dataset['slot']);
      }
    }
    return null;
  }

  private moveKey(from: number, to: number): void {
    if (from === to) return;
    if (this.isFolderPage() && (from < this.reservedSlots() || to < this.reservedSlots())) {
      return;
    }
    this.draft.update((current) => {
      if (!current) return current;
      const map = new Map(current.keys.map((key) => [key.slot, key]));
      const source = map.get(from);
      if (!source) return current;
      const target = map.get(to);
      map.delete(from);
      map.delete(to);
      map.set(to, { ...source, slot: to });
      if (target) map.set(from, { ...target, slot: from });
      return {
        ...current,
        keys: [...map.values()].sort((left, right) => left.slot - right.slot),
      };
    });
    this.selectedSlot.set(to);
    this.dirty.set(true);
    this.error.set(null);
  }

  protected onCellPointerDown(event: PointerEvent, slot: number): void {
    if (this.isFolderPage() && slot < this.reservedSlots()) return;
    if (!this.keyMap().has(slot)) return;
    if (event.pointerType === 'mouse' && event.button !== 0) return;
    this.dragState = startPointerDrag(slot, event);
    try {
      (event.currentTarget as HTMLElement | null)?.setPointerCapture(event.pointerId);
    } catch {
      // Synthetic/unsupported pointer capture: pointer events still arrive on
      // the source button, so dragging still works.
    }
  }

  protected onCellPointerMove(event: PointerEvent): void {
    const outcome = movePointerDrag(this.dragState, event, (x, y) => this.slotAtPoint(x, y));
    this.dragState = outcome.state;
    if (!outcome.dragging || outcome.state.phase !== 'dragging') return;
    event.preventDefault();
    const current = this.drag();
    if (!current || current.over !== outcome.over) {
      this.drag.set({ from: outcome.state.from, over: outcome.over });
    }
  }

  protected onCellPointerUp(event: PointerEvent): void {
    const outcome = endPointerDrag(this.dragState, event, (x, y) => this.slotAtPoint(x, y));
    if (!outcome.handled) return;
    this.dragState = outcome.state;
    try {
      (event.currentTarget as HTMLElement | null)?.releasePointerCapture(event.pointerId);
    } catch {
      // ignore
    }
    this.drag.set(null);
    if (!outcome.wasDragging) return;
    this.clickGate = 'swallow-next';
    setTimeout(() => {
      this.clickGate = 'open';
    }, 250);
    if (outcome.dropped) {
      this.moveKey(outcome.dropped.from, outcome.dropped.to);
    }
  }

  protected onCellPointerCancel(event: PointerEvent): void {
    const next = cancelPointerDrag(this.dragState, event.pointerId);
    if (next !== this.dragState) {
      this.dragState = next;
      this.drag.set(null);
    }
  }

  protected selectCell(slot: number): void {
    if (this.clickGate === 'swallow-next') {
      this.clickGate = 'open';
      return;
    }
    if (this.isFolderPage() && slot < this.reservedSlots()) return;
    this.selectedSlot.set(slot);
  }

  // --- Save / delete / navigation ------------------------------------------

  protected async save(): Promise<void> {
    const profile = this.draft();
    if (!profile || this.busy()) return;
    this.error.set(null);
    if (!profile.name.trim()) {
      this.error.set('Give the profile a name.');
      return;
    }
    const columns = profile.layout.columns;
    const rows = profile.layout.rows;
    const total = columns * rows;
    for (const key of profile.keys) {
      if (key.slot >= total) {
        this.error.set(`Slot ${key.slot + 1} is outside the ${columns}×${rows} grid.`);
        return;
      }
    }
    if (this.isFolderPage() && profile.keys.some((key) => key.slot < this.reservedSlots())) {
      this.error.set(
        this.folderDepth() > 1
          ? 'Slots 1 and 2 are reserved for the fixed Back and Home keys in nested folders. Use slot 3 or later.'
          : 'Slot 1 is reserved for the fixed Back key in folder pages. Use slot 2 or later.',
      );
      return;
    }

    // Save authored actions first (the server compiles them and broadcasts the
    // new catalog), then persist the profile that binds them.
    const actionsToSave = selectDirtyActionsToSave(
      this.dirtyActionIds(),
      this.draftActions(),
      profile.keys,
    );

    this.busy.set(true);
    try {
      // Folder actions reference a folder page profile. Create that page first
      // (empty; Back/Home are rendered by clients, never stored), so the server
      // can validate the folder target when compiling the action.
      const existingProfileIds = new Set(this.profiles().map((entry) => entry.id));
      for (const action of actionsToSave) {
        const folderProfile = folderProfileToCreate(action, profile, existingProfileIds);
        if (folderProfile) {
          await this.api.saveProfile(folderProfile);
        }
      }
      const storedProfile = this.toStoredProfile(profile);
      for (const action of actionsToSave) {
        try {
          await this.api.saveCustomAction(action);
        } catch (error) {
          throw new Error(`Action “${action.name}”: ${errorMessage(error)}`);
        }
      }
      await this.api.saveProfile(storedProfile);
      await this.store.refresh(true);
      this.dirty.set(false);
      this.toasts.show('success', `Saved “${profile.name}”.`);
      this.leaveAfterSave();
    } catch (error) {
      this.error.set(errorMessage(error));
    } finally {
      this.busy.set(false);
    }
  }

  private leaveAfterSave(): void {
    if (this.keyEditorOpen()) {
      this.closeKeyEditor();
    } else {
      this.leaveEditor();
    }
  }

  protected async removeKeyAndClose(): Promise<void> {
    const profile = this.draft();
    if (!profile || this.busy()) return;
    const slot = this.effectiveFocusSlot();
    const nextProfile: ProfileDto = {
      ...profile,
      keys: profile.keys.filter((key) => key.slot !== slot),
    };
    this.busy.set(true);
    this.error.set(null);
    try {
      await this.api.saveProfile(this.toStoredProfile(nextProfile));
      this.draft.set(nextProfile);
      await this.store.refresh(true);
      this.toasts.show('success', 'Key removed.');
      this.closeKeyEditor();
    } catch (error) {
      this.error.set(errorMessage(error));
    } finally {
      this.busy.set(false);
    }
  }

  protected askDeleteAction(action: CustomAction): void {
    void this.router.navigate([], {
      relativeTo: this.route,
      queryParams: { confirm: DELETE_CONFIRM, actionId: action.id },
      queryParamsHandling: 'merge',
    });
  }

  protected cancelDeleteConfirm(): void {
    if (window.history.length > 1) {
      this.location.back();
    } else {
      void this.router.navigate([], {
        relativeTo: this.route,
        queryParams: { confirm: null, actionId: null },
        queryParamsHandling: 'merge',
        replaceUrl: true,
      });
    }
  }

  protected async confirmDeleteAction(): Promise<void> {
    const action = this.pendingDeleteAction();
    if (!action || this.busy()) return;
    const closeAfter = this.keyEditorOpen();
    this.busy.set(true);
    this.error.set(null);
    try {
      await this.api.deleteCustomAction(action.id);
      const current = this.draft();
      if (!current) return;
      const nextProfile: ProfileDto = {
        ...current,
        keys: current.keys.filter((key) => key.actionId !== action.id),
      };
      this.draft.set(nextProfile);
      const drafts = { ...this.draftActions() };
      delete drafts[action.id];
      this.draftActions.set(drafts);
      this.dirtyActionIds.update((ids) => ids.filter((id) => id !== action.id));
      await this.api.saveProfile(this.toStoredProfile(nextProfile));

      const folderId = folderProfileId(action);
      if (folderId && folderId !== current.id) {
        const remaining = [...this.store.customActions(), ...Object.values(drafts)].filter(
          (entry) => entry.id !== action.id,
        );
        if (!folderProfileReferenced(remaining, folderId)) {
          try {
            await this.api.deleteProfile(folderId);
          } catch {
            // Page may already be gone or be the last profile; the action is
            // still deleted and the page is unreferenced/hidden.
          }
        }
      }
      await this.store.refresh(true);
      this.dirty.set(false);
      this.toasts.show('success', `Deleted “${action.name}”.`);
      if (closeAfter) {
        if (this.from() === 'layout') {
          void this.router.navigate(['/profiles', this.profileId(), 'layout'], {
            replaceUrl: true,
          });
        } else if (this.depth() != null && window.history.length > 2) {
          this.location.historyGo(-2);
        } else {
          void this.router.navigateByUrl('/profiles');
        }
      } else {
        void this.router.navigate([], {
          relativeTo: this.route,
          queryParams: { confirm: null, actionId: null },
          queryParamsHandling: 'merge',
          replaceUrl: true,
        });
      }
    } catch (error) {
      this.error.set(errorMessage(error));
    } finally {
      this.busy.set(false);
    }
  }

  protected setKeyEditorMode(mode: 'chooser' | 'edit'): void {
    void this.router.navigate([], {
      relativeTo: this.route,
      queryParams: { mode },
      queryParamsHandling: 'merge',
      replaceUrl: true,
    });
  }

  /**
   * Close button / Cancel in the key editor. Dirty drafts prompt first without
   * consuming a history pop (a guard-canceled back makes back() unreliable).
   */
  protected requestCloseKeyEditor(): void {
    if (this.busy()) return;
    if (this.dirty()) {
      this.pendingDiscard.set(true);
      return;
    }
    this.closeKeyEditor();
  }

  protected closeKeyEditor(): void {
    if ((this.depth() != null || this.from() === 'layout') && window.history.length > 1) {
      this.location.back();
    } else if (this.from() === 'layout') {
      void this.router.navigate(['/profiles', this.profileId(), 'layout'], {
        replaceUrl: true,
      });
    } else {
      void this.router.navigate([], {
        relativeTo: this.route,
        queryParams: { slot: null, mode: null },
        queryParamsHandling: 'merge',
        replaceUrl: true,
      });
    }
  }

  protected requestClose(): void {
    if (this.busy()) return;
    if (this.dirty()) {
      this.pendingDiscard.set(true);
      return;
    }
    this.leaveEditor();
  }

  protected cancelDiscard(): void {
    this.pendingDiscard.set(false);
  }

  protected confirmDiscard(): void {
    this.pendingDiscard.set(false);
    // The CanDeactivate guard must allow the navigation triggered below.
    const blockedByGuard = this.leaveState === 'blocked-by-guard';
    this.leaveState = 'allow-leave';
    // A blocked browser/hardware back already consumed the history pop; using
    // back() again here is unreliable in the WebView, so navigate explicitly.
    if (blockedByGuard) {
      this.leaveDeterministically();
    } else if (window.history.length > 1) {
      this.location.back();
    } else {
      this.leaveDeterministically();
    }
  }

  /** Explicit destination used when history back is unavailable or was blocked. */
  private leaveDeterministically(): void {
    const fromLayout = this.from() === 'layout';
    if (this.keyEditorOpen()) {
      if (fromLayout) {
        void this.router.navigate(['/profiles', this.profileId(), 'layout'], {
          replaceUrl: true,
        });
        return;
      }
      const folder = this.route.snapshot?.queryParamMap?.getAll('folder') ?? [];
      void this.router.navigate(['/deck'], {
        queryParams: folder.length > 0 ? { folder } : {},
        replaceUrl: true,
      });
    } else if (fromLayout) {
      void this.router.navigate(['/profiles', this.profileId(), 'layout'], {
        replaceUrl: true,
      });
    } else {
      void this.router.navigateByUrl('/profiles', { replaceUrl: true });
    }
  }

  protected leaveEditor(): void {
    if (window.history.length > 1) {
      this.location.back();
    } else {
      void this.router.navigateByUrl('/profiles');
    }
  }

  /** Called by the dirty CanDeactivate guard (including Android hardware back). */
  canDeactivate(): boolean {
    if (this.busy()) return false;
    if (this.leaveState === 'allow-leave') return true;
    if (this.dirty()) {
      // Browser/hardware back: Angular cancels this popstate, so remember that
      // confirmDiscard must leave via an explicit route instead of back().
      this.leaveState = 'blocked-by-guard';
      this.pendingDiscard.set(true);
      return false;
    }
    return true;
  }
}

function valueOf(event: Event): string {
  return (
    (event.target as HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement | null)?.value ?? ''
  );
}
