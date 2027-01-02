import type { Routes } from '@angular/router';
import {
  connectingGuard,
  homeGuard,
  liveDeckGuard,
  pairingGuard,
} from './core/guards/connection-guards';
import { editorDirtyGuard } from './features/profiles/editor-dirty.guard';

// Feature routes are lazily loaded so the initial deck/connect screen does not
// ship the editor, pickers and settings code. Pages that require a live deck are
// guarded; connection-state changes are also synchronized by the app shell.
export const routes: Routes = [
  {
    path: '',
    pathMatch: 'full',
    canActivate: [homeGuard],
    children: [],
  },
  {
    path: 'connect',
    title: 'Choose a PC — StreamDeck',
    loadComponent: () =>
      import('./features/connection/server-picker-page').then((m) => m.ConnectPage),
  },
  {
    path: 'pair',
    title: 'Pair — StreamDeck',
    canActivate: [pairingGuard],
    loadComponent: () => import('./features/connection/pairing-page').then((m) => m.PairingPage),
  },
  {
    path: 'connecting',
    title: 'Connecting — StreamDeck',
    canActivate: [connectingGuard],
    loadComponent: () =>
      import('./features/connection/connecting-page').then((m) => m.ConnectingPage),
  },
  {
    path: 'deck',
    title: 'Deck — StreamDeck',
    canActivate: [liveDeckGuard],
    loadComponent: () => import('./features/deck/deck-page').then((m) => m.DeckPage),
  },
  {
    path: 'settings',
    title: 'Settings — StreamDeck',
    canActivate: [liveDeckGuard],
    loadComponent: () => import('./features/settings/settings-page').then((m) => m.SettingsPage),
  },
  {
    path: 'profiles/import',
    title: 'Import profiles — StreamDeck',
    canActivate: [liveDeckGuard],
    loadComponent: () => import('./features/profiles/import-page').then((m) => m.ImportPage),
  },
  {
    path: 'profiles/export',
    title: 'Export profiles — StreamDeck',
    canActivate: [liveDeckGuard],
    loadComponent: () => import('./features/profiles/export-page').then((m) => m.ExportPage),
  },
  {
    path: 'profiles/:profileId/delete',
    title: 'Delete profile — StreamDeck',
    canActivate: [liveDeckGuard],
    loadComponent: () =>
      import('./features/profiles/delete-profile-page').then((m) => m.DeleteProfilePage),
  },
  {
    path: 'profiles/:profileId/edit',
    title: 'Edit profile — StreamDeck',
    canActivate: [liveDeckGuard],
    canDeactivate: [editorDirtyGuard],
    loadComponent: () =>
      import('./features/profiles/profile-editor-page').then((m) => m.ProfileEditorPage),
  },
  {
    path: 'profiles/:profileId/layout',
    title: 'Layout manager — StreamDeck',
    canActivate: [liveDeckGuard],
    loadComponent: () => import('./features/deck/layout-manager').then((m) => m.LayoutManager),
  },
  {
    path: 'profiles',
    title: 'Profiles — StreamDeck',
    canActivate: [liveDeckGuard],
    loadComponent: () => import('./features/profiles/profiles-page').then((m) => m.ProfilesPage),
  },
  {
    path: '**',
    title: 'Not found — StreamDeck',
    loadComponent: () => import('./features/not-found-page').then((m) => m.NotFoundPage),
  },
];
