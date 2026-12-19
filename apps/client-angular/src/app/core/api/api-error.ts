// Typed IPC error helpers shared by the Angular API layer.

import type { IpcError } from './bindings';

/** Error raised for a typed `IpcError` command result. */
export class ApiError extends Error {
  readonly code: string;

  constructor(code: string, message: string) {
    super(message);
    this.name = 'ApiError';
    this.code = code;
  }
}

/** Human-readable message for unknown thrown values. */
export function errorMessage(error: unknown): string {
  if (error instanceof Error) {
    return error.message;
  }
  if (typeof error === 'string') {
    return error;
  }
  return 'Something went wrong.';
}

/** Whether the error is a connection/availability problem the UI can explain. */
export function isConnectionError(error: unknown): boolean {
  return (
    error instanceof ApiError &&
    ['not_connected', 'transport', 'pairing_not_active', 'pairing_failed'].includes(
      error.code,
    )
  );
}

export type CommandResult<T> =
  | { status: 'ok'; data: T }
  | { status: 'error'; error: IpcError };

/** Unwrap a tauri-specta Result-mode command, throwing ApiError on failure. */
export function unwrap<T>(result: CommandResult<T>): T {
  if (result.status === 'ok') {
    return result.data;
  }
  throw new ApiError(result.error.code, result.error.message);
}
