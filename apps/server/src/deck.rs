//! Runtime compiler for app-authored custom actions and inline scripts.
//!
//! Custom actions live in the shared deck state (persisted with profiles). When
//! the state changes, the runtime:
//!
//! 1. compiles custom actions into engine [`ActionDef`]s;
//! 2. materializes inline script source into managed files under
//!    `<data>/custom_scripts/` (users never edit these files; the editor and
//!    profile bundle carry the source);
//! 3. builds a matching [`ScriptRunner`] and [`ActionRegistry`] from config
//!    actions plus custom actions;
//! 4. swaps the managed runner and replaces the engine registry, which emits
//!    `CatalogChanged` to every session.
//!
//! The same compilation runs as a pre-commit validator on [`SharedProfiles`],
//! so invalid keys, action-ID collisions, or switch-profile targets reject the
//! mutation before anything is persisted.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    str::FromStr,
    sync::{Arc, OnceLock, RwLock},
};

use streamdeck_engine::{ActionDef, ActionRegistry, ActionStep, EngineHandle};
use streamdeck_input::{KeyChord, MacroOp};
use streamdeck_protocol::{
    CustomActionStep, ProfilesState, ScriptLanguage, WaitStyle, validate_custom_actions,
};
use streamdeck_script::{RunnerConfig, ScriptDef, ScriptId, ScriptRunner, ScriptRunnerKind};

use crate::data::write_atomic;
use crate::exec::ManagedScripts;

/// Directory (inside the server data dir) holding materialized inline scripts.
pub const CUSTOM_SCRIPTS_DIR: &str = "custom_scripts";

/// A compiled view of a shared deck state, ready to install in the engine.
#[derive(Debug)]
pub struct PreparedDeck {
    /// Combined config + custom action registry.
    pub registry: Arc<ActionRegistry>,
    /// Runner covering all generated inline scripts.
    pub managed: Arc<ManagedScripts>,
    /// Generated script filenames managed by this view.
    pub script_files: Vec<String>,
}

/// Pure compilation result: the registry and managed runner are built and
/// validated, but no files have been written yet. This lets validation compile
/// a candidate state without touching disk or installing anything.
#[derive(Debug)]
struct CompiledDeck {
    registry: Arc<ActionRegistry>,
    managed: Arc<ManagedScripts>,
    script_files: Vec<String>,
    script_sources: Vec<String>,
}

/// Compiler + runtime installer for app-authored actions.
pub struct DeckRuntime {
    config_actions: Vec<ActionDef>,
    config_script_ids: HashSet<ScriptId>,
    runner_config: RunnerConfig,
    scripts_dir: PathBuf,
    managed: Arc<RwLock<Arc<ManagedScripts>>>,
    engine: Arc<OnceLock<EngineHandle>>,
}

impl std::fmt::Debug for DeckRuntime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeckRuntime")
            .field("config_actions", &self.config_actions.len())
            .field("scripts_dir", &self.scripts_dir)
            .finish_non_exhaustive()
    }
}

impl DeckRuntime {
    /// Build a runtime compiler. The managed-script runner starts empty; call
    /// [`DeckRuntime::prepare`] for the initial state, then install the managed
    /// runner before spawning the engine.
    ///
    /// # Errors
    ///
    /// Returns a message when the managed script directory or empty runner
    /// cannot be created.
    pub fn new(
        config_actions: Vec<ActionDef>,
        config_script_ids: impl IntoIterator<Item = ScriptId>,
        runner_config: RunnerConfig,
        scripts_dir: &Path,
    ) -> Result<Self, String> {
        fs::create_dir_all(scripts_dir)
            .map_err(|error| format!("could not create inline script directory: {error}"))?;
        let scripts_dir = scripts_dir
            .canonicalize()
            .map_err(|error| format!("could not resolve inline script directory: {error}"))?;
        let empty = build_runner(&runner_config, &scripts_dir, Vec::new())?;
        let managed = Arc::new(ManagedScripts::new(
            Arc::new(empty),
            HashSet::new(),
            HashMap::new(),
        ));
        Ok(Self {
            config_actions,
            config_script_ids: config_script_ids.into_iter().collect(),
            runner_config,
            scripts_dir,
            managed: Arc::new(RwLock::new(managed)),
            engine: Arc::new(OnceLock::new()),
        })
    }

    /// Shared managed-script handle passed to the script executor.
    #[must_use]
    pub fn managed_handle(&self) -> Arc<RwLock<Arc<ManagedScripts>>> {
        Arc::clone(&self.managed)
    }

    /// Shared late-bound engine handle passed to the system executor.
    #[must_use]
    pub fn engine_cell(&self) -> Arc<OnceLock<EngineHandle>> {
        Arc::clone(&self.engine)
    }

    /// Prepare the initial state and return its compiled registry/managed
    /// runner. The caller must install the managed runner via
    /// [`DeckRuntime::activate_managed`] before spawning the engine.
    ///
    /// # Errors
    ///
    /// Returns a bounded message if the state does not compile.
    pub fn prepare_initial(&self, state: &ProfilesState) -> Result<PreparedDeck, String> {
        let compiled = self.compile(state)?;
        self.materialize(compiled)
    }

    /// Make a prepared managed runner active (used during startup and after a
    /// successful registry swap).
    pub fn activate_managed(&self, prepared: &PreparedDeck) {
        *self
            .managed
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Arc::clone(&prepared.managed);
    }

    /// Validator hook: compile and validate a complete next state **without
    /// writing inline scripts or installing anything**.
    ///
    /// # Errors
    ///
    /// Returns the compiler's bounded message; the mutation is rejected.
    pub fn validate(&self, state: &ProfilesState) -> Result<(), String> {
        self.compile(state).map(|_| ())
    }

    /// Compile, materialize inline scripts, replace the engine registry (which
    /// broadcasts `CatalogChanged`), then activate the managed runner and clean
    /// up stale script files. The registry swap happens first so a failed swap
    /// leaves both the engine catalog and the managed runner on the old state.
    ///
    /// # Errors
    ///
    /// Returns a message if compilation, file materialization, or the engine
    /// swap fails.
    pub async fn install(&self, state: &ProfilesState) -> Result<(), String> {
        let compiled = self.compile(state)?;
        let prepared = self.materialize(compiled)?;
        let engine = self.engine.get().ok_or_else(|| {
            "the action engine is not started; custom actions were not installed".to_owned()
        })?;
        engine
            .replace_registry(Arc::clone(&prepared.registry))
            .await
            .map_err(|error| format!("could not apply custom actions: {error}"))?;
        self.activate_managed(&prepared);
        self.cleanup_stale_files(&prepared.script_files);
        Ok(())
    }

    /// Write already-compiled inline scripts atomically and return the ready
    /// runtime view. Validation never calls this; only initial startup and a
    /// committed install do.
    fn materialize(&self, compiled: CompiledDeck) -> Result<PreparedDeck, String> {
        for (file, code) in compiled
            .script_files
            .iter()
            .zip(compiled.script_sources.iter())
        {
            let path = self.scripts_dir.join(file);
            write_atomic(&path, code.as_bytes(), true).map_err(|error| {
                format!("could not store inline script {}: {error}", path.display())
            })?;
        }
        Ok(PreparedDeck {
            registry: compiled.registry,
            managed: compiled.managed,
            script_files: compiled.script_files,
        })
    }

    #[allow(clippy::too_many_lines)] // one linear pass compiling every custom action/step in source order
    fn compile(&self, state: &ProfilesState) -> Result<CompiledDeck, String> {
        validate_custom_actions(&state.custom_actions)
            .map_err(|error| format!("invalid custom actions: {error}"))?;
        let mut compiled_steps = Vec::with_capacity(state.custom_actions.len());
        let mut script_defs: Vec<ScriptDef> = Vec::new();
        let mut script_files: Vec<String> = Vec::new();
        let mut script_sources: Vec<String> = Vec::new();
        let mut managed_ids = HashSet::new();
        // Inline sh/bash actions open a visible console window on Windows.
        let mut shell_titles: HashMap<ScriptId, String> = HashMap::new();

        for (action_index, action) in state.custom_actions.iter().enumerate() {
            let mut steps = Vec::with_capacity(action.steps.len());
            for (step_index, step) in action.steps.iter().enumerate() {
                let step_number = step_index + 1;
                // App-authored step delays are **wait-before** delays: a 5 s delay
                // on a Mute hotkey waits 5 s, then sends Mute. Config-defined
                // actions keep their documented after-step `delay_ms` semantics.
                if !matches!(step, CustomActionStep::Wait { .. }) {
                    let wait_before = step.delay_ms();
                    if wait_before > 0 {
                        steps.push(ActionStep::Wait {
                            ms: wait_before,
                            style: WaitStyle::Number,
                        });
                    }
                }
                match step {
                    CustomActionStep::Script {
                        language,
                        code,
                        timeout_ms,
                        delay_ms: _,
                    } => {
                        let id_text = format!("sdinline.a{action_index}.s{step_index}");
                        let script_id = ScriptId::new(id_text.clone()).map_err(|error| {
                            format!(
                                "action \"{}\" step {step_number}: invalid generated script id: {error}",
                                action.id
                            )
                        })?;
                        if self.config_script_ids.contains(&script_id)
                            || !managed_ids.insert(script_id.clone())
                        {
                            return Err(format!(
                                "action \"{}\" step {step_number}: generated inline script id collides with an existing script",
                                action.id
                            ));
                        }
                        let file = format!("{id_text}.{}", language.extension());
                        script_defs.push(ScriptDef {
                            id: script_id.clone(),
                            display_name: Some(format!("{} (inline)", action.name)),
                            runner: runner_kind(*language),
                            path: file.clone(),
                            args: Vec::new(),
                            timeout_ms: *timeout_ms,
                            env: BTreeMap::new(),
                            preflight: Vec::new(),
                        });
                        script_files.push(file);
                        script_sources.push(code.clone());
                        if matches!(language, ScriptLanguage::Sh | ScriptLanguage::Bash) {
                            shell_titles.insert(script_id.clone(), action.name.to_string());
                        }
                        steps.push(ActionStep::Script {
                            script: script_id,
                            delay_ms: 0,
                        });
                    }
                    CustomActionStep::Hotkey { key, delay_ms: _ } => {
                        let chord = KeyChord::from_str(key).map_err(|error| {
                            format!(
                                "action \"{}\" step {step_number}: invalid hotkey \"{key}\": {error}",
                                action.id
                            )
                        })?;
                        steps.push(ActionStep::Macro {
                            ops: vec![MacroOp::KeyTap {
                                key: chord,
                                delay_ms: 0,
                            }],
                            delay_ms: 0,
                        });
                    }
                    CustomActionStep::Text { text, delay_ms: _ } => {
                        steps.push(ActionStep::Macro {
                            ops: vec![MacroOp::Text {
                                text: text.clone(),
                                delay_ms: 0,
                            }],
                            delay_ms: 0,
                        });
                    }
                    CustomActionStep::OpenUrl { url, delay_ms: _ } => {
                        steps.push(ActionStep::OpenUrl {
                            url: url.clone(),
                            delay_ms: 0,
                        });
                    }
                    CustomActionStep::Launch {
                        target,
                        args,
                        delay_ms: _,
                    } => {
                        steps.push(ActionStep::Launch {
                            target: target.clone(),
                            args: args.clone(),
                            delay_ms: 0,
                        });
                    }
                    CustomActionStep::Wait { ms, style } => {
                        steps.push(ActionStep::Wait {
                            ms: *ms,
                            style: *style,
                        });
                    }
                    CustomActionStep::Folder { profile_id } => {
                        if !state
                            .profiles
                            .iter()
                            .any(|profile| profile.id == *profile_id)
                        {
                            return Err(format!(
                                "action \"{}\" step {step_number}: folder target profile {profile_id} does not exist",
                                action.id
                            ));
                        }
                        // Navigation-only: clients open the folder page instead
                        // of sending Execute. If executed directly, it is a no-op.
                        steps.push(ActionStep::Wait {
                            ms: 0,
                            style: WaitStyle::None,
                        });
                    }
                    CustomActionStep::SwitchProfile {
                        profile_id,
                        delay_ms: _,
                    } => {
                        if !state
                            .profiles
                            .iter()
                            .any(|profile| profile.id == *profile_id)
                        {
                            return Err(format!(
                                "action \"{}\" step {step_number}: switch-profile target {profile_id} does not exist",
                                action.id
                            ));
                        }
                        steps.push(ActionStep::SwitchProfile {
                            profile_id: *profile_id,
                            delay_ms: 0,
                        });
                    }
                }
            }
            compiled_steps.push(ActionDef {
                id: action.id.clone(),
                name: action.name.clone(),
                description: action.description.clone(),
                icon: action.icon,
                color: action.color.clone(),
                feedback: action.feedback,
                initial_active: action.initial_active,
                concurrency: action.concurrency,
                repeat_after_ms: action.repeat_after_ms,
                enabled: true,
                steps,
            });
        }

        let mut known_scripts = self.config_script_ids.clone();
        known_scripts.extend(managed_ids.iter().cloned());
        let definitions: Vec<ActionDef> = self
            .config_actions
            .iter()
            .cloned()
            .chain(compiled_steps)
            .collect();
        let registry = ActionRegistry::new(definitions, known_scripts)
            .map_err(|error| format!("invalid custom actions: {error}"))?;

        // Also validate switch-profile targets in config-defined actions.
        for definition in registry.definitions() {
            for (index, step) in definition.steps.iter().enumerate() {
                if let ActionStep::SwitchProfile { profile_id, .. } = step
                    && !state
                        .profiles
                        .iter()
                        .any(|profile| profile.id == *profile_id)
                {
                    return Err(format!(
                        "action \"{}\" step {}: switch-profile target {profile_id} does not exist",
                        definition.id,
                        index + 1
                    ));
                }
            }
        }

        // Build the managed runner once; this validates the runner config and
        // script definitions without writing any files.
        let runner = build_runner(&self.runner_config, &self.scripts_dir, script_defs)?;
        let managed = Arc::new(ManagedScripts::new(
            Arc::new(runner),
            managed_ids,
            shell_titles,
        ));
        Ok(CompiledDeck {
            registry: Arc::new(registry),
            managed,
            script_files,
            script_sources,
        })
    }

    fn cleanup_stale_files(&self, active: &[String]) {
        let keep: HashSet<&str> = active.iter().map(String::as_str).collect();
        let Ok(entries) = fs::read_dir(&self.scripts_dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if name.starts_with("sdinline.") && !keep.contains(name) {
                let path = entry.path();
                if let Err(error) = fs::remove_file(&path) {
                    tracing::warn!(path = %path.display(), %error, "could not remove stale inline script");
                }
            }
        }
    }
}

fn runner_kind(language: ScriptLanguage) -> ScriptRunnerKind {
    match language {
        ScriptLanguage::Python => ScriptRunnerKind::Python,
        ScriptLanguage::Powershell => ScriptRunnerKind::Powershell,
        ScriptLanguage::Sh => ScriptRunnerKind::Sh,
        ScriptLanguage::Bash => ScriptRunnerKind::Bash,
        ScriptLanguage::Pwsh => ScriptRunnerKind::Pwsh,
    }
}

/// Build a managed script runner rooted at the managed script directory, using
/// the server's timeout/output/interpreter settings.
fn build_runner(
    base: &RunnerConfig,
    scripts_dir: &Path,
    scripts: Vec<ScriptDef>,
) -> Result<ScriptRunner, String> {
    let mut config = base.clone();
    config.script_root = scripts_dir.to_path_buf();
    ScriptRunner::new(config, scripts_dir, scripts)
        .map_err(|error| format!("inline script runner is invalid: {error}"))
}

/// Path of the managed inline-script directory inside a server data dir.
#[must_use]
pub fn custom_scripts_dir(data_dir: &Path) -> PathBuf {
    data_dir.join(CUSTOM_SCRIPTS_DIR)
}
