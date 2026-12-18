//! Action catalog, validated multi-action sequences, concurrency policies, and
//! authoritative runtime state.
//!
//! The engine is network-agnostic and deterministic at its boundaries: it
//! consumes `Execute` intents and emits state/feedback events. The server
//! adapts QUIC sessions to [`EngineHandle`] and forwards its event stream;
//! tests inject fake input/script executors.
//!
//! # Layers
//!
//! * [`ActionDef`], [`ActionStep`], [`ActionRegistry`] — validated
//!   `[[actions]]` configuration and the public [`ActionCatalog`].
//! * [`StateStore`] — authoritative `active`/`running` state keyed by action
//!   ID with a monotonic [`StateRevision`] and snapshot/delta generation.
//! * [`DedupeCache`] — bounded, TTL-based `(ClientId, RequestId)` idempotency
//!   cache.
//! * [`Engine`] / [`EngineHandle`] — the actor that admits requests, applies
//!   concurrency policies, runs steps through [`MacroExecutor`] and
//!   [`ScriptExecutor`] implementations, and broadcasts [`ServerEvent`]s.
//!
//! See `docs/architecture.md` §4.6 for the model and
//! `docs/configuration.md` §3 for the action schema.
//!
//! [`ActionCatalog`]: streamdeck_protocol::ActionCatalog
//! [`StateRevision`]: streamdeck_protocol::StateRevision
//! [`ServerEvent`]: streamdeck_protocol::ServerEvent
//!
//! # Example
//!
//! ```no_run
//! use std::sync::Arc;
//! use streamdeck_engine::{
//!     ActionRegistry, Engine, EngineExecutors, EngineOptions,
//! };
//! # async fn demo(
//! #     registry: Arc<ActionRegistry>,
//! #     executors: EngineExecutors,
//! # ) -> Result<(), Box<dyn std::error::Error>> {
//! let engine = Engine::spawn(registry, executors, EngineOptions::default());
//! let handle = engine.handle();
//! let (mut events, snapshot) = handle.subscribe().await?;
//! // ... server forwards `events` to the session and sends `snapshot` first ...
//! # let _ = (&mut events, snapshot);
//! engine.shutdown().await;
//! # Ok(())
//! # }
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod action;
pub mod dedupe;
pub mod engine;
pub mod state;

pub use action::{
    ActionConfigError, ActionDef, ActionRegistry, ActionStep, ConcurrencyPolicy,
    MAX_DESCRIPTION_CHARS, MAX_MACRO_OPS_PER_STEP, MAX_STEP_DELAY_MS, MAX_STEPS,
    MAX_TOTAL_DELAY_MS, MAX_WAIT_MS,
};
pub use dedupe::{DedupeCache, DedupeEntry, DedupeKey, DedupeLookup};
pub use engine::{
    DEFAULT_DEDUPE_CAPACITY, DEFAULT_DEDUPE_TTL, DEFAULT_EVENT_CAPACITY, Engine, EngineError,
    EngineExecutors, EngineHandle, EngineOptions, ExecuteAdmission, MacroExecutor, RunContext,
    ScriptExecutor, StepFailure, SystemExecutor, UnsupportedSystemExecutor,
};
pub use state::{StateDelta, StateStore};
