// Small shared UI primitives (no external UI framework).

import { useEffect, type ReactNode } from "react";
import { CircleAlert, Info, LoaderCircle, X } from "lucide-react";

/** Transient toast model. */
export interface ToastMessage {
  id: number;
  kind: "success" | "error" | "info";
  text: string;
}

/** Centered loading spinner. */
export function Spinner({ size = 18, label }: { size?: number; label?: string }) {
  return (
    <span className="spinner" role={label ? "status" : undefined} aria-label={label}>
      <LoaderCircle size={size} className="spin" aria-hidden="true" />
    </span>
  );
}

/** Inline alert/banner. */
export function Banner({
  kind = "info",
  children,
  action,
}: {
  kind?: "info" | "warning" | "error" | "success";
  children: ReactNode;
  action?: ReactNode;
}) {
  return (
    <div className={`banner banner-${kind}`} role={kind === "error" ? "alert" : "status"}>
      <span className="banner-icon" aria-hidden="true">
        {kind === "info" ? <Info size={17} /> : <CircleAlert size={17} />}
      </span>
      <div className="banner-text">{children}</div>
      {action ? <div className="banner-action">{action}</div> : null}
    </div>
  );
}

/** Accessible modal shell with backdrop close and Escape handling. */
export function Modal({
  title,
  subtitle,
  onClose,
  children,
  size = "md",
  testId,
  fullPage = true,
}: {
  title: string;
  subtitle?: string;
  onClose: () => void;
  children: ReactNode;
  size?: "sm" | "md" | "lg" | "xl";
  testId?: string;
  fullPage?: boolean;
}) {
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        onClose();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <div
      className={`modal-backdrop${fullPage ? " modal-backdrop-full" : ""}`}
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) {
          onClose();
        }
      }}
    >
      <div
        className={`modal modal-${size}${fullPage ? " modal-full" : ""}`}
        role="dialog"
        aria-modal="true"
        aria-label={title}
        data-testid={testId}
      >
        <header className="modal-header">
          <div>
            <h2>{title}</h2>
            {subtitle ? <p className="modal-subtitle">{subtitle}</p> : null}
          </div>
          <button type="button" className="icon-button" onClick={onClose} aria-label="Close dialog">
            <X size={20} />
          </button>
        </header>
        <div className="modal-body">{children}</div>
      </div>
    </div>
  );
}

/** Bottom toast with dismiss. */
export function Toast({
  toast,
  onDismiss,
}: {
  toast: ToastMessage | null;
  onDismiss: () => void;
}) {
  if (!toast) {
    return null;
  }
  return (
    <div className={`toast toast-${toast.kind}`} role="status" aria-live="polite">
      <span>{toast.text}</span>
      <button type="button" className="toast-close" onClick={onDismiss} aria-label="Dismiss message">
        <X size={16} />
      </button>
    </div>
  );
}

/** Section heading used inside modals. */
export function SectionTitle({ children }: { children: ReactNode }) {
  return <h3 className="section-title">{children}</h3>;
}
