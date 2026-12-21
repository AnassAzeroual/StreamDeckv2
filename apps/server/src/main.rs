//! StreamDeck v2 PC server entry point.
//!
//! `streamdeck-server [--config <path>] [--data-dir <path>] [--check] [--log-level <level>]`
//! `  [--pairing pin|disabled] [--pairing-pin <digits>] [--pairing-approval console|auto]`
//! `  [--list-paired] [--unpair <client-id|all>] [--import-profiles <path>]`
//! `  [--install] [--no-start] [--uninstall] [--purge-data]`
//!
//! Exit codes: `0` success, `2` configuration/validation failure, `1`
//! runtime/startup failure.

#![forbid(unsafe_code)]
#![allow(clippy::doc_markdown)] // product names in CLI help/docs

use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use streamdeck_protocol::{PairingMode, PairingPin};
use streamdeck_server::AppError;
use streamdeck_server::config::{LogLevel, PairingApproval, PairingOverrides};
use streamdeck_server::install::{install_cli, uninstall_cli};
use streamdeck_server::runtime::{
    DEFAULT_CONFIG_PATH, UnpairTarget, check_cli, import_profiles_cli, list_paired_cli, run_cli,
    unpair_cli,
};

fn parse_pairing_mode(value: &str) -> Result<PairingMode, String> {
    match value {
        "pin" => Ok(PairingMode::Pin),
        // `disabled` is the documented name; accept common synonyms on the CLI.
        "disabled" | "none" | "off" => Ok(PairingMode::Disabled),
        other => Err(format!(
            "unknown pairing mode {other:?}; expected \"pin\" or \"disabled\""
        )),
    }
}

fn parse_pairing_pin(value: &str) -> Result<PairingPin, String> {
    PairingPin::new(value).map_err(|error| error.to_string())
}

fn parse_pairing_approval(value: &str) -> Result<PairingApproval, String> {
    match value {
        "console" => Ok(PairingApproval::Console),
        "auto" => Ok(PairingApproval::Auto),
        other => Err(format!(
            "unknown pairing approval {other:?}; expected \"console\" or \"auto\""
        )),
    }
}

fn parse_unpair_target(value: &str) -> Result<UnpairTarget, String> {
    value.parse()
}

/// StreamDeck v2 PC server: mDNS identity, QUIC sessions, action engine, and
/// script/input execution.
///
/// Boolean CLI flags are independent switches; grouping them into an enum
/// would complicate clap's flat argument API.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Parser)]
#[command(name = "streamdeck-server", version, about, long_about = None)]
struct Cli {
    /// Path to the server TOML configuration file.
    #[arg(long, value_name = "PATH", default_value = DEFAULT_CONFIG_PATH)]
    config: PathBuf,

    /// Data directory for identity, TLS certificate/key, pairings, and logs.
    /// Defaults to STREAMDECK_DATA_DIR or the OS application-data directory.
    #[arg(long, value_name = "PATH")]
    data_dir: Option<PathBuf>,

    /// Load and validate the configuration, print a summary, and exit without
    /// opening sockets, creating the data directory, or running scripts.
    #[arg(long)]
    check: bool,

    /// Log level: error, warn, info, debug, or trace (overrides `[logging] level`
    /// and RUST_LOG).
    #[arg(long, value_enum, value_name = "LEVEL")]
    log_level: Option<LogLevel>,

    /// Override pairing mode for this run: `pin` (PIN required) or `disabled`
    /// (no PIN; any client on the LAN may connect — trusted networks only).
    #[arg(long, value_name = "pin|disabled", value_parser = parse_pairing_mode)]
    pairing: Option<PairingMode>,

    /// Use a fixed six-digit PIN for this run. Implies PIN pairing, overrides
    /// `[security].pairing_pin`, and never rotates; the PIN is printed at startup.
    #[arg(long, value_name = "DIGITS", value_parser = parse_pairing_pin)]
    pairing_pin: Option<PairingPin>,

    /// Override pairing approval for this run: `console` (default) or `auto`
    /// (issue a token as soon as the PIN matches; unattended setups).
    #[arg(long, value_name = "console|auto", value_parser = parse_pairing_approval)]
    pairing_approval: Option<PairingApproval>,

    /// List paired clients stored in the data directory and exit. Does not load
    /// the server configuration or open sockets.
    #[arg(long, conflicts_with_all = ["check", "unpair"])]
    list_paired: bool,

    /// Remove a paired client (`all` or a client UUID) from the data directory
    /// and exit. Stop a running server first, then restart it to reload pairings.
    #[arg(
        long,
        value_name = "CLIENT",
        value_parser = parse_unpair_target,
        conflicts_with = "check"
    )]
    unpair: Option<UnpairTarget>,

    /// Replace the server's shared profile set from a ProfileBundle JSON file
    /// (exported from either client), then exit. Stop a running server first;
    /// restart it afterwards so clients receive the imported profiles.
    #[arg(
        long,
        value_name = "PATH",
        conflicts_with_all = ["check", "unpair", "list_paired"]
    )]
    import_profiles: Option<PathBuf>,

    /// Windows: install the server for the current user. Copies the program,
    /// config, scripts and data to `%LOCALAPPDATA%\StreamDeck`, creates
    /// **StreamDeck Server** shortcuts in the Start Menu, Desktop and Startup
    /// folder, registers an Installed-apps entry, starts the server, and runs
    /// it minimized at every sign-in. Combine with `--config`/`--data-dir` to
    /// migrate an existing setup.
    #[arg(
        long,
        conflicts_with_all = ["check", "unpair", "list_paired", "import_profiles", "uninstall"]
    )]
    install: bool,

    /// Windows: remove the installed shortcuts, Installed-apps entry and program
    /// files. Data (identities, pairings, profiles, logs) is kept unless
    /// `--purge-data` is passed. Stops the installed server first.
    #[arg(
        long,
        conflicts_with_all = ["check", "unpair", "list_paired", "import_profiles", "install"]
    )]
    uninstall: bool,

    /// With `--install`, do not launch the installed server after installing.
    #[arg(long, requires = "install")]
    no_start: bool,

    /// With `--uninstall`, also delete installed data and scripts.
    #[arg(long, requires = "uninstall")]
    purge_data: bool,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let pairing_overrides = PairingOverrides {
        pairing: cli.pairing,
        pairing_pin: cli.pairing_pin.clone(),
        pairing_approval: cli.pairing_approval,
    };

    let result = if cli.install {
        install_cli(&cli.config, cli.data_dir.as_deref(), !cli.no_start)
    } else if cli.uninstall {
        uninstall_cli(cli.purge_data)
    } else if cli.list_paired {
        list_paired_cli(cli.data_dir.as_deref())
    } else if let Some(target) = cli.unpair.as_ref() {
        unpair_cli(cli.data_dir.as_deref(), target)
    } else if let Some(path) = cli.import_profiles.as_ref() {
        import_profiles_cli(cli.data_dir.as_deref(), path)
    } else if cli.check {
        check_cli(
            &cli.config,
            cli.data_dir.as_deref(),
            cli.log_level,
            &pairing_overrides,
        )
    } else {
        match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime.block_on(run_cli(
                &cli.config,
                cli.data_dir.as_deref(),
                cli.log_level,
                &pairing_overrides,
            )),
            Err(error) => Err(AppError::runtime(anyhow::anyhow!(
                "could not start the async runtime: {error}"
            ))),
        }
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {}", error.report());
            ExitCode::from(error.exit_code())
        }
    }
}
