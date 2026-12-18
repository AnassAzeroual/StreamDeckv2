// Installed-application picker: lets the user choose from applications the PC
// reported in `HelloAccepted.applications` instead of typing an executable path.

import { useMemo, useState } from "react";
import { AppWindow, Search, X } from "lucide-react";
import type { ApplicationDto } from "../bindings";

export function ApplicationPicker({
  applications,
  currentTarget,
  onPick,
  onClose,
}: {
  applications: ApplicationDto[];
  currentTarget?: string;
  onPick: (application: ApplicationDto) => void;
  onClose: () => void;
}) {
  const [query, setQuery] = useState("");

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return applications;
    return applications.filter((application) => {
      return (
        application.name.toLowerCase().includes(needle) ||
        application.path.toLowerCase().includes(needle) ||
        application.args.some((arg) => arg.toLowerCase().includes(needle))
      );
    });
  }, [applications, query]);

  return (
    <div
      className="modal-backdrop app-picker-backdrop"
      role="presentation"
      data-testid="app-picker"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div className="modal modal-md app-picker" role="dialog" aria-modal="true" aria-label="Choose an application">
        <header className="modal-header">
          <div>
            <h2>Choose an application</h2>
            <p className="modal-subtitle">
              Applications installed on the connected PC. The list is refreshed when the client connects;
              you can still type a path manually.
            </p>
          </div>
          <button type="button" className="icon-button" onClick={onClose} aria-label="Close app picker">
            <X size={20} />
          </button>
        </header>
        <div className="modal-body">
          <label className="field app-picker-search">
            <span className="sr-only">Search applications</span>
            <Search size={15} aria-hidden="true" />
            <input
              type="search"
              autoFocus
              placeholder="Search installed applications…"
              value={query}
              data-testid="app-picker-search"
              onChange={(event) => setQuery(event.target.value)}
            />
          </label>
          <div className="app-picker-meta">
            {query.trim()
              ? `${filtered.length} of ${applications.length} applications`
              : `${applications.length} installed application${applications.length === 1 ? "" : "s"}`}
          </div>
          <div className="app-picker-list" role="listbox" aria-label="Installed applications">
            {filtered.length === 0 ? (
              <div className="app-picker-empty">
                {applications.length === 0
                  ? "The PC did not report installed applications. Reconnect to refresh, or type the executable path manually in the Launch step."
                  : "No application matches that search."}
              </div>
            ) : (
              filtered.map((application, index) => (
                <button
                  key={`${application.path}\u0000${application.args.join("\u0000")}\u0000${index}`}
                  type="button"
                  role="option"
                  aria-selected={application.path === currentTarget}
                  className={`app-picker-row ${application.path === currentTarget ? "app-picker-current" : ""}`}
                  data-testid={`app-option-${index}`}
                  onClick={() => onPick(application)}
                >
                  <span className="app-picker-icon" aria-hidden="true">
                    <AppWindow size={18} />
                  </span>
                  <span className="app-picker-text">
                    <span className="app-picker-name">{application.name}</span>
                    <span className="app-picker-path" title={application.path}>
                      {application.path}
                      {application.args.length > 0 ? ` ${application.args.join(" ")}` : ""}
                    </span>
                  </span>
                  {application.path === currentTarget ? (
                    <span className="chip chip-active">Current</span>
                  ) : null}
                </button>
              ))
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
