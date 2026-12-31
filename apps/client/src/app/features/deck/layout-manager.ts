// Layout manager modal: free-form grid geometry for the active profile.
// Keys/controllers can span cells, rows and columns have independent weights,
// and gaps are adjustable. Also ships a RØDECaster-style studio template.

import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  HostListener,
  OnInit,
  computed,
  inject,
  input,
  signal,
  viewChild,
} from '@angular/core';
import { Router } from '@angular/router';
import { errorMessage } from '../../core/api/api-error';
import type {
  KeyPlacementDto,
  KeyRoleDto,
  SwiperAxisDto,
  SwiperTargetDto,
  ProfileDto_Serialize as ProfileDto,
  ProfileKeyDto_Serialize as ProfileKey,
} from '../../core/api/bindings';
import { ClientApi } from '../../core/api/client-api';
import { ClientStore } from '../../core/state/client-store';
import { Icon } from '../../core/ui/icon';
import {
  ICON_LABELS,
  ICON_NAMES,
  isProtocolIconName,
  type ProtocolIconName,
} from '../../core/ui/icons';
import { Spinner } from '../../core/ui/spinner';
import { ToastService } from '../../core/ui/toast';

interface GridCell {
  row: number;
  column: number;
  slot: number;
}

interface GridRect {
  row: number;
  column: number;
  columnSpan: number;
  rowSpan: number;
}

interface DragPreview extends GridRect {
  mode: 'create' | 'move' | 'resize';
  valid: boolean;
}

type ResizeHandle = 'e' | 's' | 'se';

type PointerDrag =
  | {
      mode: 'create';
      pointerId: number;
      origin: HTMLElement;
      startX: number;
      startY: number;
      startRow: number;
      startColumn: number;
      moved: boolean;
    }
  | {
      mode: 'move';
      pointerId: number;
      origin: HTMLElement;
      startX: number;
      startY: number;
      moved: boolean;
      slot: number;
      grabColumn: number;
      grabRow: number;
      column: number;
      row: number;
      columnSpan: number;
      rowSpan: number;
    }
  | {
      mode: 'resize';
      pointerId: number;
      origin: HTMLElement;
      startX: number;
      startY: number;
      moved: boolean;
      slot: number;
      handle: ResizeHandle;
      base: KeyPlacementDto;
    };

interface PlacedItem extends GridCell {
  key: ProfileKey;
  columnSpan: number;
  rowSpan: number;
}

interface LayoutPreset {
  label: string;
  columns: number;
  rows: number;
}

type AddKind = 'key' | 'controller' | 'swiper';

interface StudioDef {
  label: string;
  icon: ProtocolIconName;
  color: string;
  column: number;
  row: number;
  columnSpan: number;
  rowSpan: number;
}

const GRID_PRESETS: readonly LayoutPreset[] = [
  { label: '5 × 3', columns: 5, rows: 3 },
  { label: '4 × 8', columns: 4, rows: 8 },
  { label: '5 × 8', columns: 5, rows: 8 },
  { label: '8 × 7', columns: 8, rows: 7 },
];

const STUDIO_COLUMNS = 8;
const STUDIO_ROWS = 7;
const STUDIO_ROW_HEIGHTS = [2, 2, 2, 1, 3, 3, 2];
const STUDIO_GAP = 8;
const DRAG_THRESHOLD_PX = 5;
const TOUCH_DRAG_THRESHOLD_PX = 9;

const STUDIO_DEFS: readonly StudioDef[] = [
  {
    label: 'Display',
    icon: 'monitor',
    color: '#38bdf8',
    column: 0,
    row: 0,
    columnSpan: 4,
    rowSpan: 1,
  },
  {
    label: 'Knob 1',
    icon: 'volume-up',
    color: '#22c55e',
    column: 4,
    row: 0,
    columnSpan: 1,
    rowSpan: 1,
  },
  {
    label: 'Knob 2',
    icon: 'volume-down',
    color: '#3b82f6',
    column: 5,
    row: 0,
    columnSpan: 1,
    rowSpan: 1,
  },
  {
    label: 'Knob 3',
    icon: 'lightbulb',
    color: '#eab308',
    column: 6,
    row: 0,
    columnSpan: 1,
    rowSpan: 1,
  },
  {
    label: 'Knob 4',
    icon: 'settings',
    color: '#a855f7',
    column: 7,
    row: 0,
    columnSpan: 1,
    rowSpan: 1,
  },
  { label: 'Pad 1', icon: 'star', color: '#ef4444', column: 0, row: 1, columnSpan: 2, rowSpan: 1 },
  { label: 'Pad 2', icon: 'zap', color: '#f97316', column: 2, row: 1, columnSpan: 2, rowSpan: 1 },
  {
    label: 'Pad 3',
    icon: 'lightbulb',
    color: '#eab308',
    column: 4,
    row: 1,
    columnSpan: 2,
    rowSpan: 1,
  },
  { label: 'Pad 4', icon: 'music', color: '#22c55e', column: 6, row: 1, columnSpan: 2, rowSpan: 1 },
  { label: 'Pad 5', icon: 'mic', color: '#06b6d4', column: 0, row: 2, columnSpan: 2, rowSpan: 1 },
  {
    label: 'Pad 6',
    icon: 'camera',
    color: '#3b82f6',
    column: 2,
    row: 2,
    columnSpan: 2,
    rowSpan: 1,
  },
  { label: 'Pad 7', icon: 'bell', color: '#8b5cf6', column: 4, row: 2, columnSpan: 2, rowSpan: 1 },
  { label: 'Pad 8', icon: 'play', color: '#ec4899', column: 6, row: 2, columnSpan: 2, rowSpan: 1 },
  {
    label: 'Fader 1',
    icon: 'fader',
    color: '#22d3ee',
    column: 0,
    row: 4,
    columnSpan: 2,
    rowSpan: 2,
  },
  {
    label: 'Fader 2',
    icon: 'fader',
    color: '#38bdf8',
    column: 2,
    row: 4,
    columnSpan: 2,
    rowSpan: 2,
  },
  {
    label: 'Fader 3',
    icon: 'fader',
    color: '#818cf8',
    column: 4,
    row: 4,
    columnSpan: 2,
    rowSpan: 2,
  },
  {
    label: 'Fader 4',
    icon: 'fader',
    color: '#c084fc',
    column: 6,
    row: 4,
    columnSpan: 2,
    rowSpan: 2,
  },
  {
    label: 'Record',
    icon: 'record',
    color: '#ef4444',
    column: 0,
    row: 6,
    columnSpan: 1,
    rowSpan: 1,
  },
  { label: 'Play', icon: 'play', color: '#22c55e', column: 1, row: 6, columnSpan: 1, rowSpan: 1 },
  { label: 'Stop', icon: 'stop', color: '#94a3b8', column: 2, row: 6, columnSpan: 1, rowSpan: 1 },
  {
    label: 'Mute',
    icon: 'volume-mute',
    color: '#f59e0b',
    column: 3,
    row: 6,
    columnSpan: 1,
    rowSpan: 1,
  },
  { label: 'Solo', icon: 'mic', color: '#38bdf8', column: 4, row: 6, columnSpan: 1, rowSpan: 1 },
  {
    label: 'Back',
    icon: 'skip-back',
    color: '#a855f7',
    column: 5,
    row: 6,
    columnSpan: 1,
    rowSpan: 1,
  },
  {
    label: 'Next',
    icon: 'skip-forward',
    color: '#ec4899',
    column: 6,
    row: 6,
    columnSpan: 1,
    rowSpan: 1,
  },
  { label: 'Cue', icon: 'star', color: '#14b8a6', column: 7, row: 6, columnSpan: 1, rowSpan: 1 },
];

const MAX_WEIGHT = 12;
const MAX_GAP = 32;
const DEFAULT_GAP = 8;

function defaultPlacement(slot: number, columns: number): KeyPlacementDto {
  const safeColumns = Math.max(1, columns);
  return {
    column: slot % safeColumns,
    row: Math.floor(slot / safeColumns),
    columnSpan: 1,
    rowSpan: 1,
  };
}

function trackTemplate(weights: readonly number[], count: number): string {
  return Array.from({ length: Math.max(1, count) }, (_, index) => {
    const weight = weights[index];
    return `${weight && weight > 0 ? weight : 1}fr`;
  }).join(' ');
}

function clamp(value: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, value));
}

function rectanglesOverlap(left: KeyPlacementDto, right: KeyPlacementDto): boolean {
  return (
    left.column < right.column + right.columnSpan &&
    right.column < left.column + left.columnSpan &&
    left.row < right.row + right.rowSpan &&
    right.row < left.row + left.rowSpan
  );
}

@Component({
  selector: 'app-layout-manager',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Icon, Spinner],
  template: `
    <div class="layout-page">
      <section
        class="layout-panel"
        role="region"
        [attr.aria-label]="'Layout manager — ' + (profile()?.name ?? 'Layout')"
      >
        @if (loading()) {
          <div class="layout-loading"><app-spinner [size]="24" /> Loading profile…</div>
        } @else {
          <div class="layout-controls" [class.controls-collapsed]="!controlsOpen()">
            <button
              type="button"
              class="layout-controls-toggle"
              data-testid="layout-controls-toggle"
              aria-controls="layout-controls-panel"
              [attr.aria-expanded]="controlsOpen()"
              (click)="toggleControls()"
            >
              <span class="layout-controls-summary">
                <app-icon name="layout-grid" [size]="14" />
                <span class="layout-controls-title">Layout options</span>
                <span class="layout-controls-meta" data-testid="layout-controls-meta">
                  {{ columns() }} × {{ rows() }} ·
                  {{ keyCount() + controllerCount() + swiperCount() }}
                  tiles
                </span>
              </span>
              <app-icon class="layout-controls-chevron" name="chevron-down" [size]="16" />
            </button>
            <div class="layout-toolbar" id="layout-controls-panel">
              <div class="grid-stepper">
                <span class="stepper-label">Columns</span>
                <button
                  type="button"
                  class="step-btn"
                  aria-label="Remove a column"
                  [disabled]="columns() <= 1"
                  (click)="changeColumns(-1)"
                >
                  −
                </button>
                <strong data-testid="layout-columns">{{ columns() }}</strong>
                <button
                  type="button"
                  class="step-btn"
                  aria-label="Add a column"
                  [disabled]="columns() >= 8"
                  (click)="changeColumns(1)"
                >
                  +
                </button>
              </div>
              <div class="grid-stepper">
                <span class="stepper-label">Rows</span>
                <button
                  type="button"
                  class="step-btn"
                  aria-label="Remove a row"
                  [disabled]="rows() <= 1"
                  (click)="changeRows(-1)"
                >
                  −
                </button>
                <strong data-testid="layout-rows">{{ rows() }}</strong>
                <button
                  type="button"
                  class="step-btn"
                  aria-label="Add a row"
                  [disabled]="rows() >= 8"
                  (click)="changeRows(1)"
                >
                  +
                </button>
              </div>
              <div class="grid-stepper">
                <span class="stepper-label">Gap</span>
                <button
                  type="button"
                  class="step-btn"
                  aria-label="Reduce gap"
                  [disabled]="gap() <= 0"
                  (click)="changeGap(-1)"
                >
                  −
                </button>
                <strong data-testid="layout-gap">{{ gap() }}px</strong>
                <button
                  type="button"
                  class="step-btn"
                  aria-label="Increase gap"
                  [disabled]="gap() >= 32"
                  (click)="changeGap(1)"
                >
                  +
                </button>
              </div>
              <div class="layout-presets" aria-label="Grid presets">
                @for (preset of presets; track preset.label) {
                  <button
                    type="button"
                    class="preset"
                    [class.active]="columns() === preset.columns && rows() === preset.rows"
                    (click)="applyPreset(preset)"
                  >
                    {{ preset.label }}
                  </button>
                }
              </div>
              <div class="toolbar-actions">
                <button
                  type="button"
                  class="ghost-button small"
                  data-testid="layout-studio-template"
                  title="Arrange your existing keys into the studio layout — nothing is deleted."
                  (click)="applyStudioTemplate()"
                >
                  <app-icon name="layout-grid" [size]="14" /> Use studio template
                </button>
                <button
                  type="button"
                  class="ghost-button small"
                  data-testid="layout-reset-sizes"
                  (click)="resetSizing()"
                >
                  Reset sizes
                </button>
              </div>
              <div class="layout-counts" data-testid="layout-counts">
                <span
                  ><strong>{{ keyCount() }}</strong> keys</span
                >
                <span
                  ><strong>{{ controllerCount() }}</strong> controllers</span
                >
                <span
                  ><strong>{{ swiperCount() }}</strong> swipers</span
                >
                <span
                  ><strong>{{ spaceCount() }}</strong> spaces</span
                >
              </div>
            </div>
          </div>

          @if (note(); as message) {
            <p class="layout-note" role="status">{{ message }}</p>
          }
          @if (error(); as message) {
            <p class="layout-error" role="alert">{{ message }}</p>
          }

          <div class="layout-body">
            <div class="layout-canvas-wrap">
              <div
                #layoutCanvas
                class="layout-canvas"
                [class.dense]="rows() >= 7"
                [class.dragging]="dragPreview() !== null || pendingCreate() !== null"
                [style.--cols]="columns()"
                [style.--rows]="rows()"
                [style.--col-template]="columnTemplate()"
                [style.--row-template]="rowTemplate()"
                [style.--layout-gap]="gap() + 'px'"
                data-testid="layout-canvas"
                (pointermove)="onCanvasPointerMove($event)"
                (pointerup)="onCanvasPointerUp($event)"
                (pointercancel)="onCanvasPointerCancel($event)"
              >
                @for (item of placedItems(); track item.key.slot) {
                  <button
                    type="button"
                    class="layout-cell occupied"
                    [class.selected]="selectedSlot() === item.key.slot"
                    [class.is-controller]="item.key.role === 'controller'"
                    [style.grid-column]="item.column + 1 + ' / span ' + item.columnSpan"
                    [style.grid-row]="item.row + 1 + ' / span ' + item.rowSpan"
                    [attr.data-testid]="'layout-cell-' + (item.row * columns() + item.column)"
                    [attr.aria-label]="
                      displayLabel(item.key) +
                      (item.key.actionId === null
                        ? item.key.role === 'controller'
                          ? ', controller'
                          : item.key.role === 'swiper'
                            ? ', swiper'
                            : ', key slot'
                        : ', action key') +
                      ', column ' +
                      (item.column + 1) +
                      ', row ' +
                      (item.row + 1) +
                      ', ' +
                      item.columnSpan +
                      ' by ' +
                      item.rowSpan +
                      ' cells'
                    "
                    [title]="'Drag to move · drag an edge or corner to resize'"
                    (pointerdown)="onTilePointerDown($event, item)"
                    (click)="onTileClick(item.key.slot)"
                  >
                    <span class="cell-index">{{ item.row * columns() + item.column + 1 }}</span>
                    @if (item.columnSpan > 1 || item.rowSpan > 1) {
                      <span class="span-badge">{{ item.columnSpan }}×{{ item.rowSpan }}</span>
                    }
                    <span class="cell-icon">
                      <app-icon
                        [name]="iconName(item.key)"
                        [size]="itemIconSize(item)"
                        [strokeWidth]="1.8"
                      />
                    </span>
                    <span class="cell-label">{{ displayLabel(item.key) }}</span>
                    <span class="cell-kind">{{
                      item.key.actionId === null
                        ? item.key.role === 'controller'
                          ? 'Controller'
                          : item.key.role === 'swiper'
                            ? 'Swiper'
                            : 'Key'
                        : 'Key'
                    }}</span>
                    <span
                      class="resize-handle resize-handle-e"
                      aria-hidden="true"
                      [attr.data-testid]="'layout-resize-' + item.key.slot + '-e'"
                      (pointerdown)="onResizePointerDown($event, item, 'e')"
                    ></span>
                    <span
                      class="resize-handle resize-handle-s"
                      aria-hidden="true"
                      [attr.data-testid]="'layout-resize-' + item.key.slot + '-s'"
                      (pointerdown)="onResizePointerDown($event, item, 's')"
                    ></span>
                    <span
                      class="resize-handle resize-handle-se"
                      aria-hidden="true"
                      [attr.data-testid]="'layout-resize-' + item.key.slot + '-se'"
                      (pointerdown)="onResizePointerDown($event, item, 'se')"
                    ></span>
                  </button>
                }
                @for (space of spaces(); track space.row + ':' + space.column) {
                  <button
                    type="button"
                    class="layout-cell empty"
                    [class.selected]="
                      selectedSpace()?.row === space.row && selectedSpace()?.column === space.column
                    "
                    [style.grid-column]="space.column + 1 + ' / span 1'"
                    [style.grid-row]="space.row + 1 + ' / span 1'"
                    [attr.data-testid]="'layout-cell-' + space.slot"
                    [attr.aria-label]="
                      'Empty space, column ' + (space.column + 1) + ', row ' + (space.row + 1)
                    "
                    title="Click to add — or drag across empty cells to merge them into one tile"
                    (pointerdown)="onEmptyPointerDown($event, space)"
                    (click)="onEmptyClick(space)"
                  >
                    <span class="cell-index">{{ space.slot + 1 }}</span>
                    <span class="empty-plus" aria-hidden="true">+</span>
                  </button>
                }
                @if (dragPreview(); as preview) {
                  <div
                    class="layout-drag-preview"
                    [class.invalid]="!preview.valid"
                    [class.preview-move]="preview.mode === 'move'"
                    [style.grid-column]="preview.column + 1 + ' / span ' + preview.columnSpan"
                    [style.grid-row]="preview.row + 1 + ' / span ' + preview.rowSpan"
                    data-testid="layout-drag-preview"
                  >
                    <span>{{ preview.columnSpan }} × {{ preview.rowSpan }}</span>
                  </div>
                }
                @if (pendingCreate(); as pending) {
                  <div
                    class="layout-drag-preview pending"
                    [style.grid-column]="pending.column + 1 + ' / span ' + pending.columnSpan"
                    [style.grid-row]="pending.row + 1 + ' / span ' + pending.rowSpan"
                    data-testid="layout-pending-preview"
                  >
                    <span>{{ pending.columnSpan }} × {{ pending.rowSpan }}</span>
                  </div>
                }
              </div>
            </div>

            @if (pendingCreate(); as pending) {
              <div
                class="create-backdrop"
                role="presentation"
                data-testid="layout-create-backdrop"
                (click)="cancelPendingCreate()"
              >
                <section
                  #layoutCreateDialog
                  class="create-dialog"
                  role="dialog"
                  aria-modal="true"
                  aria-labelledby="layout-create-title"
                  data-testid="layout-create-dialog"
                  (click)="$event.stopPropagation()"
                >
                  <div class="create-head">
                    <div>
                      <p class="eyebrow">
                        New {{ pending.columnSpan }} × {{ pending.rowSpan }} tile
                      </p>
                      <h3 id="layout-create-title">What should this tile be?</h3>
                    </div>
                    <button
                      type="button"
                      class="icon-button inspector-remove"
                      aria-label="Cancel new tile"
                      data-testid="layout-create-cancel"
                      (click)="cancelPendingCreate()"
                    >
                      <app-icon name="x" [size]="16" />
                    </button>
                  </div>
                  <div class="create-options">
                    <button
                      type="button"
                      class="create-option"
                      data-testid="layout-create-key"
                      (click)="choosePendingKind('key')"
                    >
                      <span class="create-option-icon" aria-hidden="true">
                        <app-icon name="command" [size]="22" />
                      </span>
                      <span class="create-option-text">
                        <strong>Action key</strong>
                        <small>Tap it on the deck to choose an action.</small>
                      </span>
                    </button>
                    <button
                      type="button"
                      class="create-option"
                      data-testid="layout-create-controller"
                      (click)="choosePendingKind('controller')"
                    >
                      <span class="create-option-icon" aria-hidden="true">
                        <app-icon name="settings" [size]="22" />
                      </span>
                      <span class="create-option-text">
                        <strong>Controller</strong>
                        <small>Decorative tile — long-press or right-click to edit.</small>
                      </span>
                    </button>
                    <button
                      type="button"
                      class="create-option"
                      data-testid="layout-create-swiper"
                      (click)="choosePendingKind('swiper')"
                    >
                      <span class="create-option-icon" aria-hidden="true">
                        <app-icon name="fader" [size]="22" />
                      </span>
                      <span class="create-option-text">
                        <strong>Swiper</strong>
                        <small>Drag on the deck to set volume or brightness.</small>
                      </span>
                    </button>
                  </div>
                  <p class="hint create-hint">
                    You can change the name, icon, kind and size in the panel afterwards.
                  </p>
                </section>
              </div>
            }

            <aside class="layout-inspector" aria-live="polite">
              @if (selectedItem(); as item) {
                <div class="inspector-head">
                  <div>
                    <p class="eyebrow">
                      {{
                        item.key.actionId
                          ? 'Action key'
                          : item.key.role === 'controller'
                            ? 'Controller'
                            : item.key.role === 'swiper'
                              ? 'Swiper'
                              : 'Key slot'
                      }}
                    </p>
                    <h3>{{ item.key.actionId ? 'Edit key' : 'Edit tile' }}</h3>
                  </div>
                  @if (item.key.actionId === null) {
                    <button
                      type="button"
                      class="inspector-remove"
                      aria-label="Remove tile"
                      title="Remove tile"
                      data-testid="layout-remove"
                      (click)="removeSelected()"
                    >
                      <app-icon name="x" [size]="15" />
                    </button>
                  }
                </div>
                <label class="field">
                  <span>Name</span>
                  <input
                    #layoutNameInput
                    type="text"
                    [value]="item.key.label ?? ''"
                    placeholder="Name this tile"
                    maxlength="48"
                    data-testid="layout-name"
                    (input)="setName($event)"
                  />
                </label>
                @if (item.key.actionId === null) {
                  <div class="kind-row" role="group" aria-label="Tile kind">
                    <button
                      type="button"
                      class="kind-btn"
                      [class.active]="item.key.role !== 'controller' && item.key.role !== 'swiper'"
                      title="Action key — tap it on the deck to choose an action."
                      data-testid="layout-kind-key"
                      (click)="setKind('key')"
                    >
                      Key slot
                    </button>
                    <button
                      type="button"
                      class="kind-btn"
                      [class.active]="item.key.role === 'controller'"
                      title="Decorative controller — taps do nothing on the deck; long-press or right-click to edit."
                      data-testid="layout-kind-controller"
                      (click)="setKind('controller')"
                    >
                      Controller
                    </button>
                    <button
                      type="button"
                      class="kind-btn"
                      [class.active]="item.key.role === 'swiper'"
                      title="Interactive swiper — drag on the deck to change volume or brightness."
                      data-testid="layout-kind-swiper"
                      (click)="setKind('swiper')"
                    >
                      Swiper
                    </button>
                  </div>
                  <label class="field">
                    <span>Icon</span>
                    <select
                      [value]="item.key.icon ?? ''"
                      data-testid="layout-icon"
                      (change)="setIcon($event)"
                    >
                      <option value="" [selected]="!item.key.icon">Default</option>
                      @for (icon of iconNames; track icon) {
                        <option [value]="icon" [selected]="item.key.icon === icon">
                          {{ iconLabels[icon] }}
                        </option>
                      }
                    </select>
                  </label>
                } @else {
                  <p class="hint">
                    Bound action: <code>{{ item.key.actionId }}</code>. Rename it here or open the
                    key editor for its action and appearance.
                  </p>
                }
                @if (item.key.role === 'swiper') {
                  <div class="swiper-config" data-testid="layout-swiper-config">
                    <p class="eyebrow">Swiper target</p>
                    <div class="kind-row swiper-choice" role="group" aria-label="Swiper target">
                      <button
                        type="button"
                        class="kind-btn"
                        [class.active]="(item.key.swiper?.target ?? 'volume') === 'volume'"
                        data-testid="layout-swiper-target-volume"
                        (click)="setSwiperTarget('volume')"
                      >
                        Volume
                      </button>
                      <button
                        type="button"
                        class="kind-btn"
                        [class.active]="item.key.swiper?.target === 'brightness'"
                        data-testid="layout-swiper-target-brightness"
                        (click)="setSwiperTarget('brightness')"
                      >
                        Brightness
                      </button>
                    </div>
                    <p class="eyebrow">Drag axis</p>
                    <div class="kind-row swiper-choice" role="group" aria-label="Swiper drag axis">
                      <button
                        type="button"
                        class="kind-btn"
                        [class.active]="(item.key.swiper?.axis ?? 'vertical') === 'vertical'"
                        data-testid="layout-swiper-axis-vertical"
                        (click)="setSwiperAxis('vertical')"
                      >
                        Vertical
                      </button>
                      <button
                        type="button"
                        class="kind-btn"
                        [class.active]="item.key.swiper?.axis === 'horizontal'"
                        data-testid="layout-swiper-axis-horizontal"
                        (click)="setSwiperAxis('horizontal')"
                      >
                        Horizontal
                      </button>
                    </div>
                    <p class="hint">
                      Drag this tile on the deck to set {{ item.key.swiper?.target ?? 'volume' }}.
                    </p>
                  </div>
                }

                @if (activeRow() !== null && activeColumn() !== null) {
                  <div class="inspector-section size-section">
                    <p class="eyebrow">Row &amp; column size</p>
                    <div class="size-row">
                      <span>Row {{ activeRow()! + 1 }} height</span>
                      <button
                        type="button"
                        class="step-btn"
                        aria-label="Make row shorter"
                        data-testid="layout-row-height-dec"
                        [disabled]="rowWeight() <= 1"
                        (click)="adjustRowHeight(-1)"
                      >
                        −
                      </button>
                      <strong data-testid="layout-row-weight">{{ rowWeight() }}×</strong>
                      <button
                        type="button"
                        class="step-btn"
                        aria-label="Make row taller"
                        data-testid="layout-row-height-inc"
                        [disabled]="rowWeight() >= 12"
                        (click)="adjustRowHeight(1)"
                      >
                        +
                      </button>
                    </div>
                    <div class="size-row">
                      <span>Column {{ activeColumn()! + 1 }} width</span>
                      <button
                        type="button"
                        class="step-btn"
                        aria-label="Make column narrower"
                        data-testid="layout-col-width-dec"
                        [disabled]="columnWeight() <= 1"
                        (click)="adjustColumnWidth(-1)"
                      >
                        −
                      </button>
                      <strong data-testid="layout-column-weight">{{ columnWeight() }}×</strong>
                      <button
                        type="button"
                        class="step-btn"
                        aria-label="Make column wider"
                        data-testid="layout-col-width-inc"
                        [disabled]="columnWeight() >= 12"
                        (click)="adjustColumnWidth(1)"
                      >
                        +
                      </button>
                    </div>
                  </div>
                }

                <div class="inspector-section">
                  <p class="eyebrow">Position &amp; size</p>
                  <div class="geometry-grid">
                    <div class="geom-row">
                      <span>Column</span>
                      <button
                        type="button"
                        class="step-btn"
                        aria-label="Move tile left"
                        data-testid="layout-move-left"
                        [disabled]="item.column <= 0"
                        (click)="moveSelected(-1, 0)"
                      >
                        −
                      </button>
                      <strong data-testid="layout-item-column">{{ item.column + 1 }}</strong>
                      <button
                        type="button"
                        class="step-btn"
                        aria-label="Move tile right"
                        data-testid="layout-move-right"
                        [disabled]="item.column + item.columnSpan >= columns()"
                        (click)="moveSelected(1, 0)"
                      >
                        +
                      </button>
                    </div>
                    <div class="geom-row">
                      <span>Row</span>
                      <button
                        type="button"
                        class="step-btn"
                        aria-label="Move tile up"
                        data-testid="layout-move-up"
                        [disabled]="item.row <= 0"
                        (click)="moveSelected(0, -1)"
                      >
                        −
                      </button>
                      <strong data-testid="layout-item-row">{{ item.row + 1 }}</strong>
                      <button
                        type="button"
                        class="step-btn"
                        aria-label="Move tile down"
                        data-testid="layout-move-down"
                        [disabled]="item.row + item.rowSpan >= rows()"
                        (click)="moveSelected(0, 1)"
                      >
                        +
                      </button>
                    </div>
                    <div class="geom-row">
                      <span>Width</span>
                      <button
                        type="button"
                        class="step-btn"
                        aria-label="Narrow tile"
                        data-testid="layout-width-dec"
                        [disabled]="item.columnSpan <= 1"
                        (click)="resizeSelected(-1, 0)"
                      >
                        −
                      </button>
                      <strong data-testid="layout-item-width">{{ item.columnSpan }}</strong>
                      <button
                        type="button"
                        class="step-btn"
                        aria-label="Widen tile"
                        data-testid="layout-width-inc"
                        [disabled]="item.column + item.columnSpan >= columns()"
                        (click)="resizeSelected(1, 0)"
                      >
                        +
                      </button>
                    </div>
                    <div class="geom-row">
                      <span>Height</span>
                      <button
                        type="button"
                        class="step-btn"
                        aria-label="Shorten tile"
                        data-testid="layout-height-dec"
                        [disabled]="item.rowSpan <= 1"
                        (click)="resizeSelected(0, -1)"
                      >
                        −
                      </button>
                      <strong data-testid="layout-item-height">{{ item.rowSpan }}</strong>
                      <button
                        type="button"
                        class="step-btn"
                        aria-label="Heighten tile"
                        data-testid="layout-height-inc"
                        [disabled]="item.row + item.rowSpan >= rows()"
                        (click)="resizeSelected(0, 1)"
                      >
                        +
                      </button>
                    </div>
                  </div>
                </div>
                <p class="hint gesture-hint">
                  Drag the tile on the grid to move it, or drag its right, bottom, or corner edge to
                  resize.
                </p>

                @if (selectedNameMissing()) {
                  <p class="layout-error" role="alert">Give this tile a name before saving.</p>
                }
                @if (item.key.role !== 'swiper') {
                  <div class="inspector-actions">
                    <div class="key-editor-action">
                      <button
                        type="button"
                        class="primary-button key-editor-button"
                        data-testid="layout-open-key-editor"
                        (click)="editKey(item.key.slot)"
                      >
                        <app-icon name="layout-grid" [size]="15" /> Open key editor
                      </button>
                      <div class="key-editor-reflection" aria-hidden="true">
                        <div class="key-editor-reflection-face"></div>
                      </div>
                    </div>
                  </div>
                }
              } @else if (selectedSpace(); as space) {
                <p class="eyebrow">Empty space</p>
                <h3>Column {{ space.column + 1 }} · Row {{ space.row + 1 }}</h3>
                <p class="hint">
                  This cell is spacing. Add a key slot or controller here, resize its row/column, or
                  leave it empty. To create a merged tile, press here and drag across the empty
                  cells you want to combine.
                </p>
                @if (activeRow() !== null && activeColumn() !== null) {
                  <div class="inspector-section size-section">
                    <p class="eyebrow">Row &amp; column size</p>
                    <div class="size-row">
                      <span>Row {{ activeRow()! + 1 }} height</span>
                      <button
                        type="button"
                        class="step-btn"
                        aria-label="Make row shorter"
                        data-testid="layout-row-height-dec"
                        [disabled]="rowWeight() <= 1"
                        (click)="adjustRowHeight(-1)"
                      >
                        −
                      </button>
                      <strong data-testid="layout-row-weight">{{ rowWeight() }}×</strong>
                      <button
                        type="button"
                        class="step-btn"
                        aria-label="Make row taller"
                        data-testid="layout-row-height-inc"
                        [disabled]="rowWeight() >= 12"
                        (click)="adjustRowHeight(1)"
                      >
                        +
                      </button>
                    </div>
                    <div class="size-row">
                      <span>Column {{ activeColumn()! + 1 }} width</span>
                      <button
                        type="button"
                        class="step-btn"
                        aria-label="Make column narrower"
                        data-testid="layout-col-width-dec"
                        [disabled]="columnWeight() <= 1"
                        (click)="adjustColumnWidth(-1)"
                      >
                        −
                      </button>
                      <strong data-testid="layout-column-weight">{{ columnWeight() }}×</strong>
                      <button
                        type="button"
                        class="step-btn"
                        aria-label="Make column wider"
                        data-testid="layout-col-width-inc"
                        [disabled]="columnWeight() >= 12"
                        (click)="adjustColumnWidth(1)"
                      >
                        +
                      </button>
                    </div>
                  </div>
                }

                <div class="inspector-actions">
                  <button
                    type="button"
                    class="primary-button"
                    data-testid="layout-add-key"
                    (click)="addAt(space.row, space.column, 'key')"
                  >
                    Add key here
                  </button>
                  <button
                    type="button"
                    class="ghost-button"
                    data-testid="layout-add-controller"
                    (click)="addAt(space.row, space.column, 'controller')"
                  >
                    Add controller here
                  </button>
                  <button
                    type="button"
                    class="ghost-button"
                    data-testid="layout-add-swiper"
                    (click)="addAt(space.row, space.column, 'swiper')"
                  >
                    Add swiper here
                  </button>
                </div>
              } @else {
                <p class="eyebrow">Build your deck</p>
                <h3>Select a cell or tile</h3>
                <p class="hint">
                  Drag across empty cells to create a merged tile and choose whether it is a key,
                  controller or swiper. Drag a tile to move it, or pull its edge or corner to
                  resize.
                </p>
                <div class="inspector-actions">
                  <button
                    type="button"
                    class="primary-button"
                    data-testid="layout-add-first-key"
                    (click)="addFirst('key')"
                  >
                    Add key
                  </button>
                  <button
                    type="button"
                    class="ghost-button"
                    data-testid="layout-add-first-controller"
                    (click)="addFirst('controller')"
                  >
                    Add controller
                  </button>
                  <button
                    type="button"
                    class="ghost-button"
                    data-testid="layout-add-first-swiper"
                    (click)="addFirst('swiper')"
                  >
                    Add swiper
                  </button>
                </div>
              }
            </aside>
          </div>

          <footer class="layout-foot">
            <p class="hint">
              Tip: drag across empty cells to merge them into one tile — then pick key, controller
              or swiper. Drag a tile to move it, or grab its edge/corner to resize.
            </p>
            <div class="foot-actions">
              <button type="button" class="ghost-button" [disabled]="saving()" (click)="close()">
                Cancel
              </button>
              <button
                type="button"
                class="primary-button"
                data-testid="layout-save"
                [disabled]="saving() || !canSave()"
                (click)="save()"
              >
                {{ saving() ? 'Saving…' : 'Save layout' }}
              </button>
            </div>
          </footer>
        }
      </section>
    </div>
  `,
  styles: `
    :host {
      display: block;
      height: 100dvh;
      min-height: 0;
      background: var(--bg);
    }

    .layout-page {
      height: 100%;
      min-height: 0;
      display: flex;
      justify-content: center;
      background: var(--bg);
    }

    .layout-panel {
      display: flex;
      flex-direction: column;
      width: 100%;
      max-width: 1400px;
      height: 100%;
      min-height: 0;
      background: var(--bg);
      color: var(--text);
      overflow: hidden;
    }

    .eyebrow {
      margin: 0 0 4px;
      color: var(--accent-text-soft);
      font-size: 0.68rem;
      font-weight: 700;
      letter-spacing: 0.1em;
      text-transform: uppercase;
    }

    h2 {
      margin: 0;
      font-size: 1.3rem;
      letter-spacing: -0.02em;
    }

    h3 {
      margin: 0 0 8px;
      font-size: 1.02rem;
    }

    .hint {
      margin: 6px 0 0;
      color: var(--muted);
      font-size: 0.8rem;
      line-height: 1.42;
    }

    .layout-loading {
      flex: 1;
      display: flex;
      align-items: center;
      justify-content: center;
      gap: 10px;
      color: var(--muted);
    }

    .layout-toolbar {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 7px 12px;
      padding: calc(10px + var(--safe-top)) calc(20px + var(--safe-right)) 8px
        calc(20px + var(--safe-left));
      border-bottom: 1px solid var(--border);
    }

    .layout-controls-toggle {
      display: none;
      align-items: center;
      justify-content: space-between;
      gap: 10px;
      width: 100%;
      border: 0;
      background: transparent;
      color: var(--text);
      font: inherit;
      text-align: left;
      cursor: pointer;
    }

    .layout-controls-toggle:focus-visible {
      outline: 2px solid var(--accent);
      outline-offset: -2px;
    }

    .layout-controls-summary {
      display: inline-flex;
      align-items: center;
      gap: 7px;
      min-width: 0;
    }

    .layout-controls-title {
      font-size: 0.78rem;
      font-weight: 650;
      white-space: nowrap;
    }

    .layout-controls-meta {
      overflow: hidden;
      color: var(--muted);
      font-size: 0.68rem;
      font-variant-numeric: tabular-nums;
      white-space: nowrap;
      text-overflow: ellipsis;
    }

    .layout-controls-chevron {
      flex: 0 0 auto;
      color: var(--muted);
      transition: transform 0.16s ease;
    }

    .layout-controls.controls-collapsed .layout-controls-chevron {
      transform: rotate(-90deg);
    }

    .toolbar-actions {
      display: flex;
      flex-wrap: wrap;
      gap: 5px;
    }

    .grid-stepper {
      display: inline-flex;
      align-items: center;
      gap: 6px;
      font-size: 0.8rem;
    }

    .stepper-label {
      color: var(--muted);
      font-weight: 600;
      margin-right: 2px;
    }

    .step-btn {
      width: 26px;
      height: 26px;
      border-radius: 8px;
      border: 1px solid var(--border);
      background: var(--field);
      color: var(--text);
      font-size: 0.96rem;
      line-height: 1;
      cursor: pointer;
      flex: 0 0 auto;
    }

    .step-btn:disabled {
      opacity: 0.32;
      cursor: default;
    }

    .grid-stepper strong {
      min-width: 28px;
      text-align: center;
      font-variant-numeric: tabular-nums;
    }

    .layout-presets {
      display: flex;
      flex-wrap: wrap;
      gap: 5px;
    }

    .preset {
      padding: 5px 8px;
      border-radius: 999px;
      border: 1px solid var(--border);
      background: transparent;
      color: var(--muted);
      font: inherit;
      font-size: 0.7rem;
      font-weight: 600;
      cursor: pointer;
    }

    .preset.active {
      border-color: var(--accent);
      background: color-mix(in srgb, var(--accent) 18%, transparent);
      color: var(--accent-text);
    }

    .layout-counts {
      order: 4;
      margin-left: auto;
      display: inline-flex;
      gap: 10px;
      color: var(--muted);
      font-size: 0.76rem;
      white-space: nowrap;
    }

    .layout-counts strong {
      color: var(--text);
      font-variant-numeric: tabular-nums;
    }

    .layout-note,
    .layout-error {
      margin: 6px calc(20px + var(--safe-right)) 0 calc(20px + var(--safe-left));
      padding: 5px 10px;
      border-radius: 10px;
      font-size: 0.75rem;
      line-height: 1.4;
    }

    .layout-note {
      border: 1px solid color-mix(in srgb, var(--warning) 40%, transparent);
      background: color-mix(in srgb, var(--warning) 10%, transparent);
      color: var(--warning-text);
    }

    .layout-error {
      border: 1px solid color-mix(in srgb, var(--danger) 42%, transparent);
      background: color-mix(in srgb, var(--danger) 10%, transparent);
      color: var(--danger-text);
    }

    .layout-body {
      flex: 1;
      min-height: 0;
      display: grid;
      grid-template-columns: minmax(0, 1fr) 292px;
      grid-template-rows: minmax(0, 1fr);
      gap: 14px;
      padding: 9px calc(20px + var(--safe-right)) 9px calc(20px + var(--safe-left));
      overflow: hidden;
    }

    .layout-canvas-wrap {
      min-width: 0;
      min-height: 340px;
      display: flex;
      align-items: stretch;
      justify-content: center;
      overflow: auto;
    }

    .layout-canvas {
      display: grid;
      grid-template-columns: var(--col-template, repeat(var(--cols), minmax(0, 1fr)));
      grid-template-rows: var(--row-template, repeat(var(--rows), minmax(0, 1fr)));
      gap: var(--layout-gap, 8px);
      width: 100%;
      max-width: 800px;
      height: 100%;
      min-height: 0;
      padding: 8px;
      border-radius: 18px;
      border: 1px solid var(--border);
      background:
        radial-gradient(
          circle at 15% 0%,
          color-mix(in srgb, var(--accent) 12%, transparent),
          transparent 55%
        ),
        var(--well);
    }

    .layout-cell {
      position: relative;
      display: flex;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      gap: 4px;
      min-width: 0;
      min-height: 0;
      padding: 6px 5px;
      border-radius: clamp(9px, 1.4vw, 14px);
      border: 1px solid var(--border);
      background: var(--field);
      color: var(--text);
      font: inherit;
      text-align: center;
      cursor: pointer;
      overflow: hidden;
      user-select: none;
      touch-action: none;
      transition:
        border-color 0.15s ease,
        transform 0.15s ease,
        background 0.15s ease;
    }

    .layout-cell:hover {
      border-color: color-mix(in srgb, var(--accent) 62%, var(--border));
    }

    .layout-cell.selected {
      border-color: var(--accent);
      box-shadow:
        0 0 0 2px color-mix(in srgb, var(--accent) 55%, transparent),
        0 8px 22px -12px color-mix(in srgb, var(--accent) 65%, transparent);
      z-index: 1;
    }

    .layout-cell.empty {
      border-style: dashed;
      border-color: color-mix(in srgb, var(--border-strong) 72%, transparent);
      background: color-mix(in srgb, var(--well) 60%, transparent);
      color: var(--faint);
      cursor: crosshair;
    }

    .layout-cell.occupied {
      background: linear-gradient(
        160deg,
        color-mix(in srgb, var(--key-accent-default) 8%, var(--key-surface)),
        var(--key-surface-2)
      );
      border-color: var(--key-border);
      cursor: grab;
    }

    .layout-cell.is-controller {
      border-style: solid;
    }

    .layout-canvas.dragging .layout-cell.occupied {
      cursor: grabbing;
    }

    /* Direct manipulation handles: drag the right edge, bottom edge, or corner. */
    .resize-handle {
      position: absolute;
      z-index: 2;
      opacity: 0;
      pointer-events: none;
      touch-action: none;
      transition: opacity 0.12s ease;
    }

    .resize-handle::after {
      content: '';
      position: absolute;
      background: var(--accent);
      border-radius: 999px;
      box-shadow: 0 0 0 2px var(--well);
      opacity: 0.9;
    }

    .layout-cell:hover .resize-handle,
    .layout-cell.selected .resize-handle,
    .layout-cell:focus-visible .resize-handle {
      opacity: 1;
      pointer-events: auto;
    }

    .resize-handle-e {
      top: 22%;
      right: 0;
      width: 16px;
      height: 56%;
      cursor: ew-resize;
    }

    .resize-handle-e::after {
      top: 50%;
      right: 2px;
      width: 5px;
      height: 24px;
      transform: translateY(-50%);
    }

    .resize-handle-s {
      bottom: 0;
      left: 22%;
      width: 56%;
      height: 16px;
      cursor: ns-resize;
    }

    .resize-handle-s::after {
      bottom: 2px;
      left: 50%;
      width: 24px;
      height: 5px;
      transform: translateX(-50%);
    }

    .resize-handle-se {
      right: 0;
      bottom: 0;
      width: 24px;
      height: 24px;
      cursor: nwse-resize;
    }

    .resize-handle-se::after {
      right: 5px;
      bottom: 5px;
      width: 11px;
      height: 11px;
      border-radius: 0 0 4px 0;
      border-right: 2.5px solid var(--accent);
      border-bottom: 2.5px solid var(--accent);
      background: transparent;
      box-shadow: none;
    }

    @media (pointer: coarse) {
      .resize-handle {
        opacity: 0.75;
        pointer-events: auto;
      }
    }

    .layout-drag-preview {
      position: relative;
      z-index: 5;
      display: flex;
      align-items: center;
      justify-content: center;
      min-width: 0;
      min-height: 0;
      border: 2px solid var(--accent);
      border-radius: clamp(9px, 1.4vw, 14px);
      background: color-mix(in srgb, var(--accent) 17%, transparent);
      box-shadow:
        0 0 0 3px color-mix(in srgb, var(--accent) 28%, transparent),
        0 12px 30px -14px color-mix(in srgb, var(--accent) 70%, transparent);
      pointer-events: none;
    }

    .layout-drag-preview span {
      padding: 3px 8px;
      border-radius: 999px;
      background: color-mix(in srgb, var(--well) 86%, transparent);
      color: var(--accent-text);
      font-size: 0.68rem;
      font-weight: 800;
      font-variant-numeric: tabular-nums;
      white-space: nowrap;
    }

    .layout-drag-preview.invalid {
      border-color: var(--danger);
      background: color-mix(in srgb, var(--danger) 16%, transparent);
      box-shadow: 0 0 0 3px color-mix(in srgb, var(--danger) 22%, transparent);
    }

    .layout-drag-preview.invalid span {
      color: var(--danger-text);
    }

    .layout-drag-preview.pending {
      border-style: dashed;
    }

    .create-backdrop {
      position: fixed;
      inset: 0;
      z-index: 70;
      display: grid;
      place-items: center;
      padding: 18px;
      background: color-mix(in srgb, #02060c 64%, transparent);
      backdrop-filter: blur(4px);
    }

    .create-dialog {
      width: min(460px, 100%);
      max-height: calc(100dvh - 36px);
      overflow: auto;
      padding: 16px;
      border-radius: 20px;
      border: 1px solid color-mix(in srgb, var(--accent) 42%, var(--border));
      background: var(--well);
      box-shadow: 0 24px 80px -20px rgba(0, 0, 0, 0.82);
    }

    .create-head {
      display: flex;
      align-items: flex-start;
      justify-content: space-between;
      gap: 12px;
    }

    .create-head h3 {
      margin: 3px 0 0;
      font-size: 1.08rem;
      line-height: 1.2;
    }

    .create-options {
      display: flex;
      flex-direction: column;
      gap: 8px;
      margin-top: 14px;
    }

    .create-option {
      display: flex;
      align-items: center;
      gap: 11px;
      width: 100%;
      padding: 10px 11px;
      border-radius: 14px;
      border: 1px solid var(--border);
      background: var(--field);
      color: var(--text);
      font: inherit;
      text-align: left;
      cursor: pointer;
      transition:
        border-color 0.15s ease,
        background 0.15s ease,
        transform 0.15s ease;
    }

    .create-option:hover,
    .create-option:focus-visible {
      border-color: var(--accent);
      background: color-mix(in srgb, var(--accent) 12%, var(--field));
      outline: none;
    }

    .create-option:active {
      transform: scale(0.99);
    }

    .create-option-icon {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      flex: 0 0 auto;
      width: 40px;
      height: 40px;
      border-radius: 12px;
      background: color-mix(in srgb, var(--accent) 16%, var(--well));
      color: var(--accent-text);
    }

    .create-option-text {
      display: flex;
      flex-direction: column;
      gap: 2px;
      min-width: 0;
    }

    .create-option-text strong {
      font-size: 0.86rem;
    }

    .create-option-text small {
      color: var(--muted);
      font-size: 0.72rem;
      line-height: 1.35;
    }

    .create-hint {
      margin: 11px 2px 0;
    }

    .gesture-hint {
      margin: 7px 0 0;
    }

    .layout-canvas.dense .layout-cell {
      gap: 2px;
      padding: 4px 4px;
    }

    .layout-canvas.dense .cell-kind {
      display: none;
    }

    .layout-canvas.dense .cell-index {
      top: 2px;
      left: 4px;
      font-size: 0.5rem;
    }

    .cell-index {
      position: absolute;
      top: 4px;
      left: 6px;
      font-size: 0.58rem;
      font-weight: 700;
      color: var(--faint);
      font-variant-numeric: tabular-nums;
    }

    .span-badge {
      position: absolute;
      top: 3px;
      right: 5px;
      font-size: 0.54rem;
      font-weight: 700;
      color: var(--key-muted);
      background: color-mix(in srgb, var(--well) 70%, transparent);
      border-radius: 5px;
      padding: 1px 4px;
      font-variant-numeric: tabular-nums;
    }

    .cell-icon {
      display: flex;
      color: var(--key-accent-default);
    }

    .cell-label {
      max-width: 100%;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
      font-size: 0.7rem;
      font-weight: 650;
      line-height: 1.2;
    }

    .cell-kind {
      font-size: 0.56rem;
      font-weight: 700;
      letter-spacing: 0.06em;
      text-transform: uppercase;
      color: var(--key-muted);
    }

    .empty-plus {
      font-size: 1.05rem;
      line-height: 1;
      opacity: 0.65;
    }

    .layout-inspector {
      min-width: 0;
      padding: 9px 11px;
      border-radius: 16px;
      border: 1px solid var(--border);
      background: var(--well);
      align-self: start;
      max-height: 100%;
      overflow: auto;
    }

    .inspector-head {
      display: flex;
      align-items: flex-start;
      justify-content: space-between;
      gap: 8px;
    }

    .inspector-head > div {
      min-width: 0;
    }

    .inspector-head h3 {
      margin-bottom: 0;
    }

    .inspector-remove {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      flex: 0 0 auto;
      width: 30px;
      height: 30px;
      min-height: 30px;
      padding: 0;
      margin-top: -2px;
      border-radius: 50%;
      border: 1px solid var(--border);
      background: color-mix(in srgb, var(--muted) 10%, transparent);
      color: var(--muted);
      cursor: pointer;
      transition:
        color 0.15s ease,
        border-color 0.15s ease,
        background 0.15s ease;
    }

    .inspector-remove:hover {
      color: var(--danger-text);
      border-color: color-mix(in srgb, var(--danger) 55%, transparent);
      background: color-mix(in srgb, var(--danger) 16%, transparent);
    }

    .field {
      display: flex;
      flex-direction: column;
      gap: 5px;
      margin: 4px 0;
      font-size: 0.74rem;
      font-weight: 650;
      color: var(--muted);
    }

    .field input,
    .field select {
      width: 100%;
      box-sizing: border-box;
      padding: 6px 8px;
      border-radius: 10px;
      border: 1px solid var(--border);
      background: var(--field);
      color: var(--text);
      font: inherit;
      font-size: 0.83rem;
    }

    .field input:focus-visible,
    .field select:focus-visible {
      outline: 2px solid var(--accent);
      outline-offset: 1px;
    }

    .kind-row {
      display: grid;
      grid-template-columns: repeat(3, minmax(0, 1fr));
      gap: 5px;
      margin: 4px 0;
    }

    .kind-row.swiper-choice {
      grid-template-columns: 1fr 1fr;
      margin-top: 2px;
    }

    .swiper-config {
      margin-top: 6px;
      padding-top: 6px;
      border-top: 1px solid var(--border);
    }

    .kind-btn {
      padding: 5px 6px;
      border-radius: 9px;
      border: 1px solid var(--border);
      background: var(--field);
      color: var(--muted);
      font: inherit;
      font-size: 0.72rem;
      font-weight: 650;
      cursor: pointer;
    }

    .kind-btn.active {
      border-color: var(--accent);
      color: var(--accent-text);
      background: color-mix(in srgb, var(--accent) 16%, transparent);
    }

    .inspector-section {
      margin-top: 6px;
      padding-top: 5px;
      border-top: 1px solid var(--border);
    }

    .geometry-grid {
      display: grid;
      grid-template-columns: 1fr 1fr;
      gap: 4px 8px;
    }

    .geom-row {
      display: grid;
      grid-template-columns: 1fr 22px 20px 22px;
      align-items: center;
      gap: 3px;
      font-size: 0.7rem;
      color: var(--muted);
    }

    .geom-row strong {
      text-align: center;
      color: var(--text);
      font-variant-numeric: tabular-nums;
      font-size: 0.78rem;
    }

    .geom-row .step-btn {
      width: 22px;
      height: 22px;
      border-radius: 7px;
      font-size: 0.85rem;
    }

    .size-section {
      margin-top: 8px;
    }

    .size-row {
      display: grid;
      grid-template-columns: 1fr 23px 30px 23px;
      align-items: center;
      gap: 3px;
      margin: 3px 0;
      font-size: 0.72rem;
      color: var(--muted);
    }

    .size-row strong {
      text-align: center;
      color: var(--text);
      font-variant-numeric: tabular-nums;
      font-size: 0.8rem;
    }

    .size-row .step-btn {
      width: 23px;
      height: 23px;
      border-radius: 7px;
      font-size: 0.85rem;
    }

    .inspector-actions {
      position: sticky;
      bottom: -9px;
      z-index: 2;
      display: flex;
      flex-direction: row;
      flex-wrap: wrap;
      gap: 6px;
      margin-top: 6px;
      padding: 6px 0 8px;
      background: linear-gradient(
        to top,
        var(--well) 78%,
        color-mix(in srgb, var(--well) 0%, transparent)
      );
    }

    .inspector-actions button {
      flex: 1 1 116px;
      width: auto;
      justify-content: center;
    }

    .inspector-actions .key-editor-button {
      flex: 0 0 auto;
      width: 100%;
      min-height: 42px;
      font-weight: 650;
      transition:
        background 0.16s ease,
        box-shadow 0.16s ease,
        transform 0.1s ease;
      box-shadow:
        0 10px 26px -10px color-mix(in srgb, var(--accent-strong) 96%, transparent),
        0 18px 38px -22px color-mix(in srgb, var(--accent) 90%, transparent),
        inset 0 1px 0 color-mix(in srgb, white 38%, transparent);
    }

    .inspector-actions .key-editor-button:hover:not(:disabled) {
      transform: translateY(-1px);
      box-shadow:
        0 12px 30px -10px color-mix(in srgb, var(--accent-strong) 100%, transparent),
        0 22px 44px -22px color-mix(in srgb, var(--accent) 100%, transparent),
        inset 0 1px 0 color-mix(in srgb, white 44%, transparent);
    }

    .inspector-actions .key-editor-button:active:not(:disabled) {
      transform: translateY(1px);
    }

    .key-editor-action {
      display: flex;
      flex: 1 1 100%;
      flex-direction: column;
      min-width: 0;
    }

    /* True mirror: an upside-down copy of the button fading into the panel. */
    .key-editor-reflection {
      height: 26px;
      margin-top: 5px;
      overflow: hidden;
      pointer-events: none;
      opacity: 0.34;
      transition: opacity 0.16s ease;
      -webkit-mask-image: linear-gradient(
        to bottom,
        rgba(0, 0, 0, 0.8) 0%,
        rgba(0, 0, 0, 0.35) 45%,
        transparent 92%
      );
      mask-image: linear-gradient(
        to bottom,
        rgba(0, 0, 0, 0.8) 0%,
        rgba(0, 0, 0, 0.35) 45%,
        transparent 92%
      );
    }

    .key-editor-reflection-face {
      display: flex;
      align-items: center;
      justify-content: center;
      height: 43px;
      border-radius: 12px;
      background: linear-gradient(180deg, var(--accent-gradient-start), var(--accent-strong));
      transform: scaleY(-1);
      filter: blur(1px);
    }

    .key-editor-action:hover .key-editor-reflection {
      opacity: 0.46;
    }

    code {
      font-family: var(--font-mono, ui-monospace, monospace);
      font-size: 0.72rem;
      word-break: break-all;
      color: var(--text-soft);
    }

    .layout-foot {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: 10px;
      padding: 8px calc(20px + var(--safe-right)) calc(11px + var(--safe-bottom))
        calc(20px + var(--safe-left));
      border-top: 1px solid var(--border);
    }

    .layout-foot .hint {
      margin: 0;
      flex: 1;
      min-width: 180px;
    }

    .foot-actions {
      display: flex;
      gap: 8px;
    }

    @media (max-width: 900px), (pointer: coarse) {
      .layout-panel {
        height: 100%;
      }

      .layout-controls-toggle {
        display: flex;
        padding: calc(10px + var(--safe-top)) calc(14px + var(--safe-right)) 8px
          calc(14px + var(--safe-left));
      }

      .layout-controls.controls-collapsed .layout-controls-toggle {
        padding-bottom: 10px;
        border-bottom: 1px solid var(--border);
      }

      .layout-controls.controls-collapsed .layout-toolbar {
        display: none;
      }

      .layout-toolbar {
        gap: 7px 10px;
        padding: 8px calc(14px + var(--safe-right)) 8px calc(14px + var(--safe-left));
      }

      .layout-counts {
        order: 1;
        margin-left: 0;
        width: auto;
        flex-wrap: wrap;
        gap: 2px 5px;
        font-size: 0.66rem;
      }

      .layout-presets,
      .toolbar-actions {
        order: 2;
      }

      .layout-body {
        display: flex;
        flex-direction: column;
        gap: 14px;
        padding: 10px calc(14px + var(--safe-right)) 10px calc(14px + var(--safe-left));
        overflow: auto;
      }

      .layout-canvas-wrap {
        flex: 0 0 auto;
        align-items: flex-start;
        overflow: visible;
        min-height: 0;
      }

      .layout-canvas {
        height: auto;
        min-height: 0;
        max-height: none;
        grid-template-rows: none;
        grid-auto-rows: minmax(56px, auto);
        align-content: start;
      }

      .layout-inspector {
        flex: 0 0 auto;
        max-height: none;
      }

      .layout-note,
      .layout-error {
        margin: 6px calc(14px + var(--safe-right)) 0 calc(14px + var(--safe-left));
      }

      .layout-foot {
        padding: 8px calc(14px + var(--safe-right)) calc(12px + var(--safe-bottom))
          calc(14px + var(--safe-left));
      }
    }

    /* Touch screens: vertical swipes on the grid scroll the page instead of
       dragging a tile. Mouse drag-to-merge/move/resize stays available on
       pointer-fine desktops; touch users edit spans via the inspector steppers. */
    @media (pointer: coarse) {
      .layout-cell {
        touch-action: pan-y;
        cursor: pointer;
      }

      .layout-cell.empty {
        cursor: pointer;
      }

      .resize-handle {
        display: none !important;
      }

      .layout-body {
        -webkit-overflow-scrolling: touch;
        overscroll-behavior: contain;
      }
    }

    @media (prefers-reduced-motion: reduce) {
      .layout-cell {
        transition: none;
      }
    }
  `,
})
export class LayoutManager implements OnInit {
  private readonly api = inject(ClientApi);
  private readonly store = inject(ClientStore);
  private readonly toasts = inject(ToastService);
  private readonly router = inject(Router);

  readonly profileId = input.required<string>();

  protected readonly presets = GRID_PRESETS;
  protected readonly iconNames = ICON_NAMES;
  protected readonly iconLabels = ICON_LABELS;

  protected readonly loading = signal(true);
  protected readonly controlsOpen = signal(true);
  protected readonly saving = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly note = signal<string | null>(null);
  protected readonly profile = signal<ProfileDto | null>(null);
  protected readonly columns = signal(5);
  protected readonly rows = signal(3);
  protected readonly keys = signal<ProfileKey[]>([]);
  protected readonly rowHeights = signal<number[]>([]);
  protected readonly columnWidths = signal<number[]>([]);
  protected readonly gap = signal(DEFAULT_GAP);
  protected readonly selectedSlot = signal<number | null>(null);
  protected readonly selectedSpace = signal<{ row: number; column: number } | null>(null);
  /** Live rectangle shown while dragging to create, move, or resize a tile. */
  protected readonly dragPreview = signal<DragPreview | null>(null);
  /** Empty rectangle awaiting its tile kind after a drag-to-merge gesture. */
  protected readonly pendingCreate = signal<GridRect | null>(null);
  private pointerDrag: PointerDrag | null = null;
  private suppressClick = false;
  private readonly canvasRef = viewChild<ElementRef<HTMLElement>>('layoutCanvas');
  private readonly nameInputRef = viewChild<ElementRef<HTMLInputElement>>('layoutNameInput');
  private readonly createDialogRef = viewChild<ElementRef<HTMLElement>>('layoutCreateDialog');

  protected readonly placedItems = computed<PlacedItem[]>(() =>
    this.keys()
      .map((key) => {
        const rect = this.placementOf(key);
        return {
          key,
          row: rect.row,
          column: rect.column,
          columnSpan: rect.columnSpan,
          rowSpan: rect.rowSpan,
          slot: rect.row * this.columns() + rect.column,
        };
      })
      .sort(
        (left, right) =>
          left.row - right.row || left.column - right.column || left.key.slot - right.key.slot,
      ),
  );
  /** Effective names/icons for bound actions, for key tiles without a label. */
  private readonly actionLookup = computed(() => {
    const lookup = new Map<string, { label: string; icon: string | null }>();
    const custom = typeof this.store.customActions === 'function' ? this.store.customActions() : [];
    for (const action of custom) {
      lookup.set(action.id, { label: action.name, icon: action.icon ?? null });
    }
    const snapshot = typeof this.store.snapshot === 'function' ? this.store.snapshot() : null;
    for (const action of snapshot?.catalog?.actions ?? []) {
      lookup.set(action.id, { label: action.name, icon: action.icon ?? null });
    }
    return lookup;
  });
  protected readonly spaces = computed<GridCell[]>(() => {
    const cols = this.columns();
    const rows = this.rows();
    const occupied = new Set<number>();
    for (const item of this.placedItems()) {
      for (let row = item.row; row < item.row + item.rowSpan; row += 1) {
        for (let column = item.column; column < item.column + item.columnSpan; column += 1) {
          occupied.add(row * cols + column);
        }
      }
    }
    const cells: GridCell[] = [];
    for (let row = 0; row < rows; row += 1) {
      for (let column = 0; column < cols; column += 1) {
        const slot = row * cols + column;
        if (!occupied.has(slot)) cells.push({ row, column, slot });
      }
    }
    return cells;
  });
  protected readonly selectedItem = computed<PlacedItem | null>(
    () => this.placedItems().find((item) => item.key.slot === this.selectedSlot()) ?? null,
  );
  protected readonly selectedKey = computed(() => this.selectedItem()?.key ?? null);
  protected readonly activeRow = computed(() => {
    const item = this.selectedItem();
    if (item) return item.row;
    return this.selectedSpace()?.row ?? null;
  });
  protected readonly activeColumn = computed(() => {
    const item = this.selectedItem();
    if (item) return item.column;
    return this.selectedSpace()?.column ?? null;
  });
  protected readonly rowWeight = computed(() => {
    const row = this.activeRow();
    return row === null ? 1 : (this.rowHeights()[row] ?? 1);
  });
  protected readonly columnWeight = computed(() => {
    const column = this.activeColumn();
    return column === null ? 1 : (this.columnWidths()[column] ?? 1);
  });
  protected readonly actionCount = computed(
    () => this.keys().filter((key) => key.actionId !== null).length,
  );
  protected readonly controllerCount = computed(
    () => this.keys().filter((key) => key.actionId === null && key.role === 'controller').length,
  );
  protected readonly swiperCount = computed(
    () => this.keys().filter((key) => key.actionId === null && key.role === 'swiper').length,
  );
  protected readonly keySlotCount = computed(
    () =>
      this.keys().filter(
        (key) => key.actionId === null && key.role !== 'controller' && key.role !== 'swiper',
      ).length,
  );
  protected readonly keyCount = computed(() => this.actionCount() + this.keySlotCount());
  protected readonly spaceCount = computed(() => this.spaces().length);
  protected readonly columnTemplate = computed(() =>
    trackTemplate(this.columnWidths(), this.columns()),
  );
  protected readonly rowTemplate = computed(() => trackTemplate(this.rowHeights(), this.rows()));
  protected readonly selectedNameMissing = computed(() => {
    const key = this.selectedKey();
    return key !== null && key.actionId === null && !(key.label ?? '').trim();
  });
  protected readonly canSave = computed(
    () =>
      !this.loading() &&
      !this.saving() &&
      this.keys().every((key) => key.actionId !== null || (key.label ?? '').trim().length > 0),
  );

  ngOnInit(): void {
    void this.load();
  }

  @HostListener('document:keydown.escape', ['$event'])
  protected onEscape(event: Event): void {
    if (this.saving()) return;
    if (this.pointerDrag) {
      event.preventDefault();
      this.cancelPointerDrag();
      return;
    }
    if (this.pendingCreate()) {
      event.preventDefault();
      this.cancelPendingCreate();
      return;
    }
    if (this.selectedSlot() !== null || this.selectedSpace() !== null) {
      event.preventDefault();
      this.selectedSlot.set(null);
      this.selectedSpace.set(null);
    }
  }

  private async load(): Promise<void> {
    try {
      const profile = await this.api.getProfile(this.profileId());
      const columns = profile.layout.columns;
      const rows = profile.layout.rows;
      this.profile.set(profile);
      this.columns.set(columns);
      this.rows.set(rows);
      this.rowHeights.set(
        Array.from({ length: rows }, (_, index) => profile.layoutOptions?.rowHeights?.[index] ?? 1),
      );
      this.columnWidths.set(
        Array.from(
          { length: columns },
          (_, index) => profile.layoutOptions?.columnWidths?.[index] ?? 1,
        ),
      );
      this.gap.set(profile.layoutOptions?.gap ?? DEFAULT_GAP);
      this.keys.set(
        profile.keys.map((key) => {
          const placement = key.placement ?? defaultPlacement(key.slot, columns);
          return {
            ...key,
            placement,
            slot: placement.row * columns + placement.column,
          };
        }),
      );
    } catch (error) {
      this.error.set(errorMessage(error));
    } finally {
      this.loading.set(false);
    }
  }

  protected close(): void {
    if (this.saving()) return;
    void this.router.navigateByUrl('/deck');
  }

  protected toggleControls(): void {
    this.controlsOpen.update((open) => !open);
  }

  protected iconName(key: ProfileKey): ProtocolIconName {
    let icon = key.icon ?? '';
    if (!icon && key.actionId) {
      icon = this.actionLookup().get(key.actionId)?.icon ?? '';
    }
    return isProtocolIconName(icon) ? icon : 'command';
  }

  protected displayLabel(key: ProfileKey): string {
    const label = (key.label ?? '').trim();
    if (label) return label;
    if (key.actionId) {
      return this.actionLookup().get(key.actionId)?.label ?? key.actionId;
    }
    return key.role === 'controller' ? 'Controller' : 'Key';
  }

  private swiperFeatureLabel(target: SwiperTargetDto): string {
    return target === 'brightness' ? 'Brightness' : 'Volume';
  }

  private isAutoGeneratedSwiperLabel(label: string | null | undefined): boolean {
    const name = (label ?? '').trim();
    if (!name || name === 'Volume' || name === 'Brightness') return true;
    return /^(?:Fader|Knob|Pad|Display|Controller|Swiper|New key|Key slot|Key)(?:\s+\d+)?$/i.test(
      name,
    );
  }

  private swiperIcon(target: SwiperTargetDto, current: string | null): string {
    if (target === 'brightness') {
      return current === null || current === 'volume-up' ? 'lightbulb' : current;
    }
    return current === null || current === 'lightbulb' ? 'volume-up' : current;
  }

  protected cellIconSize(): number {
    return this.rows() >= 7 ? 16 : 22;
  }

  protected itemIconSize(item: PlacedItem): number {
    if (item.rowSpan > 1) return 24;
    return this.cellIconSize();
  }

  private placementOf(key: ProfileKey): KeyPlacementDto {
    return key.placement ?? defaultPlacement(key.slot, this.columns());
  }

  protected selectItem(slot: number): void {
    this.selectedSlot.set(slot);
    this.selectedSpace.set(null);
    this.error.set(null);
  }

  protected selectSpace(space: { row: number; column: number }): void {
    this.selectedSpace.set({ row: space.row, column: space.column });
    this.selectedSlot.set(null);
    this.error.set(null);
  }

  protected onTileClick(slot: number): void {
    if (this.suppressClick) return;
    this.selectItem(slot);
  }

  protected onEmptyClick(space: { row: number; column: number }): void {
    if (this.suppressClick) return;
    this.selectSpace(space);
  }

  protected onEmptyPointerDown(event: PointerEvent, space: { row: number; column: number }): void {
    if (this.saving() || (event.pointerType === 'mouse' && event.button !== 0)) return;
    // Touch selection happens on tap (click), not pointerdown, so scrolling a
    // grid starting on a cell does not change the inspector selection.
    if (event.pointerType !== 'touch') this.selectSpace(space);
    const origin = event.currentTarget as HTMLElement;
    this.beginPointerDrag(origin, event);
    this.pointerDrag = {
      mode: 'create',
      pointerId: event.pointerId,
      origin,
      startX: event.clientX,
      startY: event.clientY,
      startRow: space.row,
      startColumn: space.column,
      moved: false,
    };
    this.error.set(null);
    this.dragPreview.set(null);
  }

  protected onTilePointerDown(event: PointerEvent, item: PlacedItem): void {
    if (this.saving() || (event.pointerType === 'mouse' && event.button !== 0)) return;
    if (event.pointerType !== 'touch') this.selectItem(item.key.slot);
    const origin = event.currentTarget as HTMLElement;
    this.beginPointerDrag(origin, event);
    const point = this.gridCellAtPoint(event.clientX, event.clientY);
    this.pointerDrag = {
      mode: 'move',
      pointerId: event.pointerId,
      origin,
      startX: event.clientX,
      startY: event.clientY,
      moved: false,
      slot: item.key.slot,
      grabColumn: clamp(point.column - item.column, 0, Math.max(0, item.columnSpan - 1)),
      grabRow: clamp(point.row - item.row, 0, Math.max(0, item.rowSpan - 1)),
      column: item.column,
      row: item.row,
      columnSpan: item.columnSpan,
      rowSpan: item.rowSpan,
    };
    this.error.set(null);
    this.dragPreview.set(null);
  }

  protected onResizePointerDown(event: PointerEvent, item: PlacedItem, handle: ResizeHandle): void {
    if (this.saving() || (event.pointerType === 'mouse' && event.button !== 0)) return;
    event.preventDefault();
    event.stopPropagation();
    this.selectItem(item.key.slot);
    const origin = event.currentTarget as HTMLElement;
    this.beginPointerDrag(origin, event);
    this.pointerDrag = {
      mode: 'resize',
      pointerId: event.pointerId,
      origin,
      startX: event.clientX,
      startY: event.clientY,
      moved: false,
      slot: item.key.slot,
      handle,
      base: this.placementOf(item.key),
    };
    this.error.set(null);
    this.dragPreview.set(null);
  }

  protected onCanvasPointerMove(event: PointerEvent): void {
    const drag = this.pointerDrag;
    if (!drag || drag.pointerId !== event.pointerId) return;
    if (
      !drag.moved &&
      Math.hypot(event.clientX - drag.startX, event.clientY - drag.startY) < DRAG_THRESHOLD_PX
    ) {
      return;
    }
    if (!drag.moved && event.pointerType === 'touch' && drag.mode !== 'resize') {
      // Leave vertical swipes to the browser so the page scrolls; only a
      // clearly horizontal drag starts a touch move/merge gesture.
      const dx = Math.abs(event.clientX - drag.startX);
      const dy = Math.abs(event.clientY - drag.startY);
      if (dx <= dy || Math.hypot(dx, dy) < TOUCH_DRAG_THRESHOLD_PX) return;
    }
    drag.moved = true;
    event.preventDefault();
    const point = this.gridCellAtPoint(event.clientX, event.clientY);
    if (drag.mode === 'create') {
      const rect = this.rectBetween({ row: drag.startRow, column: drag.startColumn }, point);
      this.dragPreview.set({
        ...rect,
        mode: 'create',
        valid: this.rectFits(rect) && this.rectIsFree(rect),
      });
      return;
    }
    if (drag.mode === 'move') {
      const column = clamp(point.column - drag.grabColumn, 0, this.columns() - drag.columnSpan);
      const row = clamp(point.row - drag.grabRow, 0, this.rows() - drag.rowSpan);
      const rect: GridRect = {
        column,
        row,
        columnSpan: drag.columnSpan,
        rowSpan: drag.rowSpan,
      };
      this.dragPreview.set({ ...rect, mode: 'move', valid: this.rectIsFree(rect, drag.slot) });
      return;
    }
    const base = drag.base;
    const columnSpan =
      drag.handle === 's'
        ? base.columnSpan
        : clamp(point.column - base.column + 1, 1, this.columns() - base.column);
    const rowSpan =
      drag.handle === 'e'
        ? base.rowSpan
        : clamp(point.row - base.row + 1, 1, this.rows() - base.row);
    const rect: GridRect = { column: base.column, row: base.row, columnSpan, rowSpan };
    this.dragPreview.set({ ...rect, mode: 'resize', valid: this.rectIsFree(rect, drag.slot) });
  }

  protected onCanvasPointerUp(event: PointerEvent): void {
    const drag = this.pointerDrag;
    if (!drag || drag.pointerId !== event.pointerId) return;
    const preview = this.dragPreview();
    const moved = drag.moved;
    this.releasePointerDrag();
    if (!moved) return;
    this.suppressNextClick();
    if (drag.mode === 'create') {
      if (!preview) return;
      if (preview.columnSpan === 1 && preview.rowSpan === 1) {
        this.selectSpace({ row: drag.startRow, column: drag.startColumn });
        return;
      }
      if (!preview.valid) {
        this.error.set('That selection overlaps an existing tile — drag across empty cells only.');
        return;
      }
      this.selectedSlot.set(null);
      this.selectedSpace.set(null);
      this.pendingCreate.set({
        row: preview.row,
        column: preview.column,
        columnSpan: preview.columnSpan,
        rowSpan: preview.rowSpan,
      });
      this.error.set(null);
      this.focusCreateDialog();
      return;
    }
    if (!preview || !preview.valid) {
      this.error.set(
        drag.mode === 'move'
          ? 'That spot overlaps another tile — drop it on empty cells.'
          : 'That size would overlap another tile.',
      );
      return;
    }
    if (drag.mode === 'move') {
      const nextSlot = preview.row * this.columns() + preview.column;
      this.keys.update((keys) =>
        keys
          .map((key) =>
            key.slot === drag.slot
              ? {
                  ...key,
                  slot: nextSlot,
                  placement: {
                    column: preview.column,
                    row: preview.row,
                    columnSpan: drag.columnSpan,
                    rowSpan: drag.rowSpan,
                  },
                }
              : key,
          )
          .sort((left, right) => left.slot - right.slot),
      );
      this.selectedSlot.set(nextSlot);
      this.error.set(null);
      this.note.set(`Moved to column ${preview.column + 1}, row ${preview.row + 1}.`);
      return;
    }
    const placement: KeyPlacementDto = {
      column: preview.column,
      row: preview.row,
      columnSpan: preview.columnSpan,
      rowSpan: preview.rowSpan,
    };
    this.keys.update((keys) =>
      keys.map((key) => (key.slot === drag.slot ? { ...key, placement } : key)),
    );
    this.error.set(null);
    this.note.set(`Resized to ${preview.columnSpan} × ${preview.rowSpan}.`);
  }

  protected onCanvasPointerCancel(event: PointerEvent): void {
    const drag = this.pointerDrag;
    if (!drag || drag.pointerId !== event.pointerId) return;
    this.cancelPointerDrag();
  }

  protected choosePendingKind(kind: AddKind): void {
    const pending = this.pendingCreate();
    if (!pending) return;
    this.pendingCreate.set(null);
    this.dragPreview.set(null);
    if (this.addAt(pending.row, pending.column, kind, pending.columnSpan, pending.rowSpan)) {
      const label =
        kind === 'controller' ? 'controller' : kind === 'swiper' ? 'swiper' : 'key slot';
      this.note.set(
        `${pending.columnSpan} × ${pending.rowSpan} ${label} created — name it in the panel and press Save layout.`,
      );
      this.focusNameInput();
    }
  }

  protected cancelPendingCreate(): void {
    const pending = this.pendingCreate();
    this.pendingCreate.set(null);
    this.dragPreview.set(null);
    this.error.set(null);
    if (pending) this.selectSpace({ row: pending.row, column: pending.column });
  }

  private beginPointerDrag(origin: HTMLElement, event: PointerEvent): void {
    try {
      origin.setPointerCapture(event.pointerId);
    } catch {
      // Synthetic/unsupported pointer capture: pointer events still bubble to the canvas.
    }
  }

  private releasePointerDrag(): void {
    const drag = this.pointerDrag;
    if (drag) {
      try {
        drag.origin.releasePointerCapture(drag.pointerId);
      } catch {
        // ignore
      }
    }
    this.pointerDrag = null;
    this.dragPreview.set(null);
  }

  private cancelPointerDrag(): void {
    if (!this.pointerDrag) return;
    this.releasePointerDrag();
    this.suppressNextClick();
  }

  private suppressNextClick(): void {
    this.suppressClick = true;
    setTimeout(() => {
      this.suppressClick = false;
    }, 0);
  }

  private focusNameInput(): void {
    setTimeout(() => {
      const input = this.nameInputRef()?.nativeElement;
      input?.focus();
      input?.select();
    }, 40);
  }

  private focusCreateDialog(): void {
    setTimeout(() => {
      this.createDialogRef()
        ?.nativeElement.querySelector<HTMLButtonElement>('.create-option')
        ?.focus();
    }, 40);
  }

  private rectBetween(
    start: { row: number; column: number },
    current: { row: number; column: number },
  ): GridRect {
    return {
      row: Math.min(start.row, current.row),
      column: Math.min(start.column, current.column),
      columnSpan: Math.abs(current.column - start.column) + 1,
      rowSpan: Math.abs(current.row - start.row) + 1,
    };
  }

  private rectFits(rect: GridRect): boolean {
    return (
      rect.column >= 0 &&
      rect.row >= 0 &&
      rect.columnSpan >= 1 &&
      rect.rowSpan >= 1 &&
      rect.column + rect.columnSpan <= this.columns() &&
      rect.row + rect.rowSpan <= this.rows()
    );
  }

  private rectIsFree(rect: GridRect, ignoreSlot: number | null = null): boolean {
    return this.placedItems().every(
      (item) =>
        item.key.slot === ignoreSlot || !rectanglesOverlap(rect, this.placementOf(item.key)),
    );
  }

  /**
   * Resolve a pointer position to the grid cell beneath it.
   *
   * Uses the browser's resolved grid track sizes when available, falling back
   * to the row/column weights and current gap. Positions outside the grid clamp
   * to the nearest edge cell so drag gestures never lose their target.
   */
  private gridCellAtPoint(clientX: number, clientY: number): { row: number; column: number } {
    const canvas = this.canvasRef()?.nativeElement;
    const columns = this.columns();
    const rows = this.rows();
    if (!canvas) return { row: 0, column: 0 };
    const rect = canvas.getBoundingClientRect();
    const style = getComputedStyle(canvas);
    const px = (value: string): number => {
      const parsed = Number.parseFloat(value);
      return Number.isFinite(parsed) ? parsed : 0;
    };
    const borderLeft = px(style.borderLeftWidth);
    const borderRight = px(style.borderRightWidth);
    const borderTop = px(style.borderTopWidth);
    const borderBottom = px(style.borderBottomWidth);
    const padLeft = px(style.paddingLeft);
    const padRight = px(style.paddingRight);
    const padTop = px(style.paddingTop);
    const padBottom = px(style.paddingBottom);
    const contentWidth = Math.max(1, rect.width - borderLeft - borderRight - padLeft - padRight);
    const contentHeight = Math.max(1, rect.height - borderTop - borderBottom - padTop - padBottom);
    const parsedColumnGap = Number.parseFloat(style.columnGap);
    const parsedRowGap = Number.parseFloat(style.rowGap);
    const columnGap = Number.isFinite(parsedColumnGap) ? parsedColumnGap : this.gap();
    const rowGap = Number.isFinite(parsedRowGap) ? parsedRowGap : this.gap();
    const columnSizes = this.resolvedTrackSizes(
      style.gridTemplateColumns,
      contentWidth,
      columnGap,
      this.columnWidths(),
      columns,
    );
    const rowSizes = this.resolvedTrackSizes(
      style.gridTemplateRows,
      contentHeight,
      rowGap,
      this.rowHeights(),
      rows,
    );
    return {
      row: this.trackIndexAt(clientY - rect.top - borderTop - padTop, rowSizes, rowGap),
      column: this.trackIndexAt(clientX - rect.left - borderLeft - padLeft, columnSizes, columnGap),
    };
  }

  private resolvedTrackSizes(
    cssTemplate: string,
    totalPixels: number,
    gap: number,
    weights: readonly number[],
    count: number,
  ): number[] {
    const parsed = cssTemplate
      .split(/\s+/)
      .filter((value) => /^\d+(?:\.\d+)?px$/.test(value))
      .map((value) => Number.parseFloat(value))
      .filter((value) => Number.isFinite(value) && value > 0);
    if (parsed.length === count) return parsed;
    const usable = Math.max(0, totalPixels - gap * Math.max(0, count - 1));
    const safeWeights = Array.from({ length: count }, (_, index) =>
      Math.max(1, weights[index] ?? 1),
    );
    const totalWeight = safeWeights.reduce((sum, weight) => sum + weight, 0);
    return safeWeights.map((weight) =>
      totalWeight > 0 ? (usable * weight) / totalWeight : usable / Math.max(1, count),
    );
  }

  private trackIndexAt(position: number, sizes: readonly number[], gap: number): number {
    let cursor = 0;
    for (let index = 0; index < sizes.length; index += 1) {
      const end = cursor + (sizes[index] ?? 0);
      const threshold = end + (index < sizes.length - 1 ? gap / 2 : 0);
      if (position < threshold) return index;
      cursor = end + gap;
    }
    return Math.max(0, sizes.length - 1);
  }

  protected changeColumns(delta: number): void {
    this.setGrid(this.columns() + delta, this.rows());
  }

  protected changeRows(delta: number): void {
    this.setGrid(this.columns(), this.rows() + delta);
  }

  protected applyPreset(preset: LayoutPreset): void {
    this.setGrid(preset.columns, preset.rows);
  }

  protected changeGap(delta: number): void {
    this.gap.update((gap) => clamp(gap + delta, 0, MAX_GAP));
    this.error.set(null);
  }

  protected resetSizing(): void {
    this.rowHeights.set(this.rowHeights().map(() => 1));
    this.columnWidths.set(this.columnWidths().map(() => 1));
    this.gap.set(DEFAULT_GAP);
    this.note.set('Cell sizes reset to equal rows and columns with an 8px gap.');
    this.error.set(null);
  }

  private setGrid(nextColumns: number, nextRows: number): void {
    this.releasePointerDrag();
    this.pendingCreate.set(null);
    const columns = clamp(nextColumns, 1, 8);
    const rows = clamp(nextRows, 1, 8);
    const keys = this.keys();
    const selectedSlot = this.selectedSlot();
    const kept = keys.filter((key) => {
      const rect = this.placementOf(key);
      return (
        rect.column < columns &&
        rect.row < rows &&
        rect.column + rect.columnSpan <= columns &&
        rect.row + rect.rowSpan <= rows
      );
    });
    const removed = keys.length - kept.length;
    let selectedAfter: number | null = null;
    if (selectedSlot !== null) {
      const selected = keys.find((key) => key.slot === selectedSlot);
      if (selected && kept.some((key) => key.slot === selected.slot)) {
        const rect = this.placementOf(selected);
        selectedAfter = rect.row * columns + rect.column;
      }
    }
    const reindexed = kept
      .map((key) => {
        const rect = this.placementOf(key);
        return { ...key, slot: rect.row * columns + rect.column };
      })
      .sort((left, right) => left.slot - right.slot);
    const space = this.selectedSpace();
    this.columns.set(columns);
    this.rows.set(rows);
    this.rowHeights.set(Array.from({ length: rows }, (_, index) => this.rowHeights()[index] ?? 1));
    this.columnWidths.set(
      Array.from({ length: columns }, (_, index) => this.columnWidths()[index] ?? 1),
    );
    this.keys.set(reindexed);
    this.selectedSlot.set(selectedAfter);
    if (space && (space.row >= rows || space.column >= columns)) this.selectedSpace.set(null);
    this.note.set(
      removed > 0
        ? `Grid is now ${columns} × ${rows} — ${removed} tile${removed === 1 ? '' : 's'} that no longer fit were removed.`
        : null,
    );
    this.error.set(null);
  }

  private overlapsOther(slot: number, rect: KeyPlacementDto): boolean {
    return this.placedItems().some(
      (item) => item.key.slot !== slot && rectanglesOverlap(rect, this.placementOf(item.key)),
    );
  }

  protected moveSelected(deltaColumn: number, deltaRow: number): void {
    const item = this.selectedItem();
    if (!item) return;
    const current = this.placementOf(item.key);
    const next: KeyPlacementDto = {
      ...current,
      column: item.column + deltaColumn,
      row: item.row + deltaRow,
    };
    if (
      next.column < 0 ||
      next.row < 0 ||
      next.column + next.columnSpan > this.columns() ||
      next.row + next.rowSpan > this.rows()
    ) {
      this.error.set('The tile must stay inside the grid.');
      return;
    }
    if (this.overlapsOther(item.key.slot, next)) {
      this.error.set('That cell is already occupied by another tile.');
      return;
    }
    const nextSlot = next.row * this.columns() + next.column;
    this.keys.update((keys) =>
      keys
        .map((key) =>
          key.slot === item.key.slot ? { ...key, placement: next, slot: nextSlot } : key,
        )
        .sort((left, right) => left.slot - right.slot),
    );
    this.selectedSlot.set(nextSlot);
    this.error.set(null);
  }

  protected resizeSelected(deltaColumnSpan: number, deltaRowSpan: number): void {
    const item = this.selectedItem();
    if (!item) return;
    const current = this.placementOf(item.key);
    const next: KeyPlacementDto = {
      ...current,
      columnSpan: current.columnSpan + deltaColumnSpan,
      rowSpan: current.rowSpan + deltaRowSpan,
    };
    if (next.columnSpan < 1 || next.rowSpan < 1) {
      this.error.set('A tile must cover at least one cell.');
      return;
    }
    if (next.column + next.columnSpan > this.columns() || next.row + next.rowSpan > this.rows()) {
      this.error.set('The tile cannot extend outside the grid.');
      return;
    }
    if (this.overlapsOther(item.key.slot, next)) {
      this.error.set('That size would overlap another tile.');
      return;
    }
    this.keys.update((keys) =>
      keys.map((key) => (key.slot === item.key.slot ? { ...key, placement: next } : key)),
    );
    this.error.set(null);
  }

  protected adjustRowHeight(delta: number): void {
    const row = this.activeRow();
    if (row === null) return;
    this.rowHeights.update((weights) =>
      weights.map((weight, index) =>
        index === row ? clamp(weight + delta, 1, MAX_WEIGHT) : weight,
      ),
    );
    this.error.set(null);
  }

  protected adjustColumnWidth(delta: number): void {
    const column = this.activeColumn();
    if (column === null) return;
    this.columnWidths.update((weights) =>
      weights.map((weight, index) =>
        index === column ? clamp(weight + delta, 1, MAX_WEIGHT) : weight,
      ),
    );
    this.error.set(null);
  }

  protected addFirst(kind: AddKind): void {
    const space = this.spaces()[0];
    if (!space) {
      this.error.set('The grid is full — add rows/columns or remove a tile first.');
      return;
    }
    this.addAt(space.row, space.column, kind);
  }

  protected addAt(
    row: number,
    column: number,
    kind: AddKind,
    columnSpan = 1,
    rowSpan = 1,
  ): boolean {
    const rect: GridRect = { row, column, columnSpan, rowSpan };
    if (!this.rectFits(rect)) {
      this.error.set('The tile must stay inside the grid.');
      return false;
    }
    if (this.placedItems().some((item) => rectanglesOverlap(this.placementOf(item.key), rect))) {
      this.error.set(
        columnSpan === 1 && rowSpan === 1
          ? 'That cell is already occupied.'
          : 'That area is already occupied.',
      );
      return false;
    }
    const label =
      kind === 'controller'
        ? this.nextDefaultLabel('Controller', this.controllerCount() + 1)
        : kind === 'swiper'
          ? this.swiperFeatureLabel('volume')
          : this.nextDefaultLabel('New key', this.keySlotCount() + 1);
    const key: ProfileKey = {
      slot: row * this.columns() + column,
      actionId: null,
      label,
      icon: kind === 'key' ? null : 'volume-up',
      color: null,
      placement: rect,
      ...(kind === 'controller'
        ? { role: 'controller' as KeyRoleDto }
        : kind === 'swiper'
          ? {
              role: 'swiper' as KeyRoleDto,
              swiper: { target: 'volume' as SwiperTargetDto, axis: 'vertical' as SwiperAxisDto },
            }
          : {}),
    };
    this.keys.update((keys) => [...keys, key].sort((left, right) => left.slot - right.slot));
    this.selectedSlot.set(key.slot);
    this.selectedSpace.set(null);
    this.error.set(null);
    this.note.set(null);
    return true;
  }

  /** Next default `prefix N` label that isn't already used by a tile. */
  private nextDefaultLabel(prefix: string, start: number): string {
    const taken = new Set(this.keys().map((key) => (key.label ?? '').trim().toLocaleLowerCase()));
    let index = Math.max(1, start);
    while (taken.has(`${prefix} ${index}`.toLocaleLowerCase())) index += 1;
    return `${prefix} ${index}`;
  }

  protected setName(event: Event): void {
    const slot = this.selectedSlot();
    if (slot === null) return;
    const value = (event.target as HTMLInputElement).value;
    this.keys.update((keys) =>
      keys.map((key) => (key.slot === slot ? { ...key, label: value } : key)),
    );
  }

  protected setIcon(event: Event): void {
    const slot = this.selectedSlot();
    if (slot === null) return;
    const value = (event.target as HTMLSelectElement).value;
    const icon = isProtocolIconName(value) ? value : null;
    this.keys.update((keys) => keys.map((key) => (key.slot === slot ? { ...key, icon } : key)));
  }

  protected setKind(kind: 'key' | 'controller' | 'swiper'): void {
    const slot = this.selectedSlot();
    if (slot === null) return;
    this.keys.update((keys) =>
      keys.map((key) => {
        if (key.slot !== slot) return key;
        if (kind === 'controller') {
          const { swiper: _swiper, ...rest } = key;
          return { ...rest, role: 'controller', icon: key.icon ?? 'volume-up' };
        }
        if (kind === 'swiper') {
          const target = key.swiper?.target ?? 'volume';
          return {
            ...key,
            label: this.swiperFeatureLabel(target),
            role: 'swiper',
            icon: this.swiperIcon(target, key.icon ?? null),
            swiper: { target, axis: key.swiper?.axis ?? 'vertical' },
          };
        }
        const { role: _role, swiper: _swiper, ...rest } = key;
        return { ...rest, icon: null };
      }),
    );
  }

  protected setSwiperTarget(target: SwiperTargetDto): void {
    const slot = this.selectedSlot();
    if (slot === null) return;
    this.keys.update((keys) =>
      keys.map((key) => {
        if (key.slot !== slot) return key;
        const label = this.isAutoGeneratedSwiperLabel(key.label)
          ? this.swiperFeatureLabel(target)
          : key.label;
        return {
          ...key,
          label,
          icon: this.swiperIcon(target, key.icon ?? null),
          swiper: { target, axis: key.swiper?.axis ?? 'vertical' },
        };
      }),
    );
  }

  protected setSwiperAxis(axis: SwiperAxisDto): void {
    const slot = this.selectedSlot();
    if (slot === null) return;
    this.keys.update((keys) =>
      keys.map((key) =>
        key.slot === slot
          ? { ...key, swiper: { target: key.swiper?.target ?? 'volume', axis } }
          : key,
      ),
    );
  }

  protected removeSelected(): void {
    const item = this.selectedItem();
    if (!item || item.key.actionId !== null) return;
    this.keys.update((keys) => keys.filter((key) => key.slot !== item.key.slot));
    this.selectedSlot.set(null);
    this.selectedSpace.set({ row: item.row, column: item.column });
    this.error.set(null);
    this.note.set(null);
  }

  protected applyStudioTemplate(): void {
    const columns = STUDIO_COLUMNS;
    const template = [...STUDIO_DEFS].sort(
      (left, right) => left.row - right.row || left.column - right.column,
    );
    const existing = this.placedItems().map((item) => item.key);
    const usedExisting = new Set<number>();
    const assigned = new Map<number, ProfileKey>();

    // Keep tiles that already belong to a studio template in their matching
    // positions (for example Display, Knob 1, Fader 2, ...).
    for (let index = 0; index < template.length; index += 1) {
      const wanted = template[index]!.label.trim().toLowerCase();
      const match = existing.findIndex(
        (key, existingIndex) =>
          !usedExisting.has(existingIndex) && (key.label ?? '').trim().toLowerCase() === wanted,
      );
      if (match >= 0) {
        assigned.set(index, existing[match]!);
        usedExisting.add(match);
      }
    }

    // Move the remaining existing keys (with their actions, labels, icons,
    // colors, and styles) into the remaining template positions in order.
    let cursor = 0;
    for (let index = 0; index < template.length; index += 1) {
      if (assigned.has(index)) continue;
      while (cursor < existing.length && usedExisting.has(cursor)) cursor += 1;
      if (cursor >= existing.length) break;
      assigned.set(index, existing[cursor]!);
      usedExisting.add(cursor);
    }

    // Any extra keys go into the spacer cells instead of being deleted; one
    // additional row is available when a profile has more than 33 keys.
    const extras = existing.filter((_, index) => !usedExisting.has(index));
    const freeCells: { row: number; column: number }[] = Array.from(
      { length: columns },
      (_, column) => ({ row: 3, column }),
    );
    let rows = STUDIO_ROWS;
    const rowHeights = [...STUDIO_ROW_HEIGHTS];
    if (extras.length > freeCells.length) {
      rows = STUDIO_ROWS + 1;
      rowHeights.push(2);
      for (let column = 0; column < columns; column += 1) {
        freeCells.push({ row: STUDIO_ROWS, column });
      }
    }
    if (extras.length > freeCells.length) {
      this.error.set(
        `The studio template can fit ${template.length + freeCells.length} existing keys, but this profile has ${existing.length}. Remove a few tiles and try again.`,
      );
      return;
    }

    const keys: ProfileKey[] = template.map((definition, index) => {
      const rect = {
        column: definition.column,
        row: definition.row,
        columnSpan: definition.columnSpan,
        rowSpan: definition.rowSpan,
      };
      const kept = assigned.get(index);
      if (kept) {
        return {
          ...kept,
          slot: definition.row * columns + definition.column,
          placement: rect,
        };
      }
      return {
        slot: definition.row * columns + definition.column,
        actionId: null,
        label: definition.label,
        icon: definition.icon,
        color: definition.color,
        placement: rect,
        role: 'controller',
      };
    });
    extras.forEach((key, index) => {
      const cell = freeCells[index]!;
      keys.push({
        ...key,
        slot: cell.row * columns + cell.column,
        placement: { column: cell.column, row: cell.row, columnSpan: 1, rowSpan: 1 },
      });
    });
    keys.sort((left, right) => left.slot - right.slot);

    this.columns.set(columns);
    this.rows.set(rows);
    this.rowHeights.set(rowHeights);
    this.columnWidths.set(Array.from({ length: columns }, () => 1));
    this.gap.set(STUDIO_GAP);
    this.keys.set(keys);
    this.selectedSlot.set(null);
    this.selectedSpace.set(null);
    this.error.set(null);
    if (existing.length === 0) {
      this.note.set(
        'Studio template applied — 25 controller tiles added. Save to keep it, or Cancel to discard.',
      );
    } else {
      const added = template.length - assigned.size;
      const extraNote =
        extras.length > 0
          ? ` ${extras.length} extra tile${extras.length === 1 ? '' : 's'} moved into the spacer cells.`
          : '';
      this.note.set(
        `Studio template applied — kept all ${existing.length} existing tile${existing.length === 1 ? '' : 's'} and added ${added} controller placeholder${added === 1 ? '' : 's'}.${extraNote} Save to keep it, or Cancel to discard.`,
      );
    }
  }

  protected async editKey(slot: number): Promise<void> {
    if (this.saving()) return;
    const saved = await this.persistLayout('Layout saved. Opening key editor…');
    if (!saved) return;
    const profileId = this.profileId();
    void this.router.navigate(['/profiles', profileId, 'edit'], {
      queryParams: { slot, mode: 'edit', from: 'layout', depth: 0 },
    });
  }

  protected async save(): Promise<void> {
    if (await this.persistLayout('Layout saved.')) {
      void this.router.navigateByUrl('/deck');
    }
  }

  /**
   * Validate and persist the current layout. Returns true when the profile was
   * saved, so callers can navigate away without losing layout-manager edits.
   */
  private async persistLayout(successMessage: string): Promise<boolean> {
    const profile = this.profile();
    if (!profile) return false;
    const columns = this.columns();
    const rows = this.rows();
    const normalized = this.keys()
      .map((key) => {
        const placement = this.placementOf(key);
        const label = (key.label ?? '').trim();
        return {
          ...key,
          label: label.length > 0 ? label : null,
          placement,
          slot: placement.row * columns + placement.column,
        };
      })
      .sort((left, right) => left.slot - right.slot);
    if (normalized.some((key) => key.actionId === null && !key.label)) {
      this.error.set('Every key or controller needs a name before saving.');
      return false;
    }
    const wasCustom =
      profile.layoutOptions != null ||
      profile.keys.some(
        (key) =>
          key.placement != null ||
          key.role === 'controller' ||
          key.role === 'swiper' ||
          key.swiper != null,
      );
    const geometryChanged = normalized.some((key) => {
      const placement = key.placement!;
      return (
        key.role === 'controller' ||
        key.role === 'swiper' ||
        placement.columnSpan > 1 ||
        placement.rowSpan > 1 ||
        placement.column !== key.slot % columns ||
        placement.row !== Math.floor(key.slot / columns)
      );
    });
    const custom =
      wasCustom ||
      geometryChanged ||
      this.rowHeights().some((weight) => weight !== 1) ||
      this.columnWidths().some((weight) => weight !== 1) ||
      this.gap() !== DEFAULT_GAP;

    const keys: ProfileKey[] = normalized.map((key) => {
      const outgoing: ProfileKey = { ...key };
      if (custom) {
        outgoing.placement = key.placement;
        outgoing.slot = key.placement!.row * columns + key.placement!.column;
        if (key.role === 'controller') {
          outgoing.role = 'controller';
          delete outgoing.swiper;
        } else if (key.role === 'swiper') {
          outgoing.role = 'swiper';
          outgoing.swiper = key.swiper ?? { target: 'volume', axis: 'vertical' };
        } else {
          delete outgoing.role;
          delete outgoing.swiper;
        }
      } else {
        delete outgoing.placement;
        delete outgoing.role;
        delete outgoing.swiper;
      }
      return outgoing;
    });

    const payload: ProfileDto = {
      ...profile,
      layout: { columns, rows },
      keys,
    };
    if (custom) {
      payload.layoutOptions = {
        rowHeights: [...this.rowHeights()],
        columnWidths: [...this.columnWidths()],
        gap: this.gap(),
      };
    } else {
      delete payload.layoutOptions;
    }

    this.saving.set(true);
    this.error.set(null);
    try {
      await this.api.saveProfile(payload);
      await this.store.refresh(true);
      this.toasts.show('success', successMessage);
      return true;
    } catch (error) {
      this.error.set(errorMessage(error));
      return false;
    } finally {
      this.saving.set(false);
    }
  }
}
