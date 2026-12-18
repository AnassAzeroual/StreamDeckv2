// Deck screen: dynamic grid + live state, header controls, offline banner.

import { useEffect, useRef, type CSSProperties, type PointerEvent as ReactPointerEvent } from "react";
import {
  ArrowLeft,
  CircleAlert,
  Home,
  LayoutGrid,
  MonitorSmartphone,
  PowerOff,
  Signal,
  Zap,
} from "lucide-react";
import type {
  AppSnapshotDto_Serialize as AppSnapshot,
  DeckKeyDto_Serialize as DeckKey,
  DeckDto_Serialize as DeckDto,
} from "../bindings";
import { Banner } from "./ui";
import { Icon } from "../icons";
import { folderProfileIds } from "../folders";

const UNAVAILABLE_LABEL: Record<string, string> = {
  offline: "Offline",
  not_on_server: "Not on PC",
  disabled: "Disabled",
};

function unavailableHint(key: DeckKey): string {
  switch (key.unavailableReason) {
    case "offline":
      return "Not connected to the PC yet.";
    case "not_on_server":
      return "This action is not configured on the connected PC.";
    case "disabled":
      return "This action is disabled on the PC.";
    default:
      return "";
  }
}

function tileAriaLabel(key: DeckKey): string {
  const parts = [key.label];
  if (key.actionId) {
    parts.push(key.actionId);
  }
  if (key.feedback === "toggle") {
    parts.push(key.active ? "on" : "off");
  }
  if (key.countdownSeconds != null) {
    parts.push(`${key.countdownSeconds} second${key.countdownSeconds === 1 ? "" : "s"} remaining`);
  }
  if (key.running || key.pending) {
    parts.push("running");
  }
  if (key.unavailableReason) {
    parts.push(UNAVAILABLE_LABEL[key.unavailableReason] ?? "unavailable");
  }
  return parts.join(", ");
}

function KeyTile({
  keyData,
  slot,
  iconSize,
  onExecute,
  onEdit,
  placement,
}: {
  keyData: DeckKey;
  slot: number;
  iconSize: number;
  onExecute: (actionId: string) => void;
  onEdit: (slot: number) => void;
  placement?: CSSProperties;
}) {
  const unavailable = keyData.unavailableReason !== null;
  const canRun = keyData.executable && !unavailable;
  const classes = ["key-tile"];
  if (unavailable) classes.push("key-unavailable");
  if (keyData.unavailableReason === "offline") classes.push("key-offline");
  if (keyData.active) classes.push("key-active");
  if (keyData.running) classes.push("key-running");
  if (keyData.pending) classes.push("key-pending");
  if (keyData.flash) classes.push(`key-flash-${keyData.flash}`);
  if (keyData.feedback === "toggle") classes.push("key-toggle");

  const longPressTimer = useRef<number | null>(null);
  const longPressFired = useRef(false);
  const clearLongPress = () => {
    if (longPressTimer.current !== null) {
      window.clearTimeout(longPressTimer.current);
      longPressTimer.current = null;
    }
  };
  useEffect(() => clearLongPress, []);

  const style = {
    ...(keyData.color ? ({ "--key-accent": keyData.color } as CSSProperties) : {}),
    ...placement,
  } as CSSProperties | undefined;

  const countdown = keyData.countdownSeconds;
  const badge = unavailable
    ? UNAVAILABLE_LABEL[keyData.unavailableReason ?? "offline"] ?? "Unavailable"
    : keyData.flash === "success"
      ? "Done"
      : keyData.flash === "error"
        ? "Failed"
        : keyData.flash === "cancelled"
          ? "Cancelled"
          : null;

  return (
    <button
      type="button"
      className={classes.join(" ")}
      style={style}
      onClick={() => {
        if (longPressFired.current) {
          longPressFired.current = false;
          return;
        }
        if (canRun && keyData.actionId) {
          onExecute(keyData.actionId);
        }
      }}
      onContextMenu={(event) => {
        event.preventDefault();
        event.stopPropagation();
        clearLongPress();
        onEdit(slot);
      }}
      onPointerDown={(event: ReactPointerEvent<HTMLButtonElement>) => {
        if (event.pointerType === "mouse") return;
        longPressFired.current = false;
        clearLongPress();
        longPressTimer.current = window.setTimeout(() => {
          longPressTimer.current = null;
          longPressFired.current = true;
          onEdit(slot);
        }, 550);
      }}
      onPointerUp={clearLongPress}
      onPointerCancel={clearLongPress}
      onPointerLeave={clearLongPress}
      disabled={!canRun}
      aria-label={tileAriaLabel(keyData)}
      aria-pressed={keyData.feedback === "toggle" ? keyData.active : undefined}
      title={unavailable ? unavailableHint(keyData) : keyData.description ?? keyData.label}
    >
      <span className="key-icon" aria-hidden="true">
        {countdown != null ? (
          <span
            className="key-countdown"
            data-testid={`key-countdown-${keyData.slot}`}
            style={{ fontSize: Math.round(iconSize * 1.25) }}
          >
            {countdown}
          </span>
        ) : (
          <Icon name={keyData.icon} size={iconSize} strokeWidth={1.9} />
        )}
      </span>
      <span className="key-label">{keyData.label}</span>
      {badge ? (
        <span className={`key-badge ${keyData.flash ? `badge-${keyData.flash}` : "badge-unavailable"}`}>
          {badge}
        </span>
      ) : null}
      {keyData.running || keyData.pending ? <span className="key-pulse" aria-hidden="true" /> : null}
    </button>
  );
}

function DeckGrid({
  deck,
  connected,
  onExecute,
  onNewKey,
  onEditKey,
  backSlot,
  onBack,
  homeSlot,
  onHome,
}: {
  deck: DeckDto;
  connected: boolean;
  onExecute: (actionId: string) => void;
  onNewKey: (slot: number) => void;
  onEditKey: (slot: number) => void;
  backSlot?: number;
  onBack?: () => void;
  homeSlot?: number;
  onHome?: () => void;
}) {
  const { columns, rows } = deck.layout;
  const total = Math.max(1, columns * rows);
  const bySlot = new Map<number, DeckKey>();
  for (const key of deck.keys) {
    bySlot.set(key.slot, key);
  }
  const cells = Array.from({ length: total }, (_, slot) => bySlot.get(slot) ?? null);
  const iconSize = total >= 56 ? 15 : total >= 40 ? 18 : total >= 28 ? 21 : 26;
  const density = total >= 56 ? "density-xl" : total >= 40 ? "density-lg" : total >= 28 ? "density-md" : "density-sm";
  const style = { "--cols": columns, "--rows": rows } as CSSProperties;

  return (
    <div
      className={`deck-grid ${density}`}
      style={style}
      role="grid"
      aria-label={`${deck.profileName ?? "Deck"} — ${columns} by ${rows} keys`}
      data-connected={connected ? "true" : "false"}
    >
      {cells.map((keyData, slot) => {
        if (backSlot === slot && onBack) {
          return (
            <button
              key={slot}
              type="button"
              className="key-tile key-back"
              data-testid="folder-back"
              onClick={onBack}
              aria-label="Back"
              title="Back to the previous deck"
            >
              <span className="key-icon" aria-hidden="true">
                <ArrowLeft size={iconSize} strokeWidth={1.9} />
              </span>
              <span className="key-label">Back</span>
            </button>
          );
        }
        if (homeSlot === slot && onHome) {
          return (
            <button
              key={slot}
              type="button"
              className="key-tile key-home"
              data-testid="folder-home"
              onClick={onHome}
              aria-label="Home"
              title="Go to the main level"
            >
              <span className="key-icon" aria-hidden="true">
                <Home size={iconSize} strokeWidth={1.9} />
              </span>
              <span className="key-label">Home</span>
            </button>
          );
        }
        return keyData && keyData.actionId ? (
          <KeyTile
            key={slot}
            keyData={keyData}
            slot={slot}
            iconSize={iconSize}
            onExecute={onExecute}
            onEdit={onEditKey}
          />
        ) : (
          <button
            key={slot}
            type="button"
            className="key-tile key-empty"
            data-testid={`empty-key-${slot}`}
            onClick={() => onNewKey(slot)}
            aria-label={`Empty key ${slot + 1}: add an action`}
            title="Add an action"
          >
            <span className="key-empty-dot" aria-hidden="true" />
          </button>
        );
      })}
    </div>
  );
}

// Folder pages reserve leading grid cells for navigation: cell 1 is always Back;
// at depth > 1 cell 2 is Home. Keys stored in the folder profile are shifted by
// that reserved count for display; legacy keys are preserved (no migration).
function folderDisplayDeck(folderDeck: DeckDto, reserved: number): DeckDto {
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

export interface DeckScreenProps {
  snapshot: AppSnapshot;
  folderPath: string[];
  onBack: () => void;
  onHome: () => void;
  onExecute: (actionId: string) => void;
  onActivateProfile: (profileId: string) => void;
  onOpenServers: () => void;
  onOpenProfiles: () => void;
  onNewKey: (slot: number) => void;
  onEditKey: (slot: number) => void;
  onPing: () => void;
  onDisconnect: () => void;
}

export function DeckScreen({
  snapshot,
  folderPath,
  onBack,
  onHome,
  onExecute,
  onActivateProfile,
  onOpenServers,
  onOpenProfiles,
  onNewKey,
  onEditKey,
  onPing,
  onDisconnect,
}: DeckScreenProps) {
  const { connection, deck } = snapshot;
  const connected = connection.phase === "connected";
  const reconnecting = connection.phase === "reconnecting";
  const serverName =
    connection.serverName ??
    snapshot.servers.find((server) => server.id === connection.serverId)?.name ??
    "StreamDeck";
  const activeProfile = snapshot.activeProfileId ?? deck?.profileId ?? "";
  const hasDeck = deck !== null;
  const folderIds = folderProfileIds(snapshot.customActions);
  const rootProfiles = snapshot.profiles.filter((profile) => !folderIds.has(profile.id));
  const folderId = folderPath.length > 0 ? folderPath[folderPath.length - 1] : null;
  const folderProfile = folderId
    ? snapshot.profiles.find((profile) => profile.id === folderId)
    : undefined;
  const folderDepth = folderPath.length;
  // More than one folder level deep: add a Home key next to Back.
  const homeSlot = folderId && folderDepth > 1 ? 1 : undefined;
  const reservedFolderSlots = homeSlot !== undefined ? 2 : 1;
  const folderDeckRaw = folderId
    ? (snapshot.profileDecks ?? []).find((entry) => entry.profileId === folderId)
    : undefined;
  const folderDeck = folderDeckRaw
    ? folderDisplayDeck(folderDeckRaw, reservedFolderSlots)
    : undefined;
  const folderSlots = folderProfile
    ? folderProfile.layout.columns * folderProfile.layout.rows
    : 0;
  const rootSlots = deck ? deck.layout.columns * deck.layout.rows : 0;
  const keyCount = folderId ? (folderDeckRaw?.keys.length ?? 0) : (deck?.keys.length ?? 0);
  const totalSlots = folderId ? folderSlots : rootSlots;

  return (
    <div className="deck-screen">
      <header className="deck-header">
        <div className="deck-brand" aria-hidden="true">
          <Zap size={19} />
        </div>
        <div className="deck-header-main">
          <div className="deck-server-row">
            <span className={`status-dot ${connected ? "dot-online" : reconnecting ? "dot-warn" : "dot-offline"}`} />
            <span className="deck-server-name" title={serverName}>
              {serverName}
            </span>
            {connection.rttMs != null && connected ? (
              <span className="chip chip-rtt" title="Round-trip latency">
                {connection.rttMs} ms
              </span>
            ) : null}
          </div>
          <div className="deck-profile-row">
            {folderId ? (
              <div className="folder-nav">
                <span className="folder-title" data-testid="folder-title">
                  {folderProfile?.name ?? "Folder"}
                </span>
              </div>
            ) : (
              <>
                <label className="sr-only" htmlFor="deck-profile-select">
                  Active profile
                </label>
                <select
                  id="deck-profile-select"
                  className="profile-select"
                  value={activeProfile}
                  onChange={(event) => onActivateProfile(event.target.value)}
                  disabled={rootProfiles.length === 0}
                  aria-label="Active profile"
                >
                  {rootProfiles.map((profile) => (
                    <option key={profile.id} value={profile.id}>
                      {profile.name} · {profile.layout.columns}×{profile.layout.rows}
                    </option>
                  ))}
                </select>
              </>
            )}
            {totalSlots > 0 ? (
              <span
                className="chip chip-keys"
                data-testid="key-count"
                title={
                  folderId
                    ? `${keyCount} configured key${keyCount === 1 ? "" : "s"} in this folder; Back is always the first grid key${folderDepth > 1 ? " and Home is the second" : ""}.`
                    : `${keyCount} configured key${keyCount === 1 ? "" : "s"} of ${totalSlots} grid slots.`
                }
              >
                {keyCount} / {totalSlots} keys
              </span>
            ) : null}
          </div>
        </div>
        <nav className="deck-actions" aria-label="Deck controls">
          <button
            type="button"
            className="icon-button"
            onClick={onPing}
            disabled={!connected}
            title="Ping PC"
            aria-label="Ping PC"
          >
            <Signal size={18} />
          </button>
          <button
            type="button"
            className="icon-button"
            onClick={onOpenServers}
            title="Switch PC"
            aria-label="Switch PC"
          >
            <MonitorSmartphone size={18} />
          </button>
          <button
            type="button"
            className="icon-button"
            onClick={onOpenProfiles}
            title="Profiles and import/export"
            aria-label="Profiles and import/export"
          >
            <LayoutGrid size={18} />
          </button>
          <button
            type="button"
            className="icon-button danger"
            onClick={onDisconnect}
            title="Disconnect"
            aria-label="Disconnect from PC"
          >
            <PowerOff size={18} />
          </button>
        </nav>
      </header>

      {reconnecting ? (
        <Banner kind="warning">
          <strong>Connection lost.</strong> {connection.message ?? "Reconnecting…"}
          {connection.attempt > 0 ? ` (attempt ${connection.attempt})` : ""} Taps are disabled until the PC is back.
        </Banner>
      ) : null}
      {connection.phase === "error" ? (
        <Banner kind="error" action={<button type="button" className="ghost-button small" onClick={onDisconnect}>Back to PCs</button>}>
          <CircleAlert size={15} /> {connection.message ?? "The session ended unexpectedly."}
        </Banner>
      ) : null}
      {!connected && !reconnecting && connection.phase !== "error" ? (
        <Banner kind="info">The deck is offline. It will resume when the PC is reachable.</Banner>
      ) : null}

      {folderId ? (
        <main className="deck-main folder-main" data-testid="folder-view">
          {folderDeck && folderProfile ? (
            <DeckGrid
              deck={folderDeck}
              connected={connected}
              onExecute={onExecute}
              onNewKey={onNewKey}
              onEditKey={onEditKey}
              backSlot={0}
              onBack={onBack}
              homeSlot={homeSlot}
              onHome={onHome}
            />
          ) : (
            <div className="folder-missing">
              <button
                type="button"
                className="folder-back"
                data-testid="folder-back-fallback"
                onClick={onBack}
              >
                <ArrowLeft size={17} aria-hidden="true" /> Back
              </button>
              <p>This folder page is no longer available on the PC.</p>
            </div>
          )}
        </main>
      ) : hasDeck ? (
        <main className="deck-main">
          <DeckGrid deck={deck} connected={connected} onExecute={onExecute} onNewKey={onNewKey} onEditKey={onEditKey} />
        </main>
      ) : (
        <main className="deck-main deck-empty">
          <div className="empty-state">
            <h2>No profile selected</h2>
            <p>Create or choose a profile to lay out your deck.</p>
            <button type="button" className="primary-button" onClick={onOpenProfiles}>
              <LayoutGrid size={16} /> Open profiles
            </button>
          </div>
        </main>
      )}
    </div>
  );
}
