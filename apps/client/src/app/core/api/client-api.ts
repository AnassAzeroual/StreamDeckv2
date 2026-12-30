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
  type CustomActionDto_Deserialize,
  type CustomActionDto_Serialize as CustomAction,
  type CustomActionStepDto,
  type CustomActionStepDto_Deserialize,
  type ImportModeDto,
  type ImportReportDto,
  type PingDto,
  type ProfileDto_Deserialize,
  type ProfileDto_Serialize as ProfileDto,
  type ProfileSummaryDto,
  type SwiperTargetDto,
} from './bindings';
import { errorMessage, unwrap, type CommandResult } from './api-error';

export type FeedbackPayload = ActionFeedbackEvent_Deserialize;
export type ExportOutcome = 'saved' | 'cancelled' | 'failed';

/** Convert an editor profile document to the command input shape. */
export function profileSaveInput(
  profile: ProfileDto | ProfileDto_Deserialize,
): ProfileDto_Deserialize {
  return {
    id: profile.id,
    name: profile.name,
    layout: { columns: profile.layout.columns, rows: profile.layout.rows },
    keys: profile.keys.map((key) => ({
      slot: key.slot,
      actionId: key.actionId ?? null,
      label: key.label ?? null,
      icon: key.icon ?? null,
      color: key.color ?? null,
      ...(key.appearance != null ? { appearance: key.appearance } : {}),
      ...(key.placement != null
        ? {
            placement: {
              column: key.placement.column,
              row: key.placement.row,
              columnSpan: key.placement.columnSpan,
              rowSpan: key.placement.rowSpan,
            },
          }
        : {}),
      ...(key.role != null ? { role: key.role } : {}),
      ...(key.swiper != null
        ? {
            swiper: {
              target: key.swiper.target ?? 'volume',
              axis: key.swiper.axis ?? 'vertical',
            },
          }
        : {}),
    })),
    appearance: {
      theme: profile.appearance.theme,
      accent: profile.appearance.accent ?? null,
    },
    ...(profile.layoutOptions != null
      ? {
          layoutOptions: {
            rowHeights: [...(profile.layoutOptions.rowHeights ?? [])],
            columnWidths: [...(profile.layoutOptions.columnWidths ?? [])],
            gap: profile.layoutOptions.gap ?? 8,
          },
        }
      : {}),
  };
}

function customActionStepSaveInput(step: CustomActionStepDto): CustomActionStepDto_Deserialize {
  switch (step.type) {
    case 'script':
      return {
        type: 'script',
        language: step.language,
        code: step.code,
        timeoutMs: step.timeoutMs ?? null,
        delayMs: step.delayMs ?? 0,
      };
    case 'hotkey':
      return { type: 'hotkey', key: step.key, delayMs: step.delayMs ?? 0 };
    case 'text':
      return { type: 'text', text: step.text, delayMs: step.delayMs ?? 0 };
    case 'open_url':
      return { type: 'open_url', url: step.url, delayMs: step.delayMs ?? 0 };
    case 'launch':
      return {
        type: 'launch',
        target: step.target,
        args: [...(step.args ?? [])],
        delayMs: step.delayMs ?? 0,
      };
    case 'wait':
      return { type: 'wait', ms: step.ms, ...(step.style ? { style: step.style } : {}) };
    case 'switch_profile':
      return {
        type: 'switch_profile',
        profileId: step.profileId,
        delayMs: step.delayMs ?? 0,
      };
    case 'folder':
      return { type: 'folder', profileId: step.profileId };
  }
}

/** Convert an editor custom action to the command input shape. */
export function customActionSaveInput(
  action: CustomAction | CustomActionDto_Deserialize,
): CustomActionDto_Deserialize {
  return {
    id: action.id,
    name: action.name,
    description: action.description ?? null,
    icon: action.icon,
    color: action.color ?? null,
    feedback: action.feedback,
    ...(action.animation != null ? { animation: action.animation } : {}),
    initialActive: action.initialActive,
    concurrency: action.concurrency,
    ...(action.repeatAfterMs != null ? { repeatAfterMs: action.repeatAfterMs } : {}),
    steps: action.steps.map(customActionStepSaveInput),
  };
}

@Injectable({ providedIn: 'root' })
export class ClientApi {
  getAppSnapshot(): Promise<AppSnapshot> {
    return this.call(commands.getAppSnapshot());
  }

  checkClientUpdate(): Promise<ClientUpdateDto> {
    return this.call(commands.checkClientUpdate());
  }

  installClientUpdate(version: string | null = null): Promise<void> {
    return this.callVoid(commands.installClientUpdate(version));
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

  /** Set an interactive swiper's 0–100 value on the connected PC. */
  setSwiperValue(target: SwiperTargetDto, value: number): Promise<void> {
    return this.callVoid(commands.setSwiperValue(target, value));
  }

  getProfile(profileId: string): Promise<ProfileDto> {
    return this.call(commands.getProfile(profileId));
  }

  saveProfile(profile: ProfileDto): Promise<ProfileDto> {
    return this.call(commands.saveProfile(profileSaveInput(profile)));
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
    return this.call(commands.saveCustomAction(customActionSaveInput(action)));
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

  applyProfileImportOffer(): Promise<ImportReportDto> {
    return this.call(commands.applyProfileImportOffer());
  }

  dismissProfileImportOffer(): Promise<void> {
    return this.callVoid(commands.dismissProfileImportOffer());
  }

  importProfilesFile(path: string, mode: ImportModeDto): Promise<ImportReportDto> {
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
