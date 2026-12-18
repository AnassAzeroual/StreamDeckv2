//! Server TOML schema, defaults, and startup validation.
//!
//! `server.toml` deserializes into [`ServerConfig`]; unknown fields are
//! rejected at every level. [`load_config`] parses the file, validates numeric
//! ranges and addresses, builds the `streamdeck-script` runner (structural
//! script validation + script root containment), and builds the validated
//! action registry against the configured script IDs.
//!
//! Structural validation never runs a script and never opens a socket.
//! Runtime preconditions (script files, interpreters, env vars) are evaluated
//! by `ScriptRunner::preflight_all()` for `--check` and again immediately
//! before every run.

use std::{
    net::{IpAddr, SocketAddr},
    path::{Path, PathBuf},
    str::FromStr,
    sync::Arc,
};

use clap::ValueEnum;
use serde::Deserialize;
use streamdeck_engine::{ActionDef, ActionRegistry};
use streamdeck_protocol::{DEFAULT_PORT, DisplayName, PairingMode, PairingPin};
use streamdeck_script::{
    PreflightCheck, RunnerConfig, ScriptDef, ScriptPreflightOutcome, ScriptRunner,
};
use thiserror::Error;

/// Minimum accepted mDNS TTL in seconds (matches `mdns-sd`).
const MIN_MDNS_TTL_SECS: u32 = 10;
/// Maximum accepted mDNS TTL in seconds (matches `mdns-sd`).
const MAX_MDNS_TTL_SECS: u32 = i32::MAX as u32;

/// Log verbosity, configurable through `--log-level`, `[logging] level`, or
/// `RUST_LOG`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    /// Only errors.
    Error,
    /// Warnings and errors.
    Warn,
    /// Info, warnings, and errors (default).
    #[default]
    Info,
    /// Debug diagnostics.
    Debug,
    /// Trace diagnostics.
    Trace,
}

impl LogLevel {
    /// Canonical lowercase name accepted by config, CLI, and `RUST_LOG`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warn => "warn",
            Self::Info => "info",
            Self::Debug => "debug",
            Self::Trace => "trace",
        }
    }
}

impl std::fmt::Display for LogLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for LogLevel {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "error" => Ok(Self::Error),
            "warn" => Ok(Self::Warn),
            "info" => Ok(Self::Info),
            "debug" => Ok(Self::Debug),
            "trace" => Ok(Self::Trace),
            other => Err(format!(
                "unknown log level {other:?} (expected error, warn, info, debug, or trace)"
            )),
        }
    }
}

/// How the PC operator approves a pairing request that presented the current
/// six-digit PIN.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PairingApproval {
    /// Prompt on the server console and wait for `y`/`yes` (default).
    #[default]
    Console,
    /// Issue a token as soon as the PIN matches (unattended setups).
    Auto,
}

impl PairingApproval {
    /// Canonical configuration name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Console => "console",
            Self::Auto => "auto",
        }
    }
}

impl std::fmt::Display for PairingApproval {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// `[identity]` — required display name.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IdentityConfig {
    /// Human-readable server name (validated 1–48 chars, no control chars).
    pub name: DisplayName,
}

/// `[network]` — QUIC listener and connection tuning.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct NetworkConfig {
    /// Local IP to bind (`0.0.0.0` recommended so the socket survives IP changes).
    pub bind: String,
    /// UDP port for QUIC and the mDNS SRV record.
    pub port: u16,
    /// Maximum concurrent QUIC connections (authenticated + unauthenticated).
    pub max_connections: usize,
    /// QUIC keep-alive interval.
    pub keepalive_secs: u64,
    /// QUIC idle timeout.
    pub idle_timeout_secs: u64,
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            bind: "0.0.0.0".to_owned(),
            port: DEFAULT_PORT,
            max_connections: 16,
            keepalive_secs: 5,
            idle_timeout_secs: 15,
        }
    }
}

/// `[discovery]` — mDNS advertisement settings.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DiscoveryConfig {
    /// Whether to advertise via mDNS. When `false`, clients must connect by
    /// address; the server still starts.
    pub enabled: bool,
    /// SRV/A/AAAA TTL.
    pub host_ttl_secs: u32,
    /// PTR/TXT TTL.
    pub other_ttl_secs: u32,
}

impl Default for DiscoveryConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            host_ttl_secs: 60,
            other_ttl_secs: 300,
        }
    }
}

/// `[security]` — pairing, PIN, and dedupe settings.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SecurityConfig {
    /// `pin` (default) or `disabled` (trusted-LAN mode, no PIN required).
    pub pairing: PairingMode,
    /// Optional fixed six-digit PIN. When set, the PIN never rotates or
    /// expires and can be reused for later re-pairing; `pairing_pin_ttl_secs`
    /// becomes the wrong-attempt lockout window. Omit it to keep the default
    /// random rotating PIN. Cannot be combined with `pairing = "disabled"`.
    pub pairing_pin: Option<PairingPin>,
    /// `console` (default) or `auto`.
    pub pairing_approval: PairingApproval,
    /// PIN rotation interval for random PINs; lockout window for a fixed PIN.
    pub pairing_pin_ttl_secs: u64,
    /// Wrong PIN attempts allowed per PIN (or per fixed-PIN lockout window).
    pub max_pairing_attempts: u32,
    /// Maximum time to wait for console approval of one pairing request.
    pub pairing_approval_timeout_secs: u64,
    /// `Execute` idempotency cache TTL.
    pub dedupe_ttl_secs: u64,
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            pairing: PairingMode::Pin,
            pairing_pin: None,
            pairing_approval: PairingApproval::Console,
            pairing_pin_ttl_secs: 120,
            max_pairing_attempts: 5,
            pairing_approval_timeout_secs: 60,
            dedupe_ttl_secs: 300,
        }
    }
}

/// Per-run pairing overrides from CLI flags.
///
/// Overrides are applied after the TOML file is loaded and before validation;
/// they are never written back to the config file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PairingOverrides {
    /// `--pairing pin|disabled`.
    pub pairing: Option<PairingMode>,
    /// `--pairing-pin <six digits>` (fixed PIN; implies pairing mode `pin`).
    pub pairing_pin: Option<PairingPin>,
    /// `--pairing-approval console|auto`.
    pub pairing_approval: Option<PairingApproval>,
}

impl PairingOverrides {
    /// Whether no override was supplied.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.pairing.is_none() && self.pairing_pin.is_none() && self.pairing_approval.is_none()
    }
}

/// Apply CLI pairing overrides to a loaded configuration and re-validate the
/// pairing combination.
///
/// `--pairing-pin` implies `pairing = "pin"`. An explicit `--pairing disabled`
/// clears any fixed PIN from the config unless `--pairing-pin` is also given,
/// in which case the combination is rejected.
pub fn apply_pairing_overrides(
    loaded: &mut LoadedConfig,
    overrides: &PairingOverrides,
) -> Result<(), ConfigError> {
    if overrides.is_empty() {
        return Ok(());
    }
    let security = &mut loaded.config.security;
    if let Some(mode) = overrides.pairing {
        security.pairing = mode;
        if mode == PairingMode::Disabled {
            security.pairing_pin = None;
        }
    }
    if let Some(pin) = &overrides.pairing_pin {
        if overrides.pairing == Some(PairingMode::Disabled) {
            return Err(ConfigError::Invalid(
                "--pairing-pin cannot be combined with --pairing disabled".to_owned(),
            ));
        }
        security.pairing = PairingMode::Pin;
        security.pairing_pin = Some(pin.clone());
    }
    if let Some(approval) = overrides.pairing_approval {
        security.pairing_approval = approval;
    }
    validate_pairing(security)
}

/// `[logging]` — verbosity, append-only server log, and per-run script logs.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LoggingConfig {
    /// Default log level when neither `--log-level` nor `RUST_LOG` is set.
    pub level: LogLevel,
    /// Write an append-only structured log to `<data-dir>/logs/server.log`.
    pub file: bool,
    /// Write per-run script captures and metadata to
    /// `<data-dir>/logs/scripts/<run-id>.log`.
    pub script_logs: bool,
}

impl Default for LoggingConfig {
    fn default() -> Self {
        Self {
            level: LogLevel::Info,
            file: false,
            script_logs: true,
        }
    }
}

/// Complete `server.toml` contents.
///
/// `[identity]` is required; every other table and list defaults when omitted.
/// `runner` and `[[scripts]]` use `streamdeck-script`'s own strict schema and
/// `[[actions]]` uses `streamdeck-engine`'s strict schema, so unknown fields
/// are rejected at every level.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerConfig {
    /// Server display identity.
    pub identity: IdentityConfig,
    /// Listener and connection tuning.
    #[serde(default)]
    pub network: NetworkConfig,
    /// mDNS advertisement settings.
    #[serde(default)]
    pub discovery: DiscoveryConfig,
    /// Pairing and security settings.
    #[serde(default)]
    pub security: SecurityConfig,
    /// Script runner settings (`script_root`, limits, interpreter overrides).
    #[serde(default)]
    pub runner: RunnerConfig,
    /// Logging settings.
    #[serde(default)]
    pub logging: LoggingConfig,
    /// Script definitions referenced by actions.
    #[serde(default)]
    pub scripts: Vec<ScriptDef>,
    /// Action catalog and execution steps.
    #[serde(default)]
    pub actions: Vec<ActionDef>,
}

/// Error returned while loading or validating the configuration.
#[derive(Debug, Error)]
pub enum ConfigError {
    /// The config file could not be read.
    #[error("cannot read config file {path}: {source}")]
    Read {
        /// Config path as supplied.
        path: String,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
    /// The config file was not valid TOML or violated the schema.
    #[error("invalid config file {path}: {message}")]
    Parse {
        /// Config path as supplied.
        path: String,
        /// TOML/serde error with line/column information.
        message: String,
    },
    /// A semantically invalid configuration value.
    #[error("invalid configuration: {0}")]
    Invalid(String),
    /// Script configuration was structurally invalid.
    #[error("invalid [[scripts]]/[[runner]] configuration: {0}")]
    Scripts(#[from] streamdeck_script::ScriptConfigError),
    /// Action configuration was structurally invalid.
    #[error("invalid [[actions]] configuration: {0}")]
    Actions(#[from] streamdeck_engine::ActionConfigError),
}

/// Fully validated configuration plus the derived runtime pieces built at
/// startup.
///
/// Constructing this performs all structural validation (TOML schema, numeric
/// bounds, script validation, script-root containment, action/script
/// references) but opens no sockets and runs no scripts.
#[derive(Debug, Clone)]
pub struct LoadedConfig {
    /// Parsed configuration values.
    pub config: ServerConfig,
    /// Canonical path of the config file.
    pub config_path: PathBuf,
    /// Directory containing the config file; relative paths resolve here.
    pub config_dir: PathBuf,
    /// Resolved QUIC bind address.
    pub bind_addr: SocketAddr,
    /// Validated script runner (script root canonicalized).
    pub runner: Arc<ScriptRunner>,
    /// Validated action registry (catalog order).
    pub registry: Arc<ActionRegistry>,
    /// Per-script runtime preflight results for `--check` and startup warnings.
    pub preflight: Vec<ScriptPreflightOutcome>,
}

impl LoadedConfig {
    /// Warnings for `--check` and startup logs: scripts whose preflight would
    /// currently fail (missing file/interpreter/precondition). These are
    /// runtime preconditions, so they do not invalidate the configuration.
    #[must_use]
    pub fn preflight_warnings(&self) -> Vec<String> {
        self.preflight
            .iter()
            .filter_map(|outcome| match &outcome.result {
                Ok(_) => None,
                Err(error) => Some(format!("script '{}': {error}", outcome.script_id)),
            })
            .collect()
    }
}

/// Read, parse, and validate the configuration at `config_path`.
///
/// Relative paths inside the file resolve against the file's directory (the
/// `streamdeck-script` runner and engine registry enforce script-root
/// containment and action/script consistency).
pub fn load_config(config_path: &Path) -> Result<LoadedConfig, ConfigError> {
    let raw_path = config_path.display().to_string();
    let canonical = config_path
        .canonicalize()
        .map_err(|source| ConfigError::Read {
            path: raw_path.clone(),
            source,
        })?;
    let text = std::fs::read_to_string(&canonical).map_err(|source| ConfigError::Read {
        path: raw_path.clone(),
        source,
    })?;
    let config: ServerConfig = toml::from_str(&text).map_err(|error| ConfigError::Parse {
        path: raw_path.clone(),
        message: error.to_string(),
    })?;

    let config_dir = canonical
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    validate_scalar_bounds(&config)?;
    let bind_addr = resolve_bind_addr(&config)?;

    // Script runner: structural validation, script root, duplicate IDs, path
    // containment, timeouts, env/args, preflight shape, interpreter overrides.
    let runner = ScriptRunner::new(config.runner.clone(), &config_dir, config.scripts.clone())?;
    let known_scripts: Vec<_> = runner.script_ids().cloned().collect();
    let registry = ActionRegistry::new(config.actions.clone(), known_scripts)?;

    // Runtime preconditions (missing files/interpreters) are warnings, not
    // structural errors: they are re-evaluated immediately before every run.
    let preflight = runner.preflight_all();

    Ok(LoadedConfig {
        config,
        config_path: canonical,
        config_dir,
        bind_addr,
        runner: Arc::new(runner),
        registry: Arc::new(registry),
        preflight,
    })
}

fn validate_scalar_bounds(config: &ServerConfig) -> Result<(), ConfigError> {
    let invalid = |message: String| ConfigError::Invalid(message);

    validate_pairing(&config.security)?;

    if config.network.max_connections == 0 {
        return Err(invalid(
            "network.max_connections must be at least 1".to_owned(),
        ));
    }
    if config.network.keepalive_secs == 0 || config.network.keepalive_secs > 3600 {
        return Err(invalid(
            "network.keepalive_secs must be between 1 and 3600".to_owned(),
        ));
    }
    if config.network.idle_timeout_secs == 0 || config.network.idle_timeout_secs > 3600 {
        return Err(invalid(
            "network.idle_timeout_secs must be between 1 and 3600".to_owned(),
        ));
    }
    if config.discovery.enabled && config.network.port == 0 {
        return Err(invalid(
            "network.port must not be 0 when discovery.enabled is true (mDNS needs a fixed port); \
             set a port or disable discovery"
                .to_owned(),
        ));
    }
    if !(MIN_MDNS_TTL_SECS..=MAX_MDNS_TTL_SECS).contains(&config.discovery.host_ttl_secs) {
        return Err(invalid(format!(
            "discovery.host_ttl_secs must be between {MIN_MDNS_TTL_SECS} and {MAX_MDNS_TTL_SECS}"
        )));
    }
    if !(MIN_MDNS_TTL_SECS..=MAX_MDNS_TTL_SECS).contains(&config.discovery.other_ttl_secs) {
        return Err(invalid(format!(
            "discovery.other_ttl_secs must be between {MIN_MDNS_TTL_SECS} and {MAX_MDNS_TTL_SECS}"
        )));
    }
    if config.security.pairing_pin_ttl_secs == 0 || config.security.pairing_pin_ttl_secs > 86_400 {
        return Err(invalid(
            "security.pairing_pin_ttl_secs must be between 1 and 86400".to_owned(),
        ));
    }
    if config.security.max_pairing_attempts == 0 || config.security.max_pairing_attempts > 100 {
        return Err(invalid(
            "security.max_pairing_attempts must be between 1 and 100".to_owned(),
        ));
    }
    if config.security.pairing_approval_timeout_secs == 0
        || config.security.pairing_approval_timeout_secs > 3600
    {
        return Err(invalid(
            "security.pairing_approval_timeout_secs must be between 1 and 3600".to_owned(),
        ));
    }
    if config.security.dedupe_ttl_secs == 0 || config.security.dedupe_ttl_secs > 86_400 {
        return Err(invalid(
            "security.dedupe_ttl_secs must be between 1 and 86400".to_owned(),
        ));
    }
    Ok(())
}

fn validate_pairing(security: &SecurityConfig) -> Result<(), ConfigError> {
    if security.pairing == PairingMode::Disabled && security.pairing_pin.is_some() {
        return Err(ConfigError::Invalid(
            "security.pairing_pin cannot be set when security.pairing = \"disabled\"; \
             remove pairing_pin or enable pin pairing"
                .to_owned(),
        ));
    }
    Ok(())
}

fn resolve_bind_addr(config: &ServerConfig) -> Result<SocketAddr, ConfigError> {
    let raw = config.network.bind.trim();
    let ip = IpAddr::from_str(raw).map_err(|_| {
        ConfigError::Invalid(format!(
            "network.bind {raw:?} is not a valid IPv4/IPv6 address (use 0.0.0.0 for all interfaces)"
        ))
    })?;
    if ip.is_multicast() {
        return Err(ConfigError::Invalid(format!(
            "network.bind {raw:?} must not be a multicast address"
        )));
    }
    Ok(SocketAddr::new(ip, config.network.port))
}

/// Summary of the resolved interpreter/script-root view used by `--check`.
#[must_use]
pub fn preflight_warning_count(loaded: &LoadedConfig) -> usize {
    loaded
        .preflight
        .iter()
        .filter(|outcome| outcome.result.is_err())
        .count()
}

/// Validate that every `[[scripts]]` preflight check is one of the documented
/// shapes (deserialization already enforces the tagged enum; this helper is a
/// compile-time reminder that the server depends on the crate's strict schema).
#[allow(dead_code)]
fn _schema_marker(_check: &PreflightCheck) {}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn repo_config() -> PathBuf {
        // apps/server -> repo root -> config/server.example.toml (shipped config)
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("config")
            .join("server.example.toml")
    }

    fn fixture_config() -> PathBuf {
        // Server test fixture: the only place the old demo scripts/actions live.
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("fixtures")
            .join("demo")
            .join("server.toml")
    }

    #[test]
    fn example_config_loads_and_validates() {
        let loaded = load_config(&repo_config()).expect("example config must validate");
        assert_eq!(loaded.config.identity.name.as_str(), "Streaming Rig");
        assert_eq!(loaded.config.network.port, 41920);
        assert_eq!(loaded.bind_addr.to_string(), "0.0.0.0:41920");
        assert_eq!(loaded.config.security.pairing, PairingMode::Pin);
        assert_eq!(
            loaded.config.security.pairing_approval,
            PairingApproval::Console
        );
        // Shipped config is demo-free: users add their own actions via the app or
        // server-owned [[scripts]]/[[actions]]. The test fixture below is the only
        // place the old demo catalog is loaded.
        assert_eq!(loaded.registry.len(), 0);
        assert_eq!(loaded.runner.script_ids().count(), 0);
    }

    #[test]
    fn fixture_config_keeps_demo_catalog_for_loopback_tests() {
        let loaded = load_config(&fixture_config()).expect("fixture config must validate");
        assert_eq!(loaded.registry.len(), 16);
        assert_eq!(loaded.runner.script_ids().count(), 9);
        for id in [
            "mic.toggle",
            "obs.record.toggle",
            "obs.replay.save",
            "scene.next",
            "brb.toggle",
            "volume.down",
            "volume.up",
            "media.play_pause",
            "macro.copy",
            "macro.paste",
            "macro.text",
            "demo.python",
            "demo.powershell",
            "demo.shell",
            "multi.demo",
            "demo.fail",
        ] {
            assert!(
                loaded
                    .registry
                    .definition(&id.parse().expect("valid action id"))
                    .is_some(),
                "missing action {id}"
            );
        }
        let catalog = loaded.registry.catalog();
        let toggles: Vec<&str> = catalog
            .actions
            .iter()
            .filter(|action| action.feedback == streamdeck_protocol::FeedbackMode::Toggle)
            .map(|action| action.id.as_str())
            .collect();
        assert_eq!(toggles, ["mic.toggle", "obs.record.toggle", "brb.toggle"]);
    }

    #[test]
    fn fixed_pairing_pin_parses_and_is_validated() {
        let security: SecurityConfig =
            toml::from_str("pairing = \"pin\"\npairing_pin = \"246810\"\n").expect("fixed pin");
        assert_eq!(
            security.pairing_pin.as_ref().map(PairingPin::expose_secret),
            Some("246810")
        );
        assert!(
            toml::from_str::<SecurityConfig>("pairing = \"pin\"\npairing_pin = \"12345\"\n")
                .is_err()
        );
        assert!(
            toml::from_str::<SecurityConfig>("pairing = \"pin\"\npairing_pin = \"12ab56\"\n")
                .is_err()
        );

        let disabled_with_pin: SecurityConfig =
            toml::from_str("pairing = \"disabled\"\npairing_pin = \"246810\"\n")
                .expect("deserializes; semantic validation rejects it");
        assert!(validate_pairing(&disabled_with_pin).is_err());
    }

    #[test]
    fn pairing_overrides_apply_without_touching_the_config_file() {
        let pin = PairingPin::new("246810").expect("valid pin");
        let mut loaded = load_config(&fixture_config()).expect("fixture config");
        apply_pairing_overrides(
            &mut loaded,
            &PairingOverrides {
                pairing_pin: Some(pin.clone()),
                ..PairingOverrides::default()
            },
        )
        .expect("fixed pin override");
        assert_eq!(loaded.config.security.pairing, PairingMode::Pin);
        assert_eq!(loaded.config.security.pairing_pin, Some(pin.clone()));

        apply_pairing_overrides(
            &mut loaded,
            &PairingOverrides {
                pairing: Some(PairingMode::Disabled),
                pairing_approval: Some(PairingApproval::Auto),
                ..PairingOverrides::default()
            },
        )
        .expect("disable override");
        assert_eq!(loaded.config.security.pairing, PairingMode::Disabled);
        assert_eq!(loaded.config.security.pairing_pin, None);
        assert_eq!(
            loaded.config.security.pairing_approval,
            PairingApproval::Auto
        );

        let mut loaded = load_config(&fixture_config()).expect("fixture config");
        let error = apply_pairing_overrides(
            &mut loaded,
            &PairingOverrides {
                pairing: Some(PairingMode::Disabled),
                pairing_pin: Some(pin),
                ..PairingOverrides::default()
            },
        )
        .expect_err("conflicting overrides");
        assert!(
            error
                .to_string()
                .contains("--pairing-pin cannot be combined")
        );
    }

    #[test]
    fn fixture_config_has_file_exists_and_command_preflight_demos() {
        let loaded = load_config(&fixture_config()).expect("fixture config");
        let mut kinds = std::collections::BTreeSet::new();
        for script in &loaded.config.scripts {
            for check in &script.preflight {
                kinds.insert(check.kind());
            }
        }
        assert!(kinds.contains("file_exists"));
        assert!(kinds.contains("env_set"));
        assert!(kinds.contains("command_available"));
    }
}
