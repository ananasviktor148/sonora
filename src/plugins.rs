//! Cross-platform Custom Plugin System for Sonora (Windows Desktop & Android).
//!
//! Supports self-contained plugin folders (`<plugins_dir>/<plugin-id>/manifest.json`) with:
//! - **Declarative 64-bit DSP Graph Plugins** (`runtime: "graph"`) — real-time biquads,
//!   tube/tape harmonic saturation, Mid/Side stereo width, Haas/studio delay, bus compressor,
//!   DC blocker, and dry/wet mix on both Windows & Android.
//! - **Native C-ABI DSP Plugins** (`runtime: "native"`) — dynamic `.dll` (Windows) or `.so`
//!   (Android/Unix) libraries exposing the `SONORA_PLUGIN_API_VERSION = 1` C interface.
//! - **App Extension Plugins** (`kind: "extension"` or `"hybrid"`) — custom HTTP lyrics
//!   providers, playback event hooks (`now_playing` overlay file, JSON webhooks, desktop
//!   command hooks), and non-destructive metadata cleanup rules.

use std::collections::{BTreeMap, VecDeque};
use std::f64::consts::PI;
use std::ffi::c_void;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::config::AppConfig;

pub const SONORA_PLUGIN_API_VERSION: u32 = 1;
const MAX_HOOK_LOGS: usize = 32;

// ── Manifest Schema ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PluginKind {
    #[default]
    Dsp,
    Extension,
    Hybrid,
}

impl PluginKind {
    pub fn badge(self) -> &'static str {
        match self {
            Self::Dsp => "DSP",
            Self::Extension => "EXT",
            Self::Hybrid => "DSP + EXT",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DspRuntime {
    #[default]
    Graph,
    Native,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginParamSpec {
    pub id: String,
    pub label: String,
    pub unit: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub step: f32,
}

impl Default for PluginParamSpec {
    fn default() -> Self {
        Self {
            id: "amount".into(),
            label: "Amount".into(),
            unit: "%".into(),
            min: 0.0,
            max: 100.0,
            default: 50.0,
            step: 1.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BiquadKind {
    LowPass,
    HighPass,
    BandPass,
    Notch,
    #[default]
    Peaking,
    LowShelf,
    HighShelf,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum DspStageSpec {
    Gain {
        #[serde(default)]
        gain_db: f32,
        #[serde(default)]
        gain_param: Option<String>,
    },
    Biquad {
        #[serde(default)]
        filter: BiquadKind,
        #[serde(default = "default_freq_hz")]
        freq_hz: f32,
        #[serde(default = "default_q")]
        q: f32,
        #[serde(default)]
        gain_db: f32,
        #[serde(default)]
        freq_param: Option<String>,
        #[serde(default)]
        q_param: Option<String>,
        #[serde(default)]
        gain_param: Option<String>,
    },
    TubeSaturate {
        #[serde(default = "default_drive")]
        drive: f32,
        #[serde(default = "default_asymmetry")]
        asymmetry: f32,
        #[serde(default)]
        drive_param: Option<String>,
    },
    TapeSaturate {
        #[serde(default = "default_drive")]
        drive: f32,
        #[serde(default)]
        drive_param: Option<String>,
    },
    StereoWidth {
        #[serde(default = "default_width")]
        width: f32,
        #[serde(default)]
        width_param: Option<String>,
    },
    Compressor {
        #[serde(default = "default_threshold_db")]
        threshold_db: f32,
        #[serde(default = "default_ratio")]
        ratio: f32,
        #[serde(default = "default_attack_ms")]
        attack_ms: f32,
        #[serde(default = "default_release_ms")]
        release_ms: f32,
        #[serde(default)]
        makeup_db: f32,
        #[serde(default)]
        threshold_param: Option<String>,
        #[serde(default)]
        ratio_param: Option<String>,
        #[serde(default)]
        makeup_param: Option<String>,
    },
    Delay {
        #[serde(default = "default_delay_ms")]
        delay_ms: f32,
        #[serde(default = "default_feedback")]
        feedback: f32,
        #[serde(default = "default_mix")]
        mix: f32,
        #[serde(default)]
        delay_param: Option<String>,
        #[serde(default)]
        mix_param: Option<String>,
    },
    DcBlock,
    DryWet {
        #[serde(default = "default_mix")]
        mix: f32,
        #[serde(default)]
        mix_param: Option<String>,
    },
}

fn default_freq_hz() -> f32 {
    1000.0
}
fn default_q() -> f32 {
    0.707
}
fn default_drive() -> f32 {
    25.0
}
fn default_asymmetry() -> f32 {
    0.15
}
fn default_width() -> f32 {
    100.0
}
fn default_threshold_db() -> f32 {
    -14.0
}
fn default_ratio() -> f32 {
    2.5
}
fn default_attack_ms() -> f32 {
    12.0
}
fn default_release_ms() -> f32 {
    120.0
}
fn default_delay_ms() -> f32 {
    12.0
}
fn default_feedback() -> f32 {
    0.0
}
fn default_mix() -> f32 {
    50.0
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DspPluginSpec {
    pub runtime: DspRuntime,
    /// Relative path to native `.dll` (Windows) or `.so` (Android/Unix) when `runtime == Native`.
    pub entry: Option<String>,
    /// Declarative DSP stages when `runtime == Graph`.
    pub stages: Vec<DspStageSpec>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LyricsProviderSpec {
    /// URL template supporting `{artist}`, `{title}`, `{album}`, `{duration}`.
    pub url_template: String,
    /// JSON field for time-synced LRC text (default: `"syncedLyrics"`).
    pub synced_field: String,
    /// JSON field for plain lyrics text (default: `"plainLyrics"`).
    pub plain_field: String,
    /// Optional HTTP request headers.
    pub headers: BTreeMap<String, String>,
}

impl Default for LyricsProviderSpec {
    fn default() -> Self {
        Self {
            url_template: String::new(),
            synced_field: "syncedLyrics".into(),
            plain_field: "plainLyrics".into(),
            headers: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct MetadataRule {
    /// `"title"`, `"artist"`, or `"album"`.
    pub field: String,
    pub find: String,
    pub replace: String,
    pub case_insensitive: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct HookSpec {
    /// Optional HTTP endpoint that receives JSON POST payloads on track change / pause / stop.
    pub webhook_url: Option<String>,
    /// Optional path (relative to plugin folder or absolute) written on track change (e.g. OBS overlay).
    pub now_playing_file: Option<String>,
    /// Template for `now_playing_file`, supporting `{title}`, `{artist}`, `{album}`, `{format}`, `{rate}`, `{event}`.
    pub now_playing_template: Option<String>,
    /// Optional desktop executable/script invoked asynchronously on playback events.
    pub command: Option<String>,
    #[serde(default)]
    pub command_args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ExtensionSpec {
    pub lyrics_provider: Option<LyricsProviderSpec>,
    pub hooks: Option<HookSpec>,
    pub metadata_rules: Vec<MetadataRule>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub kind: PluginKind,
    pub parameters: Vec<PluginParamSpec>,
    pub dsp: Option<DspPluginSpec>,
    pub extension: Option<ExtensionSpec>,
}

impl Default for PluginManifest {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: "Untitled Plugin".into(),
            version: "1.0.0".into(),
            author: "Custom Author".into(),
            description: String::new(),
            kind: PluginKind::Dsp,
            parameters: Vec::new(),
            dsp: None,
            extension: None,
        }
    }
}

impl PluginManifest {
    pub fn validate(&self) -> Result<(), String> {
        let id = self.id.trim();
        if id.is_empty() {
            return Err("manifest.id must not be empty".into());
        }
        if !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err("manifest.id may only contain ASCII letters, digits, '-' or '_'".into());
        }
        if self.name.trim().is_empty() {
            return Err("manifest.name must not be empty".into());
        }
        if let Some(ref dsp) = self.dsp {
            match dsp.runtime {
                DspRuntime::Graph => {
                    if dsp.stages.is_empty() {
                        return Err("DSP graph plugin must define at least one stage".into());
                    }
                }
                DspRuntime::Native => {
                    let entry = dsp.entry.as_deref().unwrap_or("").trim();
                    if entry.is_empty() {
                        return Err("Native DSP plugin must specify dsp.entry library path".into());
                    }
                    if !relative_plugin_path_is_lexically_safe(entry) {
                        return Err(
                            "Native dsp.entry must be a relative path inside the plugin folder"
                                .into(),
                        );
                    }
                }
            }
        }
        if let Some(ref ext) = self.extension {
            if let Some(ref hooks) = ext.hooks {
                if let Some(ref file) = hooks.now_playing_file {
                    let trimmed = file.trim();
                    if !trimmed.is_empty() && !relative_plugin_path_is_lexically_safe(trimmed) {
                        return Err(
                            "hooks.now_playing_file must be a relative path inside the plugin folder"
                                .into(),
                        );
                    }
                }
                if let Some(ref url) = hooks.webhook_url {
                    let trimmed = url.trim();
                    if !trimmed.is_empty() && !is_https_webhook_url(trimmed) {
                        return Err("hooks.webhook_url must use https://".into());
                    }
                }
            }
        }
        for p in &self.parameters {
            if p.id.trim().is_empty() {
                return Err("Every parameter must have a non-empty id".into());
            }
            if !p.min.is_finite() || !p.max.is_finite() || p.max <= p.min {
                return Err(format!("Parameter '{}' has invalid min/max range", p.id));
            }
        }
        Ok(())
    }

    pub fn has_dsp(&self) -> bool {
        self.dsp.is_some()
    }

    pub fn has_extension(&self) -> bool {
        self.extension.as_ref().is_some_and(|e| {
            e.lyrics_provider
                .as_ref()
                .is_some_and(|l| !l.url_template.trim().is_empty())
                || e.hooks.as_ref().is_some_and(|h| {
                    h.webhook_url
                        .as_deref()
                        .is_some_and(|s| !s.trim().is_empty())
                        || h.now_playing_file
                            .as_deref()
                            .is_some_and(|s| !s.trim().is_empty())
                        || h.command.as_deref().is_some_and(|s| !s.trim().is_empty())
                })
                || !e.metadata_rules.is_empty()
        })
    }

    /// Native libraries, command hooks, and webhooks can affect the host beyond audio DSP.
    pub fn requires_privileged_consent(&self) -> bool {
        let native = self
            .dsp
            .as_ref()
            .is_some_and(|d| d.runtime == DspRuntime::Native);
        let hooks = self.extension.as_ref().and_then(|e| e.hooks.as_ref());
        let command = hooks
            .and_then(|h| h.command.as_deref())
            .is_some_and(|s| !s.trim().is_empty());
        let webhook = hooks
            .and_then(|h| h.webhook_url.as_deref())
            .is_some_and(|s| !s.trim().is_empty());
        native || command || webhook
    }

    /// Stable fingerprint of privileged capabilities. Consent is re-requested when this changes.
    pub fn capability_fingerprint(&self) -> String {
        let mut parts = Vec::new();
        if let Some(ref dsp) = self.dsp {
            if dsp.runtime == DspRuntime::Native {
                parts.push(format!(
                    "native:{}",
                    dsp.entry.as_deref().unwrap_or("").trim()
                ));
            }
        }
        if let Some(hooks) = self.extension.as_ref().and_then(|e| e.hooks.as_ref()) {
            if let Some(cmd) = hooks
                .command
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                parts.push(format!("command:{} {:?}", cmd, hooks.command_args));
            }
            if let Some(url) = hooks
                .webhook_url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                parts.push(format!("webhook:{}", url));
            }
        }
        parts.join("|")
    }

    pub fn consent_explanation(&self) -> String {
        let mut lines = vec![format!(
            "Enable \"{}\"? This plugin requests extra capabilities:",
            self.name.trim()
        )];
        if self
            .dsp
            .as_ref()
            .is_some_and(|d| d.runtime == DspRuntime::Native)
        {
            lines.push("• Load native code from the plugin folder into the Sonora process.".into());
        }
        if let Some(hooks) = self.extension.as_ref().and_then(|e| e.hooks.as_ref()) {
            if hooks
                .command
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
            {
                lines.push("• Run a desktop command on playback events (hooks.command).".into());
            }
            if let Some(url) = hooks
                .webhook_url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                lines.push(format!(
                    "• Send playback metadata, including the local file path, to {}.",
                    url
                ));
            }
        }
        lines.push(
            "Sonora will remember this choice until the plugin's capabilities change.".into(),
        );
        lines.join("\n")
    }

    /// Folder-aware checks that catch `..` and symlink escapes after the plugin is on disk.
    pub fn validate_in_folder(&self, folder: &Path) -> Result<(), String> {
        self.validate()?;
        if let Some(ref dsp) = self.dsp {
            if dsp.runtime == DspRuntime::Native {
                if let Some(ref entry) = dsp.entry {
                    confine_plugin_path(folder, entry, PathConfineMode::ExistingOrLexical)?;
                }
            }
        }
        if let Some(file) = self
            .extension
            .as_ref()
            .and_then(|e| e.hooks.as_ref())
            .and_then(|h| h.now_playing_file.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            confine_plugin_path(folder, file, PathConfineMode::Write)?;
        }
        Ok(())
    }
}

// ── Persisted User Plugin Configuration (inside AppConfig) ───────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PluginUserEntry {
    pub enabled: bool,
    pub params: BTreeMap<String, f32>,
    /// Capability fingerprint the user consented to. Empty if never consented.
    #[serde(default)]
    pub consented_capabilities: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PluginConfig {
    /// Ordered list of plugin IDs defining DSP processing order.
    pub order: Vec<String>,
    /// Per-plugin enabled flag and parameter overrides.
    pub states: BTreeMap<String, PluginUserEntry>,
}

impl PluginConfig {
    pub fn is_enabled(&self, id: &str) -> bool {
        self.states.get(id).map(|e| e.enabled).unwrap_or(false)
    }

    pub fn set_enabled(&mut self, id: &str, enabled: bool) {
        self.ensure_in_order(id);
        self.states.entry(id.to_string()).or_default().enabled = enabled;
    }

    pub fn consented_capabilities(&self, id: &str) -> Option<&str> {
        self.states
            .get(id)
            .and_then(|e| e.consented_capabilities.as_deref())
            .filter(|s| !s.is_empty())
    }

    pub fn has_consent_for(&self, id: &str, fingerprint: &str) -> bool {
        if fingerprint.is_empty() {
            return true;
        }
        self.consented_capabilities(id) == Some(fingerprint)
    }

    pub fn record_consent(&mut self, id: &str, fingerprint: &str) {
        self.ensure_in_order(id);
        self.states
            .entry(id.to_string())
            .or_default()
            .consented_capabilities = Some(fingerprint.to_string());
    }

    pub fn is_effectively_enabled(&self, plugin: &LoadedPlugin) -> bool {
        if plugin.error.is_some() || !self.is_enabled(&plugin.manifest.id) {
            return false;
        }
        if plugin.manifest.requires_privileged_consent() {
            self.has_consent_for(
                &plugin.manifest.id,
                &plugin.manifest.capability_fingerprint(),
            )
        } else {
            true
        }
    }

    pub fn param_value(&self, id: &str, param: &PluginParamSpec) -> f32 {
        self.states
            .get(id)
            .and_then(|e| e.params.get(&param.id).copied())
            .unwrap_or(param.default)
            .clamp(param.min, param.max)
    }

    pub fn set_param(&mut self, id: &str, param_id: &str, value: f32) {
        self.ensure_in_order(id);
        self.states
            .entry(id.to_string())
            .or_default()
            .params
            .insert(param_id.to_string(), value);
    }

    pub fn reset_params(&mut self, id: &str) {
        if let Some(entry) = self.states.get_mut(id) {
            entry.params.clear();
        }
    }

    pub fn ensure_in_order(&mut self, id: &str) {
        if !self.order.iter().any(|x| x == id) {
            self.order.push(id.to_string());
        }
    }

    pub fn move_plugin(&mut self, id: &str, direction: i32) {
        self.ensure_in_order(id);
        let Some(pos) = self.order.iter().position(|x| x == id) else {
            return;
        };
        if direction < 0 && pos > 0 {
            self.order.swap(pos, pos - 1);
        } else if direction > 0 && pos + 1 < self.order.len() {
            self.order.swap(pos, pos + 1);
        }
    }

    pub fn remove_plugin(&mut self, id: &str) {
        self.order.retain(|x| x != id);
        self.states.remove(id);
    }
}

// ── Loaded Plugin Registry & UI Snapshot ─────────────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct LoadedPlugin {
    pub manifest: PluginManifest,
    pub folder: PathBuf,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PluginUiEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
    pub kind: PluginKind,
    pub has_dsp: bool,
    pub dsp_runtime: Option<DspRuntime>,
    pub has_extension: bool,
    pub enabled: bool,
    pub error: Option<String>,
    pub folder: String,
    pub parameters: Vec<PluginParamUi>,
    pub capabilities_summary: String,
    pub requires_consent: bool,
    pub consent_ok: bool,
    pub consent_explanation: String,
    pub capability_fingerprint: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PluginParamUi {
    pub id: String,
    pub label: String,
    pub unit: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub step: f32,
    pub value: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct PluginsUiSnapshot {
    pub plugins_dir: String,
    pub active_dsp_count: usize,
    pub active_ext_count: usize,
    pub plugins: Vec<PluginUiEntry>,
    pub hook_logs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct PlaybackEventPayload {
    pub event: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub format: String,
    pub sample_rate: u32,
    pub duration: f64,
    pub file_path: String,
}

pub struct PluginRegistry {
    plugins_dir: PathBuf,
    plugins: Vec<LoadedPlugin>,
    hook_logs: Arc<Mutex<VecDeque<String>>>,
}

impl PluginRegistry {
    pub fn load_default() -> Self {
        Self::load_from_dir(AppConfig::plugins_dir())
    }

    pub fn load_from_dir(dir: PathBuf) -> Self {
        let mut reg = Self {
            plugins_dir: dir,
            plugins: Vec::new(),
            hook_logs: Arc::new(Mutex::new(VecDeque::with_capacity(MAX_HOOK_LOGS))),
        };
        reg.reload();
        reg
    }

    pub fn plugins_dir(&self) -> &Path {
        &self.plugins_dir
    }

    pub fn plugins(&self) -> &[LoadedPlugin] {
        &self.plugins
    }

    pub fn hook_logs(&self) -> Vec<String> {
        self.hook_logs
            .lock()
            .map(|q| q.iter().cloned().collect())
            .unwrap_or_default()
    }

    fn push_log(logs: &Arc<Mutex<VecDeque<String>>>, line: String) {
        if let Ok(mut q) = logs.lock() {
            if q.len() >= MAX_HOOK_LOGS {
                q.pop_front();
            }
            q.push_back(line);
        }
    }

    /// Scan `plugins_dir` for `<folder>/manifest.json` plugins.
    pub fn reload(&mut self) {
        self.plugins.clear();
        let _ = fs::create_dir_all(&self.plugins_dir);
        let Ok(entries) = fs::read_dir(&self.plugins_dir) else {
            return;
        };

        let mut dirs: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();

        for folder in dirs {
            let manifest_path = folder.join("manifest.json");
            if !manifest_path.is_file() {
                continue;
            }
            let fallback_id = folder
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("invalid-plugin")
                .to_string();

            match fs::read_to_string(&manifest_path) {
                Ok(raw) => match serde_json::from_str::<PluginManifest>(&raw) {
                    Ok(mut manifest) => {
                        if manifest.id.trim().is_empty() {
                            manifest.id = fallback_id;
                        }
                        let err = manifest.validate_in_folder(&folder).err();
                        self.plugins.push(LoadedPlugin {
                            manifest,
                            folder,
                            error: err,
                        });
                    }
                    Err(e) => {
                        self.plugins.push(LoadedPlugin {
                            manifest: PluginManifest {
                                id: fallback_id.clone(),
                                name: fallback_id,
                                description: "Failed to parse manifest.json".into(),
                                ..Default::default()
                            },
                            folder,
                            error: Some(format!("JSON parse error: {}", e)),
                        });
                    }
                },
                Err(e) => {
                    self.plugins.push(LoadedPlugin {
                        manifest: PluginManifest {
                            id: fallback_id.clone(),
                            name: fallback_id,
                            ..Default::default()
                        },
                        folder,
                        error: Some(format!("Read error: {}", e)),
                    });
                }
            }
        }
    }

    /// Return loaded plugins ordered according to `cfg.order` (followed by any newly discovered ones).
    pub fn ordered_plugins(&self, cfg: &PluginConfig) -> Vec<&LoadedPlugin> {
        let mut out = Vec::with_capacity(self.plugins.len());
        for id in &cfg.order {
            if let Some(p) = self.plugins.iter().find(|p| p.manifest.id == *id) {
                out.push(p);
            }
        }
        for p in &self.plugins {
            if !out.iter().any(|x| x.manifest.id == p.manifest.id) {
                out.push(p);
            }
        }
        out
    }

    pub fn active_dsp_names(&self, cfg: &PluginConfig) -> Vec<String> {
        self.ordered_plugins(cfg)
            .into_iter()
            .filter(|p| p.manifest.has_dsp() && cfg.is_effectively_enabled(p))
            .map(|p| p.manifest.name.clone())
            .collect()
    }

    pub fn ui_snapshot(&self, cfg: &PluginConfig) -> PluginsUiSnapshot {
        let ordered = self.ordered_plugins(cfg);
        let mut active_dsp_count = 0usize;
        let mut active_ext_count = 0usize;
        let mut entries = Vec::with_capacity(ordered.len());

        for p in ordered {
            let enabled = cfg.is_effectively_enabled(p);
            if enabled && p.manifest.has_dsp() {
                active_dsp_count += 1;
            }
            if enabled && p.manifest.has_extension() {
                active_ext_count += 1;
            }

            let mut caps = Vec::new();
            if let Some(ref dsp) = p.manifest.dsp {
                match dsp.runtime {
                    DspRuntime::Graph => {
                        caps.push(format!("DSP GRAPH ({} STAGES)", dsp.stages.len()))
                    }
                    DspRuntime::Native => caps.push(format!(
                        "NATIVE LIB ({})",
                        dsp.entry.as_deref().unwrap_or("lib")
                    )),
                }
            }
            if let Some(ref ext) = p.manifest.extension {
                if ext
                    .lyrics_provider
                    .as_ref()
                    .is_some_and(|l| !l.url_template.trim().is_empty())
                {
                    caps.push("LYRICS PROVIDER".into());
                }
                if let Some(ref h) = ext.hooks {
                    if h.now_playing_file
                        .as_deref()
                        .is_some_and(|s| !s.trim().is_empty())
                    {
                        caps.push("NOW-PLAYING FILE".into());
                    }
                    if h.webhook_url
                        .as_deref()
                        .is_some_and(|s| !s.trim().is_empty())
                    {
                        caps.push("WEBHOOK".into());
                    }
                    if h.command.as_deref().is_some_and(|s| !s.trim().is_empty()) {
                        caps.push("CLI HOOK".into());
                    }
                }
                if !ext.metadata_rules.is_empty() {
                    caps.push(format!("{} META RULES", ext.metadata_rules.len()));
                }
            }

            let params = p
                .manifest
                .parameters
                .iter()
                .map(|spec| PluginParamUi {
                    id: spec.id.clone(),
                    label: spec.label.clone(),
                    unit: spec.unit.clone(),
                    min: spec.min,
                    max: spec.max,
                    default: spec.default,
                    step: spec.step,
                    value: cfg.param_value(&p.manifest.id, spec),
                })
                .collect();

            entries.push(PluginUiEntry {
                id: p.manifest.id.clone(),
                name: p.manifest.name.clone(),
                version: p.manifest.version.clone(),
                author: p.manifest.author.clone(),
                description: p.manifest.description.clone(),
                kind: p.manifest.kind,
                has_dsp: p.manifest.has_dsp(),
                dsp_runtime: p.manifest.dsp.as_ref().map(|d| d.runtime),
                has_extension: p.manifest.has_extension(),
                enabled,
                error: p.error.clone(),
                folder: p.folder.to_string_lossy().into_owned(),
                parameters: params,
                capabilities_summary: if caps.is_empty() {
                    "MANIFEST ONLY".into()
                } else {
                    caps.join(" · ")
                },
                requires_consent: p.manifest.requires_privileged_consent(),
                consent_ok: cfg
                    .has_consent_for(&p.manifest.id, &p.manifest.capability_fingerprint()),
                consent_explanation: p.manifest.consent_explanation(),
                capability_fingerprint: p.manifest.capability_fingerprint(),
            });
        }

        PluginsUiSnapshot {
            plugins_dir: self.plugins_dir.to_string_lossy().into_owned(),
            active_dsp_count,
            active_ext_count,
            plugins: entries,
            hook_logs: self.hook_logs(),
        }
    }

    /// Install 3 curated editable Studio Pack plugins into `plugins_dir`.
    pub fn install_starter_plugins(&mut self) -> usize {
        let _ = fs::create_dir_all(&self.plugins_dir);
        let starters = starter_plugin_manifests();
        let mut installed = 0usize;
        for manifest in starters {
            let folder = self.plugins_dir.join(&manifest.id);
            let manifest_path = folder.join("manifest.json");
            if manifest_path.exists() {
                continue;
            }
            if fs::create_dir_all(&folder).is_ok() {
                if let Ok(json) = serde_json::to_string_pretty(&manifest) {
                    if fs::write(&manifest_path, json).is_ok() {
                        installed += 1;
                    }
                }
            }
        }
        self.reload();
        installed
    }

    /// Scaffold a new editable custom plugin folder and return its path.
    pub fn scaffold_new_plugin(&mut self, name: &str, kind: PluginKind) -> Result<PathBuf, String> {
        let slug = slugify_id(name);
        if slug.is_empty() {
            return Err("Plugin name must contain at least one alphanumeric character".into());
        }
        let folder = self.plugins_dir.join(&slug);
        if folder.join("manifest.json").exists() {
            return Err(format!("Plugin '{}' already exists", slug));
        }

        let manifest = match kind {
            PluginKind::Dsp => PluginManifest {
                id: slug,
                name: name.trim().to_string(),
                version: "1.0.0".into(),
                author: "Custom".into(),
                description: "Custom 64-bit DSP graph plugin. Edit manifest.json and click Reload."
                    .into(),
                kind: PluginKind::Dsp,
                parameters: vec![
                    PluginParamSpec {
                        id: "gain".into(),
                        label: "Output Trim".into(),
                        unit: "dB".into(),
                        min: -12.0,
                        max: 12.0,
                        default: 0.0,
                        step: 0.5,
                    },
                    PluginParamSpec {
                        id: "width".into(),
                        label: "Stereo Width".into(),
                        unit: "%".into(),
                        min: 0.0,
                        max: 180.0,
                        default: 100.0,
                        step: 1.0,
                    },
                ],
                dsp: Some(DspPluginSpec {
                    runtime: DspRuntime::Graph,
                    entry: None,
                    stages: vec![
                        DspStageSpec::StereoWidth {
                            width: 100.0,
                            width_param: Some("width".into()),
                        },
                        DspStageSpec::Gain {
                            gain_db: 0.0,
                            gain_param: Some("gain".into()),
                        },
                    ],
                }),
                extension: None,
            },
            PluginKind::Extension => PluginManifest {
                id: slug,
                name: name.trim().to_string(),
                version: "1.0.0".into(),
                author: "Custom".into(),
                description:
                    "Custom Sonora extension plugin with now-playing overlay & optional webhook."
                        .into(),
                kind: PluginKind::Extension,
                parameters: Vec::new(),
                dsp: None,
                extension: Some(ExtensionSpec {
                    lyrics_provider: None,
                    hooks: Some(HookSpec {
                        webhook_url: None,
                        now_playing_file: Some("now_playing.txt".into()),
                        now_playing_template: Some("{artist} — {title} [{format} · {rate}]".into()),
                        command: None,
                        command_args: Vec::new(),
                    }),
                    metadata_rules: Vec::new(),
                }),
            },
            PluginKind::Hybrid => PluginManifest {
                id: slug,
                name: name.trim().to_string(),
                version: "1.0.0".into(),
                author: "Custom".into(),
                description: "Hybrid DSP + Extension plugin template.".into(),
                kind: PluginKind::Hybrid,
                parameters: vec![PluginParamSpec {
                    id: "drive".into(),
                    label: "Warmth Drive".into(),
                    unit: "%".into(),
                    min: 0.0,
                    max: 100.0,
                    default: 20.0,
                    step: 1.0,
                }],
                dsp: Some(DspPluginSpec {
                    runtime: DspRuntime::Graph,
                    entry: None,
                    stages: vec![DspStageSpec::TubeSaturate {
                        drive: 20.0,
                        asymmetry: 0.12,
                        drive_param: Some("drive".into()),
                    }],
                }),
                extension: Some(ExtensionSpec {
                    lyrics_provider: None,
                    hooks: Some(HookSpec {
                        webhook_url: None,
                        now_playing_file: Some("now_playing.txt".into()),
                        now_playing_template: Some("{artist} — {title}".into()),
                        command: None,
                        command_args: Vec::new(),
                    }),
                    metadata_rules: Vec::new(),
                }),
            },
        };

        fs::create_dir_all(&folder).map_err(|e| format!("Failed to create folder: {}", e))?;
        let json = serde_json::to_string_pretty(&manifest)
            .map_err(|e| format!("Serialize error: {}", e))?;
        fs::write(folder.join("manifest.json"), json)
            .map_err(|e| format!("Failed to write manifest.json: {}", e))?;
        self.reload();
        Ok(folder)
    }

    /// Import a plugin from raw `manifest.json` text (used by Desktop & Android SAF import).
    pub fn import_manifest_json(&mut self, raw_json: &str) -> Result<PluginManifest, String> {
        let trimmed = raw_json.trim_start_matches('\u{feff}');
        let manifest: PluginManifest =
            serde_json::from_str(trimmed).map_err(|e| format!("Invalid plugin JSON: {}", e))?;
        manifest.validate()?;
        let folder = self.plugins_dir.join(&manifest.id);
        fs::create_dir_all(&folder).map_err(|e| format!("Create dir failed: {}", e))?;
        manifest.validate_in_folder(&folder)?;
        let pretty = serde_json::to_string_pretty(&manifest)
            .map_err(|e| format!("Serialize error: {}", e))?;
        fs::write(folder.join("manifest.json"), pretty)
            .map_err(|e| format!("Write failed: {}", e))?;
        self.reload();
        Ok(manifest)
    }

    /// Import a plugin folder (copying `manifest.json` and any native `.dll`/`.so` library).
    pub fn import_plugin_folder(&mut self, src_folder: &Path) -> Result<PluginManifest, String> {
        let manifest_path = src_folder.join("manifest.json");
        let raw = fs::read_to_string(&manifest_path)
            .map_err(|e| format!("Missing or unreadable manifest.json: {}", e))?;
        let manifest = self.import_manifest_json(&raw)?;
        let dst_folder = self.plugins_dir.join(&manifest.id);
        if let Some(ref dsp) = manifest.dsp {
            if let Some(ref entry) = dsp.entry {
                let src_lib =
                    confine_plugin_path(src_folder, entry, PathConfineMode::ExistingOrLexical)
                        .map_err(|e| {
                            format!("Refusing native library outside plugin folder: {}", e)
                        })?;
                if src_lib.is_file() {
                    let dst_lib =
                        confine_plugin_path(&dst_folder, entry, PathConfineMode::Write)
                            .map_err(|e| format!("Refusing native library destination: {}", e))?;
                    if let Some(parent) = dst_lib.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    let _ = fs::copy(&src_lib, &dst_lib);
                }
            }
        }
        self.reload();
        Ok(manifest)
    }

    pub fn delete_plugin(&mut self, id: &str) -> Result<(), String> {
        let Some(folder) = self
            .plugins
            .iter()
            .find(|p| p.manifest.id == id)
            .map(|p| p.folder.clone())
        else {
            return Err(format!("Plugin '{}' not found", id));
        };
        if folder.starts_with(&self.plugins_dir) && folder != self.plugins_dir {
            fs::remove_dir_all(&folder).map_err(|e| format!("Delete failed: {}", e))?;
        }
        self.reload();
        Ok(())
    }

    /// Collect active custom lyrics providers in plugin order.
    pub fn active_lyrics_providers(&self, cfg: &PluginConfig) -> Vec<(String, LyricsProviderSpec)> {
        self.ordered_plugins(cfg)
            .into_iter()
            .filter(|p| cfg.is_effectively_enabled(p))
            .filter_map(|p| {
                p.manifest
                    .extension
                    .as_ref()
                    .and_then(|e| e.lyrics_provider.as_ref())
                    .filter(|l| !l.url_template.trim().is_empty())
                    .map(|l| (p.manifest.name.clone(), l.clone()))
            })
            .collect()
    }

    /// Apply active extension metadata cleanup rules to `(title, artist, album)`.
    pub fn apply_metadata_rules(
        &self,
        cfg: &PluginConfig,
        title: &mut String,
        artist: &mut String,
        album: &mut String,
    ) {
        for p in self.ordered_plugins(cfg) {
            if !cfg.is_effectively_enabled(p) {
                continue;
            }
            let Some(ref ext) = p.manifest.extension else {
                continue;
            };
            for rule in &ext.metadata_rules {
                if rule.find.is_empty() {
                    continue;
                }
                let target: &mut String = match rule.field.to_ascii_lowercase().as_str() {
                    "title" => &mut *title,
                    "artist" => &mut *artist,
                    "album" => &mut *album,
                    _ => continue,
                };
                if rule.case_insensitive {
                    *target = replace_case_insensitive(target, &rule.find, &rule.replace);
                } else {
                    *target = target.replace(&rule.find, &rule.replace);
                }
                *target = target.trim().to_string();
            }
        }
    }

    /// Dispatch a playback lifecycle event (`track_start`, `pause`, `stop`) to enabled extension hooks.
    pub fn dispatch_playback_event(&self, cfg: &PluginConfig, payload: PlaybackEventPayload) {
        let mut jobs: Vec<(String, PathBuf, HookSpec)> = Vec::new();
        for p in self.ordered_plugins(cfg) {
            if !cfg.is_effectively_enabled(p) {
                continue;
            }
            if let Some(ref ext) = p.manifest.extension {
                if let Some(ref hooks) = ext.hooks {
                    jobs.push((p.manifest.name.clone(), p.folder.clone(), hooks.clone()));
                }
            }
        }
        if jobs.is_empty() {
            return;
        }

        let logs = Arc::clone(&self.hook_logs);
        std::thread::spawn(move || {
            for (plugin_name, folder, hooks) in jobs {
                // 1. Now-playing overlay text file (cross-platform)
                if let Some(ref rel_or_abs) = hooks.now_playing_file {
                    let trimmed = rel_or_abs.trim();
                    if !trimmed.is_empty() {
                        let out_path =
                            match confine_plugin_path(&folder, trimmed, PathConfineMode::Write) {
                                Ok(path) => path,
                                Err(e) => {
                                    Self::push_log(
                                        &logs,
                                        format!(
                                            "[{}] refused now-playing path: {}",
                                            plugin_name, e
                                        ),
                                    );
                                    continue;
                                }
                            };
                        if let Some(parent) = out_path.parent() {
                            let _ = fs::create_dir_all(parent);
                        }
                        let tpl = hooks
                            .now_playing_template
                            .as_deref()
                            .unwrap_or("{artist} — {title} [{format} · {rate}]");
                        let text = if payload.event == "stop" {
                            String::new()
                        } else {
                            expand_template(tpl, &payload)
                        };
                        match fs::write(&out_path, &text) {
                            Ok(()) => Self::push_log(
                                &logs,
                                format!(
                                    "[{}] {} -> wrote {}",
                                    plugin_name,
                                    payload.event,
                                    out_path.display()
                                ),
                            ),
                            Err(e) => Self::push_log(
                                &logs,
                                format!("[{}] file hook error: {}", plugin_name, e),
                            ),
                        }
                    }
                }

                // 2. Webhook POST (Desktop via reqwest)
                #[cfg(not(target_os = "android"))]
                if let Some(ref url) = hooks.webhook_url {
                    let url_t = url.trim();
                    if is_https_webhook_url(url_t) {
                        let body = serde_json::json!({
                            "event": payload.event,
                            "title": payload.title,
                            "artist": payload.artist,
                            "album": payload.album,
                            "format": payload.format,
                            "sample_rate": payload.sample_rate,
                            "duration": payload.duration,
                            "file_path": payload.file_path,
                        });
                        let client = reqwest::blocking::Client::builder()
                            .timeout(std::time::Duration::from_secs(4))
                            .build();
                        match client.and_then(|c| c.post(url_t).json(&body).send()) {
                            Ok(resp) => Self::push_log(
                                &logs,
                                format!(
                                    "[{}] webhook {} -> HTTP {}",
                                    plugin_name,
                                    payload.event,
                                    resp.status().as_u16()
                                ),
                            ),
                            Err(e) => Self::push_log(
                                &logs,
                                format!("[{}] webhook error: {}", plugin_name, e),
                            ),
                        }
                    }
                }

                // 3. Optional Desktop CLI command hook
                #[cfg(not(target_os = "android"))]
                if let Some(ref cmd) = hooks.command {
                    let cmd_t = cmd.trim();
                    if !cmd_t.is_empty() {
                        let mut command = std::process::Command::new(cmd_t);
                        command
                            .args(&hooks.command_args)
                            .current_dir(&folder)
                            .env("SONORA_EVENT", &payload.event)
                            .env("SONORA_TITLE", &payload.title)
                            .env("SONORA_ARTIST", &payload.artist)
                            .env("SONORA_ALBUM", &payload.album)
                            .env("SONORA_FORMAT", &payload.format)
                            .env("SONORA_SAMPLE_RATE", payload.sample_rate.to_string())
                            .env("SONORA_PATH", &payload.file_path);
                        match command.status() {
                            Ok(st) => Self::push_log(
                                &logs,
                                format!("[{}] cli '{}' -> exit {}", plugin_name, cmd_t, st),
                            ),
                            Err(e) => Self::push_log(
                                &logs,
                                format!("[{}] cli '{}' error: {}", plugin_name, cmd_t, e),
                            ),
                        }
                    }
                }
            }
        });
    }
}

/// Query enabled custom lyrics provider plugins on Desktop (`reqwest::blocking`).
#[cfg(not(target_os = "android"))]
pub fn fetch_lyrics_via_providers(
    providers: &[(String, LyricsProviderSpec)],
    artist: &str,
    title: &str,
    album: &str,
    duration: f64,
) -> Option<crate::lyrics::LyricsDocument> {
    if providers.is_empty() || title.trim().is_empty() {
        return None;
    }
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(6))
        .user_agent("Sonora/1.0 PluginHost")
        .build()
        .ok()?;

    let enc_artist = url_encode(artist);
    let enc_title = url_encode(title);
    let enc_album = url_encode(album);
    let dur_str = format!("{:.0}", duration.max(0.0));

    for (name, spec) in providers {
        let url = spec
            .url_template
            .replace("{artist}", &enc_artist)
            .replace("{title}", &enc_title)
            .replace("{album}", &enc_album)
            .replace("{duration}", &dur_str);
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            continue;
        }
        let mut req = client.get(&url);
        for (k, v) in &spec.headers {
            req = req.header(k.as_str(), v.as_str());
        }
        let Ok(resp) = req.send() else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(body) = resp.text() else {
            continue;
        };
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&body) {
            let obj = if let Some(arr) = val.as_array() {
                arr.first()
            } else {
                Some(&val)
            };
            if let Some(o) = obj {
                if let Some(synced) = o.get(&spec.synced_field).and_then(|v| v.as_str()) {
                    if !synced.trim().is_empty() {
                        return Some(crate::lyrics::parse_lyrics(
                            synced,
                            format!("Plugin · {}", name),
                        ));
                    }
                }
                if let Some(plain) = o.get(&spec.plain_field).and_then(|v| v.as_str()) {
                    if !plain.trim().is_empty() {
                        return Some(crate::lyrics::parse_lyrics(
                            plain,
                            format!("Plugin · {}", name),
                        ));
                    }
                }
            }
        } else if !body.trim().is_empty() {
            return Some(crate::lyrics::parse_lyrics(
                &body,
                format!("Plugin · {}", name),
            ));
        }
    }
    None
}

// ── Real-Time 64-Bit DSP Plugin Chain ────────────────────────────────────────

#[derive(Debug, Clone)]
struct BiquadState {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: Vec<f64>,
    z2: Vec<f64>,
    configured: bool,
    last_kind: BiquadKind,
    last_sr: u32,
    last_freq: f32,
    last_q: f32,
    last_gain: f32,
}

impl Default for BiquadState {
    fn default() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: Vec::new(),
            z2: Vec::new(),
            configured: false,
            last_kind: BiquadKind::Peaking,
            last_sr: 0,
            last_freq: 0.0,
            last_q: 0.0,
            last_gain: 0.0,
        }
    }
}

impl BiquadState {
    fn configure(&mut self, kind: BiquadKind, sr: u32, freq_hz: f32, q: f32, gain_db: f32) {
        if self.configured
            && self.last_kind == kind
            && self.last_sr == sr
            && (self.last_freq - freq_hz).abs() < 1e-4
            && (self.last_q - q).abs() < 1e-4
            && (self.last_gain - gain_db).abs() < 1e-4
        {
            return;
        }
        self.configured = true;
        self.last_kind = kind;
        self.last_sr = sr;
        self.last_freq = freq_hz;
        self.last_q = q;
        self.last_gain = gain_db;
        let fs = (sr.max(8_000)) as f64;
        let f0 = (freq_hz as f64).clamp(15.0, fs * 0.45);
        let q = (q as f64).clamp(0.1, 18.0);
        let w0 = 2.0 * PI * f0 / fs;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / (2.0 * q);
        let a_lin = 10.0_f64.powf((gain_db as f64).clamp(-24.0, 24.0) / 40.0);

        let (b0, b1, b2, a0, a1, a2) = match kind {
            BiquadKind::LowPass => (
                (1.0 - cos_w0) * 0.5,
                1.0 - cos_w0,
                (1.0 - cos_w0) * 0.5,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            BiquadKind::HighPass => (
                (1.0 + cos_w0) * 0.5,
                -(1.0 + cos_w0),
                (1.0 + cos_w0) * 0.5,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            BiquadKind::BandPass => (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cos_w0, 1.0 - alpha),
            BiquadKind::Notch => (
                1.0,
                -2.0 * cos_w0,
                1.0,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            BiquadKind::Peaking => (
                1.0 + alpha * a_lin,
                -2.0 * cos_w0,
                1.0 - alpha * a_lin,
                1.0 + alpha / a_lin,
                -2.0 * cos_w0,
                1.0 - alpha / a_lin,
            ),
            BiquadKind::LowShelf => {
                let two_sqrt_a_alpha = 2.0 * a_lin.sqrt() * alpha;
                (
                    a_lin * ((a_lin + 1.0) - (a_lin - 1.0) * cos_w0 + two_sqrt_a_alpha),
                    2.0 * a_lin * ((a_lin - 1.0) - (a_lin + 1.0) * cos_w0),
                    a_lin * ((a_lin + 1.0) - (a_lin - 1.0) * cos_w0 - two_sqrt_a_alpha),
                    (a_lin + 1.0) + (a_lin - 1.0) * cos_w0 + two_sqrt_a_alpha,
                    -2.0 * ((a_lin - 1.0) + (a_lin + 1.0) * cos_w0),
                    (a_lin + 1.0) + (a_lin - 1.0) * cos_w0 - two_sqrt_a_alpha,
                )
            }
            BiquadKind::HighShelf => {
                let two_sqrt_a_alpha = 2.0 * a_lin.sqrt() * alpha;
                (
                    a_lin * ((a_lin + 1.0) + (a_lin - 1.0) * cos_w0 + two_sqrt_a_alpha),
                    -2.0 * a_lin * ((a_lin - 1.0) + (a_lin + 1.0) * cos_w0),
                    a_lin * ((a_lin + 1.0) + (a_lin - 1.0) * cos_w0 - two_sqrt_a_alpha),
                    (a_lin + 1.0) - (a_lin - 1.0) * cos_w0 + two_sqrt_a_alpha,
                    2.0 * ((a_lin - 1.0) - (a_lin + 1.0) * cos_w0),
                    (a_lin + 1.0) - (a_lin - 1.0) * cos_w0 - two_sqrt_a_alpha,
                )
            }
        };

        let inv_a0 = 1.0 / a0.max(1e-12);
        self.b0 = b0 * inv_a0;
        self.b1 = b1 * inv_a0;
        self.b2 = b2 * inv_a0;
        self.a1 = a1 * inv_a0;
        self.a2 = a2 * inv_a0;
    }

    fn process(&mut self, planar: &mut [Vec<f32>]) {
        if self.z1.len() != planar.len() {
            self.z1.resize(planar.len(), 0.0);
            self.z2.resize(planar.len(), 0.0);
        }
        for (ch, samples) in planar.iter_mut().enumerate() {
            let mut z1 = self.z1[ch];
            let mut z2 = self.z2[ch];
            for s in samples.iter_mut() {
                let x = *s as f64;
                let y = self.b0 * x + z1;
                z1 = self.b1 * x - self.a1 * y + z2;
                z2 = self.b2 * x - self.a2 * y;
                *s = y as f32;
            }
            self.z1[ch] = z1;
            self.z2[ch] = z2;
        }
    }

    fn reset(&mut self) {
        self.z1.fill(0.0);
        self.z2.fill(0.0);
    }
}

#[derive(Debug, Clone, Default)]
struct DelayState {
    bufs: Vec<Vec<f32>>,
    write_pos: usize,
}

impl DelayState {
    fn reset(&mut self) {
        for b in &mut self.bufs {
            b.fill(0.0);
        }
        self.write_pos = 0;
    }

    fn process(
        &mut self,
        planar: &mut [Vec<f32>],
        sr: u32,
        delay_ms: f32,
        feedback: f32,
        mix: f32,
    ) {
        let delay_samples =
            ((sr as f32 * delay_ms.clamp(0.5, 250.0) / 1000.0).round() as usize).max(1);
        let buf_len = (delay_samples + 1).max(2);
        if self.bufs.len() != planar.len()
            || self.bufs.first().map(|b| b.len()).unwrap_or(0) != buf_len
        {
            self.bufs = vec![vec![0.0; buf_len]; planar.len()];
            self.write_pos = 0;
        }
        let fb = feedback.clamp(-0.85, 0.85);
        let wet = (mix / 100.0).clamp(0.0, 1.0);
        let dry = 1.0 - wet;
        let frames = planar.first().map(|c| c.len()).unwrap_or(0);

        for i in 0..frames {
            let read_pos = (self.write_pos + buf_len - delay_samples) % buf_len;
            for (ch, ch_buf) in planar.iter_mut().enumerate() {
                let x = ch_buf[i];
                let d = self.bufs[ch][read_pos];
                self.bufs[ch][self.write_pos] = (x + d * fb).clamp(-4.0, 4.0);
                ch_buf[i] = x * dry + d * wet;
            }
            self.write_pos = (self.write_pos + 1) % buf_len;
        }
    }
}

#[derive(Debug, Clone, Default)]
struct DcBlockState {
    prev_x: Vec<f64>,
    prev_y: Vec<f64>,
}

impl DcBlockState {
    fn reset(&mut self) {
        self.prev_x.fill(0.0);
        self.prev_y.fill(0.0);
    }

    fn process(&mut self, planar: &mut [Vec<f32>]) {
        if self.prev_x.len() != planar.len() {
            self.prev_x.resize(planar.len(), 0.0);
            self.prev_y.resize(planar.len(), 0.0);
        }
        const R: f64 = 0.995;
        for (ch, samples) in planar.iter_mut().enumerate() {
            let mut px = self.prev_x[ch];
            let mut py = self.prev_y[ch];
            for s in samples.iter_mut() {
                let x = *s as f64;
                let y = x - px + R * py;
                px = x;
                py = y;
                *s = y as f32;
            }
            self.prev_x[ch] = px;
            self.prev_y[ch] = py;
        }
    }
}

#[derive(Debug, Clone, Default)]
struct CompressorState {
    env: f64,
}

impl CompressorState {
    fn reset(&mut self) {
        self.env = 0.0;
    }

    #[allow(clippy::too_many_arguments)]
    fn process(
        &mut self,
        planar: &mut [Vec<f32>],
        sr: u32,
        threshold_db: f32,
        ratio: f32,
        attack_ms: f32,
        release_ms: f32,
        makeup_db: f32,
    ) {
        let frames = planar.first().map(|c| c.len()).unwrap_or(0);
        let ch_count = planar.len().max(1);
        let fs = sr.max(8_000) as f64;
        let atk_c = (-1.0 / (fs * (attack_ms.max(0.5) as f64 * 0.001))).exp();
        let rel_c = (-1.0 / (fs * (release_ms.max(5.0) as f64 * 0.001))).exp();
        let thresh = threshold_db.clamp(-48.0, 0.0) as f64;
        let ratio = ratio.clamp(1.0, 20.0) as f64;
        let makeup = 10.0_f64.powf(makeup_db.clamp(-12.0, 24.0) as f64 / 20.0);

        for i in 0..frames {
            let mut peak = 0.0_f64;
            for ch in planar.iter().take(ch_count) {
                peak = peak.max((ch[i] as f64).abs());
            }
            let coeff = if peak > self.env { atk_c } else { rel_c };
            self.env = coeff * self.env + (1.0 - coeff) * peak;

            let env_db = 20.0 * self.env.max(1e-7).log10();
            let gain_red_db = if env_db > thresh {
                (thresh - env_db) * (1.0 - 1.0 / ratio)
            } else {
                0.0
            };
            let g = (10.0_f64.powf(gain_red_db / 20.0) * makeup) as f32;
            for ch in planar.iter_mut().take(ch_count) {
                ch[i] *= g;
            }
        }
    }
}

enum StageRuntime {
    Gain {
        gain_db: f32,
        gain_param: Option<String>,
    },
    Biquad {
        kind: BiquadKind,
        freq_hz: f32,
        q: f32,
        gain_db: f32,
        freq_param: Option<String>,
        q_param: Option<String>,
        gain_param: Option<String>,
        state: BiquadState,
    },
    TubeSaturate {
        drive: f32,
        asymmetry: f32,
        drive_param: Option<String>,
    },
    TapeSaturate {
        drive: f32,
        drive_param: Option<String>,
    },
    StereoWidth {
        width: f32,
        width_param: Option<String>,
    },
    Compressor {
        threshold_db: f32,
        ratio: f32,
        attack_ms: f32,
        release_ms: f32,
        makeup_db: f32,
        threshold_param: Option<String>,
        ratio_param: Option<String>,
        makeup_param: Option<String>,
        state: CompressorState,
    },
    Delay {
        delay_ms: f32,
        feedback: f32,
        mix: f32,
        delay_param: Option<String>,
        mix_param: Option<String>,
        state: DelayState,
    },
    DcBlock(DcBlockState),
    DryWet {
        mix: f32,
        mix_param: Option<String>,
    },
}

// ── Native C-ABI DSP Loader (Zero External Crates) ───────────────────────────

type FnApiVersion = unsafe extern "C" fn() -> u32;
type FnCreate = unsafe extern "C" fn(u32, u16) -> *mut c_void;
type FnSetParam = unsafe extern "C" fn(*mut c_void, u32, f32);
type FnProcess = unsafe extern "C" fn(*mut c_void, *mut f32, u32, u16);
type FnReset = unsafe extern "C" fn(*mut c_void);
type FnDestroy = unsafe extern "C" fn(*mut c_void);

#[cfg(target_os = "windows")]
mod os_lib {
    use std::ffi::{c_void, CString};
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(lpLibFileName: *const u16) -> *mut c_void;
        fn GetProcAddress(hModule: *mut c_void, lpProcName: *const i8) -> *mut c_void;
        fn FreeLibrary(hLibModule: *mut c_void) -> i32;
    }

    pub struct DynLib(*mut c_void);
    unsafe impl Send for DynLib {}

    impl DynLib {
        pub fn open(path: &Path) -> Result<Self, String> {
            let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
            let handle = unsafe { LoadLibraryW(wide.as_ptr()) };
            if handle.is_null() {
                Err(format!("LoadLibraryW failed for {}", path.display()))
            } else {
                Ok(Self(handle))
            }
        }

        pub unsafe fn symbol(&self, name: &str) -> Option<*mut c_void> {
            let cname = CString::new(name).ok()?;
            let ptr = GetProcAddress(self.0, cname.as_ptr());
            if ptr.is_null() {
                None
            } else {
                Some(ptr)
            }
        }
    }

    impl Drop for DynLib {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    FreeLibrary(self.0);
                }
            }
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod os_lib {
    use std::ffi::{c_char, c_void, CString};
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;

    const RTLD_NOW: i32 = 2;

    extern "C" {
        fn dlopen(filename: *const c_char, flag: i32) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn dlclose(handle: *mut c_void) -> i32;
    }

    pub struct DynLib(*mut c_void);
    unsafe impl Send for DynLib {}

    impl DynLib {
        pub fn open(path: &Path) -> Result<Self, String> {
            let cpath = CString::new(path.as_os_str().as_bytes())
                .map_err(|_| "Invalid library path".to_string())?;
            let handle = unsafe { dlopen(cpath.as_ptr(), RTLD_NOW) };
            if handle.is_null() {
                Err(format!("dlopen failed for {}", path.display()))
            } else {
                Ok(Self(handle))
            }
        }

        pub unsafe fn symbol(&self, name: &str) -> Option<*mut c_void> {
            let cname = CString::new(name).ok()?;
            let ptr = dlsym(self.0, cname.as_ptr());
            if ptr.is_null() {
                None
            } else {
                Some(ptr)
            }
        }
    }

    impl Drop for DynLib {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    dlclose(self.0);
                }
            }
        }
    }
}

struct NativeDspInstance {
    _lib: os_lib::DynLib,
    ctx: *mut c_void,
    sample_rate: u32,
    channels: u16,
    fn_create: FnCreate,
    fn_set_param: Option<FnSetParam>,
    fn_process: FnProcess,
    fn_reset: Option<FnReset>,
    fn_destroy: FnDestroy,
    interleaved_scratch: Vec<f32>,
    param_scratch: Vec<f32>,
}

unsafe impl Send for NativeDspInstance {}

impl NativeDspInstance {
    fn load(lib_path: &Path, sample_rate: u32, channels: u16) -> Result<Self, String> {
        let lib = os_lib::DynLib::open(lib_path)?;
        unsafe {
            let api_ptr = lib
                .symbol("sonora_dsp_api_version")
                .ok_or("Missing symbol sonora_dsp_api_version")?;
            let fn_api: FnApiVersion = std::mem::transmute(api_ptr);
            let ver = fn_api();
            if ver != SONORA_PLUGIN_API_VERSION {
                return Err(format!(
                    "Unsupported native plugin API version {} (expected {})",
                    ver, SONORA_PLUGIN_API_VERSION
                ));
            }

            let fn_create: FnCreate = std::mem::transmute(
                lib.symbol("sonora_dsp_create")
                    .ok_or("Missing symbol sonora_dsp_create")?,
            );
            let fn_process: FnProcess = std::mem::transmute(
                lib.symbol("sonora_dsp_process")
                    .ok_or("Missing symbol sonora_dsp_process")?,
            );
            let fn_destroy: FnDestroy = std::mem::transmute(
                lib.symbol("sonora_dsp_destroy")
                    .ok_or("Missing symbol sonora_dsp_destroy")?,
            );
            let fn_set_param: Option<FnSetParam> = lib
                .symbol("sonora_dsp_set_param")
                .map(|p| std::mem::transmute(p));
            let fn_reset: Option<FnReset> = lib
                .symbol("sonora_dsp_reset")
                .map(|p| std::mem::transmute(p));

            let ctx = fn_create(sample_rate.max(8_000), channels.max(1));
            if ctx.is_null() {
                return Err("sonora_dsp_create returned null".into());
            }

            Ok(Self {
                _lib: lib,
                ctx,
                sample_rate,
                channels,
                fn_create,
                fn_set_param,
                fn_process,
                fn_reset,
                fn_destroy,
                interleaved_scratch: Vec::new(),
                param_scratch: Vec::new(),
            })
        }
    }

    fn ensure_format(&mut self, sr: u32, ch: u16) {
        if self.sample_rate == sr && self.channels == ch {
            return;
        }
        unsafe {
            if !self.ctx.is_null() {
                (self.fn_destroy)(self.ctx);
            }
            self.ctx = (self.fn_create)(sr.max(8_000), ch.max(1));
        }
        self.sample_rate = sr;
        self.channels = ch;
    }

    fn process(&mut self, planar: &mut [Vec<f32>], sr: u32) {
        let ch = planar.len();
        let frames = planar.first().map(|c| c.len()).unwrap_or(0);
        if ch == 0 || frames == 0 {
            return;
        }
        self.ensure_format(sr, ch as u16);
        if self.ctx.is_null() {
            return;
        }
        if let Some(set_param) = self.fn_set_param {
            for (idx, &val) in self.param_scratch.iter().enumerate() {
                unsafe {
                    set_param(self.ctx, idx as u32, val);
                }
            }
        }
        let total = frames * ch;
        if self.interleaved_scratch.len() != total {
            self.interleaved_scratch.resize(total, 0.0);
        }
        for i in 0..frames {
            for (c, chan) in planar.iter().enumerate() {
                self.interleaved_scratch[i * ch + c] = chan[i];
            }
        }
        unsafe {
            (self.fn_process)(
                self.ctx,
                self.interleaved_scratch.as_mut_ptr(),
                frames as u32,
                ch as u16,
            );
        }
        for i in 0..frames {
            for (c, chan) in planar.iter_mut().enumerate() {
                let v = self.interleaved_scratch[i * ch + c];
                chan[i] = if v.is_finite() { v } else { 0.0 };
            }
        }
    }

    fn reset(&mut self) {
        if let Some(reset_fn) = self.fn_reset {
            if !self.ctx.is_null() {
                unsafe {
                    reset_fn(self.ctx);
                }
            }
        }
    }
}

impl Drop for NativeDspInstance {
    fn drop(&mut self) {
        if !self.ctx.is_null() {
            unsafe {
                (self.fn_destroy)(self.ctx);
            }
            self.ctx = std::ptr::null_mut();
        }
    }
}

enum DspPluginInstance {
    Graph {
        stages: Vec<StageRuntime>,
        dry_scratch: Vec<Vec<f32>>,
    },
    Native(NativeDspInstance),
}

struct ActiveDspSlot {
    manifest: PluginManifest,
    instance: DspPluginInstance,
}

/// Real-time audio-thread DSP plugin chain (rebuilt on plugin reload/order change).
pub struct PluginDspChain {
    plugins_dir: PathBuf,
    slots: Vec<ActiveDspSlot>,
    last_order: Vec<String>,
    last_enabled_sig: Vec<(String, bool)>,
    sample_rate: u32,
    channels: u16,
}

impl PluginDspChain {
    pub fn new(plugins_dir: PathBuf) -> Self {
        Self {
            plugins_dir,
            slots: Vec::new(),
            last_order: Vec::new(),
            last_enabled_sig: Vec::new(),
            sample_rate: 48_000,
            channels: 2,
        }
    }

    pub fn active_names(&self) -> Vec<String> {
        self.slots.iter().map(|s| s.manifest.name.clone()).collect()
    }

    pub fn reset(&mut self) {
        for slot in &mut self.slots {
            match &mut slot.instance {
                DspPluginInstance::Graph { stages, .. } => {
                    for st in stages {
                        match st {
                            StageRuntime::Biquad { state, .. } => state.reset(),
                            StageRuntime::Compressor { state, .. } => state.reset(),
                            StageRuntime::Delay { state, .. } => state.reset(),
                            StageRuntime::DcBlock(state) => state.reset(),
                            _ => {}
                        }
                    }
                }
                DspPluginInstance::Native(inst) => inst.reset(),
            }
        }
    }

    /// Force a full rescan from `plugins_dir` and rebuild active DSP instances.
    pub fn reload_from_disk(&mut self, cfg: &PluginConfig, sample_rate: u32, channels: u16) {
        self.sample_rate = sample_rate.max(8_000);
        self.channels = channels.max(1);
        self.last_order = cfg.order.clone();
        self.last_enabled_sig = cfg
            .states
            .iter()
            .map(|(k, v)| (k.clone(), v.enabled))
            .collect();
        self.slots.clear();

        let reg = PluginRegistry::load_from_dir(self.plugins_dir.clone());
        for p in reg.ordered_plugins(cfg) {
            if !cfg.is_effectively_enabled(p) {
                continue;
            }
            let Some(ref dsp) = p.manifest.dsp else {
                continue;
            };
            match dsp.runtime {
                DspRuntime::Graph => {
                    let stages = dsp.stages.iter().map(stage_spec_to_runtime).collect();
                    self.slots.push(ActiveDspSlot {
                        manifest: p.manifest.clone(),
                        instance: DspPluginInstance::Graph {
                            stages,
                            dry_scratch: Vec::new(),
                        },
                    });
                }
                DspRuntime::Native => {
                    if let Some(ref entry) = dsp.entry {
                        let lib_path = match confine_plugin_path(
                            &p.folder,
                            entry,
                            PathConfineMode::ExistingOrLexical,
                        ) {
                            Ok(path) => path,
                            Err(e) => {
                                log::warn!(
                                    "Refusing native DSP plugin '{}' outside its folder: {}",
                                    p.manifest.id,
                                    e
                                );
                                continue;
                            }
                        };
                        match NativeDspInstance::load(&lib_path, self.sample_rate, self.channels) {
                            Ok(inst) => {
                                self.slots.push(ActiveDspSlot {
                                    manifest: p.manifest.clone(),
                                    instance: DspPluginInstance::Native(inst),
                                });
                            }
                            Err(e) => {
                                log::warn!(
                                    "Failed to load native DSP plugin '{}': {}",
                                    p.manifest.id,
                                    e
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    /// Sync active chain if plugin order or enabled toggles changed (zero allocations on steady state).
    pub fn sync_if_needed(&mut self, cfg: &PluginConfig, sample_rate: u32, channels: u16) {
        let states_match = self.last_enabled_sig.len() == cfg.states.len()
            && self
                .last_enabled_sig
                .iter()
                .all(|(k, en)| cfg.states.get(k).map(|v| v.enabled) == Some(*en));
        if self.last_order != cfg.order || !states_match {
            self.reload_from_disk(cfg, sample_rate, channels);
        }
    }

    /// Process planar audio in-place through all enabled DSP plugins in chain order.
    pub fn process_in_place(
        &mut self,
        planar: &mut [Vec<f32>],
        sample_rate: u32,
        cfg: &PluginConfig,
    ) {
        let ch = planar.len() as u16;
        if ch == 0 || planar.first().map(|c| c.is_empty()).unwrap_or(true) {
            return;
        }
        self.sync_if_needed(cfg, sample_rate, ch);
        if self.slots.is_empty() {
            return;
        }

        for slot in &mut self.slots {
            let pid = &slot.manifest.id;
            let param_val = |param_name: &Option<String>, fallback: f32| -> f32 {
                let Some(ref pname) = param_name else {
                    return fallback;
                };
                if let Some(spec) = slot.manifest.parameters.iter().find(|s| s.id == *pname) {
                    cfg.param_value(pid, spec)
                } else {
                    fallback
                }
            };

            match &mut slot.instance {
                DspPluginInstance::Graph {
                    stages,
                    dry_scratch,
                } => {
                    let has_dry_wet = stages
                        .iter()
                        .any(|s| matches!(s, StageRuntime::DryWet { .. }));
                    if has_dry_wet {
                        if dry_scratch.len() != planar.len() {
                            *dry_scratch = planar.to_vec();
                        } else {
                            for (dst, src) in dry_scratch.iter_mut().zip(planar.iter()) {
                                dst.clear();
                                dst.extend_from_slice(src);
                            }
                        }
                    }

                    for stage in stages.iter_mut() {
                        match stage {
                            StageRuntime::Gain {
                                gain_db,
                                gain_param,
                            } => {
                                let db = param_val(gain_param, *gain_db);
                                let lin = 10.0_f32.powf(db.clamp(-36.0, 24.0) / 20.0);
                                for ch_buf in planar.iter_mut() {
                                    for s in ch_buf.iter_mut() {
                                        *s *= lin;
                                    }
                                }
                            }
                            StageRuntime::Biquad {
                                kind,
                                freq_hz,
                                q,
                                gain_db,
                                freq_param,
                                q_param,
                                gain_param,
                                state,
                            } => {
                                let f = param_val(freq_param, *freq_hz);
                                let qv = param_val(q_param, *q);
                                let g = param_val(gain_param, *gain_db);
                                state.configure(*kind, sample_rate, f, qv, g);
                                state.process(planar);
                            }
                            StageRuntime::TubeSaturate {
                                drive,
                                asymmetry,
                                drive_param,
                            } => {
                                let drv = param_val(drive_param, *drive).clamp(0.0, 100.0);
                                if drv > 0.01 {
                                    let k = 1.0 + (drv / 100.0) * 3.5;
                                    let asym = asymmetry.clamp(-0.4, 0.4);
                                    let norm = 1.0 / (k * (1.0 + asym.abs())).tanh().max(0.25);
                                    for ch_buf in planar.iter_mut() {
                                        for s in ch_buf.iter_mut() {
                                            let x = *s;
                                            let biased = x + asym * x * x;
                                            *s = (biased * k).tanh() * norm * 0.96;
                                        }
                                    }
                                }
                            }
                            StageRuntime::TapeSaturate { drive, drive_param } => {
                                let drv = param_val(drive_param, *drive).clamp(0.0, 100.0);
                                if drv > 0.01 {
                                    let k = 1.0 + (drv / 100.0) * 2.8;
                                    let inv = 1.0 / k.tanh().max(0.25);
                                    for ch_buf in planar.iter_mut() {
                                        for s in ch_buf.iter_mut() {
                                            *s = (*s * k).tanh() * inv;
                                        }
                                    }
                                }
                            }
                            StageRuntime::StereoWidth { width, width_param } => {
                                if planar.len() >= 2 {
                                    let w =
                                        (param_val(width_param, *width) / 100.0).clamp(0.0, 2.0);
                                    let (left_slice, right_all) = planar.split_at_mut(1);
                                    let l_buf = &mut left_slice[0];
                                    let r_buf = &mut right_all[0];
                                    for (l, r) in l_buf.iter_mut().zip(r_buf.iter_mut()) {
                                        let mid = 0.5 * (*l + *r);
                                        let side = 0.5 * (*l - *r) * w;
                                        *l = mid + side;
                                        *r = mid - side;
                                    }
                                }
                            }
                            StageRuntime::Compressor {
                                threshold_db,
                                ratio,
                                attack_ms,
                                release_ms,
                                makeup_db,
                                threshold_param,
                                ratio_param,
                                makeup_param,
                                state,
                            } => {
                                let th = param_val(threshold_param, *threshold_db);
                                let ra = param_val(ratio_param, *ratio);
                                let mk = param_val(makeup_param, *makeup_db);
                                state.process(
                                    planar,
                                    sample_rate,
                                    th,
                                    ra,
                                    *attack_ms,
                                    *release_ms,
                                    mk,
                                );
                            }
                            StageRuntime::Delay {
                                delay_ms,
                                feedback,
                                mix,
                                delay_param,
                                mix_param,
                                state,
                            } => {
                                let dms = param_val(delay_param, *delay_ms);
                                let mx = param_val(mix_param, *mix);
                                state.process(planar, sample_rate, dms, *feedback, mx);
                            }
                            StageRuntime::DcBlock(state) => state.process(planar),
                            StageRuntime::DryWet { mix, mix_param } => {
                                let wet = (param_val(mix_param, *mix) / 100.0).clamp(0.0, 1.0);
                                let dry = 1.0 - wet;
                                for (ch_buf, dry_buf) in planar.iter_mut().zip(dry_scratch.iter()) {
                                    for (w, &d) in ch_buf.iter_mut().zip(dry_buf.iter()) {
                                        *w = d * dry + *w * wet;
                                    }
                                }
                            }
                        }
                    }
                }
                DspPluginInstance::Native(inst) => {
                    inst.param_scratch.clear();
                    inst.param_scratch.extend(
                        slot.manifest
                            .parameters
                            .iter()
                            .map(|spec| cfg.param_value(pid, spec)),
                    );
                    inst.process(planar, sample_rate);
                }
            }

            // Guard against NaN/Inf escaping any custom plugin into the DAC
            for ch_buf in planar.iter_mut() {
                for s in ch_buf.iter_mut() {
                    if !s.is_finite() {
                        *s = 0.0;
                    }
                }
            }
        }
    }
}

fn stage_spec_to_runtime(spec: &DspStageSpec) -> StageRuntime {
    match spec {
        DspStageSpec::Gain {
            gain_db,
            gain_param,
        } => StageRuntime::Gain {
            gain_db: *gain_db,
            gain_param: gain_param.clone(),
        },
        DspStageSpec::Biquad {
            filter,
            freq_hz,
            q,
            gain_db,
            freq_param,
            q_param,
            gain_param,
        } => StageRuntime::Biquad {
            kind: *filter,
            freq_hz: *freq_hz,
            q: *q,
            gain_db: *gain_db,
            freq_param: freq_param.clone(),
            q_param: q_param.clone(),
            gain_param: gain_param.clone(),
            state: BiquadState::default(),
        },
        DspStageSpec::TubeSaturate {
            drive,
            asymmetry,
            drive_param,
        } => StageRuntime::TubeSaturate {
            drive: *drive,
            asymmetry: *asymmetry,
            drive_param: drive_param.clone(),
        },
        DspStageSpec::TapeSaturate { drive, drive_param } => StageRuntime::TapeSaturate {
            drive: *drive,
            drive_param: drive_param.clone(),
        },
        DspStageSpec::StereoWidth { width, width_param } => StageRuntime::StereoWidth {
            width: *width,
            width_param: width_param.clone(),
        },
        DspStageSpec::Compressor {
            threshold_db,
            ratio,
            attack_ms,
            release_ms,
            makeup_db,
            threshold_param,
            ratio_param,
            makeup_param,
        } => StageRuntime::Compressor {
            threshold_db: *threshold_db,
            ratio: *ratio,
            attack_ms: *attack_ms,
            release_ms: *release_ms,
            makeup_db: *makeup_db,
            threshold_param: threshold_param.clone(),
            ratio_param: ratio_param.clone(),
            makeup_param: makeup_param.clone(),
            state: CompressorState::default(),
        },
        DspStageSpec::Delay {
            delay_ms,
            feedback,
            mix,
            delay_param,
            mix_param,
        } => StageRuntime::Delay {
            delay_ms: *delay_ms,
            feedback: *feedback,
            mix: *mix,
            delay_param: delay_param.clone(),
            mix_param: mix_param.clone(),
            state: DelayState::default(),
        },
        DspStageSpec::DcBlock => StageRuntime::DcBlock(DcBlockState::default()),
        DspStageSpec::DryWet { mix, mix_param } => StageRuntime::DryWet {
            mix: *mix,
            mix_param: mix_param.clone(),
        },
    }
}

// ── Curated Editable Starter Plugins ─────────────────────────────────────────

pub fn starter_plugin_manifests() -> Vec<PluginManifest> {
    vec![
        PluginManifest {
            id: "studio-tube-warmth".into(),
            name: "Studio Tube Warmth".into(),
            version: "1.0.0".into(),
            author: "Sonora Studio Pack".into(),
            description:
                "Even-order triode harmonic saturation with low-shelf warmth, M/S width, and parallel dry/wet blend."
                    .into(),
            kind: PluginKind::Dsp,
            parameters: vec![
                PluginParamSpec {
                    id: "warmth".into(),
                    label: "Low Warmth".into(),
                    unit: "dB".into(),
                    min: -4.0,
                    max: 6.0,
                    default: 1.5,
                    step: 0.2,
                },
                PluginParamSpec {
                    id: "drive".into(),
                    label: "Tube Drive".into(),
                    unit: "%".into(),
                    min: 0.0,
                    max: 100.0,
                    default: 26.0,
                    step: 1.0,
                },
                PluginParamSpec {
                    id: "width".into(),
                    label: "Stereo Width".into(),
                    unit: "%".into(),
                    min: 50.0,
                    max: 160.0,
                    default: 108.0,
                    step: 1.0,
                },
                PluginParamSpec {
                    id: "mix".into(),
                    label: "Dry / Wet".into(),
                    unit: "%".into(),
                    min: 0.0,
                    max: 100.0,
                    default: 55.0,
                    step: 1.0,
                },
            ],
            dsp: Some(DspPluginSpec {
                runtime: DspRuntime::Graph,
                entry: None,
                stages: vec![
                    DspStageSpec::Biquad {
                        filter: BiquadKind::LowShelf,
                        freq_hz: 115.0,
                        q: 0.707,
                        gain_db: 1.5,
                        freq_param: None,
                        q_param: None,
                        gain_param: Some("warmth".into()),
                    },
                    DspStageSpec::TubeSaturate {
                        drive: 26.0,
                        asymmetry: 0.14,
                        drive_param: Some("drive".into()),
                    },
                    DspStageSpec::StereoWidth {
                        width: 108.0,
                        width_param: Some("width".into()),
                    },
                    DspStageSpec::DcBlock,
                    DspStageSpec::DryWet {
                        mix: 55.0,
                        mix_param: Some("mix".into()),
                    },
                ],
            }),
            extension: None,
        },
        PluginManifest {
            id: "analog-master-bus".into(),
            name: "Analog Master Bus".into(),
            version: "1.0.0".into(),
            author: "Sonora Studio Pack".into(),
            description:
                "Sub-sonic rumble filter, gentle magnetic tape saturation, high-air shelf, and glue bus compressor."
                    .into(),
            kind: PluginKind::Dsp,
            parameters: vec![
                PluginParamSpec {
                    id: "tape".into(),
                    label: "Tape Saturation".into(),
                    unit: "%".into(),
                    min: 0.0,
                    max: 100.0,
                    default: 22.0,
                    step: 1.0,
                },
                PluginParamSpec {
                    id: "air".into(),
                    label: "Air Shelf (12 kHz)".into(),
                    unit: "dB".into(),
                    min: -4.0,
                    max: 6.0,
                    default: 1.2,
                    step: 0.2,
                },
                PluginParamSpec {
                    id: "threshold".into(),
                    label: "Bus Threshold".into(),
                    unit: "dB".into(),
                    min: -30.0,
                    max: 0.0,
                    default: -12.0,
                    step: 0.5,
                },
                PluginParamSpec {
                    id: "makeup".into(),
                    label: "Makeup Gain".into(),
                    unit: "dB".into(),
                    min: -6.0,
                    max: 8.0,
                    default: 0.5,
                    step: 0.2,
                },
            ],
            dsp: Some(DspPluginSpec {
                runtime: DspRuntime::Graph,
                entry: None,
                stages: vec![
                    DspStageSpec::Biquad {
                        filter: BiquadKind::HighPass,
                        freq_hz: 24.0,
                        q: 0.707,
                        gain_db: 0.0,
                        freq_param: None,
                        q_param: None,
                        gain_param: None,
                    },
                    DspStageSpec::TapeSaturate {
                        drive: 22.0,
                        drive_param: Some("tape".into()),
                    },
                    DspStageSpec::Biquad {
                        filter: BiquadKind::HighShelf,
                        freq_hz: 12_000.0,
                        q: 0.707,
                        gain_db: 1.2,
                        freq_param: None,
                        q_param: None,
                        gain_param: Some("air".into()),
                    },
                    DspStageSpec::Compressor {
                        threshold_db: -12.0,
                        ratio: 2.0,
                        attack_ms: 15.0,
                        release_ms: 140.0,
                        makeup_db: 0.5,
                        threshold_param: Some("threshold".into()),
                        ratio_param: None,
                        makeup_param: Some("makeup".into()),
                    },
                ],
            }),
            extension: None,
        },
        PluginManifest {
            id: "now-playing-bridge".into(),
            name: "Now-Playing Overlay & Meta Bridge".into(),
            version: "1.0.0".into(),
            author: "Sonora Studio Pack".into(),
            description:
                "Writes live track info to now_playing.txt for OBS/overlays on track change, and cleans common '(Remastered)' title suffixes."
                    .into(),
            kind: PluginKind::Extension,
            parameters: Vec::new(),
            dsp: None,
            extension: Some(ExtensionSpec {
                lyrics_provider: None,
                hooks: Some(HookSpec {
                    webhook_url: None,
                    now_playing_file: Some("now_playing.txt".into()),
                    now_playing_template: Some("{artist} — {title} [{format} · {rate}]".into()),
                    command: None,
                    command_args: Vec::new(),
                }),
                metadata_rules: vec![MetadataRule {
                    field: "title".into(),
                    find: " (Remastered)".into(),
                    replace: String::new(),
                    case_insensitive: true,
                }],
            }),
        },
    ]
}

// ── Path confinement & webhook policy ────────────────────────────────────────

#[derive(Clone, Copy)]
enum PathConfineMode {
    /// File may or may not exist. If it exists, canonicalize and reject symlink escapes.
    ExistingOrLexical,
    /// Destination for a write. Existing targets are canonicalized; new files stay under the folder.
    Write,
}

/// Returns true when `raw` is a relative path with no `..`, root, or Windows prefix components.
pub fn relative_plugin_path_is_lexically_safe(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.contains('\0') {
        return false;
    }
    let path = Path::new(trimmed);
    if path.is_absolute() {
        return false;
    }
    // Reject Windows drive-relative (`C:foo`) and UNC paths that `is_absolute` can miss.
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' {
        return false;
    }
    if trimmed.starts_with("\\\\") || trimmed.starts_with("//") {
        return false;
    }
    for component in path.components() {
        match component {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return false,
        }
    }
    true
}

fn path_is_within(path: &Path, root: &Path) -> bool {
    path.starts_with(root)
}

fn canonicalize_existing_ancestor(path: &Path) -> Result<PathBuf, String> {
    let mut current = path.to_path_buf();
    loop {
        if current.exists() {
            return current
                .canonicalize()
                .map_err(|e| format!("Could not resolve path: {}", e));
        }
        match current.parent() {
            Some(parent) if parent != current => current = parent.to_path_buf(),
            _ => {
                return Err("Could not resolve an existing parent directory.".into());
            }
        }
    }
}

/// Resolve `raw` inside `plugin_folder`, rejecting absolute paths, `..`, and symlink escapes
/// (including dangling symlinks that `Path::exists()` would miss).
fn confine_plugin_path(
    plugin_folder: &Path,
    raw: &str,
    mode: PathConfineMode,
) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if !relative_plugin_path_is_lexically_safe(trimmed) {
        return Err("Path must be relative and stay inside the plugin folder.".into());
    }
    fs::create_dir_all(plugin_folder).ok();
    let root = plugin_folder
        .canonicalize()
        .map_err(|e| format!("Could not resolve plugin folder: {}", e))?;
    let joined = plugin_folder.join(trimmed);

    // Reject any symlink along the relative path (including a dangling target symlink)
    // before falling back to lexical/ancestor checks.
    let mut walk = plugin_folder.to_path_buf();
    for component in Path::new(trimmed).components() {
        if let Component::Normal(seg) = component {
            walk.push(seg);
            if let Ok(meta) = fs::symlink_metadata(&walk) {
                if meta.file_type().is_symlink() {
                    match walk.canonicalize() {
                        Ok(resolved) if path_is_within(&resolved, &root) => {}
                        _ => {
                            return Err("Path resolves outside the plugin folder.".into());
                        }
                    }
                }
            }
        }
    }

    if joined.exists() {
        let resolved = joined
            .canonicalize()
            .map_err(|e| format!("Could not resolve path: {}", e))?;
        if !path_is_within(&resolved, &root) {
            return Err("Path resolves outside the plugin folder.".into());
        }
        return Ok(resolved);
    }

    match mode {
        PathConfineMode::ExistingOrLexical => {
            // Native libraries must exist to load; still reject a missing path whose
            // existing ancestor escaped via symlink.
            let ancestor = canonicalize_existing_ancestor(&joined)?;
            if !path_is_within(&ancestor, &root) {
                return Err("Path resolves outside the plugin folder.".into());
            }
            Ok(joined)
        }
        PathConfineMode::Write => {
            let ancestor =
                canonicalize_existing_ancestor(joined.parent().unwrap_or(plugin_folder))?;
            if !path_is_within(&ancestor, &root) {
                return Err("Path resolves outside the plugin folder.".into());
            }
            Ok(joined)
        }
    }
}

/// Plugin webhooks must use HTTPS. Plain HTTP is rejected, including localhost,
/// because payloads include local file paths.
pub fn is_https_webhook_url(url: &str) -> bool {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("").trim();
    !host.is_empty() && !host.contains(' ') && host != ":"
}

// ── Utilities ────────────────────────────────────────────────────────────────

fn slugify_id(name: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

fn expand_template(tpl: &str, p: &PlaybackEventPayload) -> String {
    tpl.replace("{event}", &p.event)
        .replace("{title}", &p.title)
        .replace("{artist}", &p.artist)
        .replace("{album}", &p.album)
        .replace("{format}", &p.format)
        .replace("{rate}", &crate::config::format_rate(p.sample_rate))
}

fn replace_case_insensitive(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return haystack.to_string();
    }
    let lower_h = haystack.to_ascii_lowercase();
    let lower_n = needle.to_ascii_lowercase();
    let mut out = String::with_capacity(haystack.len());
    let mut start = 0;
    while let Some(idx) = lower_h[start..].find(&lower_n) {
        let abs = start + idx;
        out.push_str(&haystack[start..abs]);
        out.push_str(replacement);
        start = abs + needle.len();
    }
    out.push_str(&haystack[start..]);
    out
}

#[cfg(not(target_os = "android"))]
fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

// ── Unit Tests ───────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_plugin_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sonora_plugins_test_{}_{}",
            tag,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn starter_pack_installs_validates_and_processes_dsp_cleanly() {
        let dir = temp_plugin_dir("dsp");
        let mut reg = PluginRegistry::load_from_dir(dir.clone());
        let n = reg.install_starter_plugins();
        assert_eq!(n, 3);
        assert_eq!(reg.plugins().len(), 3);
        assert!(reg.plugins().iter().all(|p| p.error.is_none()));

        let mut cfg = PluginConfig::default();
        cfg.set_enabled("studio-tube-warmth", true);
        cfg.set_enabled("analog-master-bus", true);
        cfg.set_param("studio-tube-warmth", "drive", 60.0);

        let mut chain = PluginDspChain::new(dir.clone());
        // Generate a 1 kHz stereo sine wave
        let sr = 48_000u32;
        let frames = 2048usize;
        let mut planar = vec![vec![0.0_f32; frames]; 2];
        for i in 0..frames {
            let s = (2.0 * std::f32::consts::PI * 1000.0 * (i as f32) / (sr as f32)).sin() * 0.4;
            planar[0][i] = s;
            planar[1][i] = s * 0.8;
        }
        let orig_l = planar[0].clone();

        chain.process_in_place(&mut planar, sr, &cfg);

        assert_eq!(chain.active_names().len(), 2);
        assert!(planar[0].iter().all(|v| v.is_finite()));
        assert!(planar[1].iter().all(|v| v.is_finite()));
        let max_diff = planar[0]
            .iter()
            .zip(orig_l.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            max_diff > 0.01,
            "DSP plugins should audibly transform signal"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn scaffold_import_reorder_and_metadata_rules_work() {
        let dir = temp_plugin_dir("meta");
        let mut reg = PluginRegistry::load_from_dir(dir.clone());
        reg.install_starter_plugins();
        let folder = reg
            .scaffold_new_plugin("My Bass Boost!", PluginKind::Dsp)
            .expect("scaffold");
        assert!(folder.join("manifest.json").exists());

        let mut cfg = PluginConfig::default();
        cfg.set_enabled("now-playing-bridge", true);
        cfg.ensure_in_order("studio-tube-warmth");
        cfg.ensure_in_order("my-bass-boost");
        cfg.move_plugin("my-bass-boost", -1);
        assert_eq!(cfg.order[1], "my-bass-boost");

        let mut title = "Time (Remastered)".to_string();
        let mut artist = "Pink Floyd".to_string();
        let mut album = "DSOTM".to_string();
        reg.apply_metadata_rules(&cfg, &mut title, &mut artist, &mut album);
        assert_eq!(title, "Time");

        // Invalid JSON reports a clean error instead of panicking
        let bad_dir = dir.join("broken-plugin");
        fs::create_dir_all(&bad_dir).unwrap();
        fs::write(bad_dir.join("manifest.json"), "{ not valid json").unwrap();
        reg.reload();
        let broken = reg
            .plugins()
            .iter()
            .find(|p| p.manifest.id == "broken-plugin")
            .unwrap();
        assert!(broken.error.is_some());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn confine_plugin_path_rejects_parent_and_absolute_escapes() {
        let dir = temp_plugin_dir("confine");
        let plugin = dir.join("safe-plugin");
        fs::create_dir_all(&plugin).unwrap();
        fs::write(plugin.join("inside.dll"), b"mz").unwrap();
        fs::write(dir.join("outside.dll"), b"mz").unwrap();

        let inside = confine_plugin_path(&plugin, "inside.dll", PathConfineMode::ExistingOrLexical)
            .expect("in-folder library");
        assert!(inside.ends_with("inside.dll"));

        assert!(confine_plugin_path(
            &plugin,
            "../outside.dll",
            PathConfineMode::ExistingOrLexical
        )
        .is_err());
        assert!(confine_plugin_path(
            &plugin,
            "..\\outside.dll",
            PathConfineMode::ExistingOrLexical
        )
        .is_err());
        let abs = dir.join("outside.dll");
        assert!(confine_plugin_path(
            &plugin,
            abs.to_str().unwrap(),
            PathConfineMode::ExistingOrLexical
        )
        .is_err());
        assert!(confine_plugin_path(&plugin, "now_playing.txt", PathConfineMode::Write).is_ok());
        assert!(confine_plugin_path(&plugin, "../escape.txt", PathConfineMode::Write).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn confine_plugin_path_rejects_symlink_escape() {
        let dir = temp_plugin_dir("symlink");
        let plugin = dir.join("safe-plugin");
        fs::create_dir_all(&plugin).unwrap();
        let outside = dir.join("outside.dll");
        fs::write(&outside, b"mz").unwrap();
        let link = plugin.join("linked.dll");

        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_file(&outside, &link);
        #[cfg(not(windows))]
        let linked = std::os::unix::fs::symlink(&outside, &link);

        if linked.is_err() {
            // Creating symlinks can require extra privileges; skip rather than flake.
            let _ = fs::remove_dir_all(&dir);
            return;
        }

        let err = confine_plugin_path(&plugin, "linked.dll", PathConfineMode::ExistingOrLexical)
            .expect_err("symlink escape must be rejected");
        assert!(err.contains("outside"), "unexpected error: {}", err);

        // Also test a dangling symlink pointing outside the plugin folder for Write mode
        let outside_nonexistent = dir.join("dangling_outside.txt");
        let dangling_link = plugin.join("now_playing.txt");
        #[cfg(windows)]
        let d_linked = std::os::windows::fs::symlink_file(&outside_nonexistent, &dangling_link);
        #[cfg(not(windows))]
        let d_linked = std::os::unix::fs::symlink(&outside_nonexistent, &dangling_link);
        if d_linked.is_ok() {
            let derr = confine_plugin_path(&plugin, "now_playing.txt", PathConfineMode::Write)
                .expect_err("dangling symlink escape must be rejected");
            assert!(derr.contains("outside"), "unexpected error: {}", derr);
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn webhook_https_required_and_http_rejected() {
        assert!(is_https_webhook_url("https://example.com/hook"));
        assert!(!is_https_webhook_url("http://example.com/hook"));
        assert!(!is_https_webhook_url("http://127.0.0.1:8080/hook"));
        assert!(!is_https_webhook_url("http://localhost/hook"));
        assert!(!is_https_webhook_url("https://"));
        assert!(!is_https_webhook_url("ftp://example.com/hook"));

        let mut manifest = PluginManifest {
            id: "hook".into(),
            name: "Hook".into(),
            ..Default::default()
        };
        manifest.extension = Some(ExtensionSpec {
            hooks: Some(HookSpec {
                webhook_url: Some("http://example.com/hook".into()),
                ..Default::default()
            }),
            ..Default::default()
        });
        assert!(manifest.validate().is_err());
        manifest
            .extension
            .as_mut()
            .unwrap()
            .hooks
            .as_mut()
            .unwrap()
            .webhook_url = Some("https://example.com/hook".into());
        assert!(manifest.validate().is_ok());
    }

    #[test]
    fn privileged_plugins_need_matching_consent() {
        let mut manifest = PluginManifest {
            id: "native-fx".into(),
            name: "Native FX".into(),
            dsp: Some(DspPluginSpec {
                runtime: DspRuntime::Native,
                entry: Some("fx.dll".into()),
                stages: Vec::new(),
            }),
            ..Default::default()
        };
        assert!(manifest.requires_privileged_consent());
        let fp = manifest.capability_fingerprint();
        assert!(fp.contains("native:fx.dll"));

        let loaded = LoadedPlugin {
            manifest: manifest.clone(),
            folder: PathBuf::from("."),
            error: None,
        };
        let mut cfg = PluginConfig::default();
        cfg.set_enabled("native-fx", true);
        assert!(!cfg.is_effectively_enabled(&loaded));
        cfg.record_consent("native-fx", &fp);
        assert!(cfg.is_effectively_enabled(&loaded));

        manifest.dsp.as_mut().unwrap().entry = Some("other.dll".into());
        let changed = LoadedPlugin {
            manifest,
            folder: PathBuf::from("."),
            error: None,
        };
        assert!(!cfg.is_effectively_enabled(&changed));
    }
}
