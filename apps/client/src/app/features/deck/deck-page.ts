// Deck page: live grid, folder pages, key feedback/countdowns, header controls.
// All presentation is component-scoped; cards use the same visual language as
// the React client, including compact mobile header and landscape reflow.

import {
  ChangeDetectionStrategy,
  Component,
  computed,
  effect,
  inject,
  signal,
} from '@angular/core';
import { Location } from '@angular/common';
import { ActivatedRoute, Router, RouterLink } from '@angular/router';
import { toSignal } from '@angular/core/rxjs-interop';
import { map } from 'rxjs';
import { ClientApi } from '../../core/api/client-api';
import { errorMessage } from '../../core/api/api-error';
import { KeyFeedback } from '../../core/platform/key-feedback';
import {
  ClientUpdate,
  isUpdateActionable,
  type ClientUpdatePhase,
} from '../../core/platform/client-update';
import { ClientStore } from '../../core/state/client-store';
import { StartupAutoConnect } from '../../core/state/startup-auto-connect';
import { folderTargetForAction } from '../../core/state/folders';
import { Banner } from '../../core/ui/banner';
import { Icon } from '../../core/ui/icon';
import { Spinner } from '../../core/ui/spinner';
import { ToastService } from '../../core/ui/toast';
import {
  buildDeckView,
  type DeckCellView,
} from './deck-view';

@Component({
  selector: 'app-deck-page',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Banner, Icon, Spinner, RouterLink],
  template: `
    <div class="deck-screen">
      <header class="deck-header">
        <div class="deck-brand" aria-hidden="true">
          <app-icon name="zap" [size]="19" />
        </div>
        <div class="deck-header-main">
          <div class="deck-server-row">
            <span [class]="'status-dot ' + statusDotClass()"></span>
            <span class="deck-server-name" [title]="serverName()">{{ serverName() }}</span>
            @if (rttMs() != null && connected()) {
              <span class="chip chip-rtt" title="Round-trip latency">{{ rttMs() }} ms</span>
            }
          </div>
          @if (view()?.folderId) {
            <div class="deck-profile-row">
              <div class="folder-nav">
                <span class="folder-title" data-testid="folder-title">
                  {{ view()?.folderProfileName }}
                </span>
              </div>
            </div>
          }
        </div>
        <nav class="deck-actions" aria-label="Deck controls">
          @if (showUpdateButton()) {
            <button
              type="button"
              class="icon-button update-button"
              [class.update-available]="updatePhase() === 'available'"
              (click)="tapUpdate()"
              [disabled]="updateDownloading()"
              [title]="updateTitle()"
              [attr.aria-label]="updateTitle()"
              data-testid="update-button"
            >
              @if (updateDownloading()) {
                <app-spinner [size]="16" />
              } @else {
                <app-icon name="download" [size]="18" />
              }
            </button>
          }
          <button
            type="button"
            class="icon-button"
            (click)="ping()"
            [disabled]="!connected() || pingBusy()"
            title="Ping PC"
            aria-label="Ping PC"
          >
            @if (pingBusy()) {
              <app-spinner [size]="16" />
            } @else {
              <app-icon name="signal" [size]="18" />
            }
          </button>
          <button
            type="button"
            class="icon-button"
            (click)="openSettings()"
            title="Settings"
            aria-label="Settings"
          >
            <app-icon name="settings" [size]="18" />
          </button>
          <button
            type="button"
            class="icon-button danger"
            (click)="disconnect()"
            title="Disconnect"
            aria-label="Disconnect from PC"
          >
            <app-icon name="power-off" [size]="18" />
          </button>
        </nav>
      </header>

      @if (reconnecting()) {
        <div class="deck-banner">
          <app-banner kind="warning" [flush]="true">
            <strong>Connection lost.</strong>
            {{ connection()?.message ?? 'Reconnecting…' }}
            @if ((connection()?.attempt ?? 0) > 0) {
              (attempt {{ connection()?.attempt }})
            }
            Taps are disabled until the PC is back.
          </app-banner>
        </div>
      }
      @if (phase() === 'error') {
        <div class="deck-banner">
          <app-banner kind="error" [flush]="true">
            <app-icon name="circle-alert" [size]="15" />
            {{ connection()?.message ?? 'The session ended unexpectedly.' }}
            <button
              bannerAction
              type="button"
              class="ghost-button small"
              (click)="disconnect()"
            >
              Back to PCs
            </button>
          </app-banner>
        </div>
      }
      @if (!connected() && !reconnecting() && phase() !== 'error') {
        <div class="deck-banner">
          <app-banner kind="info" [flush]="true">
            The deck is offline. It will resume when the PC is reachable.
          </app-banner>
        </div>
      }

      <main
        class="deck-main"
        [class.folder-main]="view()?.folderId"
        [class.deck-empty]="view() !== null && !view()!.deck && !view()!.folderMissing"
        [attr.data-testid]="view()?.folderId ? 'folder-view' : null"
      >
        @if (view(); as v) {
          @if (v.folderMissing) {
            <div class="folder-missing">
              <button
                type="button"
                class="folder-back"
                data-testid="folder-back-fallback"
                (click)="backFolder()"
              >
                <app-icon name="arrow-left" [size]="17" /> Back
              </button>
              <p>This folder page is no longer available on the PC.</p>
            </div>
          } @else if (v.deck) {
            <div
              [class]="'deck-grid ' + v.density"
              [style.--cols]="v.columns"
              [style.--rows]="v.rows"
              role="grid"
              [attr.aria-label]="v.gridLabel"
              [attr.data-connected]="connected() ? 'true' : 'false'"
            >
              @for (cell of v.cells; track $index) {
                @if (v.backSlot === $index) {
                  <button
                    type="button"
                    class="key-tile key-back"
                    data-testid="folder-back"
                    (click)="backFolder()"
                    aria-label="Back"
                    title="Back to the previous deck"
                  >
                    <span class="key-icon" aria-hidden="true">
                      <app-icon name="arrow-left" [size]="v.iconSize" [strokeWidth]="1.9" />
                    </span>
                    <span class="key-label">Back</span>
                  </button>
                } @else if (v.homeSlot === $index) {
                  <button
                    type="button"
                    class="key-tile key-home"
                    data-testid="folder-home"
                    (click)="homeFolder()"
                    aria-label="Home"
                    title="Go to the main level"
                  >
                    <span class="key-icon" aria-hidden="true">
                      <app-icon name="home" [size]="v.iconSize" [strokeWidth]="1.9" />
                    </span>
                    <span class="key-label">Home</span>
                  </button>
                } @else if (cell; as tile) {
                  @if (tile.key.actionId) {
                    <button
                      type="button"
                      [class]="tile.classes"
                      [style.--key-accent]="tile.key.color"
                      (click)="onTileClick(tile)"
                      (contextmenu)="onTileContextMenu($event, $index)"
                      (pointerdown)="onTilePointerDown($event, $index)"
                      (pointerup)="cancelPress()"
                      (pointercancel)="cancelPress()"
                      (pointerleave)="cancelPress()"
                      [attr.aria-disabled]="tile.canRun ? null : 'true'"
                      [attr.aria-label]="tile.aria"
                      [attr.aria-pressed]="tile.key.feedback === 'toggle' ? tile.key.active : null"
                      [title]="tile.title"
                      [attr.data-testid]="'key-' + tile.key.slot"
                    >
                      <span class="key-icon" aria-hidden="true">
                        @if (tile.key.countdownSeconds != null) {
                          <span
                            class="key-countdown"
                            [attr.data-testid]="'key-countdown-' + tile.key.slot"
                            [style.font-size.px]="countdownFontSize(v.iconSize)"
                          >
                            {{ tile.key.countdownSeconds }}
                          </span>
                        } @else {
                          <app-icon
                            [name]="tile.key.icon"
                            [size]="v.iconSize"
                            [strokeWidth]="1.9"
                          />
                        }
                      </span>
                      <span class="key-label">{{ tile.key.label }}</span>
                      @if (tile.badge; as badge) {
                        <span [class]="'key-badge ' + badge.kind">{{ badge.text }}</span>
                      }
                      @if (tile.key.running || tile.key.pending) {
                        <span class="key-pulse" aria-hidden="true"></span>
                      }
                    </button>
                  } @else {
                    <button
                      type="button"
                      class="key-tile key-empty"
                      [attr.data-testid]="'empty-key-' + $index"
                      (click)="onEmptyKeyClick($index)"
                      [attr.aria-label]="'Empty key ' + ($index + 1) + ': add an action'"
                      title="Add an action"
                    >
                      <span class="key-empty-dot" aria-hidden="true"></span>
                    </button>
                  }
                } @else {
                  <button
                    type="button"
                    class="key-tile key-empty"
                    [attr.data-testid]="'empty-key-' + $index"
                    (click)="onEmptyKeyClick($index)"
                    [attr.aria-label]="'Empty key ' + ($index + 1) + ': add an action'"
                    title="Add an action"
                  >
                    <span class="key-empty-dot" aria-hidden="true"></span>
                  </button>
                }
              }
            </div>
          } @else {
            <div class="empty-state">
              <h2>No profile selected</h2>
              <p>Create or choose a profile to lay out your deck.</p>
              <a class="primary-button" routerLink="/profiles">
                <app-icon name="layout-grid" [size]="16" /> Open profiles
              </a>
            </div>
          }
        }
      </main>
    </div>
  `,
  styles: `
    :host {
      display: block;
      height: 100dvh;
      min-height: 0;
    }

    .deck-screen {
      height: 100%;
      display: flex;
      flex-direction: column;
      padding: var(--safe-top) var(--safe-right) var(--safe-bottom) var(--safe-left);
      overflow: hidden;
    }

    .deck-header {
      display: flex;
      align-items: center;
      gap: 12px;
      padding: 10px 12px 8px;
      flex: 0 0 auto;
      min-height: 62px;
    }

    .deck-brand {
      width: 38px;
      height: 38px;
      border-radius: 12px;
      flex: 0 0 auto;
      display: grid;
      place-items: center;
      background: linear-gradient(145deg, rgba(56, 189, 248, 0.28), rgba(168, 85, 247, 0.24));
      border: 1px solid rgba(56, 189, 248, 0.4);
      color: #e0f4ff;
    }

    .deck-header-main {
      flex: 1;
      min-width: 0;
      display: flex;
      flex-direction: row;
      align-items: center;
      gap: 12px;
    }

    .deck-server-row {
      display: flex;
      align-items: center;
      gap: 7px;
      min-width: 0;
      flex: 0 0 auto;
    }

    .deck-server-name {
      font-weight: 650;
      font-size: 0.98rem;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
      max-width: 220px;
    }

    .deck-profile-row {
      display: flex;
      align-items: center;
      gap: 8px;
      min-width: 0;
      flex: 0 1 auto;
    }

    .folder-nav {
      display: flex;
      align-items: center;
      gap: 10px;
      min-width: 0;
    }

    .folder-title {
      color: var(--muted);
      font-size: 0.86rem;
      font-weight: 600;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }

    .deck-actions {
      display: flex;
      align-items: center;
      gap: 5px;
      flex: 0 0 auto;
    }

    .deck-actions .icon-button {
      width: 42px;
      min-height: 42px;
      border-radius: 12px;
      background: transparent;
      border-color: transparent;
      color: var(--muted);
    }

    .deck-actions .icon-button:hover:not(:disabled) {
      background: rgba(148, 163, 184, 0.12);
      border-color: var(--border);
      color: var(--text);
    }

    .deck-actions .icon-button.danger:hover:not(:disabled) {
      color: #fca5a5;
    }

    .deck-actions .icon-button.update-available {
      color: var(--accent, #38bdf8);
    }

    .deck-banner {
      margin: 0 12px 8px;
      flex: 0 0 auto;
    }

    .deck-banner app-banner {
      display: block;
    }

    .deck-main {
      flex: 1;
      min-height: 0;
      display: flex;
      padding: 4px 10px 10px;
    }

    .deck-empty {
      align-items: center;
      justify-content: center;
    }

    .deck-grid {
      flex: 1;
      min-height: 0;
      min-width: 0;
      display: grid;
      grid-template-columns: repeat(var(--cols), minmax(0, 1fr));
      grid-template-rows: repeat(var(--rows), minmax(0, 1fr));
      gap: clamp(4px, 1.2vw, 10px);
      width: 100%;
      max-width: min(100%, calc(var(--rows) * 150px));
      margin: 0 auto;
    }

    .key-tile {
      position: relative;
      display: flex;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      gap: clamp(2px, 0.7vh, 6px);
      min-width: 0;
      min-height: 0;
      padding: 6px 5px;
      border-radius: clamp(10px, 2.6vw, 18px);
      border: 1px solid var(--border);
      background: linear-gradient(165deg, rgba(23, 36, 62, 0.96), rgba(9, 15, 29, 0.96));
      color: var(--text);
      text-align: center;
      overflow: hidden;
      transition:
        transform 0.09s ease,
        border-color 0.14s ease,
        box-shadow 0.16s ease,
        background 0.16s ease,
        opacity 0.16s ease;
      -webkit-tap-highlight-color: transparent;
      touch-action: manipulation;
      user-select: none;
      font-weight: 600;
      z-index: 0;
    }

    .key-tile::before {
      content: '';
      position: absolute;
      inset: 0;
      background: linear-gradient(160deg, rgba(255, 255, 255, 0.06), transparent 55%);
      pointer-events: none;
    }

    button.key-tile:hover {
      border-color: rgba(56, 189, 248, 0.5);
    }

    button.key-tile:active {
      transform: scale(0.965);
    }

    button.key-tile[aria-disabled='true'] {
      opacity: 0.5;
      filter: saturate(0.35);
    }

    button.key-tile[aria-disabled='true']:active {
      transform: none;
    }

    .key-icon {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      color: var(--key-accent, var(--accent));
      filter: drop-shadow(0 4px 12px rgba(0, 0, 0, 0.4));
      flex: 0 0 auto;
      pointer-events: none;
    }

    .key-countdown {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      min-width: 1.2em;
      font-weight: 700;
      line-height: 1;
      letter-spacing: -0.03em;
      font-variant-numeric: tabular-nums;
      color: var(--key-accent, var(--accent));
      text-shadow: 0 0 18px color-mix(in srgb, var(--key-accent, var(--accent)) 55%, transparent);
      animation: countdown-pulse 1s ease-in-out infinite;
    }

    @keyframes countdown-pulse {
      0%,
      100% {
        opacity: 1;
      }
      50% {
        opacity: 0.72;
      }
    }

    .key-label {
      display: -webkit-box;
      -webkit-line-clamp: 2;
      -webkit-box-orient: vertical;
      overflow: hidden;
      overflow-wrap: anywhere;
      font-size: clamp(0.68rem, 2.5vw, 0.92rem);
      line-height: 1.18;
      max-width: 100%;
      pointer-events: none;
      letter-spacing: 0.005em;
    }

    .density-md .key-label {
      font-size: clamp(0.62rem, 2.1vw, 0.82rem);
    }

    .density-lg .key-label {
      font-size: clamp(0.58rem, 1.9vw, 0.74rem);
    }

    .density-xl .key-label {
      font-size: clamp(0.52rem, 1.7vw, 0.66rem);
    }

    .density-lg .key-tile,
    .density-xl .key-tile {
      padding: 4px 3px;
      gap: 2px;
    }

    .key-empty {
      border-style: dashed;
      border-color: rgba(30, 42, 68, 0.75);
      background: rgba(8, 13, 25, 0.35);
      box-shadow: none;
    }

    .key-empty:hover {
      border-color: rgba(56, 189, 248, 0.4);
      background: rgba(14, 24, 42, 0.55);
    }

    .key-empty-dot {
      width: 5px;
      height: 5px;
      border-radius: 50%;
      background: rgba(148, 163, 184, 0.24);
    }

    .key-back .key-icon,
    .key-home .key-icon {
      color: var(--accent, #38bdf8);
    }

    .key-back:hover,
    .key-home:hover {
      border-color: rgba(56, 189, 248, 0.7);
    }

    .key-unavailable .key-icon,
    .key-offline .key-icon {
      color: #94a3b8;
      filter: none;
    }

    .key-offline {
      opacity: 0.42;
    }

    .key-active {
      border-color: var(--key-accent, var(--accent));
      background: linear-gradient(165deg, rgba(26, 44, 74, 0.98), rgba(11, 19, 35, 0.98));
      box-shadow:
        inset 0 0 0 1px rgba(255, 255, 255, 0.04),
        0 0 0 1px var(--key-accent, var(--accent)),
        0 0 26px -6px var(--key-accent, var(--accent));
    }

    .key-active .key-icon {
      filter: drop-shadow(0 0 12px var(--key-accent, var(--accent)));
    }

    .key-active::after {
      content: '';
      position: absolute;
      inset: 0;
      background: var(--key-accent, var(--accent));
      opacity: 0.12;
      pointer-events: none;
    }

    .key-running {
      border-color: var(--key-accent, var(--accent));
      animation: running-pulse 1.15s ease-in-out infinite;
    }

    @keyframes running-pulse {
      0%,
      100% {
        box-shadow:
          0 0 0 1px rgba(56, 189, 248, 0.55),
          0 0 0 0 rgba(56, 189, 248, 0.34);
      }
      50% {
        box-shadow:
          0 0 0 1px rgba(56, 189, 248, 0.95),
          0 0 0 8px rgba(56, 189, 248, 0);
      }
    }

    .key-pulse {
      position: absolute;
      top: 7px;
      left: 7px;
      width: 7px;
      height: 7px;
      border-radius: 50%;
      background: var(--accent);
      box-shadow: 0 0 10px rgba(56, 189, 248, 0.9);
      animation: dot-blink 0.9s ease-in-out infinite;
    }

    .key-flash-success {
      border-color: var(--success);
      box-shadow:
        0 0 0 1px var(--success),
        0 0 30px -4px rgba(34, 197, 94, 0.8);
      animation: flash-success 0.55s ease-out;
    }

    .key-flash-error {
      border-color: var(--danger);
      box-shadow:
        0 0 0 1px var(--danger),
        0 0 30px -4px rgba(239, 68, 68, 0.8);
      animation: flash-error 0.42s ease-out;
    }

    .key-flash-cancelled {
      border-color: var(--warning);
      box-shadow:
        0 0 0 1px var(--warning),
        0 0 24px -6px rgba(245, 158, 11, 0.7);
    }

    @keyframes flash-success {
      0% {
        transform: scale(1.035);
        filter: brightness(1.25);
      }
      100% {
        transform: scale(1);
        filter: brightness(1);
      }
    }

    @keyframes flash-error {
      0%,
      100% {
        transform: translateX(0);
      }
      20% {
        transform: translateX(-3px);
      }
      40% {
        transform: translateX(3px);
      }
      60% {
        transform: translateX(-2px);
      }
      80% {
        transform: translateX(2px);
      }
    }

    .key-badge {
      position: absolute;
      top: 5px;
      right: 5px;
      padding: 1px 6px;
      border-radius: 999px;
      font-size: 0.56rem;
      font-weight: 700;
      letter-spacing: 0.02em;
      text-transform: uppercase;
      line-height: 1.55;
      pointer-events: none;
      border: 1px solid transparent;
      max-width: calc(100% - 10px);
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }

    .badge-unavailable {
      color: #cbd5e1;
      background: rgba(15, 23, 42, 0.86);
      border-color: rgba(148, 163, 184, 0.35);
    }

    .badge-success {
      color: #bbf7d0;
      background: rgba(6, 78, 59, 0.9);
      border-color: rgba(34, 197, 94, 0.5);
    }

    .badge-error {
      color: #fecaca;
      background: rgba(127, 29, 29, 0.9);
      border-color: rgba(239, 68, 68, 0.5);
    }

    .badge-cancelled {
      color: #fde68a;
      background: rgba(120, 53, 15, 0.9);
      border-color: rgba(245, 158, 11, 0.5);
    }

    .empty-state {
      display: flex;
      flex-direction: column;
      align-items: center;
      text-align: center;
      gap: 10px;
      padding: 32px 20px;
      border-radius: var(--radius);
      border: 1px dashed var(--border-strong);
      background: rgba(10, 17, 32, 0.55);
      margin: auto;
      max-width: 460px;
    }

    .empty-state h2 {
      font-size: 1.15rem;
      font-weight: 650;
    }

    .empty-state p {
      color: var(--muted);
      font-size: 0.9rem;
      max-width: 430px;
    }

    .folder-missing {
      display: flex;
      flex-direction: column;
      align-items: center;
      justify-content: center;
      gap: 12px;
      width: 100%;
      color: var(--muted);
      text-align: center;
    }

    .folder-back {
      display: inline-flex;
      align-items: center;
      gap: 6px;
      min-height: 36px;
      padding: 5px 12px;
      border: 1px solid rgba(148, 163, 184, 0.28);
      border-radius: 10px;
      background: rgba(15, 23, 42, 0.72);
      color: var(--text);
      font: inherit;
      font-size: 0.84rem;
    }

    @media (max-width: 760px) {
      .deck-header {
        position: relative;
        gap: 8px;
        padding: 6px 8px 8px;
      }

      .deck-header-main {
        flex-direction: column;
        align-items: stretch;
        gap: 2px;
        min-width: 0;
      }

      .deck-server-row {
        min-height: 42px;
        padding-right: 150px;
      }

      .deck-server-name {
        max-width: none;
        min-width: 0;
      }

      .deck-profile-row {
        width: 100%;
        gap: 6px;
      }

      .deck-actions {
        position: absolute;
        top: 6px;
        right: 8px;
      }
    }

    @media (max-width: 560px) {
      .deck-header {
        gap: 7px;
        padding: 6px 8px 8px;
      }

      .deck-brand {
        display: none;
      }

      .deck-server-row {
        min-height: 40px;
        padding-right: 130px;
      }

      .deck-actions {
        gap: 1px;
        right: 8px;
      }

      .deck-actions .icon-button {
        width: 38px;
        min-height: 40px;
      }

      .deck-main {
        padding: 2px 6px 6px;
      }

      .deck-grid {
        gap: 4px;
      }
    }

    @media (max-height: 640px) {
      .deck-header {
        min-height: 52px;
        padding-top: 5px;
        padding-bottom: 4px;
      }

      .deck-actions .icon-button {
        width: 38px;
        min-height: 38px;
      }
    }

    /* Phone landscape: compact header, rotate the grid so C×R becomes R×C. */
    @media (orientation: landscape) and (max-height: 560px) and (pointer: coarse) {
      .deck-header {
        position: relative;
        min-height: 0;
        gap: 7px;
        padding: 6px 8px;
      }

      .deck-brand {
        display: none;
      }

      .deck-header-main {
        flex-direction: column;
        align-items: stretch;
        gap: 2px;
        width: 100%;
        min-width: 0;
      }

      .deck-server-row {
        min-height: 40px;
        padding-right: 130px;
      }

      .deck-server-name {
        max-width: none;
        min-width: 0;
      }

      .deck-actions {
        position: absolute;
        top: 6px;
        right: 8px;
        gap: 1px;
      }

      .deck-actions .icon-button {
        width: 38px;
        min-height: 40px;
      }

      .deck-main {
        padding: 2px 6px 6px;
      }

      .deck-grid {
        grid-template-columns: repeat(var(--rows), minmax(0, 1fr));
        grid-template-rows: repeat(var(--cols), minmax(0, 1fr));
        max-width: 100%;
        gap: 4px;
      }
    }
  `,
})
export class DeckPage {
  protected readonly store = inject(ClientStore);
  private readonly api = inject(ClientApi);
  private readonly startupAutoConnect = inject(StartupAutoConnect);
  private readonly keyFeedback = inject(KeyFeedback);
  protected readonly update = inject(ClientUpdate);
  private readonly toasts = inject(ToastService);
  private readonly router = inject(Router);
  private readonly route = inject(ActivatedRoute);
  private readonly location = inject(Location);

  protected readonly connection = this.store.connection;
  protected readonly phase = this.store.phase;
  protected readonly connected = this.store.isConnected;
  protected readonly reconnecting = computed(() => this.phase() === 'reconnecting');
  protected readonly pingBusy = signal(false);
  protected readonly updatePhase = computed<ClientUpdatePhase | null>(
    () => this.update.status()?.phase ?? null,
  );
  protected readonly showUpdateButton = computed(() =>
    isUpdateActionable(this.update.status()),
  );
  protected readonly updateDownloading = computed(
    () => this.updatePhase() === 'downloading',
  );
  protected readonly updateTitle = computed(() => {
    const status = this.update.status();
    if (!status) return 'Update StreamDeck';
    if (status.phase === 'downloading') {
      const progress =
        status.totalBytes > 0
          ? ` ${Math.min(100, Math.round((status.bytesDownloaded / status.totalBytes) * 100))}%`
          : '';
      return `Downloading StreamDeck ${status.latestVersion ?? 'update'}…${progress}`;
    }
    if (status.phase === 'permission') {
      return 'Allow StreamDeck to install the update, then return';
    }
    if (status.phase === 'ready' || status.phase === 'installing') {
      return `Install StreamDeck ${status.latestVersion ?? 'update'}`;
    }
    return `Download and install StreamDeck ${status.latestVersion ?? 'update'}`;
  });

  // Folder navigation is URL state (`/deck?folder=a&folder=b`), so browser and
  // Android hardware back move one folder level at a time and deep links work.
  private readonly queryFolderPath = toSignal(
    this.route.queryParamMap.pipe(map((params) => params.getAll('folder'))),
    { initialValue: [] as string[] },
  );
  private readonly folderPath = computed(() =>
    this.queryFolderPath().filter((id) => id.length > 0),
  );

  protected readonly view = computed(() => {
    const snapshot = this.store.snapshot();
    return snapshot ? buildDeckView(snapshot, this.folderPath()) : null;
  });

  protected readonly serverName = computed(() => {
    const snapshot = this.store.snapshot();
    const connection = snapshot?.connection;
    return (
      connection?.serverName ??
      snapshot?.servers.find((server) => server.id === connection?.serverId)?.name ??
      'StreamDeck'
    );
  });

  protected readonly rttMs = computed(() => this.connection()?.rttMs ?? null);
  protected readonly statusDotClass = computed(() =>
    this.connected() ? 'dot-online' : this.reconnecting() ? 'dot-warn' : 'dot-offline',
  );

  private pressTimer: ReturnType<typeof setTimeout> | null = null;
  private pressFired = false;
  private lastUpdatePhase: ClientUpdatePhase | null = null;

  constructor() {
    this.update.start();
    effect(() => {
      const status = this.update.status();
      if (!status || status.phase === this.lastUpdatePhase) return;
      this.lastUpdatePhase = status.phase;
      if (status.phase === 'available') {
        this.toasts.show(
          'info',
          `StreamDeck ${status.latestVersion ?? 'update'} is available. Tap the download icon to install it.`,
        );
      } else if (status.phase === 'error') {
        this.toasts.show('error', status.error ?? 'Update check failed');
      } else if (status.phase === 'permission') {
        this.toasts.show(
          'info',
          status.message ??
            'Allow StreamDeck to install the update, then return to the app.',
        );
      }
    });
  }

  protected tapUpdate(): void {
    const status = this.update.status();
    if (!status) return;
    if (status.phase === 'available') {
      this.update.install();
      const after = this.update.status();
      if (after?.phase === 'error') {
        this.toasts.show('error', after.error ?? 'Could not start update download');
      } else {
        this.toasts.show(
          'info',
          `Downloading StreamDeck ${status.latestVersion ?? 'update'}…`,
        );
      }
    } else if (
      status.phase === 'ready' ||
      status.phase === 'permission' ||
      status.phase === 'installing'
    ) {
      this.update.install();
    }
  }

  protected countdownFontSize(iconSize: number): number {
    return Math.round(iconSize * 1.25);
  }

  protected onTilePointerDown(event: PointerEvent, slot: number): void {
    if (event.pointerType === 'mouse') return;
    this.pressFired = false;
    this.clearPress();
    this.pressTimer = setTimeout(() => {
      this.pressTimer = null;
      this.pressFired = true;
      this.openKey(slot, 'edit');
    }, 550);
  }

  protected onTileClick(tile: DeckCellView): void {
    if (this.pressFired) {
      this.pressFired = false;
      this.clearPress();
      return;
    }
    this.clearPress();
    // Every normal tap/click on a deck key gets click feedback; long-press
    // (edit) and right-click never reach this point.
    this.keyFeedback.play();
    const actionId = tile.key.actionId;
    if (!tile.canRun || !actionId) return;
    this.execute(actionId);
  }

  protected onEmptyKeyClick(slot: number): void {
    this.keyFeedback.play();
    this.openKey(slot, 'chooser');
  }

  protected onTileContextMenu(event: MouseEvent, slot: number): void {
    event.preventDefault();
    event.stopPropagation();
    this.clearPress();
    this.pressFired = false;
    this.openKey(slot, 'edit');
  }

  protected cancelPress(): void {
    this.clearPress();
  }

  protected openKey(slot: number, mode: 'edit' | 'chooser'): void {
    const snapshot = this.store.snapshot();
    const target = this.view()?.folderId ?? snapshot?.activeProfileId ?? null;
    if (!target) {
      this.toasts.show('error', 'Choose or create a profile before editing keys.');
      return;
    }
    // `folder` lets the key editor return to the same folder view after a
    // dirty-guard discard (explicit navigation fallback).
    void this.router.navigate(['/profiles', target, 'edit'], {
      queryParams: { slot, mode, depth: this.folderPath().length, folder: this.folderPath() },
    });
  }

  private clearPress(): void {
    if (this.pressTimer !== null) {
      clearTimeout(this.pressTimer);
      this.pressTimer = null;
    }
  }

  private execute(actionId: string): void {
    const target = folderTargetForAction(this.store.customActions(), actionId);
    if (target) {
      if (this.store.profiles().some((profile) => profile.id === target)) {
        this.openFolder(target);
      } else {
        this.toasts.show('error', 'That folder page no longer exists on the PC.');
        void this.store.refresh(true);
      }
      return;
    }
    void this.runAction(actionId);
  }

  /** Push a folder level into the URL query so hardware/browser back pops it. */
  private openFolder(profileId: string): void {
    void this.router.navigate([], {
      relativeTo: this.route,
      queryParams: { folder: [...this.folderPath(), profileId] },
      queryParamsHandling: 'merge',
    });
  }

  protected backFolder(): void {
    this.keyFeedback.play();
    if (this.folderPath().length > 0) {
      this.location.back();
    }
  }

  protected homeFolder(): void {
    this.keyFeedback.play();
    void this.router.navigate([], {
      relativeTo: this.route,
      queryParams: { folder: null },
      queryParamsHandling: 'merge',
    });
  }

  private async runAction(actionId: string): Promise<void> {
    try {
      await this.api.executeAction(actionId);
    } catch (error) {
      this.toasts.show('error', errorMessage(error));
      void this.store.refresh(true);
    }
  }

  protected async ping(): Promise<void> {
    if (this.pingBusy()) return;
    this.pingBusy.set(true);
    try {
      const result = await this.api.pingServer();
      await this.store.refresh(true);
      this.toasts.show('info', `Round trip: ${result.rttMs} ms`);
    } catch (error) {
      this.toasts.show('error', errorMessage(error));
    } finally {
      this.pingBusy.set(false);
    }
  }

  protected openSettings(): void {
    void this.router.navigateByUrl('/settings');
  }

  protected async disconnect(): Promise<void> {
    try {
      this.startupAutoConnect.suppress();
      await this.api.disconnect();
      await this.store.refresh(true);
    } catch (error) {
      this.toasts.show('error', errorMessage(error));
    }
  }
}
