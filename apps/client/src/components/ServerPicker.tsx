// Server picker: discovered PCs with trust/online warnings and pairing affordances.

import { useMemo, useState } from "react";
import {
  CircleAlert,
  Monitor,
  Pencil,
  MonitorSmartphone,
  Radio,
  RefreshCw,
  ShieldAlert,
  Wifi,
  WifiOff,
} from "lucide-react";
import type {
  DiscoveryStatusDto_Serialize as DiscoveryStatus,
  IncompatibleServerDto_Serialize as IncompatibleServer,
  ServerDto_Serialize as ServerDto,
} from "../bindings";
import { Banner, Spinner } from "./ui";

const PLATFORM_LABEL: Record<string, string> = {
  windows: "Windows",
  linux: "Linux",
  macos: "macOS",
  other: "PC",
};

interface ServerPickerProps {
  servers: ServerDto[];
  incompatible: IncompatibleServer[];
  discovery: DiscoveryStatus;
  lastServerId: string | null;
  busy: boolean;
  embedded?: boolean;
  /** Currently connected server; only this PC can be renamed live. */
  selectedServerId?: string | null;
  /** Rename the connected PC; resolves after the server persists and broadcasts it. */
  onRename?: (serverId: string, name: string) => Promise<void>;
  onSelect: (id: string) => void;
  onForget: (id: string) => void;
  onRefresh: () => void;
}

function trustWarning(server: ServerDto): string | null {
  if (server.trust === "fingerprint_changed") {
    return "This PC's certificate fingerprint changed since you paired. It may be a different machine or a reinstall. Remove the pairing and pair again only if you trust it.";
  }
  if (server.trust === "conflict") {
    return "Two devices are advertising this server ID with different fingerprints. Connection is blocked for your safety.";
  }
  return null;
}

function canConnect(server: ServerDto): boolean {
  return server.online && server.trust !== "fingerprint_changed" && server.trust !== "conflict";
}

export function ServerPicker({
  servers,
  incompatible,
  discovery,
  lastServerId,
  busy,
  embedded = false,
  selectedServerId = null,
  onRename,
  onSelect,
  onForget,
  onRefresh,
}: ServerPickerProps) {
  const [confirmForget, setConfirmForget] = useState<string | null>(null);
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameValue, setRenameValue] = useState("");
  const [renameBusy, setRenameBusy] = useState(false);
  const [renameError, setRenameError] = useState<string | null>(null);
  const sorted = useMemo(
    () => [...servers].sort((a, b) => Number(b.online) - Number(a.online) || a.name.localeCompare(b.name)),
    [servers],
  );

  function startRename(server: ServerDto) {
    setRenamingId(server.id);
    setRenameValue(server.name);
    setRenameError(null);
  }

  async function submitRename(serverId: string) {
    const name = renameValue.trim();
    if (!onRename || !name || renameBusy) return;
    setRenameBusy(true);
    setRenameError(null);
    try {
      await onRename(serverId, name);
      setRenamingId(null);
    } catch (error) {
      setRenameError(error instanceof Error ? error.message : "Could not rename the PC.");
    } finally {
      setRenameBusy(false);
    }
  }

  return (
    <div className={embedded ? "picker picker-embedded" : "picker"}>
      {!embedded ? (
        <header className="picker-hero">
          <div className="brand-mark" aria-hidden="true">
            <MonitorSmartphone size={26} />
          </div>
          <div>
            <h1>StreamDeck</h1>
            <p>Choose the PC you want to control.</p>
          </div>
          <button
            type="button"
            className="icon-button"
            onClick={onRefresh}
            disabled={busy}
            aria-label="Refresh discovered PCs"
            title="Refresh"
          >
            <RefreshCw size={18} className={busy ? "spin" : undefined} />
          </button>
        </header>
      ) : (
        <div className="picker-toolbar">
          <p className="muted">Tap a PC to switch. The current deck closes and the selected PC’s profile opens.</p>
          <button type="button" className="ghost-button" onClick={onRefresh} disabled={busy}>
            <RefreshCw size={16} className={busy ? "spin" : undefined} /> Refresh
          </button>
        </div>
      )}

      {discovery.error ? (
        <Banner kind="warning">
          Local discovery could not start: {discovery.error}. You can still retry; if it keeps failing, restart the app.
        </Banner>
      ) : null}

      {!discovery.active ? (
        <Banner kind="info">
          Discovery is starting… PCs on the same Wi‑Fi will appear here automatically.
        </Banner>
      ) : null}

      {sorted.length === 0 ? (
        <div className="empty-state">
          <div className="empty-radar" aria-hidden="true">
            <Radio size={34} />
          </div>
          <h2>Looking for StreamDeck PCs…</h2>
          <p>
            Make sure the StreamDeck server is running on your PC, both devices are on the same Wi‑Fi network, and
            your router does not isolate clients (AP isolation).
          </p>
          {discovery.wifiOnly ? (
            <p className="hint">
              On Android 17 and newer, allow <strong>Nearby devices</strong> when the system asks. Without it, the app
              cannot discover or reach PCs on your local network.
            </p>
          ) : null}
          <button type="button" className="primary-button" onClick={onRefresh} disabled={busy}>
            {busy ? <Spinner size={16} /> : <RefreshCw size={16} />} Scan again
          </button>
        </div>
      ) : (
        <ul className="server-list" aria-label="Discovered PCs">
          {sorted.map((server) => {
            const warning = trustWarning(server);
            const connectable = canConnect(server);
            const canRename = Boolean(onRename) && server.id === selectedServerId && server.online;
            const title = server.name;
            return (
              <li key={server.id} className={`server-item ${server.online ? "" : "server-offline"}`}>
                <button
                  type="button"
                  className="server-card"
                  onClick={() => onSelect(server.id)}
                  disabled={!connectable || busy}
                  aria-label={`${server.online ? "Connect to" : "Offline:"} ${title}, ${
                    server.paired
                      ? "paired"
                      : server.pairing === "disabled"
                        ? "no PIN required"
                        : "not paired"
                  }`}
                >
                  <div className="server-icon" aria-hidden="true">
                    {server.online ? <Monitor size={24} /> : <WifiOff size={24} />}
                  </div>
                  <div className="server-main">
                    <div className="server-title-row">
                      <span className="server-name">{title}</span>
                      {server.online ? (
                        <span className="chip chip-online">
                          <Wifi size={12} /> Online
                        </span>
                      ) : (
                        <span className="chip chip-offline">Offline</span>
                      )}
                      {server.id === lastServerId ? <span className="chip">Last used</span> : null}
                    </div>
                    <div className="server-meta">
                      {PLATFORM_LABEL[server.platform] ?? "PC"} · {server.addresses[0] ?? "unknown address"}:{server.port}
                    </div>
                    <div className="server-meta">
                      ID {server.id.slice(0, 8)} · certificate {server.fingerprintShort}…
                      {server.paired
                        ? ` · ${server.trust === "paired" ? "Paired" : "Pairing check"}`
                        : server.pairing === "disabled"
                          ? " · No PIN required"
                          : " · Not paired"}
                    </div>
                    {warning ? (
                      <div className="server-warning">
                        <ShieldAlert size={14} /> {warning}
                      </div>
                    ) : null}
                  </div>
                  <div className="server-cta" aria-hidden="true">
                    {server.online && connectable ? (
                      server.paired ? (
                        <span className="cta-text">Connect</span>
                      ) : server.pairing === "disabled" ? (
                        <span className="cta-text">Connect</span>
                      ) : (
                        <span className="cta-text">Pair</span>
                      )
                    ) : null}
                  </div>
                </button>
                {server.paired || canRename ? (
                  <div className="server-links">
                    {canRename ? (
                      <button
                        type="button"
                        className="link-button small"
                        data-testid={`rename-pc-${server.id}`}
                        onClick={() => startRename(server)}
                      >
                        <Pencil size={13} /> Rename PC
                      </button>
                    ) : null}
                    {server.paired ? (
                      confirmForget === server.id ? (
                        <div className="forget-confirm">
                          <span>Remove the pairing with this PC? Its saved fingerprint and token are deleted from this device.</span>
                          <button
                            type="button"
                            className="danger-button small"
                            onClick={() => {
                              setConfirmForget(null);
                              onForget(server.id);
                            }}
                          >
                            Remove
                          </button>
                          <button type="button" className="ghost-button small" onClick={() => setConfirmForget(null)}>
                            Cancel
                          </button>
                        </div>
                      ) : (
                        <button
                          type="button"
                          className="link-button small"
                          onClick={() => setConfirmForget(server.id)}
                        >
                          Remove pairing
                        </button>
                      )
                    ) : null}
                  </div>
                ) : null}
                {renamingId === server.id ? (
                  <form
                    className="pc-rename-form"
                    data-testid="pc-rename-form"
                    onSubmit={(event) => {
                      event.preventDefault();
                      void submitRename(server.id);
                    }}
                  >
                    <label className="field grow">
                      <span>PC name</span>
                      <input
                        type="text"
                        value={renameValue}
                        maxLength={48}
                        autoFocus
                        placeholder="e.g. Editing Studio"
                        data-testid="pc-rename-input"
                        disabled={renameBusy}
                        onChange={(event) => setRenameValue(event.target.value)}
                      />
                    </label>
                    <div className="pc-rename-actions">
                      <button
                        type="submit"
                        className="primary-button small"
                        data-testid="pc-rename-save"
                        disabled={renameBusy || !renameValue.trim()}
                      >
                        {renameBusy ? <Spinner size={14} /> : "Save name"}
                      </button>
                      <button
                        type="button"
                        className="ghost-button small"
                        disabled={renameBusy}
                        onClick={() => {
                          setRenamingId(null);
                          setRenameError(null);
                        }}
                      >
                        Cancel
                      </button>
                    </div>
                    {renameError ? (
                      <div className="form-error" role="alert" data-testid="pc-rename-error">
                        {renameError}
                      </div>
                    ) : null}
                  </form>
                ) : null}
              </li>
            );
          })}
        </ul>
      )}

      {incompatible.length > 0 ? (
        <section className="incompatible" aria-label="Incompatible services">
          <h2>
            <CircleAlert size={16} /> Incompatible services
          </h2>
          <ul>
            {incompatible.map((entry) => (
              <li key={`${entry.instanceLabel}-${entry.reason}`}>
                <strong>{entry.instanceLabel || "Unknown device"}</strong> — {entry.reason}
              </li>
            ))}
          </ul>
        </section>
      ) : null}

      <footer className="picker-footer">
        <p>
          First time on a PC? Tap it, then enter the 6‑digit PIN shown in the server window. You approve the phone on
          the PC.
        </p>
        <p className="hint">
          Android 17+: allow <strong>Nearby devices</strong> for local network access. Local discovery needs Wi‑Fi and
          does not cross VPNs or guest networks.
        </p>
      </footer>
    </div>
  );
}
