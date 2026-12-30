//! Portable profile schema (the JSON export/import and local persistence format).
//!
//! A profile is **presentation + bindings**: grid geometry, labels/icons/colors,
//! and [`ActionId`] references into the connected PC's action catalog. Since
//! protocol v3, a bundle may additionally carry `custom_actions` (typed steps
//! with inline script source) so exporting/importing restores runnable actions;
//! that makes bundles executable content that must only be imported from trusted
//! sources. Server config actions/scripts remain PC-specific and are not part of
//! a bundle. This means:
//!
//! * bindings whose action is missing are shown as unavailable instead of being
//!   silently rebound to something else;
//! * a profile's own layout/binding data stays portable between phones and PCs;
//! * importing a bundle can install custom actions that run on the PC when
//!   pressed (never automatically), so import requires an explicit trusted
//!   action and the UI warns.
//!
//! The single-file export envelope is [`ProfileBundle`]. It contains every
//! profile, schema metadata, and optional timestamps/version, which is also the
//! format used for local persistence and backup/sync.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{
    deck::{CustomAction, CustomActionError, MAX_CUSTOM_ACTIONS},
    icon::IconName,
    ids::{ActionId, ProfileId},
    text::{ColorHex, KeyLabel, ProfileName, SlotIndex, TimestampMs},
};

/// Current portable profile schema version. Import rejects other versions with
/// an explicit error rather than guessing; future migrations run before
/// validation.
pub const PROFILE_SCHEMA_VERSION: u16 = 1;
/// Maximum profiles in one bundle.
pub const MAX_PROFILES_PER_BUNDLE: usize = 100;
/// Maximum keys in one profile (also the largest grid, 8 x 8).
pub const MAX_KEYS_PER_PROFILE: usize = 64;
/// Maximum size of an imported JSON document.
pub const MAX_PROFILE_BUNDLE_BYTES: usize = 2 * 1024 * 1024;
/// Maximum grid dimension (rows or columns).
pub const MAX_GRID_DIMENSION: u8 = 8;
/// Maximum relative height/width weight for one layout row or column.
pub const MAX_LAYOUT_WEIGHT: u8 = 12;
/// Maximum custom gap between layout cells, in CSS pixels.
pub const MAX_LAYOUT_GAP: u8 = 32;

/// Curated background artwork available on a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyBackgroundImage {
    /// Teal and violet aurora ribbons.
    Aurora,
    /// Purple and pink nebula clouds.
    Nebula,
    /// Warm orange and rose sunset glow.
    Sunset,
    /// Deep blue ocean waves.
    Ocean,
    /// Emerald forest light.
    Forest,
    /// Cyan technical grid.
    Grid,
    /// Red-orange ember glow.
    Ember,
    /// Midnight field with stars.
    Stars,
}

/// Motion applied to a key's background artwork or accent glow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyBackgroundAnimation {
    /// Slow diagonal drift.
    Drift,
    /// Gentle glow breathing.
    Breathe,
    /// Moving light sweep.
    Shimmer,
    /// Slowly orbiting glow.
    Orbit,
}

/// Font family preset for a key's label.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyTextFont {
    /// System sans-serif.
    System,
    /// Monospace.
    Mono,
    /// Editorial serif.
    Serif,
    /// Soft rounded sans.
    Rounded,
    /// Bold display sans.
    Display,
    /// Casual handwriting.
    Hand,
}

/// Relative label size preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyTextSize {
    /// Compact label.
    Small,
    /// Standard label.
    Medium,
    /// Prominent label.
    Large,
}

/// Horizontal label alignment inside a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyTextAlign {
    /// Left aligned.
    Left,
    /// Centered.
    Center,
    /// Right aligned.
    Right,
}

/// Vertical label placement inside a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyTextVAlign {
    /// At the top.
    Top,
    /// Centered vertically.
    Middle,
    /// At the bottom.
    Bottom,
}

/// Optional per-key look overrides for background, typography, and text placement.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct KeyAppearance {
    /// Solid background color override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_color: Option<ColorHex>,
    /// Background artwork preset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_image: Option<KeyBackgroundImage>,
    /// Background motion preset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background_animation: Option<KeyBackgroundAnimation>,
    /// Label color override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_color: Option<ColorHex>,
    /// Label font family preset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_font: Option<KeyTextFont>,
    /// Label size preset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_size: Option<KeyTextSize>,
    /// Horizontal label alignment.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_align: Option<KeyTextAlign>,
    /// Vertical label placement.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_valign: Option<KeyTextVAlign>,
}

impl KeyAppearance {
    /// Whether no look overrides are set.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.background_color.is_none()
            && self.background_image.is_none()
            && self.background_animation.is_none()
            && self.text_color.is_none()
            && self.text_font.is_none()
            && self.text_size.is_none()
            && self.text_align.is_none()
            && self.text_valign.is_none()
    }
}

/// Magic value identifying a `StreamDeck` v2 profile bundle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileFormat {
    /// Envelope value for a bundled profile export.
    #[serde(rename = "streamdeck.profiles")]
    #[default]
    StreamDeckProfiles,
}

/// Named layout presets for common key counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GridPreset {
    /// 15 keys: 3 columns x 5 rows (portrait phone).
    Keys15,
    /// 32 keys: 4 columns x 8 rows.
    Keys32,
    /// 40 keys: 5 columns x 8 rows.
    Keys40,
}

/// Error returned for an invalid grid geometry.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum GridLayoutError {
    /// A dimension was zero.
    #[error("grid columns and rows must both be at least 1")]
    ZeroDimension,
    /// A dimension exceeded [`MAX_GRID_DIMENSION`].
    #[error("grid dimension must be at most {max}")]
    DimensionTooLarge {
        /// Maximum permitted dimension.
        max: u8,
    },
    /// The total number of cells exceeded [`MAX_KEYS_PER_PROFILE`].
    #[error("grid has {slots} slots; at most {max} are supported")]
    TooManySlots {
        /// Requested slot count.
        slots: u16,
        /// Maximum permitted slot count.
        max: usize,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct GridLayoutWire {
    columns: u8,
    rows: u8,
}

impl From<GridLayout> for GridLayoutWire {
    fn from(value: GridLayout) -> Self {
        Self {
            columns: value.columns,
            rows: value.rows,
        }
    }
}

impl TryFrom<GridLayoutWire> for GridLayout {
    type Error = GridLayoutError;

    fn try_from(value: GridLayoutWire) -> Result<Self, Self::Error> {
        Self::new(value.columns, value.rows)
    }
}

/// Validated grid geometry: `columns` x `rows`, 1..=8 each, at most 64 slots.
///
/// Fields are private to keep the invariant true everywhere a `GridLayout` is
/// used; use [`GridLayout::new`] or the preset constants.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "GridLayoutWire", into = "GridLayoutWire")]
pub struct GridLayout {
    columns: u8,
    rows: u8,
}

impl GridLayout {
    /// 15-key portrait preset: 3 columns x 5 rows.
    pub const KEYS_15: Self = Self {
        columns: 3,
        rows: 5,
    };
    /// 32-key preset: 4 columns x 8 rows.
    pub const KEYS_32: Self = Self {
        columns: 4,
        rows: 8,
    };
    /// 40-key preset: 5 columns x 8 rows.
    pub const KEYS_40: Self = Self {
        columns: 5,
        rows: 8,
    };

    /// Validate and construct a custom grid.
    ///
    /// # Errors
    ///
    /// Returns [`GridLayoutError`] when a dimension is zero or exceeds
    /// [`MAX_GRID_DIMENSION`], or when the total slots exceed
    /// [`MAX_KEYS_PER_PROFILE`].
    pub fn new(columns: u8, rows: u8) -> Result<Self, GridLayoutError> {
        if columns == 0 || rows == 0 {
            return Err(GridLayoutError::ZeroDimension);
        }
        if columns > MAX_GRID_DIMENSION || rows > MAX_GRID_DIMENSION {
            return Err(GridLayoutError::DimensionTooLarge {
                max: MAX_GRID_DIMENSION,
            });
        }
        let slots = u16::from(columns) * u16::from(rows);
        if usize::from(slots) > MAX_KEYS_PER_PROFILE {
            return Err(GridLayoutError::TooManySlots {
                slots,
                max: MAX_KEYS_PER_PROFILE,
            });
        }
        Ok(Self { columns, rows })
    }

    /// Return the layout for a named preset.
    #[must_use]
    pub const fn preset(preset: GridPreset) -> Self {
        match preset {
            GridPreset::Keys15 => Self::KEYS_15,
            GridPreset::Keys32 => Self::KEYS_32,
            GridPreset::Keys40 => Self::KEYS_40,
        }
    }

    /// Number of columns.
    #[must_use]
    pub const fn columns(self) -> u8 {
        self.columns
    }

    /// Number of rows.
    #[must_use]
    pub const fn rows(self) -> u8 {
        self.rows
    }

    /// Total number of cells, columns x rows.
    #[must_use]
    pub fn slot_count(self) -> usize {
        usize::from(self.columns) * usize::from(self.rows)
    }

    /// Whether a slot exists in this grid.
    #[must_use]
    pub fn contains_slot(self, slot: SlotIndex) -> bool {
        slot.as_usize() < self.slot_count()
    }
}

/// Visual theme family. The UI owns the actual palette; the profile only
/// selects a named theme and optional accent color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileTheme {
    /// Deep navy/charcoal, optimized for dark rooms and OLED phones.
    #[default]
    Midnight,
    /// Neutral slate.
    Slate,
    /// Light theme for daylight use.
    Daylight,
}

/// Profile appearance settings.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Appearance {
    /// Named theme family.
    #[serde(default)]
    pub theme: ProfileTheme,
    /// Optional accent color override.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accent: Option<ColorHex>,
}

/// Semantic role of one key tile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyRole {
    /// An executable key, or a placeholder waiting for an action.
    #[default]
    Key,
    /// A named decorative control tile (fader, knob, pad, display, ...).
    Controller,
    /// An interactive slider that sets a system value (volume or brightness).
    Swiper,
}

impl KeyRole {
    /// Whether this is the default role (omitted from JSON for classic keys).
    #[must_use]
    pub const fn is_default(&self) -> bool {
        matches!(self, Self::Key)
    }
}

/// System value controlled by an interactive swiper tile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwiperTarget {
    /// Output volume, 0–100%.
    #[default]
    Volume,
    /// Display brightness, 0–100%.
    Brightness,
}

/// Drag direction of an interactive swiper tile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwiperAxis {
    /// Drag up/down; higher is up.
    #[default]
    Vertical,
    /// Drag left/right; higher is right.
    Horizontal,
}

/// Configuration of an interactive swiper tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SwiperConfig {
    /// System value controlled by the swiper.
    pub target: SwiperTarget,
    /// Drag axis (default: vertical).
    #[serde(default)]
    pub axis: SwiperAxis,
}

impl Default for SwiperConfig {
    fn default() -> Self {
        Self {
            target: SwiperTarget::default(),
            axis: SwiperAxis::default(),
        }
    }
}

const fn unit_span() -> u8 {
    1
}

/// Explicit rectangle of a key binding on the profile grid.
///
/// `column` and `row` are zero-based; spans are at least one cell. When absent
/// from a key, the legacy row-major `slot` position is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyPlacement {
    /// Zero-based starting column.
    pub column: u8,
    /// Zero-based starting row.
    pub row: u8,
    /// Number of columns covered (default 1).
    #[serde(default = "unit_span")]
    pub column_span: u8,
    /// Number of rows covered (default 1).
    #[serde(default = "unit_span")]
    pub row_span: u8,
}

impl KeyPlacement {
    /// Construct an explicit placement rectangle.
    #[must_use]
    pub const fn new(column: u8, row: u8, column_span: u8, row_span: u8) -> Self {
        Self {
            column,
            row,
            column_span,
            row_span,
        }
    }

    /// Legacy placement derived from a row-major slot index.
    #[must_use]
    pub fn from_slot(slot: SlotIndex, columns: u8) -> Self {
        let columns = u16::from(columns.max(1));
        let index = u16::from(slot.get());
        let column = u8::try_from(index % columns).unwrap_or(0);
        let row = u8::try_from(index / columns).unwrap_or(u8::MAX);
        Self::new(column, row, 1, 1)
    }

    /// Exclusive ending column.
    #[must_use]
    pub const fn end_column(self) -> u16 {
        self.column as u16 + self.column_span as u16
    }

    /// Exclusive ending row.
    #[must_use]
    pub const fn end_row(self) -> u16 {
        self.row as u16 + self.row_span as u16
    }

    /// Whether two rectangles share at least one grid cell.
    #[must_use]
    pub const fn overlaps(self, other: Self) -> bool {
        (self.column as u16) < other.end_column()
            && (other.column as u16) < self.end_column()
            && (self.row as u16) < other.end_row()
            && (other.row as u16) < self.end_row()
    }
}

/// Custom sizing for a profile's grid.
///
/// An empty vector means every row/column has the default weight of 1. Row
/// heights and column widths are relative weights, allowing taller rows for
/// faders or wider columns for a display without leaving the grid model.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LayoutOptions {
    /// Optional relative height weight per row.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub row_heights: Vec<u8>,
    /// Optional relative width weight per column.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub column_widths: Vec<u8>,
    /// Gap between cells in CSS pixels.
    #[serde(default = "default_layout_gap")]
    pub gap: u8,
}

const fn default_layout_gap() -> u8 {
    8
}

impl Default for LayoutOptions {
    fn default() -> Self {
        Self {
            row_heights: Vec::new(),
            column_widths: Vec::new(),
            gap: default_layout_gap(),
        }
    }
}

/// One occupied (or placeholder) cell in a profile.
///
/// A binding must reference an action, provide a label, or both. A binding
/// with neither is rejected as an empty entry. A label without an action is a
/// decorative/placeholder tile; an action without a label uses the action's
/// catalog name and icon.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyBinding {
    /// Zero-based row-major cell index; must be within the layout.
    pub slot: SlotIndex,
    /// Action executed when the key is tapped. `None` creates a non-executable
    /// placeholder tile (which must still carry a label).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_id: Option<ActionId>,
    /// Label override. If absent, the bound action's catalog name is used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<KeyLabel>,
    /// Icon override. If absent, the bound action's catalog icon is used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<IconName>,
    /// Accent color override for this key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<ColorHex>,
    /// Background, typography, and label-placement overrides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appearance: Option<KeyAppearance>,
    /// Explicit rectangle on the grid. Absent uses the legacy row-major slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement: Option<KeyPlacement>,
    /// Semantic role; controllers are named decorative control tiles.
    #[serde(default, skip_serializing_if = "KeyRole::is_default")]
    pub role: KeyRole,
    /// Target and drag axis for interactive swipers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swiper: Option<SwiperConfig>,
}

impl KeyBinding {
    /// Whether this entry carries any content.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.action_id.is_none() && self.label.is_none()
    }
}

/// A validated portable profile.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    /// Stable profile identity; preserved across export/import.
    pub id: ProfileId,
    /// Human-readable profile name.
    pub name: ProfileName,
    /// Grid geometry; determines valid slots and maximum key count.
    pub layout: GridLayout,
    /// Bindings in the grid. Sparse: unoccupied slots are simply absent.
    #[serde(default)]
    pub keys: Vec<KeyBinding>,
    /// Theme and accent settings.
    #[serde(default)]
    pub appearance: Appearance,
    /// Optional custom row heights, column widths, and cell gap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_options: Option<LayoutOptions>,
}

/// Error returned when a profile violates cross-field invariants.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ProfileError {
    /// More bindings than grid cells.
    #[error("profile has {count} keys, but its grid has only {capacity} slots")]
    TooManyKeys {
        /// Number of key bindings.
        count: usize,
        /// Grid capacity.
        capacity: usize,
    },
    /// A key refers to a slot outside the grid.
    #[error("key slot {slot} is outside a {capacity}-slot grid")]
    SlotOutOfBounds {
        /// Offending slot.
        slot: u16,
        /// Grid capacity.
        capacity: usize,
    },
    /// Two keys claim the same slot.
    #[error("duplicate key binding for slot {slot}")]
    DuplicateSlot {
        /// Duplicated slot.
        slot: u16,
    },
    /// A binding has neither action nor label.
    #[error("key at slot {slot} has neither an action nor a label")]
    EmptyBinding {
        /// Offending slot.
        slot: u16,
    },
    /// A key placement is outside the grid or has a zero/oversized span.
    #[error("key at slot {slot} has an invalid placement on the {columns} x {rows} grid")]
    InvalidPlacement {
        /// Offending key's slot.
        slot: u16,
        /// Grid columns.
        columns: u8,
        /// Grid rows.
        rows: u8,
    },
    /// Two placed keys overlap on the grid.
    #[error("key at slot {slot} overlaps key at slot {other}")]
    OverlappingKeys {
        /// Later key in profile order.
        slot: u16,
        /// Earlier key that owns the overlapping cell.
        other: u16,
    },
    /// Row heights or column widths do not match the grid or are out of range.
    #[error("invalid layout options: {reason}")]
    InvalidLayoutOptions {
        /// Why the options were rejected.
        reason: &'static str,
    },
    /// A swiper role/config combination is invalid.
    #[error("key at slot {slot} has an invalid swiper: {reason}")]
    InvalidSwiper {
        /// Offending key's slot.
        slot: u16,
        /// Why the swiper was rejected.
        reason: &'static str,
    },
}

impl Profile {
    /// Create an empty profile with a fresh ID and no keys.
    #[must_use]
    pub fn new(name: ProfileName, layout: GridLayout) -> Self {
        Self {
            id: ProfileId::new(),
            name,
            layout,
            keys: Vec::new(),
            appearance: Appearance::default(),
            layout_options: None,
        }
    }

    /// Validate all cross-field invariants.
    ///
    /// # Errors
    ///
    /// Returns [`ProfileError`] when a key exceeds the grid, is outside the
    /// layout, is duplicated, or has neither an action nor a label.
    pub fn validate(&self) -> Result<(), ProfileError> {
        let capacity = self.layout.slot_count();
        if self.keys.len() > capacity {
            return Err(ProfileError::TooManyKeys {
                count: self.keys.len(),
                capacity,
            });
        }
        let mut seen = std::collections::BTreeSet::new();
        let mut rectangles: Vec<(u16, KeyPlacement)> = Vec::new();
        for binding in &self.keys {
            let slot = binding.slot.get();
            if !self.layout.contains_slot(binding.slot) {
                return Err(ProfileError::SlotOutOfBounds { slot, capacity });
            }
            if !seen.insert(slot) {
                return Err(ProfileError::DuplicateSlot { slot });
            }
            if binding.is_empty() {
                return Err(ProfileError::EmptyBinding { slot });
            }
            match binding.role {
                KeyRole::Swiper => {
                    if binding.swiper.is_none() {
                        return Err(ProfileError::InvalidSwiper {
                            slot,
                            reason: "a target and drag axis are required",
                        });
                    }
                    if binding.action_id.is_some() {
                        return Err(ProfileError::InvalidSwiper {
                            slot,
                            reason: "a swiper controls a system value and cannot also run an action",
                        });
                    }
                }
                _ if binding.swiper.is_some() => {
                    return Err(ProfileError::InvalidSwiper {
                        slot,
                        reason: "only swiper tiles may carry a swiper config",
                    });
                }
                _ => {}
            }
            let placement = binding
                .placement
                .unwrap_or_else(|| KeyPlacement::from_slot(binding.slot, self.layout.columns()));
            if placement.column_span == 0
                || placement.row_span == 0
                || placement.end_column() > u16::from(self.layout.columns())
                || placement.end_row() > u16::from(self.layout.rows())
            {
                return Err(ProfileError::InvalidPlacement {
                    slot,
                    columns: self.layout.columns(),
                    rows: self.layout.rows(),
                });
            }
            if let Some((other, _)) = rectangles
                .iter()
                .find(|(_, other_placement)| placement.overlaps(*other_placement))
            {
                return Err(ProfileError::OverlappingKeys {
                    slot,
                    other: *other,
                });
            }
            rectangles.push((slot, placement));
        }
        if let Some(options) = &self.layout_options {
            if !options.row_heights.is_empty()
                && options.row_heights.len() != usize::from(self.layout.rows())
            {
                return Err(ProfileError::InvalidLayoutOptions {
                    reason: "row_heights length must match grid rows",
                });
            }
            if !options.column_widths.is_empty()
                && options.column_widths.len() != usize::from(self.layout.columns())
            {
                return Err(ProfileError::InvalidLayoutOptions {
                    reason: "column_widths length must match grid columns",
                });
            }
            if options
                .row_heights
                .iter()
                .chain(options.column_widths.iter())
                .any(|weight| *weight == 0 || *weight > MAX_LAYOUT_WEIGHT)
            {
                return Err(ProfileError::InvalidLayoutOptions {
                    reason: "weights must be between 1 and 12",
                });
            }
            if options.gap > MAX_LAYOUT_GAP {
                return Err(ProfileError::InvalidLayoutOptions {
                    reason: "gap must be between 0 and 32 pixels",
                });
            }
        }
        Ok(())
    }

    /// Return a copy with keys sorted by slot for deterministic JSON exports.
    #[must_use]
    pub fn sorted(mut self) -> Self {
        self.keys.sort_by_key(|binding| binding.slot);
        self
    }
}

/// Error returned when a profile bundle fails parsing or validation.
#[derive(Debug, Error)]
pub enum ProfileBundleError {
    /// The bundle exceeded [`MAX_PROFILE_BUNDLE_BYTES`].
    #[error("profile bundle is {bytes} bytes; maximum is {max} bytes")]
    TooLarge {
        /// Input size.
        bytes: usize,
        /// Maximum accepted size.
        max: usize,
    },
    /// The JSON could not be parsed into the schema.
    #[error("invalid profile JSON: {0}")]
    Json(#[from] serde_json::Error),
    /// The schema version is not supported by this build.
    #[error("unsupported profile schema version {found}; this build supports {supported}")]
    UnsupportedSchemaVersion {
        /// Version found in the document.
        found: u16,
        /// Version supported by this build.
        supported: u16,
    },
    /// Too many profiles in one bundle.
    #[error("bundle contains {count} profiles; maximum is {max}")]
    TooManyProfiles {
        /// Number of profiles.
        count: usize,
        /// Maximum accepted.
        max: usize,
    },
    /// Two profiles share an ID.
    #[error("duplicate profile id {id}")]
    DuplicateProfileId {
        /// Duplicated profile ID.
        id: ProfileId,
    },
    /// A profile inside the bundle is invalid.
    #[error("profile {index} ({profile_id}): {source}")]
    InvalidProfile {
        /// Zero-based index in the bundle.
        index: usize,
        /// Profile ID for diagnostics.
        profile_id: ProfileId,
        /// Underlying validation error.
        #[source]
        source: ProfileError,
    },
    /// Too many custom actions in one bundle.
    #[error("bundle contains {count} custom actions; maximum is {max}")]
    TooManyCustomActions {
        /// Number of custom actions.
        count: usize,
        /// Maximum accepted.
        max: usize,
    },
    /// Two custom actions share an ID.
    #[error("duplicate custom action id {id}")]
    DuplicateCustomActionId {
        /// Duplicated action ID.
        id: ActionId,
    },
    /// A custom action inside the bundle is invalid.
    #[error("custom action {index} ({action_id}): {source}")]
    InvalidCustomAction {
        /// Zero-based index in the bundle.
        index: usize,
        /// Action ID for diagnostics.
        action_id: ActionId,
        /// Underlying validation error.
        #[source]
        source: CustomActionError,
    },
}

/// Portable multi-profile export envelope (also the local persistence format).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileBundle {
    /// Magic format marker.
    pub format: ProfileFormat,
    /// Schema version; must equal [`PROFILE_SCHEMA_VERSION`] on import.
    pub schema_version: u16,
    /// Profiles in this backup.
    #[serde(default)]
    pub profiles: Vec<Profile>,
    /// App-authored actions and inline scripts used by the profiles. Included
    /// in the single export file so an imported deck can execute immediately.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom_actions: Vec<CustomAction>,
    /// Export timestamp (optional).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exported_at_ms: Option<TimestampMs>,
    /// App version that produced the export (optional).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_version: Option<String>,
}

impl ProfileBundle {
    /// Create a validated bundle for the current schema.
    #[must_use]
    pub fn new(profiles: Vec<Profile>, app_version: Option<String>) -> Self {
        Self {
            format: ProfileFormat::StreamDeckProfiles,
            schema_version: PROFILE_SCHEMA_VERSION,
            profiles,
            custom_actions: Vec::new(),
            exported_at_ms: Some(TimestampMs::now()),
            app_version,
        }
    }

    /// Attach app-authored actions/scripts to this bundle (builder style).
    #[must_use]
    pub fn with_custom_actions(mut self, custom_actions: Vec<CustomAction>) -> Self {
        self.custom_actions = custom_actions;
        self
    }

    /// Validate schema version, count limits, unique IDs, and every profile.
    ///
    /// # Errors
    ///
    /// Returns [`ProfileBundleError`] when the schema version or limits are
    /// violated, IDs collide, or a profile/custom action is invalid.
    pub fn validate(&self) -> Result<(), ProfileBundleError> {
        if self.schema_version != PROFILE_SCHEMA_VERSION {
            return Err(ProfileBundleError::UnsupportedSchemaVersion {
                found: self.schema_version,
                supported: PROFILE_SCHEMA_VERSION,
            });
        }
        if self.profiles.len() > MAX_PROFILES_PER_BUNDLE {
            return Err(ProfileBundleError::TooManyProfiles {
                count: self.profiles.len(),
                max: MAX_PROFILES_PER_BUNDLE,
            });
        }
        let mut seen = std::collections::BTreeSet::new();
        for (index, profile) in self.profiles.iter().enumerate() {
            if !seen.insert(profile.id) {
                return Err(ProfileBundleError::DuplicateProfileId { id: profile.id });
            }
            profile
                .validate()
                .map_err(|source| ProfileBundleError::InvalidProfile {
                    index,
                    profile_id: profile.id,
                    source,
                })?;
        }
        if self.custom_actions.len() > MAX_CUSTOM_ACTIONS {
            return Err(ProfileBundleError::TooManyCustomActions {
                count: self.custom_actions.len(),
                max: MAX_CUSTOM_ACTIONS,
            });
        }
        let mut action_ids = std::collections::BTreeSet::new();
        for (index, action) in self.custom_actions.iter().enumerate() {
            if !action_ids.insert(action.id.clone()) {
                return Err(ProfileBundleError::DuplicateCustomActionId {
                    id: action.id.clone(),
                });
            }
            action
                .validate()
                .map_err(|source| ProfileBundleError::InvalidCustomAction {
                    index,
                    action_id: action.id.clone(),
                    source,
                })?;
        }
        Ok(())
    }

    /// Parse, size-check, and validate a JSON profile bundle.
    ///
    /// # Errors
    ///
    /// Returns [`ProfileBundleError`] when the document is too large, cannot be
    /// parsed, or fails [`Self::validate`].
    pub fn from_json(json: &str) -> Result<Self, ProfileBundleError> {
        if json.len() > MAX_PROFILE_BUNDLE_BYTES {
            return Err(ProfileBundleError::TooLarge {
                bytes: json.len(),
                max: MAX_PROFILE_BUNDLE_BYTES,
            });
        }
        let bundle: Self = serde_json::from_str(json)?;
        bundle.validate()?;
        Ok(bundle)
    }

    /// Serialize deterministic, human-readable JSON.
    ///
    /// # Errors
    ///
    /// Returns [`ProfileBundleError`] when validation fails or serialization
    /// errors.
    pub fn to_json_pretty(&self) -> Result<String, ProfileBundleError> {
        self.validate()?;
        let mut normalized = self.clone();
        normalized.profiles = normalized
            .profiles
            .into_iter()
            .map(Profile::sorted)
            .collect();
        Ok(serde_json::to_string_pretty(&normalized)?)
    }
}

/// Error returned when parsing a `GridPreset` string (reserved for CLI/API use).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("unknown grid preset {0:?}; expected 15, 32, 40")]
pub struct GridPresetParseError(pub String);

impl FromStr for GridPreset {
    type Err = GridPresetParseError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "15" => Ok(Self::Keys15),
            "32" => Ok(Self::Keys32),
            "40" => Ok(Self::Keys40),
            other => Err(GridPresetParseError(other.to_owned())),
        }
    }
}

impl fmt::Display for GridPreset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Keys15 => f.write_str("15"),
            Self::Keys32 => f.write_str("32"),
            Self::Keys40 => f.write_str("40"),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    fn action(id: &str) -> ActionId {
        ActionId::new(id).expect("valid action id")
    }

    fn sample_profile() -> Profile {
        Profile {
            id: ProfileId::new(),
            name: ProfileName::new("Streaming").unwrap(),
            layout: GridLayout::KEYS_15,
            keys: vec![
                KeyBinding {
                    slot: SlotIndex::new(0),
                    action_id: Some(action("mic.toggle")),
                    label: Some(KeyLabel::new("Mic").unwrap()),
                    icon: Some(IconName::Mic),
                    color: None,

                    appearance: None,
                    placement: None,
                    role: KeyRole::Key,
                    swiper: None,
                },
                KeyBinding {
                    slot: SlotIndex::new(1),
                    action_id: None,
                    label: Some(KeyLabel::new("BRB").unwrap()),
                    icon: None,
                    color: None,

                    appearance: None,
                    placement: None,
                    role: KeyRole::Key,
                    swiper: None,
                },
            ],
            appearance: Appearance {
                theme: ProfileTheme::Midnight,
                accent: ColorHex::new("#38bdf8").ok(),
            },
            layout_options: None,
        }
    }

    #[test]
    fn presets_have_expected_key_counts() {
        assert_eq!(GridLayout::KEYS_15.slot_count(), 15);
        assert_eq!(GridLayout::KEYS_32.slot_count(), 32);
        assert_eq!(GridLayout::KEYS_40.slot_count(), 40);
        assert_eq!(GridLayout::preset(GridPreset::Keys40), GridLayout::KEYS_40);
        assert_eq!("40".parse::<GridPreset>().unwrap(), GridPreset::Keys40);
    }

    #[test]
    fn grid_geometry_is_validated() {
        assert!(matches!(
            GridLayout::new(0, 5),
            Err(GridLayoutError::ZeroDimension)
        ));
        assert!(matches!(
            GridLayout::new(9, 1),
            Err(GridLayoutError::DimensionTooLarge { max: 8 })
        ));
        assert!(GridLayout::new(8, 8).is_ok());
    }

    #[test]
    fn profile_validation_rejects_bad_layouts() {
        let mut profile = sample_profile();
        profile.keys.push(KeyBinding {
            slot: SlotIndex::new(15),
            action_id: Some(action("x")),
            label: None,
            icon: None,
            color: None,

            appearance: None,
            placement: None,
            role: KeyRole::Key,
            swiper: None,
        });
        assert_eq!(
            profile.validate(),
            Err(ProfileError::SlotOutOfBounds {
                slot: 15,
                capacity: 15
            })
        );

        let mut duplicate = sample_profile();
        duplicate.keys.push(KeyBinding {
            slot: SlotIndex::new(0),
            action_id: Some(action("y")),
            label: None,
            icon: None,
            color: None,

            appearance: None,
            placement: None,
            role: KeyRole::Key,
            swiper: None,
        });
        assert_eq!(
            duplicate.validate(),
            Err(ProfileError::DuplicateSlot { slot: 0 })
        );

        let mut empty = sample_profile();
        empty.keys.push(KeyBinding {
            slot: SlotIndex::new(2),
            action_id: None,
            label: None,
            icon: None,
            color: None,

            appearance: None,
            placement: None,
            role: KeyRole::Key,
            swiper: None,
        });
        assert_eq!(
            empty.validate(),
            Err(ProfileError::EmptyBinding { slot: 2 })
        );
    }

    #[test]
    fn custom_placements_and_sizes_are_validated() {
        let mut profile = sample_profile();
        profile.keys[0].placement = Some(KeyPlacement::new(0, 0, 2, 2));
        profile.keys[1].placement = Some(KeyPlacement::new(1, 1, 1, 1));
        assert_eq!(
            profile.validate(),
            Err(ProfileError::OverlappingKeys { slot: 1, other: 0 })
        );

        profile.keys[1].placement = Some(KeyPlacement::new(2, 0, 1, 1));
        assert!(profile.validate().is_ok());

        profile.keys[1].placement = Some(KeyPlacement::new(2, 0, 2, 1));
        assert_eq!(
            profile.validate(),
            Err(ProfileError::InvalidPlacement {
                slot: 1,
                columns: 3,
                rows: 5
            })
        );

        profile.keys[1].placement = Some(KeyPlacement::new(2, 0, 1, 1));
        profile.layout_options = Some(LayoutOptions {
            row_heights: vec![2, 1],
            column_widths: vec![1, 1, 1],
            gap: 8,
        });
        assert_eq!(
            profile.validate(),
            Err(ProfileError::InvalidLayoutOptions {
                reason: "row_heights length must match grid rows"
            })
        );

        profile.layout_options = Some(LayoutOptions {
            row_heights: vec![2, 1, 1, 1, 1],
            column_widths: vec![1, 1, 1],
            gap: 8,
        });
        assert!(profile.validate().is_ok());
        profile.layout_options.as_mut().unwrap().gap = 33;
        assert_eq!(
            profile.validate(),
            Err(ProfileError::InvalidLayoutOptions {
                reason: "gap must be between 0 and 32 pixels"
            })
        );
    }

    #[test]
    fn bundle_round_trips_through_export_json() {
        let bundle = ProfileBundle::new(vec![sample_profile()], Some("0.1.0".to_owned()));
        let json = bundle.to_json_pretty().expect("export");
        assert!(json.contains("\"format\": \"streamdeck.profiles\""));
        let parsed = ProfileBundle::from_json(&json).expect("import");
        assert_eq!(parsed.profiles, bundle.profiles);
        assert_eq!(parsed.schema_version, PROFILE_SCHEMA_VERSION);
    }

    #[test]
    fn bundle_rejects_unsupported_version_and_duplicate_ids() {
        let mut bundle = ProfileBundle::new(vec![sample_profile()], None);
        bundle.schema_version = PROFILE_SCHEMA_VERSION + 1;
        assert!(matches!(
            bundle.validate(),
            Err(ProfileBundleError::UnsupportedSchemaVersion { .. })
        ));

        let profile = sample_profile();
        let mut duplicated = ProfileBundle::new(vec![profile.clone(), profile], None);
        assert!(matches!(
            duplicated.validate(),
            Err(ProfileBundleError::DuplicateProfileId { .. })
        ));
        duplicated.profiles.truncate(1);
        assert!(duplicated.validate().is_ok());
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let mut value = serde_json::to_value(sample_profile()).unwrap();
        value["surprise"] = serde_json::json!(true);
        assert!(serde_json::from_value::<Profile>(value).is_err());

        let mut bundle = serde_json::to_value(ProfileBundle::new(vec![], None)).unwrap();
        bundle["extra"] = serde_json::json!(1);
        assert!(serde_json::from_value::<ProfileBundle>(bundle).is_err());
    }

    #[test]
    fn oversized_document_is_rejected_before_parsing() {
        let huge = " ".repeat(MAX_PROFILE_BUNDLE_BYTES + 1);
        assert!(matches!(
            ProfileBundle::from_json(&huge),
            Err(ProfileBundleError::TooLarge { .. })
        ));
    }

    #[test]
    fn sorted_orders_keys_deterministically() {
        let mut profile = sample_profile();
        profile.keys.push(KeyBinding {
            slot: SlotIndex::new(5),
            action_id: Some(action("z")),
            label: None,
            icon: None,
            color: None,

            appearance: None,
            placement: None,
            role: KeyRole::Key,
            swiper: None,
        });
        let sorted = profile.sorted();
        let slots: Vec<u16> = sorted.keys.iter().map(|k| k.slot.get()).collect();
        assert_eq!(slots, vec![0, 1, 5]);
    }

    #[test]
    fn swiper_bindings_are_validated() {
        let mut profile = sample_profile();
        profile.keys[0].action_id = None;
        profile.keys[0].role = KeyRole::Swiper;
        assert_eq!(
            profile.validate(),
            Err(ProfileError::InvalidSwiper {
                slot: 0,
                reason: "a target and drag axis are required",
            })
        );

        profile.keys[0].swiper = Some(SwiperConfig {
            target: SwiperTarget::Volume,
            axis: SwiperAxis::Vertical,
        });
        assert!(profile.validate().is_ok());

        profile.keys[0].action_id = Some(action("mic.toggle"));
        assert_eq!(
            profile.validate(),
            Err(ProfileError::InvalidSwiper {
                slot: 0,
                reason: "a swiper controls a system value and cannot also run an action",
            })
        );

        let mut wrong_role = sample_profile();
        wrong_role.keys[0].swiper = Some(SwiperConfig::default());
        assert_eq!(
            wrong_role.validate(),
            Err(ProfileError::InvalidSwiper {
                slot: 0,
                reason: "only swiper tiles may carry a swiper config",
            })
        );
    }
}
