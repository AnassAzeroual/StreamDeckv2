# ADR-0005: End-to-end strong typing with a narrow IPC layer

- Status: Accepted
- Date: 2026-12-17

## Context

The system spans Rust server, Rust client core, Tauri shell, and TypeScript UI,
plus a JSON protocol and portable profile files. "Clean modularity, strictly
enforced by strong typing" must survive boundaries where data is untrusted:
network frames, config files, profile imports, Tauri IPC. Type erosion (strings
for IDs, unvalidated structs, `any` in TS) tends to cause exactly the bugs this
project can least afford (wrong target, double execution, invalid layout).

## Decision

1. **Single protocol crate** defines all shared wire/profile/discovery types with
   no I/O. Both server and client depend on it; it is the only source of truth for
   message shapes.
2. **Newtypes and validated deserialization** enforce invariants at the boundary:
   IDs (`ServerId`, `ClientId`, `ProfileId`, `RequestId`, `RunId`, `SessionId`),
   validated text (`DisplayName`, `ProfileName`, `KeyLabel`), `ColorHex`,
   `ActionId`, `GridLayout`, `CertificateFingerprint`, `PairingPin`, `ClientToken`.
   Constructors/TryFrom and serde `try_from` make invalid values unrepresentable;
   cross-field invariants are checked by explicit `validate()` at load/import/run.
3. **Closed enums for controlled vocabularies:** feedback mode, concurrency,
   icons, runner kinds, preflight checks, macro operations, error codes, profile
   themes, shutdown reasons, protocols/platforms.
4. **Untrusted inputs are bounded and validated:** frame size, catalog size,
   names/IDs, profile bundle bytes/profiles/keys/slots, config limits, script root
   containment, typed macro DSL. Unknown config/profile fields are rejected; wire
   messages ignore unknown fields for forward compatibility.
5. **Typed IPC with an anti-corruption layer:** shell DTOs derive
   `specta::Type`; `tauri-specta` generates `bindings.ts`; commands return
   `Result<T, ClientError>`; events are typed. Protocol newtypes do not leak into
   TS, and secrets never cross IPC. `bindings.ts` is committed and checked for
   drift; TypeScript is strict.
6. **Lints/policy:** `unsafe_code = "forbid"`, no unwrap/expect/panic in production
   paths, clippy pedantic + unwrap/expect/panic warnings; tests cover validation,
   framing, profile roundtrips.
7. **Errors are typed at boundaries and sanitized on the wire:** domain errors
   (`FrameError`, `ProfileBundleError`, `ActionIdError`, `TransportError`,
   `ScriptRunError`, `RpcError`) rather than stringly `Box<dyn Error>` except at
   binary startup.

## Consequences

Positive:

- Mixing IDs or passing an unvalidated name/color/layout is a compile error;
  malformed wire/config/profile data is rejected deterministically before use.
- Server builds stay free of UI/specta dependencies; IPC contract changes are
  visible in generated TS and fail `tsc` if mismatched.
- Type-safe IPC catches frontend/backend drift for commands/events, including
  payload shapes; Rust remains the security boundary.
- Profile import/export is robust and portable; unknown fields catch typos.

Negative / trade-offs:

- More boilerplate (newtypes, DTO conversion, validation) than raw strings/structs.
- tauri-specta 2 is an RC; pinning exact versions is required. DTO isolation and
  a documented ts-rs fallback contain the risk.
- Manual DTO↔domain conversion adds code; tests and exhaustive `match` reduce
  drift.
- Strict config/profile unknown-field rejection means adding fields requires
  updating types and (for profiles) schema versions; intentional for validation.

## Alternatives considered

- **Raw strings/JSON across boundaries:** less code, but invalid IDs/layouts/paths
  can propagate; rejected.
- **Expose protocol types directly to TS with specta derives:** one type source,
  but requires annotating custom-serde newtypes and couples protocol to an RC
  codegen; the DTO layer is narrower and safer for secrets/UI evolution.
- **ts-rs stable only:** avoids RC; types still need manual command/event wrappers,
  losing compile-checked command signatures. Kept as fallback.
- **JSON Schema validation for profiles:** could complement; Rust newtypes +
  explicit validation already enforce structure and bounds without a second schema.
- **OpenAPI/Protobuf codegen for IPC/wire:** overkill for LAN messages and
  adds codegen/toolchain dependencies; JSON + typed Rust/TS is sufficient.

## Follow-ups

- Regenerate bindings in CI and fail on diff.
- Add property/fuzz tests for frame and profile parsers.
- Consider `#[serde(deny_unknown_fields)]` review on all config types.
