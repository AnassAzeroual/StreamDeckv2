// Profile editor page: full profile grid + inspector + focus key editor (query
// `slot`/`mode`), action templates/ActionBuilder, app picker/hotkey recorder,
// drag/drop key swapping, folder-page slot reservation, save sequencing,
// delete-action confirmation (query `confirm`) and a CanDeactivate dirty guard.

import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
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
  FeedbackModeDto,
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
import { ICON_LABELS, ICON_NAMES } from '../../core/ui/icons';
import { ActionBuilder } from './action-builder';
import {
  COLOR_SWATCHES,
  CREATE_GROUPS,
  PRESETS,
  createApplicationTemplate,
  createSystemActionTemplate,
  createTemplate,
  createUserActionTemplate,
  emptyKey,
  type CreateKind,
} from './action-model';

interface ResolvedAction {
  readonly id: string;
  readonly name: string;
  readonly description: string | null;
  readonly icon: string;
  readonly color: string | null;
  readonly feedback: FeedbackModeDto;
  readonly enabled: boolean;
}

interface EditorCellView {
  readonly slot: number;
  readonly reserved: boolean;
  readonly isHome: boolean;
  readonly key: ProfileKey | null;
  readonly label: string;
  readonly icon: string;
  readonly color: string | null;
  readonly unavailable: boolean;
  readonly classes: string;
  readonly aria: string;
}

interface AppChoiceView {
  readonly application: ApplicationDto;
  readonly trackKey: string;
  readonly initials: string;
  readonly hue: number;
  readonly title: string;
  /** Extracted app icon data URL, or null to show the monogram fallback. */
  readonly icon: string | null;
}

const DELETE_CONFIRM = 'delete-action';

function applicationInitials(name: string): string {
  const words = name.trim().split(/[\s\-_./|]+/).filter(Boolean);
  if (words.length === 0) return '?';
  if (words.length === 1) return Array.from(words[0] ?? '').slice(0, 2).join('').toUpperCase();
  const first = Array.from(words[0] ?? '')[0] ?? '';
  const second = Array.from(words[1] ?? '')[0] ?? '';
  return (first + second).toUpperCase();
}

function applicationHue(value: string): number {
  let hash = 0;
  for (const char of value) {
    hash = (hash * 31 + (char.codePointAt(0) ?? 0)) >>> 0;
  }
  return hash % 360;
}

@Component({
  selector: 'app-profile-editor-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [PageFrame, ActionBuilder, Banner, Icon, Spinner],
  templateUrl: './profile-editor-page.html',
  styleUrl: './profile-editor-page.css',
})
export class ProfileEditorPage {
  readonly profileId = input.required<string>();
  // Query parameters are absent (undefined) when not present in the URL; type
  // them as nullable/undefined so optional checks are safe.
  readonly slot = input<string | null | undefined>(null);
  readonly mode = input<string | null | undefined>(null);
  readonly depth = input<string | null | undefined>(null);
  readonly confirm = input<string | null | undefined>(null);
  readonly actionId = input<string | null | undefined>(null);

  protected readonly store = inject(ClientStore);
  protected readonly api = inject(ClientApi);
  protected readonly toasts = inject(ToastService);
  private readonly router = inject(Router);
  private readonly route = inject(ActivatedRoute);
  protected readonly location = inject(Location);

  protected readonly iconNames = ICON_NAMES;
  protected readonly iconLabels = ICON_LABELS;
  protected readonly colorSwatches = COLOR_SWATCHES;
  protected readonly presets = PRESETS;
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
  protected readonly appSearch = signal('');
  private readonly collapsedStorageKey = 'streamdeck.keyChooser.collapsedSections';

  /** Installed apps filtered by the chooser search, with monogram + tone data. */
  protected readonly visibleApplications = computed<AppChoiceView[]>(() => {
    const query = this.appSearch().trim().toLowerCase();
    return this.applications()
      .filter((application) => {
        if (!query) return true;
        const haystack =
          `${application.name} ${application.path} ${application.args.join(' ')}`.toLowerCase();
        return haystack.includes(query);
      })
      .map((application, index) => ({
        application,
        trackKey: `${application.path}|${application.args.join('|')}|${index}`,
        initials: applicationInitials(application.name),
        hue: applicationHue(
          `${application.name}|${application.path}|${application.args.join(' ')}`,
        ),
        title: [application.name, application.path, ...application.args]
          .filter(Boolean)
          .join(' — '),
        icon: this.store.applicationIcons().get(applicationIconKey(application)) ?? null,
      }));
  });

  protected readonly catalog = computed<Catalog | null>(
    () => this.store.snapshot()?.catalog ?? null,
  );
  protected readonly profiles = this.store.profiles;
  protected readonly applications = this.store.applications;
  protected readonly systemActions = this.store.systemActions;
  protected readonly userAccounts = this.store.userAccounts;
  /** Per-account password inputs in the chooser; never stored in the profile. */
  protected readonly accountPasswords = signal<Record<string, string>>({});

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

  protected readonly customActionById = computed(() => {
    const map = new Map<string, CustomAction>();
    for (const action of this.store.customActions()) {
      map.set(action.id, action);
    }
    for (const action of Object.values(this.draftActions())) {
      map.set(action.id, action);
    }
    return map;
  });

  protected readonly actionById = computed(() => {
    const map = new Map<string, ResolvedAction>();
    for (const action of this.catalog()?.actions ?? []) {
      map.set(action.id, {
        id: action.id,
        name: action.name,
        description: action.description ?? null,
        icon: action.icon,
        color: action.color ?? null,
        feedback: action.feedback,
        enabled: action.enabled,
      });
    }
    // Draft/custom action definitions override catalog descriptors so the grid
    // and inspector preview unsaved renames/icons immediately.
    for (const action of this.customActionById().values()) {
      map.set(action.id, {
        id: action.id,
        name: action.name,
        description: action.description,
        icon: action.icon,
        color: action.color,
        feedback: action.feedback,
        enabled: true,
      });
    }
    return map;
  });

  protected readonly selectedCustomAction = computed(() => {
    const key = this.selectedKey();
    return key?.actionId ? (this.customActionById().get(key.actionId) ?? null) : null;
  });

  protected readonly serverActions = computed(() =>
    (this.catalog()?.actions ?? []).filter(
      (action) => !this.customActionById().has(action.id),
    ),
  );

  protected readonly customList = computed(() =>
    [...this.customActionById().values()].sort((left, right) =>
      left.name.localeCompare(right.name),
    ),
  );

  protected iconLabel(name: string | null | undefined): string {
    if (!name) return '';
    return (ICON_LABELS as Readonly<Record<string, string>>)[name] ?? name;
  }

  protected readonly columns = computed(() => this.draft()?.layout.columns ?? 0);
  protected readonly rows = computed(() => this.draft()?.layout.rows ?? 0);
  protected readonly total = computed(() => this.columns() * this.rows());

  protected readonly keyMap = computed(() => {
    const map = new Map<number, ProfileKey>();
    for (const key of this.draft()?.keys ?? []) {
      map.set(key.slot, key);
    }
    return map;
  });

  protected readonly selectedKey = computed(
    () => this.keyMap().get(this.selectedSlot()) ?? null,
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
    const wanted = Math.max(0, Math.min(slots - 1, raw));
    if (this.isFolderPage() && wanted < this.reservedSlots()) {
      return this.reservedSlots() < slots ? this.reservedSlots() : 0;
    }
    return wanted;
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

  protected readonly effectiveKeyMode = computed<'chooser' | 'edit'>(() =>
    this.mode() !== 'chooser' && this.focusKey() ? 'edit' : 'chooser',
  );

  protected readonly deleteConfirmOpen = computed(
    () => this.confirm() === DELETE_CONFIRM,
  );

  protected readonly pendingDeleteAction = computed(() => {
    const id = this.actionId();
    return id ? (this.customActionById().get(id) ?? null) : null;
  });

  protected readonly grid = viewChild<ElementRef<HTMLDivElement>>('editorGrid');

  protected readonly cells = computed<readonly EditorCellView[]>(() => {
    const profile = this.draft();
    if (!profile) return [];
    const columns = profile.layout.columns;
    const rows = profile.layout.rows;
    const total = columns * rows;
    const keyMap = this.keyMap();
    const actionById = this.actionById();
    const catalog = this.catalog();
    const reserved = this.reservedSlots();
    const depth = this.folderDepth();
    const selected = this.selectedSlot();
    const drag = this.drag();
    return Array.from({ length: total }, (_, slot) => {
      if (this.isFolderPage() && slot < reserved) {
        const isHome = slot === 1 && depth > 1;
        return {
          slot,
          reserved: true,
          isHome,
          key: null,
          label: isHome ? 'Home' : 'Back',
          icon: isHome ? 'home' : 'arrow-left',
          color: null,
          unavailable: false,
          classes: `editor-cell ${isHome ? 'editor-cell-home' : 'editor-cell-back'}`,
          aria: `Slot ${slot + 1}: ${isHome ? 'Home' : 'Back'} (fixed in folder pages)`,
        };
      }
      const key = keyMap.get(slot) ?? null;
      const action = key?.actionId ? actionById.get(key.actionId) : undefined;
      const label =
        key?.label ?? action?.name ?? (key?.actionId ? key.actionId : 'Empty');
      const icon = key?.icon ?? action?.icon ?? 'plus';
      const color = key?.color ?? action?.color ?? null;
      const unavailable = Boolean(key?.actionId && catalog && !action);
      const isSelected = selected === slot;
      const isDragging = drag?.from === slot;
      const isDropTarget = drag !== null && drag.over === slot && drag.from !== slot;
      const classes = [
        'editor-cell',
        key ? 'editor-cell-bound editor-cell-draggable' : 'editor-cell-empty',
        unavailable ? 'editor-cell-unavailable' : '',
        isSelected ? 'selected' : '',
        isDragging ? 'editor-cell-dragging' : '',
        isDropTarget ? 'editor-cell-drop-target' : '',
      ]
        .filter(Boolean)
        .join(' ');
      return {
        slot,
        reserved: false,
        isHome: false,
        key,
        label,
        icon,
        color,
        unavailable,
        classes,
        aria: `Slot ${slot + 1}: ${key ? label : 'empty'}`,
      };
    });
  });

  private dragSession: {
    from: number;
    pointerId: number;
    startX: number;
    startY: number;
    active: boolean;
  } | null = null;
  private suppressClick = false;
  private allowLeave = false;
  /** True when a dirty popstate (hardware/browser back) was blocked by the guard. */
  private blockedByGuard = false;
  private loadedProfileId: string | null = null;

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
      let wanted = Math.max(0, Math.min(slots - 1, raw));
      if (this.isFolderPage() && wanted < this.reservedSlots()) {
        wanted = this.reservedSlots() < slots ? this.reservedSlots() : 0;
      }
      if (wanted !== this.selectedSlot()) this.selectedSlot.set(wanted);
    });

    // A fresh chooser starts with the full app list and no leftover passwords.
    effect(() => {
      if (this.effectiveKeyMode() !== 'chooser') {
        this.appSearch.set('');
        if (Object.keys(this.accountPasswords()).length > 0) this.accountPasswords.set({});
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
      const slots = loaded.layout.columns * loaded.layout.rows;
      const bound = loaded.keys.filter((key) => key.actionId !== null);
      const reserved = this.reservedSlots();
      const display: ProfileDto = this.isFolderPage()
        ? {
            ...loaded,
            keys: bound
              .map((key) => ({ ...key, slot: key.slot + reserved }))
              .filter((key) => key.slot < slots),
          }
        : { ...loaded, keys: bound };
      this.draft.set(display);
      const first = [...display.keys].sort((a, b) => a.slot - b.slot)[0];
      const focus = this.focusSlotRaw();
      if (focus !== null) {
        const wanted = Math.max(0, Math.min(slots - 1, focus));
        this.selectedSlot.set(
          this.isFolderPage() && wanted < reserved
            ? reserved < slots
              ? reserved
              : 0
            : wanted,
        );
      } else {
        this.selectedSlot.set(
          first ? first.slot : this.isFolderPage() ? (reserved < slots ? reserved : 0) : 0,
        );
      }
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
    if (!this.isFolderPage()) return next;
    const reserved = this.reservedSlots();
    return {
      ...next,
      keys: next.keys
        .filter((key) => key.slot >= reserved)
        .map((key) => ({ ...key, slot: key.slot - reserved })),
    };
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

  protected setLabel(slot: number, event: Event): void {
    const trimmed = valueOf(event).trim();
    const existing = this.keyMap().get(slot) ?? emptyKey(slot);
    const next: ProfileKey = { ...existing, label: trimmed ? trimmed : null };
    if (next.actionId === null && next.label === null) {
      this.putKey(slot, null);
    } else {
      this.putKey(slot, next);
    }
  }

  protected setKeyIcon(slot: number, event: Event): void {
    const value = valueOf(event);
    this.patchKey(slot, { icon: value || null });
  }

  protected setKeyColor(slot: number, color: string | null): void {
    this.patchKey(slot, { color });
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
    const template = createTemplate(kind, this.profiles());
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
    const template = createTemplate(kind, this.profiles());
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

  protected onAccountPassword(name: string, event: Event): void {
    const value = (event.target as HTMLInputElement).value;
    this.accountPasswords.update((current) => ({ ...current, [name]: value }));
  }

  /**
   * Create a switch key for a local account. If a password was entered (or the
   * account is offline), save it through the helper first; signed-in accounts
   * with an empty password use the password-less session switch.
   */
  protected async useUserAccount(account: UserAccountDto): Promise<void> {
    if (this.busy() || !this.catalog()) {
      if (!this.catalog()) this.error.set('Connect to a PC to create account actions.');
      return;
    }
    const password = this.accountPasswords()[account.name] ?? '';
    this.busy.set(true);
    this.error.set(null);
    try {
      if (!account.signedIn || password.length > 0) {
        await this.api.setUserCredential(account.name, password);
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
      this.accountPasswords.update((current) => {
        const next = { ...current };
        delete next[account.name];
        return next;
      });
      this.setKeyEditorMode('edit');
    } catch (error) {
      this.error.set(errorMessage(error));
    } finally {
      this.busy.set(false);
    }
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

  /** Visual hint: shutdown/restart/sign-out read as destructive. */
  protected systemActionColor(action: SystemActionDto): string | null {
    return action.id === 'os.shutdown' ||
      action.id === 'os.restart' ||
      action.id === 'os.sign_out' ||
      action.id === 'os.log_out'
      ? '#fca5a5'
      : null;
  }

  protected onAppSearch(event: Event): void {
    this.appSearch.set((event.target as HTMLInputElement).value);
  }

  protected clearAppSearch(): void {
    this.appSearch.set('');
  }

  protected isCollapsed(sectionId: string): boolean {
    return this.collapsedSections().has(sectionId);
  }

  protected toggleSection(sectionId: string): void {
    this.collapsedSections.update((current) => {
      const next = new Set(current);
      if (next.has(sectionId)) {
        next.delete(sectionId);
      } else {
        next.add(sectionId);
      }
      this.persistCollapsedSections(next);
      return next;
    });
  }

  private loadCollapsedSections(): ReadonlySet<string> {
    try {
      const raw = localStorage.getItem(this.collapsedStorageKey);
      if (!raw) return new Set();
      const parsed: unknown = JSON.parse(raw);
      if (Array.isArray(parsed)) {
        return new Set(parsed.filter((value): value is string => typeof value === 'string'));
      }
    } catch {
      // Private mode / storage unavailable: start with all categories open.
    }
    return new Set();
  }

  private persistCollapsedSections(sections: ReadonlySet<string>): void {
    try {
      localStorage.setItem(this.collapsedStorageKey, JSON.stringify([...sections]));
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
    this.draftActions.update((current) => ({ ...current, [next.id]: next }));
    this.dirtyActionIds.update((ids) => (ids.includes(next.id) ? ids : [...ids, next.id]));
    this.dirty.set(true);
    this.error.set(null);
  }

  protected applyPickedApplication(next: CustomAction): void {
    this.updateDraftAction(next);
    this.clearLabelsFor(next.id);
    this.dirty.set(true);
  }

  private clearLabelsFor(actionId: string): void {
    this.draft.update((current) =>
      current
        ? {
            ...current,
            keys: current.keys.map((key) =>
              key.actionId === actionId ? { ...key, label: null } : key,
            ),
          }
        : current,
    );
  }

  // --- Layout ---------------------------------------------------------------

  protected applyLayout(nextColumns: number, nextRows: number): void {
    const safeColumns = Math.min(8, Math.max(1, Math.floor(nextColumns) || 1));
    const safeRows = Math.min(8, Math.max(1, Math.floor(nextRows) || 1));
    if (safeColumns * safeRows > 64) {
      this.error.set('A profile can hold at most 64 keys.');
      return;
    }
    const slots = safeColumns * safeRows;
    const current = this.draft();
    if (!current) return;
    const before = current.keys.length;
    const keys = current.keys.filter((key) => key.slot < slots);
    this.updateDraft({
      layout: { columns: safeColumns, rows: safeRows },
      keys,
    });
    const removed = before - keys.length;
    this.note.set(
      removed > 0
        ? `Layout shrunk: ${removed} binding${removed === 1 ? '' : 's'} outside the new grid were removed.`
        : null,
    );
    if (
      this.selectedSlot() >= slots ||
      (this.isFolderPage() && this.selectedSlot() < this.reservedSlots())
    ) {
      this.selectedSlot.set(
        this.isFolderPage()
          ? this.reservedSlots() < slots
            ? this.reservedSlots()
            : 0
          : 0,
      );
    }
  }

  protected presetSelected(columns: number, rows: number): boolean {
    return this.columns() === columns && this.rows() === rows;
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
    this.dragSession = {
      from: slot,
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      active: false,
    };
    try {
      (event.currentTarget as HTMLElement | null)?.setPointerCapture(event.pointerId);
    } catch {
      // Synthetic/unsupported pointer capture: pointer events still arrive on
      // the source button, so dragging still works.
    }
  }

  protected onCellPointerMove(event: PointerEvent): void {
    const state = this.dragSession;
    if (!state || state.pointerId !== event.pointerId) return;
    const distance = Math.hypot(event.clientX - state.startX, event.clientY - state.startY);
    if (!state.active && distance > 6) {
      state.active = true;
      this.drag.set({ from: state.from, over: state.from });
    }
    if (!state.active) return;
    event.preventDefault();
    const over = this.slotAtPoint(event.clientX, event.clientY);
    const current = this.drag();
    if (!current || current.over !== over) {
      this.drag.set({ from: state.from, over });
    }
  }

  protected onCellPointerUp(event: PointerEvent): void {
    const state = this.dragSession;
    if (!state || state.pointerId !== event.pointerId) return;
    this.dragSession = null;
    try {
      (event.currentTarget as HTMLElement | null)?.releasePointerCapture(event.pointerId);
    } catch {
      // ignore
    }
    if (state.active) {
      this.suppressClick = true;
      setTimeout(() => {
        this.suppressClick = false;
      }, 250);
      const to = this.slotAtPoint(event.clientX, event.clientY);
      this.drag.set(null);
      if (to !== null && to !== state.from) {
        this.moveKey(state.from, to);
      }
    } else {
      this.drag.set(null);
    }
  }

  protected onCellPointerCancel(event: PointerEvent): void {
    const state = this.dragSession;
    if (state && state.pointerId === event.pointerId) {
      this.dragSession = null;
      this.drag.set(null);
    }
  }

  protected selectCell(slot: number): void {
    if (this.suppressClick) {
      this.suppressClick = false;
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
    if (
      this.isFolderPage() &&
      profile.keys.some((key) => key.slot < this.reservedSlots())
    ) {
      this.error.set(
        this.folderDepth() > 1
          ? 'Slots 1 and 2 are reserved for the fixed Back and Home keys in nested folders. Use slot 3 or later.'
          : 'Slot 1 is reserved for the fixed Back key in folder pages. Use slot 2 or later.',
      );
      return;
    }

    // Save authored actions first (the server compiles them and broadcasts the
    // new catalog), then persist the profile that binds them.
    const referencedActionIds = new Set(
      profile.keys
        .map((key) => key.actionId)
        .filter((id): id is string => Boolean(id)),
    );
    const actionsToSave = this.dirtyActionIds()
      .map((id) => this.draftActions()[id])
      .filter((action): action is CustomAction => Boolean(action))
      .filter((action) => referencedActionIds.has(action.id));

    this.busy.set(true);
    try {
      // Folder actions reference a folder page profile. Create that page first
      // (empty; Back/Home are rendered by clients, never stored), so the server
      // can validate the folder target when compiling the action.
      for (const action of actionsToSave) {
        const folderStep = action.steps.find((step) => step.type === 'folder');
        if (!folderStep || folderStep.type !== 'folder') continue;
        const targetId = folderStep.profileId;
        if (targetId === profile.id || this.profiles().some((entry) => entry.id === targetId)) {
          continue;
        }
        const folderProfile: ProfileDto = {
          id: targetId,
          name: action.name.trim() || 'Folder',
          layout: { columns: profile.layout.columns, rows: profile.layout.rows },
          keys: [],
          appearance: profile.appearance,
        };
        await this.api.saveProfile(folderProfile);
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

      const folderStep = action.steps.find((step) => step.type === 'folder');
      if (
        folderStep &&
        folderStep.type === 'folder' &&
        folderStep.profileId !== current.id
      ) {
        const stillReferenced = [...this.store.customActions(), ...Object.values(drafts)]
          .filter((entry) => entry.id !== action.id)
          .some((entry) =>
            entry.steps.some(
              (step) => step.type === 'folder' && step.profileId === folderStep.profileId,
            ),
          );
        if (!stillReferenced) {
          try {
            await this.api.deleteProfile(folderStep.profileId);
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
        if (this.depth() != null && window.history.length > 2) {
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
    if (this.depth() != null && window.history.length > 1) {
      this.location.back();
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
    this.allowLeave = true;
    // A blocked browser/hardware back already consumed the history pop; using
    // back() again here is unreliable in the WebView, so navigate explicitly.
    if (this.blockedByGuard) {
      this.blockedByGuard = false;
      this.leaveDeterministically();
    } else if (window.history.length > 1) {
      this.location.back();
    } else {
      this.leaveDeterministically();
    }
  }

  /** Explicit destination used when history back is unavailable or was blocked. */
  private leaveDeterministically(): void {
    if (this.keyEditorOpen()) {
      const folder = this.route.snapshot?.queryParamMap?.getAll('folder') ?? [];
      void this.router.navigate(['/deck'], {
        queryParams: folder.length > 0 ? { folder } : {},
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
    if (this.allowLeave) return true;
    if (this.dirty()) {
      // Browser/hardware back: Angular cancels this popstate, so remember that
      // confirmDiscard must leave via an explicit route instead of back().
      this.blockedByGuard = true;
      this.pendingDiscard.set(true);
      return false;
    }
    return true;
  }
}

function valueOf(event: Event): string {
  return (
    (
      event.target as
        | HTMLInputElement
        | HTMLSelectElement
        | HTMLTextAreaElement
        | null
    )?.value ?? ''
  );
}
