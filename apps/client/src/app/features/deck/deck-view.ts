// Pure deck-view derivation shared by the Deck page and its tests. Folder pages
// reserve leading cells for navigation: slot 0 is always Back; at depth > 1 slot
// 1 is Home. Keys stored in the folder profile are shifted by that reserved
// count for display; legacy keys in the last cells move to the first free cell.

import type {
  AppSnapshotDto_Serialize as AppSnapshot,
  DeckDto_Serialize as DeckDto,
  DeckKeyDto_Serialize as DeckKey,
  KeyAnimationDto,
  SwiperAxisDto,
  SwiperTargetDto,
} from '../../core/api/bindings';
import { keyStyleClasses } from '../profiles/key-style';

export const UNAVAILABLE_LABEL: Readonly<Record<string, string>> = {
  offline: 'Offline',
  not_on_server: 'Not on PC',
  disabled: 'Disabled',
};

export interface DeckCellGeometry {
  /** Zero-based grid rectangle (explicit placement or row-major slot fallback). */
  readonly column: number;
  readonly row: number;
  readonly columnSpan: number;
  readonly rowSpan: number;
}

export interface DeckCellView extends DeckCellGeometry {
  readonly key: DeckKey;
  /** Label-only placeholder tile (named controller / not yet bound to an action). */
  readonly placeholder: boolean;
  /** Decorative controller tile: taps do nothing, long-press/right-click edits it. */
  readonly controller: boolean;
  /** Interactive swiper config (target + drag axis), or null for other tiles. */
  readonly swiper: { readonly target: SwiperTargetDto; readonly axis: SwiperAxisDto } | null;
  readonly animation: KeyAnimationDto;
  readonly classes: string;
  readonly aria: string;
  readonly title: string;
  readonly badge: { readonly text: string; readonly kind: string } | null;
  readonly canRun: boolean;
}

/** An unoccupied cell in a custom layout, rendered as a classic empty key. */
export interface DeckEmptyCell extends DeckCellGeometry {
  readonly slot: number;
}

export interface DeckView {
  readonly deck: DeckDto | null;
  readonly folderId: string | null;
  readonly folderProfileName: string | null;
  readonly folderMissing: boolean;
  readonly backSlot: number | null;
  readonly homeSlot: number | null;
  readonly cells: readonly (DeckCellView | null)[];
  /** Unoccupied grid cells for custom layouts (clickable empty keys). */
  readonly spaces: readonly DeckEmptyCell[];
  /** True when the layout uses named controller/placeholder tiles. */
  readonly customLayout: boolean;
  /** CSS grid track templates for custom row/column weights. */
  readonly columnTemplate: string | null;
  readonly rowTemplate: string | null;
  /** Custom gap in CSS pixels; null uses the responsive default. */
  readonly gapPx: number | null;
  /** Aspect ratio matching weighted tracks (custom layouts only). */
  readonly aspectRatio: string | null;
  readonly columns: number;
  readonly rows: number;
  readonly total: number;
  readonly iconSize: number;
  readonly density: string;
  readonly gridLabel: string;
}

export function iconSizeFor(total: number): number {
  return total >= 56 ? 15 : total >= 40 ? 18 : total >= 28 ? 21 : 26;
}

/** Resolve a key's rectangle, falling back to its row-major slot. */
export function geometryFor(key: DeckKey, columns: number): DeckCellGeometry {
  const placement = key.placement;
  if (placement) {
    return {
      column: placement.column,
      row: placement.row,
      columnSpan: placement.columnSpan,
      rowSpan: placement.rowSpan,
    };
  }
  const safeColumns = Math.max(1, columns);
  return {
    column: key.slot % safeColumns,
    row: Math.floor(key.slot / safeColumns),
    columnSpan: 1,
    rowSpan: 1,
  };
}

function trackTemplate(
  weights: readonly number[] | undefined,
  count: number,
  fallbackWeight: number,
): string {
  return Array.from({ length: Math.max(1, count) }, (_, index) => {
    const weight = weights?.[index];
    return `${weight && weight > 0 ? weight : fallbackWeight}fr`;
  }).join(' ');
}

export function densityFor(total: number): string {
  return total >= 56
    ? 'density-xl'
    : total >= 40
      ? 'density-lg'
      : total >= 28
        ? 'density-md'
        : 'density-sm';
}

export function unavailableHint(key: DeckKey): string {
  switch (key.unavailableReason) {
    case 'offline':
      return 'Not connected to the PC yet.';
    case 'not_on_server':
      return 'This action is not configured on the connected PC.';
    case 'disabled':
      return 'This action is disabled on the PC.';
    default:
      return '';
  }
}

export function tileAriaLabel(key: DeckKey): string {
  const parts = [key.label];
  if (key.actionId) {
    parts.push(key.actionId);
  }
  if (key.feedback === 'toggle') {
    parts.push(key.active ? 'on' : 'off');
  }
  if (key.countdownSeconds != null) {
    parts.push(`${key.countdownSeconds} second${key.countdownSeconds === 1 ? '' : 's'} remaining`);
  }
  if (key.running || key.pending) {
    parts.push('running');
  }
  if (key.unavailableReason) {
    parts.push(
      key.unavailableReason === 'placeholder'
        ? key.role === 'controller'
          ? 'controller'
          : key.role === 'swiper'
            ? 'swiper'
            : 'key slot, not bound'
        : (UNAVAILABLE_LABEL[key.unavailableReason] ?? 'unavailable'),
    );
  }
  return parts.join(', ');
}

export function folderDisplayDeck(folderDeck: DeckDto, reserved: number): DeckDto {
  const total = Math.max(1, folderDeck.layout.columns * folderDeck.layout.rows);
  const shifted: DeckKey[] = [];
  const used = new Set<number>();
  for (const key of folderDeck.keys) {
    const slot = key.slot + reserved;
    if (slot < total) {
      shifted.push({ ...key, slot });
      used.add(slot);
    }
  }
  // If a legacy folder had a key in one of the last cells, move it to a free
  // display cell after the navigation keys.
  for (const key of folderDeck.keys) {
    if (key.slot + reserved < total) continue;
    const free = Array.from({ length: total }, (_, index) => index).find(
      (index) => index >= reserved && !used.has(index),
    );
    if (free !== undefined) {
      shifted.push({ ...key, slot: free });
      used.add(free);
    }
  }
  return { ...folderDeck, keys: shifted };
}

export function buildDeckView(snapshot: AppSnapshot, folderPath: readonly string[]): DeckView {
  const folderId = folderPath.length > 0 ? (folderPath[folderPath.length - 1] ?? null) : null;
  const folderDepth = folderPath.length;
  const folderProfile = folderId
    ? snapshot.profiles.find((profile) => profile.id === folderId)
    : undefined;
  // More than one folder level deep: add a Home key next to Back.
  const homeSlot = folderId !== null && folderDepth > 1 ? 1 : null;
  const reservedFolderSlots = homeSlot !== null ? 2 : 1;
  const folderDeckRaw = folderId
    ? (snapshot.profileDecks ?? []).find((entry) => entry.profileId === folderId)
    : undefined;
  const folderDeck = folderDeckRaw ? folderDisplayDeck(folderDeckRaw, reservedFolderSlots) : null;

  const folderMissing = folderId !== null && (!folderDeck || !folderProfile);
  const deck = folderId !== null ? (folderMissing ? null : folderDeck) : snapshot.deck;
  const columns = deck?.layout.columns ?? 0;
  const rows = deck?.layout.rows ?? 0;
  const total = Math.max(1, columns * rows);
  const layoutOptions = folderId === null ? (deck?.layoutOptions ?? null) : null;
  const customLayout =
    folderId === null &&
    (layoutOptions != null ||
      (deck?.keys ?? []).some(
        (key) =>
          key.role === 'controller' ||
          key.role === 'swiper' ||
          key.swiper != null ||
          key.placement != null,
      ));
  const columnTemplate = customLayout
    ? trackTemplate(layoutOptions?.columnWidths, columns, 1)
    : null;
  const rowTemplate = customLayout ? trackTemplate(layoutOptions?.rowHeights, rows, 1) : null;
  const columnWeightSum =
    layoutOptions?.columnWidths?.length === columns
      ? layoutOptions.columnWidths.reduce((sum, weight) => sum + weight, 0)
      : columns;
  const rowWeightSum =
    layoutOptions?.rowHeights?.length === rows
      ? layoutOptions.rowHeights.reduce((sum, weight) => sum + weight, 0)
      : rows;
  const aspectRatio = customLayout
    ? `${Math.max(1, columnWeightSum)} / ${Math.max(1, rowWeightSum)}`
    : null;
  const bySlot = new Map<number, DeckKey>();
  for (const key of deck?.keys ?? []) {
    bySlot.set(key.slot, key);
  }
  const animationByAction = new Map<string, KeyAnimationDto>(
    (snapshot.customActions ?? []).map((action) => [action.id, action.animation ?? 'classic']),
  );
  const cells = Array.from({ length: total }, (_, slot) => {
    const key = bySlot.get(slot);
    if (!key) return null;
    const placeholder = key.unavailableReason === 'placeholder';
    const controller = placeholder && key.role === 'controller';
    const swiper: { target: SwiperTargetDto; axis: SwiperAxisDto } | null =
      key.role === 'swiper' ? (key.swiper ?? { target: 'volume', axis: 'vertical' }) : null;
    const geometry = geometryFor(key, columns);
    const canRun = key.executable && key.unavailableReason === null;
    const animation = key.actionId ? (animationByAction.get(key.actionId) ?? 'classic') : 'classic';
    return {
      key,
      placeholder,
      controller,
      swiper,
      ...geometry,
      animation,
      classes: keyClasses(key, animation),
      aria: tileAriaLabel(key),
      title: swiper
        ? `Swiper — drag ${swiper.axis === 'horizontal' ? 'left/right' : 'up/down'} to adjust ${swiper.target}`
        : controller
          ? 'Controller — decorative; long-press or right-click to edit'
          : placeholder
            ? 'Key slot — tap to choose an action'
            : key.unavailableReason !== null
              ? unavailableHint(key)
              : (key.description ?? key.label),
      badge: keyBadge(key),
      canRun,
    };
  });
  const spaces: DeckEmptyCell[] = [];
  if (customLayout) {
    const safeColumns = Math.max(1, columns);
    const occupied = new Set<number>();
    for (const key of deck?.keys ?? []) {
      const geometry = geometryFor(key, safeColumns);
      for (let row = geometry.row; row < geometry.row + geometry.rowSpan; row += 1) {
        for (
          let column = geometry.column;
          column < geometry.column + geometry.columnSpan;
          column += 1
        ) {
          occupied.add(row * safeColumns + column);
        }
      }
    }
    for (let slot = 0; slot < total; slot += 1) {
      if (occupied.has(slot)) continue;
      spaces.push({
        slot,
        column: slot % safeColumns,
        row: Math.floor(slot / safeColumns),
        columnSpan: 1,
        rowSpan: 1,
      });
    }
  }
  const profileName = folderId ? (folderProfile?.name ?? 'Folder') : deck?.profileName;
  return {
    deck,
    folderId,
    folderProfileName: folderId ? (folderProfile?.name ?? 'Folder') : null,
    folderMissing,
    backSlot: folderId !== null ? 0 : null,
    homeSlot,
    cells,
    spaces,
    customLayout,
    columnTemplate,
    rowTemplate,
    gapPx: customLayout ? (layoutOptions?.gap ?? 8) : null,
    aspectRatio,
    columns,
    rows,
    total,
    iconSize: iconSizeFor(total),
    density: densityFor(total),
    gridLabel: `${profileName ?? 'Deck'} — ${columns} by ${rows} keys`,
  };
}

export function keyClasses(key: DeckKey, animation: KeyAnimationDto = 'classic'): string {
  const classes = ['key-tile'];
  if (key.unavailableReason !== null) classes.push('key-unavailable');
  if (key.unavailableReason === 'placeholder') classes.push('key-placeholder');
  if (key.unavailableReason === 'placeholder' && key.role === 'controller') {
    classes.push('key-controller');
  }
  if (
    key.unavailableReason === 'placeholder' &&
    key.role !== 'controller' &&
    key.role !== 'swiper'
  ) {
    classes.push('key-key-slot');
  }
  if (key.role === 'swiper') classes.push('key-swiper');
  if (key.unavailableReason === 'offline') classes.push('key-offline');
  // `active` is durable toggle state. Don't paint it on a key whose feedback is
  // Momentary (for example after switching a previously-on toggle action).
  if (key.active && key.feedback === 'toggle') classes.push('key-active');
  if (key.running) classes.push('key-running');
  if (key.pending) classes.push('key-pending');
  if (key.flash && key.feedback !== 'none') classes.push(`key-flash-${key.flash}`);
  if (key.feedback === 'toggle') classes.push('key-toggle');
  classes.push(`key-anim-${animation}`);
  const styleClasses = keyStyleClasses(key.appearance);
  if (styleClasses) classes.push(styleClasses);
  if (key.countdownSeconds != null) {
    classes.push(`key-wait-${key.countdownStyle ?? 'number'}`);
  }
  return classes.join(' ');
}

export function keyBadge(key: DeckKey): { text: string; kind: string } | null {
  if (key.unavailableReason === 'placeholder') return null;
  if (key.unavailableReason !== null) {
    return {
      text: UNAVAILABLE_LABEL[key.unavailableReason] ?? 'Unavailable',
      kind: 'badge-unavailable',
    };
  }
  if (key.flash && key.feedback !== 'none') {
    const text = key.flash === 'success' ? 'Done' : key.flash === 'error' ? 'Failed' : 'Cancelled';
    return { text, kind: `badge-${key.flash}` };
  }
  return null;
}
