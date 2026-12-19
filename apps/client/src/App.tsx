import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { CircleAlert, RefreshCw } from "lucide-react";
import type { AppSnapshotDto_Serialize as AppSnapshot } from "./bindings";
import {
  activateProfile,
  cancelPairing,
  disconnect,
  errorMessage,
  executeAction,
  forgetServer,
  getAppSnapshot,
  pingServer,
  renameServer,
  selectServer,
  submitPairingPin,
  subscribeToEvents,
  type FeedbackPayload,
} from "./api";
import { ConnectingView, PairingView } from "./components/StatusViews";
import { DeckScreen } from "./components/DeckScreen";
import { folderTargetForAction } from "./folders";
import { ProfileEditor } from "./components/ProfileEditor";
import { ProfileManager } from "./components/ProfileManager";
import { ServerPicker } from "./components/ServerPicker";
import { SettingsPage } from "./components/SettingsPage";
import { Banner, Modal, Spinner, Toast, type ToastMessage } from "./components/ui";

export default function App() {
  const [snapshot, setSnapshot] = useState<AppSnapshot | null>(null);
  const [bootError, setBootError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [toast, setToast] = useState<ToastMessage | null>(null);
  const [serverSheet, setServerSheet] = useState(false);
  const [profilesOpen, setProfilesOpen] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [editorId, setEditorId] = useState<string | null>(null);
  const [editorFocus, setEditorFocus] = useState<{ slot: number; mode: "chooser" | "edit" } | null>(null);
  // Folder navigation is client-local; the shared active profile stays the
  // root deck's profile while a folder page is open.
  const [folderPath, setFolderPath] = useState<string[]>([]);
  const toastTimer = useRef<number | null>(null);

  const showToast = useCallback((kind: ToastMessage["kind"], text: string) => {
    if (toastTimer.current !== null) {
      window.clearTimeout(toastTimer.current);
    }
    setToast({ id: Date.now(), kind, text });
    toastTimer.current = window.setTimeout(() => setToast(null), 4200);
  }, []);

  useEffect(
    () => () => {
      if (toastTimer.current !== null) {
        window.clearTimeout(toastTimer.current);
      }
    },
    [],
  );

  // Drop folder pages that disappear (deleted action/page, server switch).
  useEffect(() => {
    if (!snapshot) return;
    setFolderPath((prev) => {
      const next = prev.filter((id) => snapshot.profiles.some((profile) => profile.id === id));
      return next.length === prev.length ? prev : next;
    });
  }, [snapshot]);

  const refresh = useCallback(async (silent = false) => {
    try {
      const next = await getAppSnapshot();
      setSnapshot(next);
      setBootError(null);
    } catch (error) {
      if (!silent) {
        setBootError(errorMessage(error));
      }
    }
  }, []);

  useEffect(() => {
    let disposed = false;
    let stop: (() => void) | null = null;

    const handleFeedback = (payload: FeedbackPayload) => {
      if (payload.outcome.status === "failed") {
        showToast("error", payload.outcome.message);
      } else if (payload.outcome.status === "succeeded") {
        showToast("success", "Action completed.");
      } else {
        showToast("info", "Action cancelled.");
      }
      void refresh(true);
    };

    void subscribeToEvents(() => {
      void refresh(true);
    }, handleFeedback)
      .then((unlisten) => {
        if (disposed) {
          unlisten();
        } else {
          stop = unlisten;
        }
      })
      .catch((error) => {
        // Event subscription should never take the app down; polling/refresh
        // still works if it fails.
        console.warn("event subscription failed", error);
      });

    void refresh(false);
    return () => {
      disposed = true;
      stop?.();
    };
  }, [refresh, showToast]);

  const selectServerAction = useCallback(
    async (serverId: string) => {
      if (busy) return;
      setBusy(true);
      setServerSheet(false);
      setFolderPath([]);
      try {
        await selectServer(serverId);
        await refresh(true);
      } catch (error) {
        showToast("error", errorMessage(error));
      } finally {
        setBusy(false);
      }
    },
    [busy, refresh, showToast],
  );

  const forgetServerAction = useCallback(
    async (serverId: string) => {
      try {
        await forgetServer(serverId);
        await refresh(true);
        showToast("info", "Pairing removed. You can pair this PC again.");
      } catch (error) {
        showToast("error", errorMessage(error));
      }
    },
    [refresh, showToast],
  );

  const renameServerAction = useCallback(
    async (_serverId: string, name: string) => {
      try {
        await renameServer(name);
        await refresh(false);
        showToast("success", `PC renamed to “${name}”.`);
      } catch (error) {
        throw error instanceof Error ? error : new Error(errorMessage(error));
      }
    },
    [refresh, showToast],
  );

  const disconnectAction = useCallback(async () => {
    setServerSheet(false);
    setProfilesOpen(false);
    setSettingsOpen(false);
    setEditorId(null);
    setEditorFocus(null);
    setFolderPath([]);
    try {
      await disconnect();
      await refresh(true);
    } catch (error) {
      showToast("error", errorMessage(error));
    }
  }, [refresh, showToast]);

  const cancelPairingAction = useCallback(async () => {
    setBusy(true);
    try {
      await cancelPairing();
      await refresh(true);
    } catch (error) {
      showToast("error", errorMessage(error));
    } finally {
      setBusy(false);
    }
  }, [refresh, showToast]);

  const submitPinAction = useCallback(
    async (pin: string) => {
      await submitPairingPin(pin);
      await refresh(true);
    },
    [refresh],
  );

  const executeActionAction = useCallback(
    async (actionId: string) => {
      try {
        await executeAction(actionId);
      } catch (error) {
        showToast("error", errorMessage(error));
        void refresh(true);
      }
    },
    [refresh, showToast],
  );

  // Folder keys navigate locally; every other key is executed on the server.
  const handleKeyExecute = useCallback(
    (actionId: string) => {
      const target = folderTargetForAction(snapshot?.customActions ?? [], actionId);
      if (target) {
        if (snapshot?.profiles.some((profile) => profile.id === target)) {
          setFolderPath((prev) => [...prev, target]);
        } else {
          showToast("error", "That folder page no longer exists on the PC.");
          void refresh(true);
        }
        return;
      }
      void executeActionAction(actionId);
    },
    [executeActionAction, refresh, showToast, snapshot?.customActions, snapshot?.profiles],
  );

  const pingAction = useCallback(async () => {
    try {
      const result = await pingServer();
      await refresh(true);
      showToast("info", `Round trip: ${result.rttMs} ms`);
    } catch (error) {
      showToast("error", errorMessage(error));
    }
  }, [refresh, showToast]);

  const activateProfileAction = useCallback(
    async (profileId: string) => {
      try {
        await activateProfile(profileId, snapshot?.selectedServerId ?? null);
        setFolderPath([]);
        await refresh(true);
      } catch (error) {
        showToast("error", errorMessage(error));
      }
    },
    [refresh, showToast, snapshot?.selectedServerId],
  );

  let content: ReactNode;
  if (!snapshot) {
    if (bootError) {
      content = (
        <div className="status-screen" role="alert">
          <div className="status-icon status-icon-error" aria-hidden="true">
            <CircleAlert size={34} />
          </div>
          <h1>StreamDeck could not start</h1>
          <p className="status-detail">{bootError}</p>
          <Banner kind="info">
            Check that app storage is available, then retry. If this keeps happening, restart the app.
          </Banner>
          <button type="button" className="primary-button" onClick={() => void refresh(false)}>
            <RefreshCw size={16} /> Retry
          </button>
        </div>
      );
    } else {
      content = (
        <div className="status-screen" role="status">
          <div className="status-icon" aria-hidden="true">
            <Spinner size={34} />
          </div>
          <h1>Starting StreamDeck…</h1>
          <p className="status-detail">Opening profiles and starting local discovery.</p>
        </div>
      );
    }
  } else {
    const { connection, pairing, deck } = snapshot;
    const phase = connection.phase;
    const pairingActive =
      pairing.phase === "pin_required" || pairing.phase === "awaiting_approval" || pairing.phase === "failed";
    const pairingScreen =
      phase === "pairing" ||
      (pairingActive && ["connecting", "authenticating", "syncing"].includes(phase));
    const hasLiveDeck = deck !== null && (phase === "connected" || (phase === "reconnecting" && deck.revision > 0));

    if (pairingScreen) {
      content = (
        <PairingView
          pairing={pairing}
          serverName={connection.serverName ?? pairing.serverName}
          onCancel={cancelPairingAction}
          onSubmit={submitPinAction}
        />
      );
    } else if (hasLiveDeck || phase === "connected") {
      content = (
        <DeckScreen
          snapshot={snapshot}
          folderPath={folderPath}
          onBack={() => setFolderPath((prev) => prev.slice(0, -1))}
          onHome={() => setFolderPath([])}
          onExecute={handleKeyExecute}
          onOpenProfiles={() => setProfilesOpen(true)}
          onOpenSettings={() => setSettingsOpen(true)}
          onNewKey={(slot) => {
            const target = folderPath[folderPath.length - 1] ?? snapshot.activeProfileId;
            if (target) {
              setEditorFocus({ slot, mode: "chooser" });
              setEditorId(target);
            }
          }}
          onEditKey={(slot) => {
            const target = folderPath[folderPath.length - 1] ?? snapshot.activeProfileId;
            if (target) {
              setEditorFocus({ slot, mode: "edit" });
              setEditorId(target);
            }
          }}
          onPing={() => void pingAction()}
          onDisconnect={() => void disconnectAction()}
        />
      );
    } else if (phase === "disconnected") {
      content = (
        <ServerPicker
          servers={snapshot.servers}
          incompatible={snapshot.incompatibleServers}
          discovery={snapshot.discovery}
          lastServerId={snapshot.lastServerId}
          busy={busy}
          onSelect={(id) => void selectServerAction(id)}
          onForget={(id) => void forgetServerAction(id)}
          onRefresh={() => void refresh(true)}
        />
      );
    } else {
      content = (
        <ConnectingView
          phase={phase}
          serverName={connection.serverName}
          message={connection.message}
          attempt={connection.attempt}
          reconnectInMs={connection.reconnectInMs}
          onCancel={() => void disconnectAction()}
        />
      );
    }
  }

  return (
    <div className="app-shell">
      {content}

      {snapshot && serverSheet ? (
        <Modal
          title="Switch PC"
          subtitle="Discovery updates live while this sheet is open."
          onClose={() => setServerSheet(false)}
          size="lg"
          testId="server-sheet"
        >
          <ServerPicker
            embedded
            servers={snapshot.servers}
            incompatible={snapshot.incompatibleServers}
            discovery={snapshot.discovery}
            lastServerId={snapshot.lastServerId}
            selectedServerId={snapshot.selectedServerId}
            busy={busy}
            onRename={renameServerAction}
            onSelect={(id) => void selectServerAction(id)}
            onForget={(id) => void forgetServerAction(id)}
            onRefresh={() => void refresh(true)}
          />
        </Modal>
      ) : null}

      {snapshot && settingsOpen ? (
        <SettingsPage
          snapshot={snapshot}
          onClose={() => setSettingsOpen(false)}
          onRename={renameServerAction}
          onOpenServers={() => {
            setSettingsOpen(false);
            setServerSheet(true);
          }}
          onOpenProfiles={() => {
            setSettingsOpen(false);
            setProfilesOpen(true);
          }}
        />
      ) : null}

      {snapshot && profilesOpen ? (
        <ProfileManager
          snapshot={snapshot}
          onClose={() => setProfilesOpen(false)}
          onEdit={(id) => {
            setEditorFocus(null);
            setEditorId(id);
          }}
          onActivate={(id) => {
            setFolderPath([]);
            void activateProfileAction(id);
          }}
          onRefresh={() => refresh(false)}
          onToast={showToast}
        />
      ) : null}

      {snapshot && editorId ? (
        <ProfileEditor
          key={`${editorId}:${editorFocus?.slot ?? "full"}:${editorFocus?.mode ?? "full"}`}
          profileId={editorId}
          folderDepth={editorId === folderPath[folderPath.length - 1] ? folderPath.length : 0}
          focusSlot={editorFocus?.slot ?? null}
          startMode={editorFocus?.mode ?? "chooser"}
          catalog={snapshot.catalog}
          customActions={snapshot.customActions}
          profiles={snapshot.profiles}
          applications={snapshot.applications ?? []}
          onClose={() => {
            setEditorId(null);
            setEditorFocus(null);
          }}
          onSaved={() => refresh(false)}
          onToast={showToast}
        />
      ) : null}

      <Toast toast={toast} onDismiss={() => setToast(null)} />
    </div>
  );
}
