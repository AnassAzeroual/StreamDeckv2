# ADR-0003: Server owns actions; client owns portable profiles

- Status: Amended by [ADR-0006](0006-realtime-shared-profiles.md) (profile
  ownership) and [ADR-0007](0007-in-app-actions-and-inline-scripts.md) (app-authored
  custom actions/inline scripts; clients can now author code through the server,
  though execution still happens only on the server)
- Date: 2026-12-17

## Context

The system needs configurable scripts/macros on the PC, multi-action chains,
dynamic layouts on the phone, and full JSON profile export/import. A naive design
would put scripts/macros into exported profiles (portability) or let the phone
define action steps. Both create security and consistency problems:

- Client-supplied scripts/paths/args = remote shell / arbitrary code execution.
- Server-owned layouts make offline profile editing and backup awkward.
- Client-supplied buttons could reference scripts that differ per PC.

## Decision

Split ownership along a strict boundary:

- **Server owns the action library and execution:** `[[actions]]` and `[[scripts]]`
  in `server.toml`, macro operations, preflight checks, timeouts, concurrency,
  feedback/toggle state. The client sees only an `ActionDescriptor` catalog and
  sends only `ActionId` (plus idempotent `RequestId`).
- **Client owns profiles:** grid geometry, key slots, labels/icons/colors, and
  bindings to action IDs. Profiles live on the phone, are exported/imported as
  versioned `ProfileBundle` JSON, and never contain executable definitions.
- **Action catalog is authoritative:** the client fetches it at connect. Bindings
  whose action IDs are missing/disabled are rendered unavailable; they are not
  silently rebound or dropped. Profiles remain portable across PCs that expose
  matching action IDs.
- **State is server-authoritative, keyed by `ActionId`**, shared by all clients
  and all profiles. Toggle feedback flips `active` on full success.
- **Binding/ID checks:** profile import validates structure only (action IDs may
  refer to a server not currently connected); execution requires an authenticated
  session and a valid enabled action.

## Consequences

Positive:

- Importing a profile can never install or run code; a compromised profile file
  is a UI DoS at worst (bounded size/shape).
- Scripts, args, and environment never leave the PC; catalog reveals only names,
  descriptions, icons, colors, feedback mode.
- Portable JSON backup/sync covers presentation and bindings; server config is
  backed up separately (plus TLS identity/pairings).
- Multiple PCs can share one phone layout when their action IDs match; switching
  shows unavailable bindings explicitly.
- Server action catalog can evolve without rewriting stored profiles.

Negative / trade-offs:

- Users must maintain action IDs consistently across PCs they want to share
  profiles with; no automatic cross-PC binding translation in v1.
- A profile cannot carry a self-contained script; exporting to another user
  requires sharing server config manually. This is intentional.
- Toggle state is inferred from configured feedback, not read from OBS/OS; a
  future state hook is needed for real device truth.
- **Amended (protocol v2):** the "client owns profiles" part is superseded by
  [ADR-0006](0006-realtime-shared-profiles.md): the server now owns a shared,
  revisioned profile set per server instance and broadcasts changes live so
  Windows and Android show the same keys. Profiles still contain only
  presentation + `ActionId` references; the action/script trust boundary is
  unchanged. Export/import remains a portable backup/migration path.

## Alternatives considered

- **Server-hosted canonical profiles:** easier multi-device sync and cross-PC
  mapping, but requires server storage/API, makes offline profile editing harder,
  and blurs the trust boundary; rejected for v1.
- **Embed actions/scripts in profiles with server-side allowlists:** greater
  portability of "complete" profiles, but paths/args still cannot be portable and
  the security surface grows; rejected.
- **Client sends key index/label instead of action ID:** server would need to know
  layouts; couples UI changes to server config and makes multi-PC switching
  inconsistent; rejected.
- **State keyed by (profile, slot) or connection:** duplicates state per client /
  breaks shared illumination when two clients bind the same action; rejected.

## Follow-ups

- ~~Optional server-side profile store/sync using the same `ProfileBundle`.~~
  Implemented in protocol v2; see [ADR-0006](0006-realtime-shared-profiles.md).
- Script-provided state hooks (e.g. stdout sentinel or OBS/OS integration) for
  truthful toggle indicators.
- Binding validation UX when switching to servers with different catalogs.
