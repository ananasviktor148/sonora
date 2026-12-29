use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::hotkeys::HotkeyConfig;
use crate::plugins::PluginConfig;

static DATA_DIR_OVERRIDE: OnceLock<PathBuf> = OnceLock::new();

pub const EQ_FREQUENCIES: [f64; 10] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];

pub const EQ_LABELS: [&str; 10] = [
    "31", "62", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
];

pub const STANDARD_SAMPLE_RATES: [(u32, &str); 10] = [
    (44_100, "44.1 kHz"),
    (48_000, "48 kHz"),
    (88_200, "88.2 kHz"),
    (96_000, "96 kHz"),
    (176_400, "176.4 kHz"),
    (192_000, "192 kHz"),
    (352_800, "352.8 kHz"),
    (384_000, "384 kHz"),
    (705_600, "705.6 kHz"),
    (768_000, "768 kHz"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpsampleMode {
    Bypass,
    Factor2x,
    Factor4x,
    Factor8x,
    Fixed(u32),
}

impl UpsampleMode {
    pub fn label(&self) -> String {
        match self {
            Self::Bypass => "Bypass (Bit-Perfect)".to_string(),
            Self::Factor2x => "2x Integer Family".to_string(),
            Self::Factor4x => "4x Integer Family".to_string(),
            Self::Factor8x => "8x Integer Family".to_string(),
            Self::Fixed(r) => format!("Fixed {}", format_rate(*r)),
        }
    }

    /// Compute the target sample rate given an input sample rate, clamped to 768 kHz.
    pub fn resolve_rate(&self, input_rate: u32) -> u32 {
        if input_rate == 0 {
            return 48_000;
        }
        match self {
            Self::Bypass => input_rate,
            Self::Factor2x => (input_rate.saturating_mul(2)).min(768_000),
            Self::Factor4x => (input_rate.saturating_mul(4)).min(768_000),
            Self::Factor8x => (input_rate.saturating_mul(8)).min(768_000),
            Self::Fixed(rate) => *rate,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ResamplerQuality {
    Fast,
    High,
    Audiophile,
    Reference,
}

impl ResamplerQuality {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Fast => "Fast (64-tap Linear)",
            Self::High => "High (128-tap Blackman)",
            Self::Audiophile => "Audiophile (256-tap BH2 Cubic)",
            Self::Reference => "Reference (512-tap BH2 Cubic)",
        }
    }

    pub fn sinc_len(&self) -> usize {
        match self {
            Self::Fast => 64,
            Self::High => 128,
            Self::Audiophile => 256,
            Self::Reference => 512,
        }
    }

    pub fn oversampling_factor(&self) -> usize {
        match self {
            Self::Fast => 64,
            Self::High => 128,
            Self::Audiophile => 256,
            Self::Reference => 512,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilterRolloff {
    Sharp,
    Balanced,
    Gentle,
}

impl FilterRolloff {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Sharp => "Sharp (0.95 Nyquist)",
            Self::Balanced => "Balanced (0.91 Nyquist)",
            Self::Gentle => "Gentle / Slow (0.85 Nyquist)",
        }
    }

    pub fn f_cutoff(&self) -> f32 {
        match self {
            Self::Sharp => 0.95,
            Self::Balanced => 0.91,
            Self::Gentle => 0.85,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DsdOutputMode {
    Pcm88k,
    Pcm176k,
    Pcm352k,
    DoP,
}

impl DsdOutputMode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Pcm88k => "PCM 88.2 kHz (32-bit float)",
            Self::Pcm176k => "PCM 176.4 kHz (Audiophile)",
            Self::Pcm352k => "PCM 352.8 kHz (DXD Studio)",
            Self::DoP => "DoP v1.1 (DSD over PCM)",
        }
    }

    pub fn target_pcm_rate(&self) -> Option<u32> {
        match self {
            Self::Pcm88k => Some(88_200),
            Self::Pcm176k => Some(176_400),
            Self::Pcm352k => Some(352_800),
            Self::DoP => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DsdSettings {
    pub output_mode: DsdOutputMode,
    pub cutoff_hz: u32,
    pub gain_boost_6db: bool,
}

impl Default for DsdSettings {
    fn default() -> Self {
        Self {
            output_mode: DsdOutputMode::Pcm176k,
            cutoff_hz: 30_000,
            gain_boost_6db: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DownmixMode {
    Auto,
    NativePassthrough,
    StereoItu,
    HeadphoneSpatial,
}

impl DownmixMode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Auto => "Auto (Native / ITU Downmix)",
            Self::NativePassthrough => "Native Multi-Channel",
            Self::StereoItu => "Stereo Downmix (ITU-R BS.775)",
            Self::HeadphoneSpatial => "Headphone Spatial Crossfeed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UpmixMode {
    #[default]
    Off,
    Quad40,
    Surround51,
    Surround71,
}

impl UpmixMode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Off => "Off (Source Channels)",
            Self::Quad40 => "4.0 Quad",
            Self::Surround51 => "5.1 Surround",
            Self::Surround71 => "7.1 Surround",
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            Self::Off => "OFF",
            Self::Quad40 => "4.0",
            Self::Surround51 => "5.1",
            Self::Surround71 => "7.1",
        }
    }

    /// Resolve effective channel count after upmixing (never downmixes).
    pub fn target_channels(&self, source_channels: u16) -> u16 {
        let min_ch = match self {
            Self::Off => 0,
            Self::Quad40 => 4,
            Self::Surround51 => 6,
            Self::Surround71 => 8,
        };
        source_channels.max(min_ch)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UpmixAlgorithm {
    #[default]
    StudioSurround,
    ConcertHall,
    MultiStereo,
}

impl UpmixAlgorithm {
    pub fn label(&self) -> &'static str {
        match self {
            Self::StudioSurround => "Studio Surround (M/S Matrix)",
            Self::ConcertHall => "Concert Hall Ambience",
            Self::MultiStereo => "Multi-Channel Stereo",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MultiChannelSettings {
    pub downmix_mode: DownmixMode,
    pub include_lfe_in_downmix: bool,
    pub lfe_gain_db: f32,
    pub center_gain_db: f32,
    pub surround_gain_db: f32,
    pub crossfeed_amount: f32,
    pub upmix_mode: UpmixMode,
    pub upmix_algorithm: UpmixAlgorithm,
    /// 0.0 = focus correlated center tightly in FC; 1.0 = keep wide stereo front stage.
    pub upmix_center_width: f32,
    /// Surround channel level trim in dB (-12.0 to +3.0).
    pub upmix_surround_level_db: f32,
    /// Linkwitz-Riley 24 dB/oct subwoofer low-pass crossover frequency (40 – 160 Hz).
    pub upmix_lfe_crossover_hz: f32,
    /// Acoustic Haas delay applied to rear surrounds (0.0 – 25.0 ms).
    pub upmix_surround_delay_ms: f32,
}

impl Default for MultiChannelSettings {
    fn default() -> Self {
        Self {
            downmix_mode: DownmixMode::Auto,
            include_lfe_in_downmix: true,
            lfe_gain_db: -6.0,
            center_gain_db: -3.0,
            surround_gain_db: -3.0,
            crossfeed_amount: 0.25,
            upmix_mode: UpmixMode::Off,
            upmix_algorithm: UpmixAlgorithm::StudioSurround,
            upmix_center_width: 0.35,
            upmix_surround_level_db: -3.0,
            upmix_lfe_crossover_hz: 80.0,
            upmix_surround_delay_ms: 12.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EqFilterType {
    #[default]
    Peak,
    LowShelf,
    HighShelf,
    LowPass,
    HighPass,
    BandPass,
    Notch,
}

impl EqFilterType {
    pub fn apo_code(self) -> &'static str {
        match self {
            Self::Peak => "PK",
            Self::LowShelf => "LSC",
            Self::HighShelf => "HSC",
            Self::LowPass => "LP",
            Self::HighPass => "HP",
            Self::BandPass => "BP",
            Self::Notch => "NO",
        }
    }

    pub fn from_apo_code(code: &str) -> Self {
        match code.to_ascii_uppercase().as_str() {
            "LS" | "LSC" | "LSQ" => Self::LowShelf,
            "HS" | "HSC" | "HSQ" => Self::HighShelf,
            "LP" | "LPQ" => Self::LowPass,
            "HP" | "HPQ" => Self::HighPass,
            "BP" => Self::BandPass,
            "NO" | "NOTCH" => Self::Notch,
            _ => Self::Peak,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EqChannelTarget {
    #[default]
    All,
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomEqBand {
    pub freq_hz: f32,
    pub gain_db: f32,
    #[serde(default = "default_custom_eq_q")]
    pub q: f32,
    #[serde(default)]
    pub filter_type: EqFilterType,
    #[serde(default)]
    pub channel: EqChannelTarget,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_custom_eq_q() -> f32 {
    1.414
}

fn default_true() -> bool {
    true
}

impl CustomEqBand {
    pub fn new(freq_hz: f32) -> Self {
        Self {
            freq_hz: freq_hz.clamp(20.0, 20_000.0),
            gain_db: 0.0,
            q: 1.414,
            filter_type: EqFilterType::Peak,
            channel: EqChannelTarget::All,
            enabled: true,
        }
    }

    pub fn label(&self) -> String {
        if self.freq_hz >= 1000.0 {
            let khz = self.freq_hz / 1000.0;
            if (khz - khz.round()).abs() < 0.05 {
                format!("{}k", khz.round() as u32)
            } else {
                format!("{:.1}k", khz)
            }
        } else {
            format!("{}", self.freq_hz.round() as u32)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EqSettings {
    pub enabled: bool,
    pub preamp_db: f32,
    pub bands_db: [f32; 10],
    #[serde(default)]
    pub custom_bands: Vec<CustomEqBand>,
    #[serde(default)]
    pub prevent_clipping: bool,
    /// Stereo balance: -1.0 (full Left) .. 0.0 (Center) .. +1.0 (full Right)
    #[serde(default)]
    pub balance: f32,
    #[serde(default)]
    pub swap_lr: bool,
    #[serde(default)]
    pub mono: bool,
    pub preset_name: String,
}

impl Default for EqSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            preamp_db: 0.0,
            bands_db: [0.0; 10],
            custom_bands: Vec::new(),
            prevent_clipping: false,
            balance: 0.0,
            swap_lr: false,
            mono: false,
            preset_name: "Flat".to_string(),
        }
    }
}

impl EqSettings {
    /// Parse an Equalizer APO / Peace / AutoEQ `.txt` profile into `EqSettings`.
    /// Supports `Preamp: -4.2 dB` and `Filter N: ON PK Fc 105 Hz Gain 3.5 dB Q 0.71`.
    pub fn import_apo_text(&mut self, text: &str) -> usize {
        let mut parsed_preamp: Option<f32> = None;
        let mut imported: Vec<CustomEqBand> = Vec::new();
        let mut cur_channel = EqChannelTarget::All;

        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let lower = line.to_ascii_lowercase();
            if let Some(rest) = lower.strip_prefix("channel:") {
                let r = rest.trim();
                cur_channel = if r == "l" || r == "left" {
                    EqChannelTarget::Left
                } else if r == "r" || r == "right" {
                    EqChannelTarget::Right
                } else {
                    EqChannelTarget::All
                };
                continue;
            }
            if let Some(rest) = lower.strip_prefix("preamp:") {
                if let Some(tok) = rest.split_whitespace().next() {
                    if let Ok(db) = tok.parse::<f32>() {
                        parsed_preamp = Some(db.clamp(-24.0, 24.0));
                    }
                }
                continue;
            }
            if lower.starts_with("filter") {
                if let Some((_, rhs)) = line.split_once(':') {
                    let tokens: Vec<&str> = rhs.split_whitespace().collect();
                    if tokens.len() < 4 {
                        continue;
                    }
                    let enabled = !tokens[0].eq_ignore_ascii_case("OFF");
                    let filter_type = EqFilterType::from_apo_code(tokens[1]);
                    let mut freq_hz = None;
                    let mut gain_db = 0.0f32;
                    let mut q = 1.414f32;
                    let mut i = 2;
                    while i + 1 < tokens.len() {
                        match tokens[i].to_ascii_lowercase().as_str() {
                            "fc" => {
                                if let Ok(v) = tokens[i + 1].parse::<f32>() {
                                    freq_hz = Some(v.clamp(20.0, 20_000.0));
                                }
                                i += 2;
                            }
                            "gain" => {
                                if let Ok(v) = tokens[i + 1].parse::<f32>() {
                                    gain_db = v.clamp(-24.0, 24.0);
                                }
                                i += 2;
                            }
                            "q" => {
                                if let Ok(v) = tokens[i + 1].parse::<f32>() {
                                    q = v.clamp(0.1, 18.0);
                                }
                                i += 2;
                            }
                            _ => i += 1,
                        }
                    }
                    if let Some(hz) = freq_hz {
                        imported.push(CustomEqBand {
                            freq_hz: hz,
                            gain_db,
                            q,
                            filter_type,
                            channel: cur_channel,
                            enabled,
                        });
                    }
                }
            }
        }

        if !imported.is_empty() || parsed_preamp.is_some() {
            self.bands_db = [0.0; 10];
            self.custom_bands = imported;
            self.custom_bands.sort_by(|a, b| {
                a.freq_hz
                    .partial_cmp(&b.freq_hz)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            if let Some(pre) = parsed_preamp {
                self.preamp_db = pre;
            }
            self.enabled = true;
            self.preset_name = "APO Imported".to_string();
        }
        self.custom_bands.len()
    }

    /// Export current EQ settings as standard Equalizer APO / Peace `.txt` config.
    pub fn export_apo_text(&self) -> String {
        let mut out = String::new();
        out.push_str("# Exported from Sonora Hi-Res Audio Player (Equalizer APO / Peace format)\n");
        out.push_str(&format!("Preamp: {:.1} dB\n", self.preamp_db));
        let mut idx = 1usize;
        for (i, &gain) in self.bands_db.iter().enumerate() {
            if gain.abs() > 0.05 {
                let code = match i {
                    0 => "LSC",
                    9 => "HSC",
                    _ => "PK",
                };
                out.push_str(&format!(
                    "Filter {}: ON {} Fc {:.0} Hz Gain {:.1} dB Q 1.41\n",
                    idx, code, EQ_FREQUENCIES[i], gain
                ));
                idx += 1;
            }
        }
        for b in &self.custom_bands {
            let state_str = if b.enabled { "ON" } else { "OFF" };
            out.push_str(&format!(
                "Filter {}: {} {} Fc {:.0} Hz Gain {:.1} dB Q {:.2}\n",
                idx,
                state_str,
                b.filter_type.apo_code(),
                b.freq_hz,
                b.gain_db,
                b.q
            ));
            idx += 1;
        }
        out
    }
}

impl EqSettings {
    pub fn presets() -> &'static [(&'static str, f32, [f32; 10])] {
        &[
            ("Flat", 0.0, [0.0; 10]),
            (
                "Audiophile Warm",
                -1.0,
                [1.5, 2.0, 1.5, 0.5, 0.0, -0.5, 0.0, 1.0, 1.5, 1.0],
            ),
            (
                "Studio Reference",
                0.0,
                [0.5, 0.0, 0.0, -0.5, 0.0, 0.0, 0.5, 0.5, 1.0, 0.5],
            ),
            (
                "Vocal Clarity",
                -1.5,
                [-1.0, -0.5, 0.0, 1.5, 3.0, 3.5, 2.5, 1.0, 0.5, 0.0],
            ),
            (
                "Deep Bass",
                -3.0,
                [5.0, 4.5, 3.0, 1.0, 0.0, 0.0, 0.5, 1.0, 1.0, 0.5],
            ),
            (
                "Classical Hall",
                -1.0,
                [1.0, 0.5, 0.0, 0.0, -0.5, -0.5, 0.5, 1.5, 2.5, 2.0],
            ),
            (
                "Jazz Club",
                -1.0,
                [2.0, 1.5, 1.0, 1.5, -0.5, -0.5, 0.5, 1.5, 2.0, 1.5],
            ),
            (
                "Electronic",
                -2.5,
                [4.0, 3.5, 1.5, 0.0, -1.0, 0.5, 1.5, 2.5, 3.5, 3.0],
            ),
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AutoVolumeMode {
    Off,
    Song,
    Album,
}

impl AutoVolumeMode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Off => "Off (Original Master Level)",
            Self::Song => "Song (Normalize Each Track)",
            Self::Album => "Album (Preserve Album Dynamics)",
        }
    }

    pub fn short_label(&self) -> &'static str {
        match self {
            Self::Off => "OFF",
            Self::Song => "SONG",
            Self::Album => "ALBUM",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoVolumeSettings {
    pub mode: AutoVolumeMode,
    /// Target integrated loudness in LUFS (e.g. -16.0 audiophile, -18.0 ReplayGain, -14.0 streaming, -23.0 EBU R128).
    pub target_lufs: f32,
    /// Prevent clipping by limiting positive boost against peak level (-1.0 dBFS ceiling).
    pub prevent_clipping: bool,
    /// Prefer embedded REPLAYGAIN / R128 tags when present before falling back to EBU R128 scan.
    pub prefer_replaygain_tags: bool,
}

impl Default for AutoVolumeSettings {
    fn default() -> Self {
        Self {
            mode: AutoVolumeMode::Off,
            target_lufs: -16.0,
            prevent_clipping: true,
            prefer_replaygain_tags: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoUpdateSettings {
    /// Automatically check GitHub Releases for newer versions on startup (throttled to 6h).
    pub enabled: bool,
    /// Automatically download the installer in the background when a new version is found.
    /// Defaults to off so a newly discovered installer is fetched only after the user opts in.
    pub auto_download: bool,
    /// Version tag skipped by the user (e.g. "1.1.0"); manual checks still display it.
    pub skipped_version: Option<String>,
    /// Unix timestamp (seconds) of the last completed update check.
    pub last_checked_unix: u64,
    /// Last Sonora version for which post-update patch notes were shown (e.g. "1.2.0").
    pub last_seen_version: Option<String>,
    /// Cached release notes saved right before launching an in-app update installer.
    pub pending_patch_notes_version: Option<String>,
    pub pending_patch_notes_title: Option<String>,
    pub pending_patch_notes_body: Option<String>,
}

impl Default for AutoUpdateSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            auto_download: false,
            skipped_version: None,
            last_checked_unix: 0,
            last_seen_version: None,
            pending_patch_notes_version: None,
            pending_patch_notes_title: None,
            pending_patch_notes_body: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RepeatMode {
    #[serde(alias = "All")]
    Off,
    One,
    Once,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub volume: f32,
    pub headroom_db: f32,
    pub soft_clip: bool,
    pub selected_device: Option<String>,
    pub upsample_mode: UpsampleMode,
    pub resampler_quality: ResamplerQuality,
    pub filter_rolloff: FilterRolloff,
    pub dsd: DsdSettings,
    pub multichannel: MultiChannelSettings,
    pub eq: EqSettings,
    pub auto_volume: AutoVolumeSettings,
    pub lyrics_font_size: f32,
    pub lyrics_auto_scroll: bool,
    pub shuffle: bool,
    pub repeat_mode: RepeatMode,
    pub theme_mode: ThemeMode,
    pub wasapi_exclusive: bool,
    pub auto_update: AutoUpdateSettings,
    pub hotkeys: HotkeyConfig,
    pub plugins: PluginConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            volume: 0.80,
            headroom_db: -1.0,
            soft_clip: true,
            selected_device: None,
            upsample_mode: UpsampleMode::Bypass,
            resampler_quality: ResamplerQuality::Audiophile,
            filter_rolloff: FilterRolloff::Sharp,
            dsd: DsdSettings::default(),
            multichannel: MultiChannelSettings::default(),
            eq: EqSettings::default(),
            auto_volume: AutoVolumeSettings::default(),
            lyrics_font_size: 16.0,
            lyrics_auto_scroll: true,
            shuffle: false,
            repeat_mode: RepeatMode::Off,
            theme_mode: ThemeMode::System,
            wasapi_exclusive: false,
            auto_update: AutoUpdateSettings::default(),
            hotkeys: HotkeyConfig::default(),
            plugins: PluginConfig::default(),
        }
    }
}

impl AppConfig {
    /// Override the storage directory (used on Android to store files under `Context.filesDir`).
    #[allow(dead_code)]
    pub fn set_data_dir_override(dir: PathBuf) {
        let _ = DATA_DIR_OVERRIDE.set(dir);
    }

    pub fn data_dir() -> PathBuf {
        if let Some(dir) = DATA_DIR_OVERRIDE.get() {
            return dir.clone();
        }

        #[cfg(target_os = "windows")]
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));

        #[cfg(not(target_os = "windows"))]
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from("."));

        base.join("HiResAudioPlayer")
    }

    pub fn config_path() -> PathBuf {
        Self::data_dir().join("config.json")
    }

    pub fn lyrics_store_dir() -> PathBuf {
        Self::data_dir().join("lyrics")
    }

    pub fn playlists_path() -> PathBuf {
        Self::data_dir().join("playlists.json")
    }

    pub fn loudness_cache_path() -> PathBuf {
        Self::data_dir().join("loudness_cache.json")
    }

    pub fn plugins_dir() -> PathBuf {
        Self::data_dir().join("plugins")
    }

    pub fn updates_dir() -> PathBuf {
        Self::data_dir().join("updates")
    }

    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(content) = fs::read_to_string(&path) {
            if let Ok(mut cfg) = serde_json::from_str::<Self>(&content) {
                cfg.hotkeys.ensure_all_actions_present();
                return cfg;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = fs::write(path, json);
        }
    }
}

pub fn format_rate(rate: u32) -> String {
    if rate >= 1_000_000 {
        format!("{:.4} MHz", rate as f64 / 1_000_000.0)
    } else if rate >= 1_000 {
        let khz = rate as f64 / 1_000.0;
        if (khz - khz.round()).abs() < 0.01 {
            format!("{} kHz", khz.round() as u32)
        } else {
            format!("{:.1} kHz", khz)
        }
    } else {
        format!("{} Hz", rate)
    }
}
