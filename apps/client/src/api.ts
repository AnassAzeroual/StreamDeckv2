// Typed IPC client for the StreamDeck shell.
//
// All calls go through the generated tauri-specta bindings. Commands use the
// `Result` error mode, so every fallible call resolves to
// `{ status: "ok", data }` or `{ status: "error", error: IpcError }`.

import { open, save } from "@tauri-apps/plugin-dialog";
import { readTextFile, writeTextFile } from "@tauri-apps/plugin-fs";
import { commands, events } from "./bindings";
import type {
  ActionFeedbackEvent_Deserialize,
  AppSnapshotDto_Serialize as AppSnapshot,
  CustomActionDto_Serialize as CustomAction,
  IpcError,
  ImportModeDto,
  ImportReportDto,
  PingDto,
  ProfileDto_Deserialize,
  ProfileDto_Serialize as ProfileDto,
  ProfileSummaryDto,
} from "./bindings";

/** Error raised for an `IpcError` command result. */
export class ApiError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = "ApiError";
    this.code = code;
  }
}

type CommandResult<T> = { status: "ok"; data: T } | { status: "error"; error: IpcError };

function unwrap<T>(result: CommandResult<T>): T {
  if (result.status === "ok") {
    return result.data;
  }
  throw new ApiError(result.error.code, result.error.message);
}

/** Human-readable message for unknown thrown values. */
export function errorMessage(error: unknown): string {
  if (error instanceof Error) {
    return error.message;
  }
  if (typeof error === "string") {
    return error;
  }
  return "Something went wrong.";
}

/** Whether the error is a connection/availability problem the UI can explain. */
export function isConnectionError(error: unknown): boolean {
  return (
    error instanceof ApiError &&
    ["not_connected", "transport", "pairing_not_active", "pairing_failed"].includes(error.code)
  );
}

export async function getAppSnapshot(): Promise<AppSnapshot> {
  return unwrap(await commands.getAppSnapshot());
}

export async function getServers() {
  return unwrap(await commands.getServers());
}

export async function selectServer(serverId: string): Promise<void> {
  unwrap(await commands.selectServer(serverId));
}

export async function disconnect(): Promise<void> {
  unwrap(await commands.disconnect());
}

export async function submitPairingPin(pin: string): Promise<void> {
  unwrap(await commands.submitPairingPin(pin));
}

export async function cancelPairing(): Promise<void> {
  unwrap(await commands.cancelPairing());
}

export async function forgetServer(serverId: string): Promise<void> {
  unwrap(await commands.forgetServer(serverId));
}

export async function executeAction(actionId: string): Promise<void> {
  unwrap(await commands.executeAction(actionId));
}

export async function pingServer(): Promise<PingDto> {
  return unwrap(await commands.pingServer());
}

/** Rename the connected PC; the server persists the name and broadcasts it live. */
export async function renameServer(name: string): Promise<void> {
  unwrap(await commands.renameServer(name));
}

export async function getProfile(profileId: string): Promise<ProfileDto> {
  return unwrap(await commands.getProfile(profileId));
}

export async function saveProfile(profile: ProfileDto): Promise<ProfileDto> {
  return unwrap(await commands.saveProfile(profile as unknown as ProfileDto_Deserialize));
}

export async function createProfile(
  name: string,
  columns: number,
  rows: number,
): Promise<ProfileDto> {
  return unwrap(await commands.createProfile(name, columns, rows));
}

export async function deleteProfile(profileId: string): Promise<void> {
  unwrap(await commands.deleteProfile(profileId));
}

export async function activateProfile(profileId: string, serverId: string | null): Promise<void> {
  unwrap(await commands.activateProfile(profileId, serverId));
}

export async function listProfiles(): Promise<ProfileSummaryDto[]> {
  return unwrap(await commands.listProfiles());
}

export async function saveCustomAction(action: CustomAction): Promise<CustomAction> {
  return unwrap(
    await commands.saveCustomAction(action as unknown as Parameters<typeof commands.saveCustomAction>[0]),
  ) as CustomAction;
}

export async function deleteCustomAction(actionId: string): Promise<void> {
  unwrap(await commands.deleteCustomAction(actionId));
}

export async function importProfiles(json: string, mode: ImportModeDto): Promise<ImportReportDto> {
  return unwrap(await commands.importProfiles(json, mode));
}

export async function exportProfiles(): Promise<string> {
  return unwrap(await commands.exportProfiles());
}

export async function importProfilesFile(
  path: string,
  mode: ImportModeDto,
): Promise<ImportReportDto> {
  return unwrap(await commands.importProfilesFile(path, mode));
}

export async function exportProfilesFile(path: string): Promise<void> {
  unwrap(await commands.exportProfilesFile(path));
}

export type FeedbackPayload = ActionFeedbackEvent_Deserialize;

/**
 * Subscribe to shell events. The Rust forwarder emits all typed snapshot slices
 * together for every core event, so one canonical invalidation listener
 * (`profilesChangedEvent`) is enough to trigger a single snapshot refresh;
 * listening to all six slice events caused six full snapshot fetches per event.
 * Feedback events drive toasts only; the snapshot event that follows them
 * handles the refresh, avoiding a duplicate fetch.
 */
export async function subscribeToEvents(
  onChange: () => void,
  onFeedback: (feedback: FeedbackPayload) => void,
): Promise<() => void> {
  const unlisten = await Promise.all([
    events.profilesChangedEvent.listen(() => onChange()),
    events.actionFeedbackEvent.listen(({ payload }) => onFeedback(payload)),
  ]);
  return () => {
    for (const stop of unlisten) {
      stop();
    }
  };
}

export interface ImportFromDialogResult {
  report: ImportReportDto;
  source: "file" | "text";
}

/**
 * Pick a JSON file and import it. Tries the fs plugin first (handles Android
 * content URIs); falls back to the Rust file command; throws a user-facing
 * message so the UI can point at the manual paste fallback.
 */
export async function pickAndImport(
  mode: ImportModeDto,
): Promise<ImportReportDto | null> {
  let selected: string | string[] | null;
  try {
    selected = await open({
      multiple: false,
      directory: false,
      title: "Import StreamDeck profiles",
      filters: [{ name: "StreamDeck profiles", extensions: ["json"] }],
    });
  } catch (error) {
    throw new Error(
      `The file picker is unavailable (${errorMessage(error)}). Paste the profile JSON below instead.`,
    );
  }
  const path = Array.isArray(selected) ? (selected[0] ?? null) : selected;
  if (!path) {
    return null;
  }

  // 1) fs plugin (works with Android content URIs where supported). Only a
  //    read failure falls back to the Rust path; a validation/import error from
  //    a successfully read file must be surfaced directly instead of retried.
  let json: string;
  try {
    json = await readTextFile(path);
  } catch {
    // 2) Rust fallback for plain desktop paths.
    try {
      return await importProfilesFile(path, mode);
    } catch (error) {
      throw new Error(
        `Could not read the selected file (${errorMessage(error)}). Copy the JSON and paste it below instead.`,
      );
    }
  }
  return await importProfiles(json, mode);
}

export type ExportOutcome = "saved" | "cancelled" | "failed";

/**
 * Save the exported bundle to a user-chosen file. Tries the fs plugin first,
 * then the Rust file command, then reports failure so the UI can offer the JSON
 * as copyable text.
 */
export async function pickAndExport(json: string): Promise<ExportOutcome> {
  let path: string | null;
  try {
    path = await save({
      title: "Export StreamDeck profiles",
      defaultPath: "streamdeck-profiles.json",
      filters: [{ name: "StreamDeck profiles", extensions: ["json"] }],
    });
  } catch {
    return "failed";
  }
  if (!path) {
    return "cancelled";
  }
  try {
    await writeTextFile(path, json);
    return "saved";
  } catch {
    try {
      await exportProfilesFile(path);
      return "saved";
    } catch {
      return "failed";
    }
  }
}
