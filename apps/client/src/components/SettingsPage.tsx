// General app settings: connection/rename, current page access, Android
// keep-screen status, and app/protocol information.

import { useEffect, useState, type FormEvent } from "react";
import { LayoutGrid, MonitorSmartphone, Pencil, Smartphone } from "lucide-react";
import type { AppSnapshotDto_Serialize as AppSnapshot } from "../bindings";
import { Modal } from "./ui";

interface StreamDeckNative {
  getKeepScreenOn?: () => boolean;
  setKeepScreenOn?: (enabled: boolean) => void;
}

function nativeBridge(): StreamDeckNative | undefined {
  return (window as unknown as { StreamDeckNative?: StreamDeckNative }).StreamDeckNative;
}

export interface SettingsPageProps {
  snapshot: AppSnapshot;
  onClose: () => void;
  /** Rename the connected PC; resolves after the server persists/broadcasts. */
  onRename: (serverId: string, name: string) => Promise<void>;
  onOpenServers: () => void;
  onOpenProfiles: () => void;
}

function phaseLabel(phase: string): string {
  return phase.charAt(0).toUpperCase() + phase.slice(1);
}

export function SettingsPage({
  snapshot,
  onClose,
  onRename,
  onOpenServers,
  onOpenProfiles,
}: SettingsPageProps) {
  const { connection, client, profiles, activeProfileId, servers } = snapshot;
  const selectedId = connection.serverId ?? snapshot.selectedServerId ?? null;
  const server = servers.find((entry) => entry.id === selectedId) ?? servers.find((entry) => entry.id === snapshot.selectedServerId);
  const activeProfile = profiles.find((profile) => profile.id === activeProfileId) ?? profiles.find((profile) => profile.active);
  const isAndroid = /android/i.test(client.platform) || /android/i.test(navigator.userAgent);
  const connected = connection.phase === "connected";
  const canRename = Boolean(server?.online) && connected;

  const [name, setName] = useState(server?.name ?? "");
  const [renameBusy, setRenameBusy] = useState(false);
  const [renameError, setRenameError] = useState<string | null>(null);
  const [keepScreenOn, setKeepScreenOn] = useState(true);

  useEffect(() => {
    setName(server?.name ?? "");
    setRenameError(null);
  }, [server?.id, server?.name]);

  useEffect(() => {
    if (!isAndroid) return;
    try {
      const value = nativeBridge()?.getKeepScreenOn?.();
      if (typeof value === "boolean") setKeepScreenOn(value);
    } catch {
      // Bridge unavailable (e.g. a browser preview): keep the default On.
    }
  }, [isAndroid]);

  function changeKeepScreen(next: boolean) {
    setKeepScreenOn(next);
    try {
      nativeBridge()?.setKeepScreenOn?.(next);
    } catch {
      // No native bridge: the UI still reflects the choice locally.
    }
  }

  async function submitRename(event: FormEvent) {
    event.preventDefault();
    const value = name.trim();
    if (!server || !canRename || !value || renameBusy || value === server.name) return;
    setRenameBusy(true);
    setRenameError(null);
    try {
      await onRename(server.id, value);
    } catch (error) {
      setRenameError(error instanceof Error ? error.message : "Could not rename the PC.");
    } finally {
      setRenameBusy(false);
    }
  }

  const address = server?.addresses?.[0]
    ? `${server.addresses[0]}:${server.port}`
    : server
      ? `port ${server.port}`
      : "—";

  return (
    <Modal
      title="Settings"
      subtitle="Connection, current page, device and app information."
      onClose={onClose}
      size="lg"
      testId="settings-page"
    >
      <div className="settings-page" data-testid="settings-content">
        <section className="settings-section" aria-labelledby="settings-connection">
          <h3 className="section-title" id="settings-connection">
            <MonitorSmartphone size={14} aria-hidden="true" /> Connection
          </h3>
          <div className="settings-card">
            <div className="settings-rows">
              <span className="settings-row-label">PC</span>
              <span className="settings-row-value" data-testid="settings-server-name">
                {server?.name ?? connection.serverName ?? "—"}
              </span>
              <span className="settings-row-label">Status</span>
              <span className="settings-row-value settings-status">
                <span className={`status-dot ${connected ? "dot-online" : connection.phase === "reconnecting" ? "dot-warn" : "dot-offline"}`} />
                {phaseLabel(connection.phase)}
                {connection.rttMs != null && connected ? (
                  <span className="chip chip-rtt">{connection.rttMs} ms</span>
                ) : null}
              </span>
              <span className="settings-row-label">Address</span>
              <span className="settings-row-value">{address}</span>
              <span className="settings-row-label">Server ID</span>
              <span className="settings-row-value settings-mono">{server?.id ?? selectedId ?? "—"}</span>
              <span className="settings-row-label">Protocol</span>
              <span className="settings-row-value">
                {server ? `v${server.protocolVersion}` : "v6"}
                {server ? ` · pairing ${server.pairing === "disabled" ? "disabled" : "PIN"}` : ""}
              </span>
            </div>
            <form className="settings-rename" onSubmit={(event) => void submitRename(event)}>
              <label className="field" htmlFor="settings-pc-name">
                <span>PC name</span>
                <input
                  id="settings-pc-name"
                  value={name}
                  maxLength={48}
                  onChange={(event) => setName(event.target.value)}
                  disabled={!canRename || renameBusy}
                  placeholder="PC name"
                  autoComplete="off"
                />
              </label>
              <button
                type="submit"
                className="primary-button"
                disabled={!canRename || renameBusy || !name.trim() || name.trim() === server?.name}
              >
                <Pencil size={14} aria-hidden="true" /> {renameBusy ? "Saving…" : "Rename PC"}
              </button>
            </form>
            {renameError ? (
              <p className="settings-error" role="alert">
                {renameError}
              </p>
            ) : (
              <p className="settings-help">The new name is saved on the PC and pushed to every connected client (1–48 characters).</p>
            )}
            <div className="dialog-actions">
              <button type="button" className="ghost-button" onClick={onOpenServers}>
                <MonitorSmartphone size={15} aria-hidden="true" /> Switch PC
              </button>
            </div>
          </div>
        </section>

        <section className="settings-section" aria-labelledby="settings-page">
          <h3 className="section-title" id="settings-page">
            <LayoutGrid size={14} aria-hidden="true" /> Current page
          </h3>
          <div className="settings-card">
            <div className="settings-rows">
              <span className="settings-row-label">Active page</span>
              <span className="settings-row-value">{activeProfile?.name ?? "No page selected"}</span>
              <span className="settings-row-label">Grid</span>
              <span className="settings-row-value">
                {activeProfile ? `${activeProfile.layout.columns} × ${activeProfile.layout.rows}` : "—"}
                {activeProfile ? ` · ${activeProfile.keyCount} key${activeProfile.keyCount === 1 ? "" : "s"}` : ""}
              </span>
            </div>
            <p className="settings-help">
              Switch pages, create or rename pages, change the grid, drag &amp; drop keys, and import/export layouts in the
              Profiles dialog.
            </p>
            <div className="dialog-actions">
              <button type="button" className="primary-button" onClick={onOpenProfiles}>
                <LayoutGrid size={15} aria-hidden="true" /> Profiles &amp; layout
              </button>
            </div>
          </div>
        </section>

        <section className="settings-section" aria-labelledby="settings-screen">
          <h3 className="section-title" id="settings-screen">
            <Smartphone size={14} aria-hidden="true" /> Screen
          </h3>
          <div className="settings-card">
            <div className="settings-toggle-row">
              <div className="settings-toggle-copy">
                <div className="settings-row-value">Keep screen on</div>
                <p className="settings-help">
                  {isAndroid
                    ? keepScreenOn
                      ? "The display stays awake while the deck is in the foreground. Leaving or exiting restores the normal timeout; the power button still turns the screen off."
                      : "The display follows the normal screen timeout while the deck is open."
                    : "Available on Android only."}
                </p>
              </div>
              {isAndroid ? (
                <div className="toggle-group" role="group" aria-label="Keep screen on">
                  <button
                    type="button"
                    className={`toggle-option ${keepScreenOn ? "toggle-option-active" : ""}`}
                    aria-pressed={keepScreenOn}
                    data-testid="keep-screen-on"
                    onClick={() => changeKeepScreen(true)}
                  >
                    On
                  </button>
                  <button
                    type="button"
                    className={`toggle-option ${!keepScreenOn ? "toggle-option-active" : ""}`}
                    aria-pressed={!keepScreenOn}
                    data-testid="keep-screen-off"
                    onClick={() => changeKeepScreen(false)}
                  >
                    Off
                  </button>
                </div>
              ) : (
                <span className="chip">Android only</span>
              )}
            </div>
          </div>
        </section>
      </div>
    </Modal>
  );
}
