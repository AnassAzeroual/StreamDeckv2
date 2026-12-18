# ADR-0006: Server-authoritative shared profiles for real-time client sync

- Status: Accepted (protocol v2); extended by
  [ADR-0007](0007-in-app-actions-and-inline-scripts.md) (shared state now also
  carries app-authored custom actions/inline scripts and exports them)
- Date: 2026-12-17
- Amends: [ADR-0003](0003-profile-action-split.md) (profile ownership only; the
  action/trust boundary is unchanged in v2)

## Context

ADR-0003 made profiles client-owned (layout, labels, bindings stored on each
device) with portable JSON export/import. That kept the server free of
presentation state and allowed offline editing, but in practice the Windows
desktop client and the Android client maintained independent profile copies. A
key added in the Windows profile editor never reached Android: the edit existed
only in the Windows client's local `profiles.json`. Live action state already
synced (server-authoritative), so buttons and execution matched while the decks
themselves silently diverged.

The user requirement is explicit: adding/changing a key on one client must show
on the other client in real time, and all clients on a PC should share the same
layout and active profile. Profiles still contain only presentation and
`ActionId` references, so server storage/broadcast does not cross the trust
boundary: no scripts, paths, or tokens enter a profile.

## Decision

Make the **server own one revisioned shared profile set per server instance**,
while keeping portable JSON export/import and a local cache:

- **Storage:** `<data>/shared_profiles.json` with
  `{ revision, active_profile_id, profiles }`; atomic writes and validation of
  the complete set before persisting. Missing file = uninitialized (`revision 0`).
- **Protocol v2:** `HelloAccepted.profiles` carries the initial `ProfilesState`.
  New authenticated RPCs: `profile_save` (upsert), `profile_delete`,
  `profile_activate`, `profiles_import` (merge/replace), `profiles_bootstrap`.
  Replies use `profiles_accepted { state, added, replaced }`. Accepted mutations
  increment `revision` and broadcast `profiles_changed { state }` to every
  authenticated session. Action state/toggle/flash remain unchanged and
  independent.
- **Shared active profile:** `active_profile_id` is part of the shared state;
  switching profile on either client switches all clients connected to that
  server. (A different server keeps its own set/active selection.)
- **Bootstrap migration:** if the server has no shared set (`revision 0`), a
  connecting client seeds it with its local profiles + active selection via
  `profiles_bootstrap`. The server accepts exactly one seed; concurrent/other
  clients receive the current state (idempotent, race-safe). This preserves
  edits made before the upgrade (validated with the Windows-added key).
- **Client behavior:** `ProfileStore` becomes a local cache. On connect the
  client adopts server state (or seeds an empty server); while connected all
  profile mutations are server RPCs; the supervisor applies `profiles_changed`
  to the cache and active-profile preference and emits existing
  `ProfilesChanged`/`ActiveProfileChanged` UI events. UI commands now require a
  connection; offline mutations return `NotConnected` instead of diverging.
- **Import/export:** export reads the local cache (works offline). Import while
  connected is applied atomically by the server, validated, broadcast, and
  returns the report. Offline migration/restore uses
  `streamdeck-server --import-profiles <bundle.json>` with the server stopped.
- **Preserved boundaries:** server `[actions]`/`[[scripts]]` remain the only
  executable definitions and are still loaded at startup (catalog hot reload is
  not part of this change). Profiles still validate schema, grid, unique slots,
  and bounded size (2 MiB bundle; 4 MiB frame cap) and never execute code.

## Consequences

Positive:

- Windows, Android, and any other client on the same PC show the same keys,
  layout, labels, and active profile; edits appear immediately without reconnect.
- The server persists the shared set, so restarts and reconnects preserve it.
- Initial upgrade is lossless via bootstrap/`--import-profiles`; no client-only
  edits are silently stranded in the normal connected flow.
- Existing export/import remains a portable backup/migration format, and
  profiles still reveal nothing executable.

Negative / trade-offs:

- The server now stores presentation data; the "client-only profiles" part of
  ADR-0003 is superseded. Trust boundary for code/paths is unchanged.
- Offline UI profile editing is refused (cache is authoritative only while
  disconnected for rendering/export); conflicts are last-writer-wins per
  operation, with revisions for convergence, not per-key merging.
- Profiles are per server instance, not per user account; two separate PCs keep
  independent sets and must exchange exports to match.
- Adding/removing server actions still requires restarting the server; only
  profiles/keys sync live.
- Protocol v2 is a breaking wire change (ALPN `streamdeck/2`, `pv=2`,
  `Hello.protocol_version=2`); server and all clients must be updated together.
  v1 peers are hidden as incompatible rather than half-working.
- Active-profile selection is now shared, so a client cannot independently browse
  a different profile on the same server without switching the other client too.

## Alternatives considered

- **Keep profiles client-owned and add peer-to-peer relay:** requires each client
  to track peer state, merge conflicts, and handle offline peers; the server
  already relays events and persists state, so server authority is simpler.
- **Sync only active-profile ID and fire "reload" events:** clients would still
  diverge in content; export/import would be the only way to transfer keys.
- **Share profiles globally across all PCs/servers:** would require a separate
  account service or shared filesystem and conflict resolution; out of scope for
  LAN-local StreamDeck.
- **Granular per-key RPCs:** more messages and conflict cases for little benefit;
  a full profile upsert is small (≤64 keys) and simpler to validate atomically.

## Follow-ups

- Server action-catalog hot reload / `catalog_changed` for config edits without
  restart.
- Optional conflict resolution / revision precondition on `profile_save`
  (`expected_revision`) for concurrent editors.
- Optional per-client active-profile override (currently shared by design) if
  multi-view use cases emerge.
- Cross-PC profile sync service or explicit export→import workflow improvements.
