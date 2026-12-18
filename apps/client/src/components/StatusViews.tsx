// Connecting / pairing / error views shown between the server picker and deck.

import { useEffect, useRef, useState, type FormEvent } from "react";
import { ArrowLeft, CircleAlert, KeyRound, LoaderCircle, ShieldCheck, Smartphone, X } from "lucide-react";
import type {
  ConnectionPhaseDto,
  PairingDto_Serialize as PairingDto,
} from "../bindings";
import { errorMessage } from "../api";
import { Banner, Spinner } from "./ui";

const PHASE_COPY: Record<ConnectionPhaseDto, { title: string; detail: string }> = {
  disconnected: { title: "Disconnected", detail: "Choose a PC to get started." },
  connecting: { title: "Connecting…", detail: "Finding the PC and securing the channel." },
  authenticating: { title: "Signing in…", detail: "Checking this phone’s pairing with the PC." },
  pairing: { title: "Pairing…", detail: "Enter the PIN shown on the PC." },
  syncing: { title: "Loading deck…", detail: "Fetching the PC’s actions and live state." },
  connected: { title: "Connected", detail: "" },
  reconnecting: { title: "Reconnecting…", detail: "The PC dropped off the network. Retrying automatically." },
  error: { title: "Could not connect", detail: "Something needs your attention." },
};

export function ConnectingView({
  phase,
  serverName,
  message,
  attempt,
  reconnectInMs,
  onCancel,
}: {
  phase: ConnectionPhaseDto;
  serverName: string | null;
  message: string | null;
  attempt: number;
  reconnectInMs: number | null;
  onCancel: () => void;
}) {
  const copy = PHASE_COPY[phase] ?? PHASE_COPY.connecting;
  const title = phase === "error" ? copy.title : serverName ? `${copy.title}` : copy.title;

  if (phase === "error") {
    return (
      <div className="status-screen" role="alert">
        <div className="status-icon status-icon-error" aria-hidden="true">
          <CircleAlert size={34} />
        </div>
        <h1>{title}</h1>
        <p className="status-detail">{message ?? copy.detail}</p>
        <Banner kind="warning">
          If the PC was reinstalled or its certificate changed, choose <strong>Back to PCs</strong>, forget the pairing,
          and pair again. On Android 17+, make sure <strong>Nearby devices</strong> is allowed for StreamDeck.
        </Banner>
        <button type="button" className="primary-button" onClick={onCancel}>
          <ArrowLeft size={17} /> Back to PCs
        </button>
      </div>
    );
  }

  if (phase === "reconnecting") {
    return (
      <div className="status-screen" role="status">
        <div className="status-icon" aria-hidden="true">
          <LoaderCircle size={34} className="spin" />
        </div>
        <h1>{copy.title}</h1>
        <p className="status-detail">
          {serverName ? `${serverName} — ` : ""}
          {message ?? copy.detail}
        </p>
        {attempt > 0 ? (
          <p className="status-meta">
            Attempt {attempt}
            {reconnectInMs != null ? ` · next try in ${Math.max(1, Math.round(reconnectInMs / 1000))}s` : ""}
          </p>
        ) : null}
        <Banner kind="info">
          Keep the PC’s StreamDeck server running and this phone on the same Wi‑Fi. The deck resumes automatically when
          the PC is reachable again.
        </Banner>
        <button type="button" className="ghost-button" onClick={onCancel}>
          <X size={17} /> Cancel and choose another PC
        </button>
      </div>
    );
  }

  return (
    <div className="status-screen" role="status">
      <div className="status-icon" aria-hidden="true">
        <Spinner size={34} />
      </div>
      <h1>{title}</h1>
      <p className="status-detail">
        {serverName ? `${serverName} — ` : ""}
        {message ?? copy.detail}
      </p>
      <button type="button" className="ghost-button" onClick={onCancel}>
        <X size={17} /> Cancel
      </button>
    </div>
  );
}

export function PairingView({
  pairing,
  serverName,
  onCancel,
  onSubmit,
}: {
  pairing: PairingDto;
  serverName: string | null;
  onCancel: () => Promise<void> | void;
  onSubmit: (pin: string) => Promise<void>;
}) {
  const [pin, setPin] = useState("");
  const [busy, setBusy] = useState(false);
  const [localError, setLocalError] = useState<string | null>(null);
  const [cancelling, setCancelling] = useState(false);
  const inputRef = useRef<HTMLInputElement | null>(null);

  const awaiting = pairing.phase === "awaiting_approval";
  const failed = pairing.phase === "failed";
  const errorText = localError ?? (failed ? pairing.message ?? "Pairing failed. Check the PIN and try again." : null);

  useEffect(() => {
    if (!awaiting && !busy) {
      inputRef.current?.focus();
    }
  }, [awaiting, busy]);

  useEffect(() => {
    if (failed) {
      setBusy(false);
    }
  }, [failed]);

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (pin.length !== 6 || busy) {
      return;
    }
    setBusy(true);
    setLocalError(null);
    try {
      await onSubmit(pin);
      setPin("");
    } catch (error) {
      setLocalError(errorMessage(error));
      setBusy(false);
    }
  }

  async function cancel() {
    setCancelling(true);
    try {
      await onCancel();
    } finally {
      setCancelling(false);
    }
  }

  return (
    <div className="status-screen pairing-screen">
      <div className="status-icon status-icon-accent" aria-hidden="true">
        {awaiting ? <LoaderCircle size={32} className="spin" /> : <KeyRound size={32} />}
      </div>
      <h1>{awaiting ? "Waiting for approval on the PC" : "Pair this phone"}</h1>
      <p className="status-detail">
        {serverName ? (
          <>
            Pairing with <strong>{serverName}</strong>.
          </>
        ) : (
          "Pair with your PC."
        )}
      </p>

      {awaiting ? (
        <>
          <p className="status-detail">
            Look at the PC and approve the request from <strong>{serverName ?? "StreamDeck"}</strong>. Keep this screen
            open — approval usually takes a few seconds.
          </p>
          <div className="pairing-steps">
            <span className="step-chip done">1 · PIN sent</span>
            <span className="step-chip active">2 · Approve on PC</span>
            <span className="step-chip">3 · Deck loads</span>
          </div>
        </>
      ) : (
        <>
          <form className="pin-form" onSubmit={submit}>
            <label htmlFor="pairing-pin" className="pin-label">
              Enter the 6‑digit PIN shown in the StreamDeck server window
            </label>
            <input
              id="pairing-pin"
              ref={inputRef}
              className="pin-input"
              value={pin}
              onChange={(event) => {
                setPin(event.target.value.replace(/\D+/g, "").slice(0, 6));
                setLocalError(null);
              }}
              inputMode="numeric"
              pattern="[0-9]*"
              autoComplete="one-time-code"
              maxLength={6}
              placeholder="••••••"
              aria-invalid={errorText ? true : undefined}
              aria-describedby={errorText ? "pairing-error" : undefined}
              disabled={busy}
            />
            {errorText ? (
              <p id="pairing-error" className="form-error" role="alert">
                <CircleAlert size={15} /> {errorText}
              </p>
            ) : null}
            <button type="submit" className="primary-button pin-submit" disabled={pin.length !== 6 || busy}>
              {busy ? <Spinner size={16} /> : <ShieldCheck size={17} />}
              {busy ? "Checking…" : "Submit PIN"}
            </button>
          </form>
          <div className="pairing-steps">
            <span className="step-chip active">1 · Enter PIN</span>
            <span className="step-chip">2 · Approve on PC</span>
            <span className="step-chip">3 · Deck loads</span>
          </div>
        </>
      )}

      <p className="hint pairing-hint">
        <Smartphone size={14} /> The PIN is shown on the PC and changes every couple of minutes. The phone never stores
        or displays the pairing token.
      </p>
      <button type="button" className="ghost-button" onClick={() => void cancel()} disabled={cancelling}>
        <X size={17} /> {cancelling ? "Cancelling…" : "Cancel pairing"}
      </button>
    </div>
  );
}
