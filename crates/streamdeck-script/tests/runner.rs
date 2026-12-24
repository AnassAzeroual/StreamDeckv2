#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::field_reassign_with_default,
    clippy::match_same_arms
)]

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use serde::Deserialize;
use streamdeck_script::{
    InterpreterOverride, Platform, PreflightCheck, RunnerConfig, ScriptConfigError, ScriptDef,
    ScriptId, ScriptPreflightError, ScriptRun, ScriptRunContext, ScriptRunError, ScriptRunStatus,
    ScriptRunner, ScriptRunnerKind, current_hostname,
};
use tokio_util::sync::CancellationToken;

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "streamdeck-script-test-{label}-{}-{}",
            std::process::id(),
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn scripts_dir(&self) -> PathBuf {
        let dir = self.path.join("scripts");
        std::fs::create_dir_all(&dir).expect("create scripts dir");
        dir
    }

    fn write(&self, relative: &str, contents: &str) -> PathBuf {
        let path = self.path.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent");
        }
        std::fs::write(&path, contents).expect("write test file");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[cfg(windows)]
const SHELL_EXT: &str = "ps1";
#[cfg(unix)]
const SHELL_EXT: &str = "sh";

#[cfg(windows)]
const SHELL_PROGRAM: &str = "powershell.exe";
#[cfg(unix)]
const SHELL_PROGRAM: &str = "sh";

#[cfg(windows)]
const fn shell_kind() -> ScriptRunnerKind {
    ScriptRunnerKind::Powershell
}

#[cfg(unix)]
const fn shell_kind() -> ScriptRunnerKind {
    ScriptRunnerKind::Sh
}

fn shell_path(stem: &str) -> String {
    format!("{stem}.{SHELL_EXT}")
}

fn id(raw: &str) -> ScriptId {
    ScriptId::new(raw).expect("valid script id")
}

fn def(script_id: &str, path: &str) -> ScriptDef {
    ScriptDef {
        id: id(script_id),
        display_name: None,
        runner: shell_kind(),
        path: path.to_owned(),
        args: Vec::new(),
        timeout_ms: None,
        env: BTreeMap::new(),
        preflight: Vec::new(),
    }
}

fn config_with_output_cap(cap: usize) -> RunnerConfig {
    RunnerConfig {
        max_output_bytes: cap,
        ..RunnerConfig::default()
    }
}

fn build_runner(base: &TempDir, config: RunnerConfig, scripts: Vec<ScriptDef>) -> ScriptRunner {
    ScriptRunner::new(config, base.path(), scripts).expect("valid runner configuration")
}

fn context() -> ScriptRunContext {
    ScriptRunContext::new("run-1", "action.one", "request-1")
}

fn other_platform() -> Platform {
    match Platform::current() {
        Platform::Windows => Platform::Linux,
        Platform::Linux => Platform::MacOs,
        Platform::MacOs => Platform::Windows,
    }
}

fn skip_if_interpreter_missing(runner: &ScriptRunner, script_id: &ScriptId) -> bool {
    match runner.preflight(script_id) {
        Ok(_) => false,
        Err(ScriptRunError::Preflight(ScriptPreflightError::InterpreterUnavailable {
            runner: kind,
            tried,
        })) => {
            eprintln!("skipping: interpreter for {kind} unavailable (tried {tried})");
            true
        }
        // A failing user preflight check proves implicit checks (file and
        // interpreter) succeeded; the interpreter is available.
        Err(ScriptRunError::Preflight(_)) => false,
        Err(error) => panic!("unexpected preflight error: {error:?}"),
    }
}

#[test]
fn public_types_are_send_sync() {
    fn assert_send_sync<T: Send + Sync + 'static>() {}
    assert_send_sync::<ScriptRunner>();
    assert_send_sync::<ScriptDef>();
    assert_send_sync::<RunnerConfig>();
    assert_send_sync::<ScriptId>();
    assert_send_sync::<ScriptRun>();
    assert_send_sync::<ScriptRunContext>();
    assert_send_sync::<ScriptRunError>();
    assert_send_sync::<ScriptConfigError>();
}

#[derive(Debug, Deserialize)]
struct ConfigFile {
    runner: RunnerConfig,
    #[serde(default)]
    scripts: Vec<ScriptDef>,
}

#[test]
fn parses_documented_toml_shape_and_defaults() {
    let toml = r#"
[runner]
script_root = "scripts"
max_output_bytes = 4096
default_timeout_ms = 5000
max_timeout_ms = 60000
max_parallel_scripts = 2

[runner.interpreters.python]
program = "py"
args = ["-3"]

[[scripts]]
id = "hello_python"
display_name = "Hello Python"
runner = "python"
path = "examples/hello_python.py"
args = ["--from-streamdeck"]
timeout_ms = 10000
env = { STREAMDECK_DEMO = "1" }

[[scripts.preflight]]
kind = "file_exists"
path = "scripts/examples/hello_python.py"

[[scripts.preflight]]
kind = "env_set"
name = "STREAMDECK_DEMO"

[[scripts.preflight]]
kind = "command_available"
command = "python"

[[scripts.preflight]]
kind = "platform"
one_of = ["windows", "linux", "macos"]

[[scripts.preflight]]
kind = "hostname"
one_of = ["DESKTOP-ABC"]
"#;
    let parsed: ConfigFile = toml::from_str(toml).expect("parse config");
    assert_eq!(parsed.runner.script_root, PathBuf::from("scripts"));
    assert_eq!(parsed.runner.max_output_bytes, 4096);
    assert_eq!(parsed.runner.default_timeout_ms, 5000);
    assert_eq!(parsed.runner.max_timeout_ms, 60000);
    assert_eq!(parsed.runner.max_parallel_scripts, 2);
    let python_override = parsed
        .runner
        .interpreters
        .get(&ScriptRunnerKind::Python)
        .expect("python override");
    assert_eq!(python_override.program, "py");
    assert_eq!(python_override.args, vec!["-3"]);
    assert_eq!(parsed.scripts.len(), 1);
    let script = &parsed.scripts[0];
    assert_eq!(script.id.as_str(), "hello_python");
    assert_eq!(script.display_name.as_deref(), Some("Hello Python"));
    assert_eq!(script.runner, ScriptRunnerKind::Python);
    assert_eq!(script.path, "examples/hello_python.py");
    assert_eq!(script.args, vec!["--from-streamdeck"]);
    assert_eq!(script.timeout_ms, Some(10000));
    assert_eq!(
        script.env.get("STREAMDECK_DEMO").map(String::as_str),
        Some("1")
    );
    assert_eq!(script.preflight.len(), 5);
    assert_eq!(script.preflight[0].kind(), "file_exists");
    assert_eq!(script.preflight[1].kind(), "env_set");
    assert_eq!(script.preflight[2].kind(), "command_available");
    assert!(matches!(
        &script.preflight[3],
        PreflightCheck::Platform { one_of } if one_of == &vec![Platform::Windows, Platform::Linux, Platform::MacOs]
    ));
    assert!(matches!(
        &script.preflight[4],
        PreflightCheck::Hostname { one_of } if one_of == &vec!["DESKTOP-ABC".to_owned()]
    ));

    // Empty [runner] table uses documented defaults.
    let defaults: ConfigFile = toml::from_str("[runner]\n").expect("parse defaults");
    assert_eq!(defaults.runner, RunnerConfig::default());
    assert_eq!(defaults.runner.script_root, PathBuf::from("scripts"));
    assert_eq!(defaults.runner.max_output_bytes, 8192);
    assert_eq!(defaults.runner.default_timeout_ms, 30_000);
    assert_eq!(defaults.runner.max_timeout_ms, 120_000);
    assert_eq!(defaults.runner.max_parallel_scripts, 4);

    // Unknown fields are rejected at every level.
    assert!(toml::from_str::<ConfigFile>("[runner]\nbogus = 1\n").is_err());
    assert!(
        serde_json::from_str::<ScriptDef>(r#"{"id":"x","runner":"sh","path":"a.sh","bogus":1}"#)
            .is_err()
    );
    assert!(
        serde_json::from_str::<PreflightCheck>(r#"{"kind":"env_set","name":"X","bogus":1}"#)
            .is_err()
    );
    assert!(
        toml::from_str::<ConfigFile>("[runner]\n[runner.interpreters.bogus]\nprogram = \"x\"\n")
            .is_err()
    );
}

#[test]
fn validates_duplicate_ids_and_path_shapes() {
    let base = TempDir::new("validation");
    base.scripts_dir();

    // Duplicate IDs.
    let duplicate = ScriptRunner::new(
        RunnerConfig::default(),
        base.path(),
        vec![def("dup", &shell_path("a")), def("dup", &shell_path("b"))],
    );
    assert!(matches!(
        duplicate,
        Err(ScriptConfigError::DuplicateScriptId(script_id)) if script_id.as_str() == "dup"
    ));

    // Path shapes.
    let absolute = base.path().join(shell_path("abs"));
    for bad in [
        "../escape".to_owned() + "." + SHELL_EXT,
        format!("dir/../../escape.{SHELL_EXT}"),
        String::new(),
        absolute.display().to_string(),
    ] {
        let result =
            ScriptRunner::new(RunnerConfig::default(), base.path(), vec![def("bad", &bad)]);
        match result {
            Err(ScriptConfigError::InvalidScriptPath { script_id, .. }) => {
                assert_eq!(script_id.as_str(), "bad", "path {bad:?}");
            }
            other => panic!("expected invalid path for {bad:?}, got {other:?}"),
        }
    }
    // Leading-dot file names are allowed lexically.
    assert!(
        ScriptRunner::new(
            RunnerConfig::default(),
            base.path(),
            vec![def("dot", &format!(".hidden.{SHELL_EXT}"))],
        )
        .is_ok()
    );

    // Absolute script_root works without config-dir joining.
    let mut config = RunnerConfig::default();
    config.script_root = base.scripts_dir();
    assert!(ScriptRunner::new(config, base.path(), vec![def("absroot", &shell_path("x"))]).is_ok());
}

#[test]
fn validates_timeouts_env_args_and_preflight_shapes() {
    let base = TempDir::new("fields");
    base.scripts_dir();

    // Timeout bounds.
    for bad_timeout in [0_u64, 120_001_u64] {
        let mut script = def("timeout", &shell_path("a"));
        script.timeout_ms = Some(bad_timeout);
        let result = ScriptRunner::new(RunnerConfig::default(), base.path(), vec![script]);
        assert!(matches!(
            result,
            Err(ScriptConfigError::InvalidTimeout { timeout_ms, .. }) if timeout_ms == bad_timeout
        ));
    }
    let mut max_timeout = def("max_timeout", &shell_path("a"));
    max_timeout.timeout_ms = Some(120_000);
    assert!(ScriptRunner::new(RunnerConfig::default(), base.path(), vec![max_timeout]).is_ok());

    // Environment names/values and args.
    let mut bad_env_name = def("envname", &shell_path("a"));
    bad_env_name
        .env
        .insert("BAD-NAME".to_owned(), "1".to_owned());
    assert!(matches!(
        ScriptRunner::new(RunnerConfig::default(), base.path(), vec![bad_env_name]),
        Err(ScriptConfigError::InvalidEnvName { .. })
    ));
    let mut bad_env_value = def("envvalue", &shell_path("a"));
    bad_env_value
        .env
        .insert("GOOD_NAME".to_owned(), "a\0b".to_owned());
    assert!(matches!(
        ScriptRunner::new(RunnerConfig::default(), base.path(), vec![bad_env_value]),
        Err(ScriptConfigError::InvalidEnvValue { .. })
    ));
    let mut bad_arg = def("arg", &shell_path("a"));
    bad_arg.args.push("a\0b".to_owned());
    assert!(matches!(
        ScriptRunner::new(RunnerConfig::default(), base.path(), vec![bad_arg]),
        Err(ScriptConfigError::InvalidArg { index: 0, .. })
    ));
    let mut bad_display = def("display", &shell_path("a"));
    bad_display.display_name = Some("bad\nname".to_owned());
    assert!(matches!(
        ScriptRunner::new(RunnerConfig::default(), base.path(), vec![bad_display]),
        Err(ScriptConfigError::InvalidScript { .. })
    ));

    // Preflight shape errors use one-based indices.
    let cases: Vec<(PreflightCheck, &str)> = vec![
        (
            PreflightCheck::FileExists {
                path: String::new(),
            },
            "file_exists",
        ),
        (
            PreflightCheck::EnvSet {
                name: "BAD-NAME".to_owned(),
            },
            "env_set",
        ),
        (
            PreflightCheck::CommandAvailable {
                command: "tools/python".to_owned(),
            },
            "command_available",
        ),
        (PreflightCheck::Platform { one_of: Vec::new() }, "platform"),
        (
            PreflightCheck::Hostname {
                one_of: vec![String::new()],
            },
            "hostname",
        ),
    ];
    for (check, label) in cases {
        let mut script = def("preflight", &shell_path("a"));
        script.preflight.push(check);
        let result = ScriptRunner::new(RunnerConfig::default(), base.path(), vec![script]);
        assert!(
            matches!(
                result,
                Err(ScriptConfigError::InvalidPreflight { index: 1, .. })
            ),
            "expected InvalidPreflight for {label}, got {:?}",
            result.err()
        );
    }

    // Runner-level validation.
    let mut bad_config = RunnerConfig {
        max_output_bytes: 0,
        ..RunnerConfig::default()
    };
    assert!(matches!(
        ScriptRunner::new(bad_config, base.path(), Vec::new()),
        Err(ScriptConfigError::InvalidRunnerConfig(_))
    ));
    bad_config = RunnerConfig {
        max_parallel_scripts: 0,
        ..RunnerConfig::default()
    };
    assert!(matches!(
        ScriptRunner::new(bad_config, base.path(), Vec::new()),
        Err(ScriptConfigError::InvalidRunnerConfig(_))
    ));
    bad_config = RunnerConfig {
        default_timeout_ms: 120_001,
        ..RunnerConfig::default()
    };
    assert!(matches!(
        ScriptRunner::new(bad_config, base.path(), Vec::new()),
        Err(ScriptConfigError::InvalidRunnerConfig(_))
    ));
    let mut bad_override = RunnerConfig::default();
    bad_override.interpreters.insert(
        ScriptRunnerKind::Python,
        InterpreterOverride {
            program: "tools/python".to_owned(),
            args: Vec::new(),
        },
    );
    assert!(matches!(
        ScriptRunner::new(bad_override, base.path(), Vec::new()),
        Err(ScriptConfigError::InvalidInterpreterOverride { .. })
    ));

    // Config dir / root errors.
    assert!(matches!(
        ScriptRunner::new(
            RunnerConfig::default(),
            base.path().join("missing"),
            Vec::new()
        ),
        Err(ScriptConfigError::InvalidConfigDir { .. })
    ));
    let mut missing_root = RunnerConfig::default();
    missing_root.script_root = PathBuf::from("nope");
    assert!(matches!(
        ScriptRunner::new(missing_root, base.path(), Vec::new()),
        Err(ScriptConfigError::InvalidScriptRoot { .. })
    ));
    base.write("not-a-dir.txt", "x");
    let mut file_root = RunnerConfig::default();
    file_root.script_root = PathBuf::from("not-a-dir.txt");
    assert!(matches!(
        ScriptRunner::new(file_root, base.path(), Vec::new()),
        Err(ScriptConfigError::InvalidScriptRoot { .. })
    ));
}

#[cfg(windows)]
#[test]
fn enforces_powershell_extension_on_windows() {
    let base = TempDir::new("ps1");
    base.scripts_dir();
    for runner in [ScriptRunnerKind::Pwsh, ScriptRunnerKind::Powershell] {
        let mut script = def("ps", "run.py");
        script.runner = runner;
        let result = ScriptRunner::new(RunnerConfig::default(), base.path(), vec![script]);
        assert!(matches!(
            result,
            Err(ScriptConfigError::PowerShellRequiresPs1 { .. })
        ));
        let mut valid = def("ps", "run.ps1");
        valid.runner = runner;
        assert!(ScriptRunner::new(RunnerConfig::default(), base.path(), vec![valid]).is_ok());
    }
}

#[cfg(not(windows))]
#[test]
fn non_windows_allows_non_ps1_pwsh_paths() {
    let base = TempDir::new("nops1");
    base.scripts_dir();
    let mut script = def("pwsh", "run.py");
    script.runner = ScriptRunnerKind::Pwsh;
    assert!(ScriptRunner::new(RunnerConfig::default(), base.path(), vec![script]).is_ok());
}

#[test]
fn preflight_checks_file_first_then_interpreter() {
    let base = TempDir::new("preflight");
    let scripts = base.scripts_dir();
    assert!(scripts.is_dir());

    let runner = build_runner(
        &base,
        RunnerConfig::default(),
        vec![def("missing", &shell_path("missing"))],
    );
    let error = runner.preflight(&id("missing")).unwrap_err();
    assert!(
        matches!(
            &error,
            ScriptRunError::Preflight(ScriptPreflightError::MissingFile { path })
                if path == &shell_path("missing")
        ),
        "unexpected: {error:?}"
    );
    assert!(error.is_preflight());

    // A directory target is rejected as NotAFile.
    let dir_name = shell_path("a_directory");
    std::fs::create_dir_all(scripts.join(&dir_name)).expect("create dir target");
    let runner = build_runner(&base, RunnerConfig::default(), vec![def("dir", &dir_name)]);
    let error = runner.preflight(&id("dir")).unwrap_err();
    assert!(
        matches!(
            &error,
            ScriptRunError::Preflight(ScriptPreflightError::NotAFile { .. })
        ),
        "unexpected: {error:?}"
    );

    // A present file reaches interpreter resolution.
    base.write(&format!("scripts/{}", shell_path("present")), "exit 0\n");
    let runner = build_runner(
        &base,
        RunnerConfig::default(),
        vec![def("present", &shell_path("present"))],
    );
    match runner.preflight(&id("present")) {
        Ok(report) => {
            assert_eq!(report.script_id.as_str(), "present");
            assert!(report.resolved_path.ends_with(shell_path("present")));
            assert_eq!(report.timeout_ms, 30_000);
            assert_eq!(report.checks_evaluated, 0);
            assert!(!report.interpreter.program.as_os_str().is_empty());
        }
        Err(ScriptRunError::Preflight(ScriptPreflightError::InterpreterUnavailable { .. })) => {
            eprintln!("skipping preflight interpreter assertion: shell interpreter unavailable");
        }
        Err(error) => panic!("unexpected preflight error: {error:?}"),
    }
}

#[test]
fn preflight_evaluates_user_checks_in_order() {
    let base = TempDir::new("userchecks");
    let scripts = base.scripts_dir();
    let script_name = shell_path("checks");
    std::fs::write(scripts.join(&script_name), "exit 0\n").expect("write script");
    base.write("marker.txt", "marker");
    let marker_abs = base.path().join("marker.txt");

    // Two failing checks: the first must be reported.
    let mut failing = def("failing", &script_name);
    failing.preflight = vec![
        PreflightCheck::EnvSet {
            name: "SD_TEST_SURELY_MISSING_ENV".to_owned(),
        },
        PreflightCheck::Platform {
            one_of: vec![other_platform()],
        },
    ];
    let runner = build_runner(&base, RunnerConfig::default(), vec![failing]);
    if skip_if_interpreter_missing(&runner, &id("failing")) {
        return;
    }
    let error = runner.preflight(&id("failing")).unwrap_err();
    match error {
        ScriptRunError::Preflight(ScriptPreflightError::CheckFailed {
            index,
            kind,
            message,
            ..
        }) => {
            assert_eq!(index, 1);
            assert_eq!(kind, "env_set");
            assert!(
                message.contains("SD_TEST_SURELY_MISSING_ENV"),
                "message={message}"
            );
        }
        other => panic!("unexpected error: {other:?}"),
    }

    // Reverse the order: platform is reported first.
    let mut platform_first = def("platform_first", &script_name);
    platform_first.preflight = vec![
        PreflightCheck::Platform {
            one_of: vec![other_platform()],
        },
        PreflightCheck::EnvSet {
            name: "SD_TEST_SURELY_MISSING_ENV".to_owned(),
        },
    ];
    // A fresh script id is not required for construction; reuse base.
    let mut checks = Vec::new();
    let mut def_for_checks = def("checks_ok", &script_name);
    checks.push(PreflightCheck::FileExists {
        path: "marker.txt".to_owned(),
    });
    checks.push(PreflightCheck::FileExists {
        path: marker_abs.display().to_string(),
    });
    checks.push(PreflightCheck::EnvSet {
        name: "PATH".to_owned(),
    });
    checks.push(PreflightCheck::EnvSet {
        name: "SD_TEST_CONFIG_OVERRIDE".to_owned(),
    });
    checks.push(PreflightCheck::CommandAvailable {
        command: SHELL_PROGRAM.to_owned(),
    });
    checks.push(PreflightCheck::Platform {
        one_of: vec![Platform::current()],
    });
    if let Some(hostname) = current_hostname() {
        checks.push(PreflightCheck::Hostname {
            one_of: vec![hostname],
        });
    }
    def_for_checks
        .env
        .insert("SD_TEST_CONFIG_OVERRIDE".to_owned(), "1".to_owned());
    def_for_checks.preflight = checks;
    let expected_checks = def_for_checks.preflight.len();
    let runner = build_runner(
        &base,
        RunnerConfig::default(),
        vec![platform_first, def_for_checks],
    );
    if skip_if_interpreter_missing(&runner, &id("platform_first")) {
        return;
    }
    let error = runner.preflight(&id("platform_first")).unwrap_err();
    match error {
        ScriptRunError::Preflight(ScriptPreflightError::CheckFailed { index, kind, .. }) => {
            assert_eq!(index, 1);
            assert_eq!(kind, "platform");
        }
        other => panic!("unexpected error: {other:?}"),
    }

    let report = runner.preflight(&id("checks_ok")).expect("all checks pass");
    assert_eq!(report.checks_evaluated, expected_checks);

    // hostname mismatch and env override-empty failures.
    let mut hostname_bad = def("hostname_bad", &script_name);
    hostname_bad.preflight = vec![PreflightCheck::Hostname {
        one_of: vec!["definitely-not-this-host-xyz".to_owned()],
    }];
    let mut env_empty = def("env_empty", &script_name);
    env_empty
        .env
        .insert("SD_TEST_EMPTY_OVERRIDE".to_owned(), String::new());
    env_empty.preflight = vec![PreflightCheck::EnvSet {
        name: "SD_TEST_EMPTY_OVERRIDE".to_owned(),
    }];
    let mut command_bad = def("command_bad", &script_name);
    command_bad.preflight = vec![PreflightCheck::CommandAvailable {
        command: "definitely-not-a-real-command-xyz".to_owned(),
    }];
    let runner = build_runner(
        &base,
        RunnerConfig::default(),
        vec![hostname_bad, env_empty, command_bad],
    );
    if skip_if_interpreter_missing(&runner, &id("hostname_bad")) {
        return;
    }
    for (script_id, expected_kind) in [
        ("hostname_bad", "hostname"),
        ("env_empty", "env_set"),
        ("command_bad", "command_available"),
    ] {
        let error = runner.preflight(&id(script_id)).unwrap_err();
        match error {
            ScriptRunError::Preflight(ScriptPreflightError::CheckFailed { kind, .. }) => {
                assert_eq!(kind, expected_kind, "script {script_id}");
            }
            other => panic!("unexpected error for {script_id}: {other:?}"),
        }
    }
}

#[test]
fn preflight_all_is_sorted_and_reports_failures() {
    let base = TempDir::new("all");
    let scripts = base.scripts_dir();
    let ok_name = shell_path("ok");
    std::fs::write(scripts.join(&ok_name), "exit 0\n").expect("write script");
    let runner = build_runner(
        &base,
        RunnerConfig::default(),
        vec![
            def("b_missing", &shell_path("missing")),
            def("a_present", &ok_name),
        ],
    );
    let outcomes = runner.preflight_all();
    assert_eq!(
        outcomes
            .iter()
            .map(|outcome| outcome.script_id.as_str())
            .collect::<Vec<_>>(),
        vec!["a_present", "b_missing"]
    );
    assert!(matches!(
        &outcomes[1].result,
        Err(ScriptRunError::Preflight(
            ScriptPreflightError::MissingFile { .. }
        ))
    ));
    assert!(!matches!(
        &outcomes[0].result,
        Err(ScriptRunError::Preflight(
            ScriptPreflightError::MissingFile { .. }
        ))
    ));
    assert_eq!(
        runner
            .script_ids()
            .map(ScriptId::as_str)
            .collect::<Vec<_>>(),
        vec!["a_present", "b_missing"]
    );
    assert!(runner.script(&id("a_present")).is_some());
    assert!(runner.script(&id("nope")).is_none());

    // Unknown IDs are an error for preflight and run.
    let runner = build_runner(&base, RunnerConfig::default(), Vec::new());
    assert!(matches!(
        runner.preflight(&id("nope")),
        Err(ScriptRunError::UnknownScript { .. })
    ));
}

#[test]
fn failure_summary_maps_outcomes() {
    let run = |status, exit_code, duration_ms| ScriptRun {
        status,
        exit_code,
        duration_ms,
        stdout: Vec::new(),
        stderr: Vec::new(),
        stdout_truncated: false,
        stderr_truncated: false,
        timed_out: status == ScriptRunStatus::TimedOut,
        cancelled: status == ScriptRunStatus::Cancelled,
    };
    let ok = run(ScriptRunStatus::Exited, Some(0), 10);
    assert!(ok.success());
    assert_eq!(ok.failure_summary(), None);
    let failed = run(ScriptRunStatus::Exited, Some(7), 10);
    assert!(!failed.success());
    assert_eq!(
        failed.failure_summary().as_deref(),
        Some("exited with code 7")
    );
    let signal = run(ScriptRunStatus::Exited, None, 10);
    assert_eq!(
        signal.failure_summary().as_deref(),
        Some("terminated by a signal")
    );
    let timed_out = run(ScriptRunStatus::TimedOut, Some(1), 1500);
    assert_eq!(
        timed_out.failure_summary().as_deref(),
        Some("timed out after 1500 ms")
    );
    let cancelled = run(ScriptRunStatus::Cancelled, None, 20);
    assert_eq!(cancelled.failure_summary(), None);
    assert!(cancelled.cancelled);
    assert!(!cancelled.timed_out);
}

#[tokio::test]
async fn cancelled_before_run_returns_cancelled_without_spawning() {
    let base = TempDir::new("precancel");
    base.scripts_dir();
    let runner = build_runner(
        &base,
        RunnerConfig::default(),
        vec![def("missing", &shell_path("missing"))],
    );
    let token = CancellationToken::new();
    token.cancel();
    let run = runner
        .run(&id("missing"), &context(), &token)
        .await
        .expect("cancelled run is not an error");
    assert_eq!(run.status, ScriptRunStatus::Cancelled);
    assert!(run.cancelled);
    assert!(!run.timed_out);
    assert_eq!(run.exit_code, None);
    assert_eq!(run.duration_ms, 0);
    assert!(run.stdout.is_empty());
}

#[tokio::test]
async fn invalid_context_is_rejected_before_preflight() {
    let base = TempDir::new("context");
    base.scripts_dir();
    let runner = build_runner(
        &base,
        RunnerConfig::default(),
        vec![def("missing", &shell_path("missing"))],
    );
    let token = CancellationToken::new();
    let bad = ScriptRunContext::new("bad\0run", "action", "request");
    assert!(matches!(
        runner.run(&id("missing"), &bad, &token).await,
        Err(ScriptRunError::InvalidContext { .. })
    ));
    let long = ScriptRunContext::new("x".repeat(257), "action", "request");
    assert!(matches!(
        runner.run(&id("missing"), &long, &token).await,
        Err(ScriptRunError::InvalidContext { .. })
    ));
}

#[tokio::test]
async fn run_missing_file_is_preflight_error() {
    let base = TempDir::new("runmissing");
    base.scripts_dir();
    let runner = build_runner(
        &base,
        RunnerConfig::default(),
        vec![def("missing", &shell_path("missing"))],
    );
    let error = runner
        .run(&id("missing"), &context(), &CancellationToken::new())
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        ScriptRunError::Preflight(ScriptPreflightError::MissingFile { .. })
    ));
    assert!(error.is_preflight());
    assert!(!error.is_spawn());
}

#[tokio::test]
async fn run_rechecks_file_immediately_before_spawn() {
    let base = TempDir::new("removed");
    let scripts = base.scripts_dir();
    let name = shell_path("gone");
    let path = scripts.join(&name);
    std::fs::write(&path, "exit 0\n").expect("write script");
    let runner = build_runner(&base, RunnerConfig::default(), vec![def("gone", &name)]);
    std::fs::remove_file(&path).expect("remove script");
    let error = runner
        .run(&id("gone"), &context(), &CancellationToken::new())
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        ScriptRunError::Preflight(ScriptPreflightError::MissingFile { .. })
    ));
}

#[cfg(windows)]
fn basic_script() -> &'static str {
    r#"param([string]$Who = "world")
Write-Output "hello $Who"
[Console]::Error.WriteLine("warn-line")
Write-Output ("context=" + $env:STREAMDECK_RUN_ID + "|" + $env:STREAMDECK_ACTION_ID + "|" + $env:STREAMDECK_REQUEST_ID)
Write-Output ("config=" + $env:SD_TEST_CONFIG)
exit 7
"#
}

#[cfg(unix)]
fn basic_script() -> &'static str {
    r#"#!/bin/sh
echo "hello $1"
echo "warn-line" >&2
echo "context=$STREAMDECK_RUN_ID|$STREAMDECK_ACTION_ID|$STREAMDECK_REQUEST_ID"
echo "config=$SD_TEST_CONFIG"
exit 7
"#
}

#[cfg(windows)]
fn basic_args() -> Vec<String> {
    vec!["-Who".to_owned(), "Probe".to_owned()]
}

#[cfg(unix)]
fn basic_args() -> Vec<String> {
    vec!["Probe".to_owned()]
}

#[cfg(windows)]
fn success_script() -> &'static str {
    "Write-Output \"ok\"\nexit 0\n"
}

#[cfg(unix)]
fn success_script() -> &'static str {
    "#!/bin/sh\necho ok\nexit 0\n"
}

#[tokio::test]
async fn runs_shell_script_and_captures_output_env_and_exit_code() {
    let base = TempDir::new("shellrun");
    let scripts = base.scripts_dir();
    let name = shell_path("basic");
    std::fs::write(scripts.join(&name), basic_script()).expect("write script");
    let mut script = def("basic", &name);
    script.args = basic_args();
    script.timeout_ms = Some(15_000);
    script
        .env
        .insert("SD_TEST_CONFIG".to_owned(), "from-config".to_owned());
    let runner = build_runner(&base, RunnerConfig::default(), vec![script]);
    if skip_if_interpreter_missing(&runner, &id("basic")) {
        return;
    }
    let run = runner
        .run(&id("basic"), &context(), &CancellationToken::new())
        .await
        .expect("run script");
    assert_eq!(run.status, ScriptRunStatus::Exited);
    assert_eq!(run.exit_code, Some(7));
    assert!(!run.success());
    assert!(!run.timed_out);
    assert!(!run.cancelled);
    let stdout = run.stdout_lossy();
    assert!(stdout.contains("hello Probe"), "stdout={stdout:?}");
    assert!(
        stdout.contains("context=run-1|action.one|request-1"),
        "stdout={stdout:?}"
    );
    assert!(stdout.contains("config=from-config"), "stdout={stdout:?}");
    let stderr = run.stderr_lossy();
    assert!(stderr.contains("warn-line"), "stderr={stderr:?}");
    assert!(!run.stdout_truncated);
    assert!(!run.stderr_truncated);
    assert_eq!(run.failure_summary().as_deref(), Some("exited with code 7"));
}

#[tokio::test]
async fn runs_successful_script() {
    let base = TempDir::new("success");
    let scripts = base.scripts_dir();
    let name = shell_path("ok");
    std::fs::write(scripts.join(&name), success_script()).expect("write script");
    let runner = build_runner(&base, RunnerConfig::default(), vec![def("ok", &name)]);
    if skip_if_interpreter_missing(&runner, &id("ok")) {
        return;
    }
    let run = runner
        .run(&id("ok"), &context(), &CancellationToken::new())
        .await
        .expect("run script");
    assert!(run.success());
    assert_eq!(run.status, ScriptRunStatus::Exited);
    assert_eq!(run.exit_code, Some(0));
    assert_eq!(run.failure_summary(), None);
    assert_eq!(run.stdout_lossy().trim(), "ok");
    assert!(run.stderr.is_empty());
}

#[tokio::test]
async fn runs_python_script_when_available() {
    let base = TempDir::new("python");
    let scripts = base.scripts_dir();
    let name = "probe.py";
    std::fs::write(
        scripts.join(name),
        r#"import os
import sys
print("py", sys.version_info[0])
print("arg", sys.argv[1])
print("ctx", os.environ.get("STREAMDECK_RUN_ID"))
print("pyerr", file=sys.stderr)
sys.exit(3)
"#,
    )
    .expect("write python script");
    let mut script = def("py_probe", name);
    script.runner = ScriptRunnerKind::Python;
    script.args = vec!["hello".to_owned()];
    let runner = build_runner(&base, RunnerConfig::default(), vec![script]);
    if skip_if_interpreter_missing(&runner, &id("py_probe")) {
        return;
    }
    let run = runner
        .run(&id("py_probe"), &context(), &CancellationToken::new())
        .await
        .expect("run python script");
    assert_eq!(run.status, ScriptRunStatus::Exited);
    assert_eq!(run.exit_code, Some(3));
    let stdout = run.stdout_lossy();
    assert!(stdout.contains("py 3"), "stdout={stdout:?}");
    assert!(stdout.contains("arg hello"), "stdout={stdout:?}");
    assert!(stdout.contains("ctx run-1"), "stdout={stdout:?}");
    assert!(run.stderr_lossy().contains("pyerr"));
}

#[cfg(windows)]
fn big_output_script() -> &'static str {
    "[Console]::Out.Write((\"x\" * 20000))\nexit 0\n"
}

#[cfg(unix)]
fn big_output_script() -> &'static str {
    "#!/bin/sh\nhead -c 20000 /dev/zero | tr '\\0' 'x'\nexit 0\n"
}

#[tokio::test]
async fn truncates_captured_output_and_drains_without_deadlock() {
    let base = TempDir::new("truncate");
    let scripts = base.scripts_dir();
    let name = shell_path("big");
    std::fs::write(scripts.join(&name), big_output_script()).expect("write script");
    let runner = build_runner(&base, config_with_output_cap(128), vec![def("big", &name)]);
    if skip_if_interpreter_missing(&runner, &id("big")) {
        return;
    }
    let run = runner
        .run(&id("big"), &context(), &CancellationToken::new())
        .await
        .expect("run big script");
    assert!(run.success());
    assert!(run.stdout_truncated);
    assert_eq!(run.stdout.len(), 128);
    assert!(run.stderr.is_empty());
    assert!(!run.stderr_truncated);
}

#[cfg(windows)]
fn tree_script() -> &'static str {
    r#"$p = Start-Process -FilePath "ping.exe" -ArgumentList @("-n","60","127.0.0.1") -PassThru -WindowStyle Hidden
Write-Output "child=$($p.Id)"
Start-Sleep -Seconds 60
"#
}

#[cfg(unix)]
fn tree_script() -> &'static str {
    r#"#!/bin/sh
sleep 60 &
echo "child=$!"
wait
"#
}

fn parse_child_pid(run: &ScriptRun) -> u32 {
    run.stdout_lossy()
        .lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix("child=")
                .and_then(|value| value.parse().ok())
        })
        .expect("script printed child=<pid>")
}

#[cfg(windows)]
fn process_is_alive(pid: u32, image: &str) -> bool {
    let output = std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
        .expect("run tasklist");
    String::from_utf8_lossy(&output.stdout)
        .to_lowercase()
        .contains(&image.to_lowercase())
}

#[cfg(unix)]
fn process_is_alive(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[tokio::test]
async fn timeout_kills_the_whole_process_tree() {
    let base = TempDir::new("timeout");
    let scripts = base.scripts_dir();
    let name = shell_path("tree");
    std::fs::write(scripts.join(&name), tree_script()).expect("write script");
    let mut script = def("tree", &name);
    // Leave room for cold PowerShell startup on CI runners before the script
    // prints the child PID; the test is about process-tree cleanup, not
    // interpreter startup latency.
    script.timeout_ms = Some(5000);
    let runner = build_runner(&base, RunnerConfig::default(), vec![script]);
    if skip_if_interpreter_missing(&runner, &id("tree")) {
        return;
    }
    let run = runner
        .run(&id("tree"), &context(), &CancellationToken::new())
        .await
        .expect("run tree script");
    assert_eq!(run.status, ScriptRunStatus::TimedOut);
    assert!(run.timed_out);
    assert!(!run.cancelled);
    assert!(!run.success());
    assert!(
        run.failure_summary()
            .as_deref()
            .is_some_and(|summary| summary.starts_with("timed out after ")),
        "summary={:?}",
        run.failure_summary()
    );
    let child = parse_child_pid(&run);
    tokio::time::sleep(Duration::from_millis(500)).await;
    #[cfg(windows)]
    assert!(
        !process_is_alive(child, "ping.exe"),
        "descendant ping.exe {child} survived the job kill"
    );
    #[cfg(unix)]
    assert!(
        !process_is_alive(child),
        "descendant sleep {child} survived the group kill"
    );
    #[cfg(unix)]
    {
        let _ = run.exit_code;
    }
}

#[cfg(windows)]
fn sleep_script() -> &'static str {
    "Start-Sleep -Seconds 30\n"
}

#[cfg(unix)]
fn sleep_script() -> &'static str {
    "#!/bin/sh\nsleep 30\n"
}

#[tokio::test]
async fn cancellation_kills_the_script_and_reports_cancelled() {
    let base = TempDir::new("cancel");
    let scripts = base.scripts_dir();
    let name = shell_path("sleep");
    std::fs::write(scripts.join(&name), sleep_script()).expect("write script");
    let mut script = def("sleep", &name);
    script.timeout_ms = Some(10_000);
    let runner = build_runner(&base, RunnerConfig::default(), vec![script]);
    if skip_if_interpreter_missing(&runner, &id("sleep")) {
        return;
    }
    let token = CancellationToken::new();
    let cancel = token.clone();
    let cancel_task = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        cancel.cancel();
    });
    let started = std::time::Instant::now();
    let run = runner
        .run(&id("sleep"), &context(), &token)
        .await
        .expect("run sleep script");
    cancel_task.await.expect("cancel task");
    assert_eq!(run.status, ScriptRunStatus::Cancelled);
    assert!(run.cancelled);
    assert!(!run.timed_out);
    assert!(!run.success());
    assert_eq!(run.failure_summary(), None);
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "cancellation took too long: {:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn preflight_failure_prevents_spawn() {
    let base = TempDir::new("nospawn");
    let scripts = base.scripts_dir();
    let name = shell_path("guarded");
    std::fs::write(scripts.join(&name), "exit 0\n").expect("write script");
    let mut script = def("guarded", &name);
    script.preflight = vec![PreflightCheck::EnvSet {
        name: "SD_TEST_SURELY_MISSING_ENV".to_owned(),
    }];
    let runner = build_runner(&base, RunnerConfig::default(), vec![script]);
    if skip_if_interpreter_missing(&runner, &id("guarded")) {
        return;
    }
    let error = runner
        .run(&id("guarded"), &context(), &CancellationToken::new())
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        ScriptRunError::Preflight(ScriptPreflightError::CheckFailed {
            kind: "env_set",
            ..
        })
    ));
    assert!(error.is_preflight());
}

#[tokio::test]
async fn spawn_failure_is_distinct_from_preflight() {
    let base = TempDir::new("spawnfail");
    let scripts = base.scripts_dir();
    let name = shell_path("spawn");
    std::fs::write(scripts.join(&name), "exit 0\n").expect("write script");
    let fake_interpreter = base.write("not-an-executable.txt", "not a program");
    let mut config = RunnerConfig::default();
    config.interpreters.insert(
        shell_kind(),
        InterpreterOverride {
            program: fake_interpreter.display().to_string(),
            args: Vec::new(),
        },
    );
    let runner = build_runner(&base, config, vec![def("spawn", &name)]);
    match runner.preflight(&id("spawn")) {
        Ok(_) => {}
        Err(ScriptRunError::Preflight(ScriptPreflightError::InterpreterUnavailable { .. })) => {
            eprintln!(
                "skipping spawn-failure test: non-executable absolute program did not resolve"
            );
            return;
        }
        Err(error) => panic!("unexpected preflight error: {error:?}"),
    }
    let error = runner
        .run(&id("spawn"), &context(), &CancellationToken::new())
        .await
        .unwrap_err();
    assert!(error.is_spawn(), "expected spawn failure, got {error:?}");
    assert!(!error.is_preflight());
}
