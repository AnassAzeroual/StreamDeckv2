// Typed Tauri IPC facade for the Angular UI. The generated bindings remain the
// single source of truth for commands/DTOs; this service adds Result unwrapping,
// user-facing file import/export fallbacks, and keeps components free of Tauri
// plugin details.

import { Injectable } from '@angular/core';
import { open, save } from '@tauri-apps/plugin-dialog';
import { readTextFile, writeTextFile } from '@tauri-apps/plugin-fs';
import {
  commands,
  type ActionFeedbackEvent_Deserialize,
  type AppSnapshotDto_Serialize as AppSnapshot,
  type ApplicationIconDto,
  type ClientUpdateDto_Serialize as ClientUpdateDto,
  type CustomActionDto_Serialize as CustomAction,
  type ImportModeDto,
  type ImportReportDto,
  type PingDto,
  type ProfileDto_Deserialize,
  type ProfileDto_Serialize as ProfileDto,
  type ProfileSummaryDto,
} from './bindings';
import { errorMessage, unwrap, type CommandResult } from './api-error';

export type FeedbackPayload = ActionFeedbackEvent_Deserialize;
export type ExportOutcome = 'saved' | 'cancelled' | 'failed';

@Injectable({ providedIn: 'root' })
export class ClientApi {
  getAppSnapshot(): Promise<AppSnapshot> {
    return this.call(commands.getAppSnapshot());
  }

  checkClientUpdate(): Promise<ClientUpdateDto> {
    return this.call(commands.checkClientUpdate());
  }

  installClientUpdate(): Promise<void> {
    return this.callVoid(commands.installClientUpdate());
  }

  /** Icons for the connected PC's installed apps (fetched separately from snapshots). */
  getApplicationIcons(): Promise<ApplicationIconDto[]> {
    return this.call(commands.getApplicationIcons());
  }

  selectServer(serverId: string): Promise<void> {
    return this.callVoid(commands.selectServer(serverId));
  }

  disconnect(): Promise<void> {
    return this.callVoid(commands.disconnect());
  }

  submitPairingPin(pin: string): Promise<void> {
    return this.callVoid(commands.submitPairingPin(pin));
  }

  cancelPairing(): Promise<void> {
    return this.callVoid(commands.cancelPairing());
  }

  forgetServer(serverId: string): Promise<void> {
    return this.callVoid(commands.forgetServer(serverId));
  }

  executeAction(actionId: string): Promise<void> {
    return this.callVoid(commands.executeAction(actionId));
  }

  pingServer(): Promise<PingDto> {
    return this.call(commands.pingServer());
  }

  renameServer(name: string): Promise<void> {
    return this.callVoid(commands.renameServer(name));
  }

  getProfile(profileId: string): Promise<ProfileDto> {
    return this.call(commands.getProfile(profileId));
  }

  saveProfile(profile: ProfileDto): Promise<ProfileDto> {
    return this.call(
      commands.saveProfile(profile as unknown as ProfileDto_Deserialize),
    );
  }

  createProfile(name: string, columns: number, rows: number): Promise<ProfileDto> {
    return this.call(commands.createProfile(name, columns, rows));
  }

  deleteProfile(profileId: string): Promise<void> {
    return this.callVoid(commands.deleteProfile(profileId));
  }

  activateProfile(profileId: string, serverId: string | null): Promise<void> {
    return this.callVoid(commands.activateProfile(profileId, serverId));
  }

  listProfiles(): Promise<ProfileSummaryDto[]> {
    return this.call(commands.listProfiles());
  }

  saveCustomAction(action: CustomAction): Promise<CustomAction> {
    return this.call(
      commands.saveCustomAction(
        action as unknown as Parameters<typeof commands.saveCustomAction>[0],
      ),
    ) as Promise<CustomAction>;
  }

  deleteCustomAction(actionId: string): Promise<void> {
    return this.callVoid(commands.deleteCustomAction(actionId));
  }

  importProfiles(json: string, mode: ImportModeDto): Promise<ImportReportDto> {
    return this.call(commands.importProfiles(json, mode));
  }

  exportProfiles(): Promise<string> {
    return this.call(commands.exportProfiles());
  }

  importProfilesFile(
    path: string,
    mode: ImportModeDto,
  ): Promise<ImportReportDto> {
    return this.call(commands.importProfilesFile(path, mode));
  }

  exportProfilesFile(path: string): Promise<void> {
    return this.callVoid(commands.exportProfilesFile(path));
  }

  /**
   * Pick a JSON file and import it. Tries the fs plugin first (Android content
   * URIs); falls back to the Rust file command on read failure only. Errors
   * from a successfully read file (validation/import) are surfaced directly.
   */
  async pickAndImport(mode: ImportModeDto): Promise<ImportReportDto | null> {
    let selected: string | string[] | null;
    try {
      selected = await open({
        multiple: false,
        directory: false,
        title: 'Import StreamDeck profiles',
        filters: [{ name: 'StreamDeck profiles', extensions: ['json'] }],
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

    let json: string;
    try {
      json = await readTextFile(path);
    } catch {
      try {
        return await this.importProfilesFile(path, mode);
      } catch (error) {
        throw new Error(
          `Could not read the selected file (${errorMessage(error)}). Copy the JSON and paste it below instead.`,
        );
      }
    }
    return await this.importProfiles(json, mode);
  }

  /**
   * Save the exported bundle to a user-chosen file. Tries the fs plugin first,
   * then the Rust file command; returns "failed" so the UI can offer copyable
   * JSON as a fallback.
   */
  async pickAndExport(json: string): Promise<ExportOutcome> {
    let path: string | null;
    try {
      path = await save({
        title: 'Export StreamDeck profiles',
        defaultPath: 'streamdeck-profiles.json',
        filters: [{ name: 'StreamDeck profiles', extensions: ['json'] }],
      });
    } catch {
      return 'failed';
    }
    if (!path) {
      return 'cancelled';
    }
    try {
      await writeTextFile(path, json);
      return 'saved';
    } catch {
      try {
        await this.exportProfilesFile(path);
        return 'saved';
      } catch {
        return 'failed';
      }
    }
  }

  private async call<T>(result: Promise<CommandResult<T>>): Promise<T> {
    return unwrap(await result);
  }

  private async callVoid(result: Promise<CommandResult<unknown>>): Promise<void> {
    unwrap(await result);
  }
}
