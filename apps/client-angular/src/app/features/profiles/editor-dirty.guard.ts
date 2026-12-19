// CanDeactivate guard for the profile editor. Dirty drafts are kept in the
// component; the guard asks the component to open its full-page discard
// confirmation and blocks navigation until the user chooses.
//
// This also covers Android hardware back (Wry navigates WebView history), so
// back from a dirty editor opens the same confirmation instead of losing edits.

import type { CanDeactivateFn } from '@angular/router';
import type { ProfileEditorPage } from './profile-editor-page';

export const editorDirtyGuard: CanDeactivateFn<ProfileEditorPage> = (component) =>
  component ? component.canDeactivate() : true;
