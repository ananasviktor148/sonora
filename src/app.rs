use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;

use crate::audio::decoder::{
    channel_layout_label, is_supported_audio_file, probe_track_info, TrackInfo,
    SUPPORTED_AUDIO_EXTENSIONS,
};
use crate::audio::demo::{
    demo_spec_for_path, demo_track_info, generate_swiss_cover_rgba, DEMO_CATALOG,
};
use crate::audio::dsd::default_channel_labels;
use crate::audio::dsp::{ChannelMuteSolo, SpectrumAnalyzer, SPECTRUM_BANDS};
use crate::audio::loudness::{
    invalidate_cached_loudness, resolve_auto_volume, try_resolve_auto_volume_fast, AutoVolumeResult,
};
use crate::audio::ringbuf::{MAX_METER_CHANNELS, VISUALIZER_FFT_SIZE};
use crate::audio::{AudioCommand, AudioEngine, AutoVolumeStatus, PlaybackState, PlaybackStatus};
use crate::config::{
    format_rate, AppConfig, AutoVolumeMode, CustomEqBand, DownmixMode, DsdOutputMode,
    EqChannelTarget, EqFilterType, EqSettings, FilterRolloff, RepeatMode, ResamplerQuality,
    ThemeMode, UpmixAlgorithm, UpmixMode, UpsampleMode, EQ_FREQUENCIES, EQ_LABELS,
    STANDARD_SAMPLE_RATES,
};
use crate::hotkeys::manager::GlobalHotkeyManager;
use crate::hotkeys::{HotkeyAction, HotkeyCategory, HotkeyCode, HotkeyCombo, HotkeyScope};
use crate::lyrics::{self, is_lyrics_file, LyricsDocument, SUPPORTED_LYRICS_EXTENSIONS};
use crate::playlists::{
    export_m3u8, is_playlist_file, parse_m3u_file, PlaylistEntry, PlaylistLibrary, ShuffleDeck,
};
use crate::plugins::{
    self, DspRuntime, PlaybackEventPayload, PluginKind, PluginRegistry, PluginsUiSnapshot,
};
use crate::updater::{
    format_bytes, now_unix_secs, open_url_in_browser, should_show_post_update_notes, UpdateManager,
    UpdateState, CURRENT_RELEASE_NOTES, CURRENT_RELEASE_TITLE, CURRENT_VERSION,
    GITHUB_RELEASES_PAGE, GITHUB_REPO,
};

// ── Atelier R1 Live Light / Dark Theme Engine (Braun / Dieter Rams Tactile) ─
thread_local! {
    static ATELIER_DARK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[inline(always)]
fn atelier_is_dark() -> bool {
    ATELIER_DARK.with(|c| c.get())
}

#[inline(always)]
fn set_atelier_dark(dark: bool) {
    ATELIER_DARK.with(|c| c.set(dark));
}

#[inline(always)]
fn bg_chassis() -> egui::Color32 {
    if atelier_is_dark() {
        egui::Color32::from_rgb(21, 21, 19) // #151513 anodized black
    } else {
        egui::Color32::from_rgb(236, 234, 228) // #ECEAE4 warm matte alabaster
    }
}
#[inline(always)]
fn bg_panel() -> egui::Color32 {
    if atelier_is_dark() {
        egui::Color32::from_rgb(21, 21, 19) // #151513 unified chassis
    } else {
        egui::Color32::from_rgb(236, 234, 228) // #ECEAE4 unified chassis
    }
}
#[inline(always)]
fn bg_card() -> egui::Color32 {
    if atelier_is_dark() {
        egui::Color32::from_rgb(30, 30, 27) // #1E1E1B floating dock & cards
    } else {
        egui::Color32::from_rgb(246, 244, 239) // #F6F4EF warm paper cards & dock
    }
}
#[inline(always)]
fn bg_control() -> egui::Color32 {
    if atelier_is_dark() {
        egui::Color32::from_rgb(38, 38, 34) // #262622 tactile control
    } else {
        egui::Color32::from_rgb(227, 224, 216) // #E3E0D8 subtle chip fill
    }
}
#[inline(always)]
fn bg_control_hover() -> egui::Color32 {
    if atelier_is_dark() {
        egui::Color32::from_rgb(48, 47, 42) // #302F2A hover lift
    } else {
        egui::Color32::from_rgb(218, 214, 205) // #DAD6CD hover lift
    }
}
#[inline(always)]
fn bg_well() -> egui::Color32 {
    if atelier_is_dark() {
        egui::Color32::from_rgb(25, 25, 22) // #191916 recessed well
    } else {
        egui::Color32::from_rgb(244, 241, 235) // #F4F1EB warm gallery well
    }
}
#[inline(always)]
fn border_subtle() -> egui::Color32 {
    if atelier_is_dark() {
        egui::Color32::from_rgb(46, 45, 40) // #2E2D28 1px hairline
    } else {
        egui::Color32::from_rgb(212, 208, 199) // #D4D0C7 1px hairline
    }
}
#[inline(always)]
fn border_strong() -> egui::Color32 {
    if atelier_is_dark() {
        egui::Color32::from_rgb(72, 70, 63) // #48463F dock & active border
    } else {
        egui::Color32::from_rgb(184, 179, 168) // #B8B3A8 dock & active border
    }
}
#[inline(always)]
fn text_primary() -> egui::Color32 {
    if atelier_is_dark() {
        egui::Color32::from_rgb(241, 238, 231) // #F1EEE7 warm ivory ink
    } else {
        egui::Color32::from_rgb(26, 26, 24) // #1A1A18 deep charcoal ink
    }
}
#[inline(always)]
fn text_secondary() -> egui::Color32 {
    if atelier_is_dark() {
        egui::Color32::from_rgb(184, 180, 170) // #B8B4AA WCAG AA
    } else {
        egui::Color32::from_rgb(79, 77, 71) // #4F4D47 WCAG AA
    }
}
#[inline(always)]
fn text_muted() -> egui::Color32 {
    if atelier_is_dark() {
        egui::Color32::from_rgb(150, 146, 136) // #969288 WCAG AA (>=5.0:1)
    } else {
        egui::Color32::from_rgb(95, 92, 84) // #5F5C54 WCAG AA (>=5.4:1)
    }
}
#[inline(always)]
fn accent_signal() -> egui::Color32 {
    if atelier_is_dark() {
        egui::Color32::from_rgb(240, 106, 62) // #F06A3E Braun vermilion (dark AA)
    } else {
        egui::Color32::from_rgb(179, 56, 14) // #B3380E Braun vermilion (light AA >=4.56:1 on all surfaces)
    }
}
#[inline(always)]
fn accent_signal_hover() -> egui::Color32 {
    if atelier_is_dark() {
        egui::Color32::from_rgb(247, 123, 82) // #F77B52 hover lift (dark AA)
    } else {
        egui::Color32::from_rgb(158, 47, 11) // #9E2F0B hover press (light AA)
    }
}
#[inline(always)]
fn on_accent_signal() -> egui::Color32 {
    if atelier_is_dark() {
        egui::Color32::from_rgb(21, 21, 19) // #151513 high-contrast ink on #F06A3E
    } else {
        egui::Color32::WHITE // #FFFFFF high-contrast ink on #B3380E (6.02:1)
    }
}
#[inline(always)]
fn status_active() -> egui::Color32 {
    if atelier_is_dark() {
        egui::Color32::from_rgb(94, 194, 105) // #5EC269 active green LED (dark AA)
    } else {
        egui::Color32::from_rgb(27, 110, 64) // #1B6E40 high-contrast emerald (>=4.75:1 on all surfaces)
    }
}
#[inline(always)]
fn status_warn() -> egui::Color32 {
    if atelier_is_dark() {
        egui::Color32::from_rgb(232, 170, 79) // #E8AA4F warm amber (dark AA)
    } else {
        egui::Color32::from_rgb(135, 88, 0) // #875800 readable amber (>=5.6:1)
    }
}
#[inline(always)]
fn status_danger() -> egui::Color32 {
    if atelier_is_dark() {
        egui::Color32::from_rgb(244, 107, 104) // #F46B68 danger red (dark AA)
    } else {
        egui::Color32::from_rgb(184, 36, 38) // #B82426 danger red (>=4.80:1 on all surfaces)
    }
}
#[inline(always)]
fn on_status_danger() -> egui::Color32 {
    if atelier_is_dark() {
        egui::Color32::from_rgb(21, 21, 19) // #151513 high-contrast ink on #F46B68
    } else {
        egui::Color32::WHITE // #FFFFFF high-contrast ink on #B82426 (6.33:1)
    }
}

// Geometry & Control Metrics (Atelier R1 Tactile Hardware)
const RADIUS_CONTROL: u8 = 6;
const RADIUS_PANEL: u8 = 10;
const CONTROL_H_COMPACT: f32 = 30.0;
const CONTROL_H_STD: f32 = 34.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EqBandSelection {
    Core(usize),
    Custom(usize),
}

const EDITORIAL_FONT: &str = "editorial";

// Consistent vertical & horizontal spacing rhythm across all UI sections
const SPACE_XS: f32 = 4.0;
const SPACE_SM: f32 = 8.0;
const SPACE_MD: f32 = 12.0;
const SPACE_LG: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CenterTab {
    NowPlaying,
    UpsamplerDsd,
    MultiChannel,
    Equalizer,
    Plugins,
}

#[derive(Debug, Clone)]
enum PlaylistEditorMode {
    Create {
        copy_current: bool,
        seed_track: Option<PlaylistEntry>,
    },
    Rename(String),
}

#[derive(Debug, Clone)]
enum LyricsState {
    Empty,
    Loading,
    Loaded(LyricsDocument),
    NotFound,
}

struct ToastMessage {
    text: String,
    is_error: bool,
    expires_at: Instant,
    undo_clear: bool,
}

struct ClearedPlaylistUndo {
    playlist_id: String,
    playlist_name: String,
    tracks: Vec<PlaylistEntry>,
    was_playing_index: Option<usize>,
}

#[derive(Debug, Clone)]
struct PendingPlaylistDelete {
    playlist_id: String,
    playlist_name: String,
    track_count: usize,
}

#[derive(Clone)]
struct PendingPluginConsent {
    plugin_id: String,
    plugin_name: String,
    explanation: String,
    fingerprint: String,
}

pub struct AudioPlayerApp {
    engine: AudioEngine,
    config: AppConfig,
    library: PlaylistLibrary,
    playing_playlist_id: Option<String>,
    current_index: Option<usize>,
    shuffle_deck: ShuffleDeck,
    playlist_editor: Option<PlaylistEditorMode>,
    playlist_editor_focus: bool,
    playlist_name_buf: String,
    search_query: String,
    active_tab: CenterTab,
    show_library_panel: bool,
    show_lyrics_panel: bool,
    show_lyrics_tools: bool,
    show_signal_chain: bool,
    reduced_motion: bool,

    // Playback state cache
    status: PlaybackStatus,
    track_info: Option<TrackInfo>,
    album_art_texture: Option<egui::TextureHandle>,
    album_art_path: Option<PathBuf>,
    album_art_tint: Option<egui::Color32>,
    muted: bool,
    seeking: bool,
    seek_preview: f64,

    // Multi-channel mute/solo & metering
    mute_solo: ChannelMuteSolo,
    spectrum: SpectrumAnalyzer,
    fft_scratch: [f32; VISUALIZER_FFT_SIZE],
    smooth_peaks: [f32; MAX_METER_CHANNELS],
    smooth_rms: [f32; MAX_METER_CHANNELS],
    peak_hold: [f32; MAX_METER_CHANNELS],

    // Lyrics state
    lyrics_state: Arc<Mutex<LyricsState>>,
    lyrics_generation: Arc<Mutex<u64>>,
    lyrics_offset_ms: i64,
    last_scrolled_lyric_line: Option<usize>,
    lyrics_force_scroll: bool,
    lyrics_reset_scroll_to_top: bool,
    lyrics_last_scroll_y: f32,
    lyrics_programmatic_scroll: bool,
    editing_lyrics: bool,
    lyrics_editor_buf: String,

    // Auto Adjust Playback Volume (AudioGate loudness analysis generation)
    auto_volume_generation: Arc<Mutex<u64>>,

    // Hotkeys & global system-wide shortcuts
    global_hotkeys: GlobalHotkeyManager,
    show_hotkeys_modal: bool,
    recording_hotkey: Option<(HotkeyAction, HotkeyScope)>,
    focus_search_requested: bool,

    // Safe Undo & Notifications
    cleared_playlist_undo: Option<ClearedPlaylistUndo>,
    pending_delete_playlist: Option<PendingPlaylistDelete>,
    pending_plugin_consent: Option<PendingPluginConsent>,
    toast: Option<ToastMessage>,

    // Custom Plugins Host & UI State
    plugin_registry: PluginRegistry,
    plugins_snapshot: Option<PluginsUiSnapshot>,
    plugins_snapshot_dirty: bool,
    plugins_snapshot_at: Instant,
    new_plugin_name_buf: String,
    new_plugin_kind: PluginKind,
    show_plugin_author_spec: bool,
    new_eq_freq_buf: String,
    // Atelier R1 Live Theme, Simplified Upsampler & Peace EQ Studio
    last_applied_dark: Option<bool>,
    cached_sys_dark: bool,
    last_sys_theme_check: Instant,
    upsampler_adv_open: bool,
    eq_selected_band: EqBandSelection,
    eq_slot_is_b: bool,
    eq_slot_b: EqSettings,
    show_apo_modal: bool,
    apo_text_buf: String,
    taskbar_icon_applied: bool,
    // Automatic GitHub Releases updater & post-update patch notes
    updater: UpdateManager,
    show_update_modal: bool,
    show_patch_notes_modal: bool,
    patch_notes_title: String,
    patch_notes_body: String,
    update_banner_dismissed_ver: Option<String>,
    auto_update_boot_checked: bool,
    app_started_at: Instant,
    // Play Next / Up Next queue
    up_next_queue: VecDeque<UpNextItem>,
}

#[derive(Debug, Clone)]
struct UpNextItem {
    playlist_id: String,
    entry: PlaylistEntry,
}

impl AudioPlayerApp {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        install_editorial_fonts(&cc.egui_ctx);
        apply_swiss_theme(&cc.egui_ctx);

        let config_existed = AppConfig::config_path().exists();
        let mut config = AppConfig::load();
        let mut show_patch_notes_modal = false;
        let mut patch_notes_title = CURRENT_RELEASE_TITLE.to_string();
        let mut patch_notes_body = CURRENT_RELEASE_NOTES.to_string();
        if should_show_post_update_notes(
            config_existed,
            config.auto_update.last_seen_version.as_deref(),
            CURRENT_VERSION,
        ) {
            if config.auto_update.pending_patch_notes_version.as_deref() == Some(CURRENT_VERSION) {
                if let Some(ref t) = config.auto_update.pending_patch_notes_title {
                    if !t.trim().is_empty() {
                        patch_notes_title = t.clone();
                    }
                }
                if let Some(ref b) = config.auto_update.pending_patch_notes_body {
                    if !b.trim().is_empty() {
                        patch_notes_body = b.clone();
                    }
                }
            }
            show_patch_notes_modal = true;
            config.auto_update.last_seen_version = Some(CURRENT_VERSION.to_string());
            config.auto_update.pending_patch_notes_version = None;
            config.auto_update.pending_patch_notes_title = None;
            config.auto_update.pending_patch_notes_body = None;
            config.save();
        } else if config.auto_update.last_seen_version.as_deref() != Some(CURRENT_VERSION)
            && std::env::var_os("SONORA_DISABLE_AUTO_UPDATE").is_none()
        {
            config.auto_update.last_seen_version = Some(CURRENT_VERSION.to_string());
            config.save();
        }
        let engine = AudioEngine::new(config.clone());
        let library = PlaylistLibrary::load();
        let initial_pl_id = library.active_id.clone();
        let has_tracks = library
            .active()
            .map(|p| !p.tracks.is_empty())
            .unwrap_or(false);

        let repaint_ctx = cc.egui_ctx.clone();
        let global_hotkeys = GlobalHotkeyManager::new(
            &config.hotkeys,
            Arc::new(move || repaint_ctx.request_repaint()),
        );

        let reduced_motion = prefers_reduced_motion();
        let plugin_registry = PluginRegistry::load_default();
        let initial_tab = match std::env::var("SONORA_INITIAL_TAB")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "upsampler" => CenterTab::UpsamplerDsd,
            "multichannel" => CenterTab::MultiChannel,
            "eq" | "equalizer" => CenterTab::Equalizer,
            "plugins" => CenterTab::Plugins,
            _ => CenterTab::NowPlaying,
        };

        let mut app = Self {
            engine,
            config,
            library,
            playing_playlist_id: None,
            current_index: None,
            shuffle_deck: ShuffleDeck::new(),
            playlist_editor: None,
            playlist_editor_focus: false,
            playlist_name_buf: String::new(),
            search_query: String::new(),
            active_tab: initial_tab,
            show_library_panel: true,
            show_lyrics_panel: false,
            show_lyrics_tools: false,
            show_signal_chain: false,
            reduced_motion,
            status: PlaybackStatus::default(),
            track_info: None,
            album_art_texture: None,
            album_art_path: None,
            album_art_tint: None,
            muted: false,
            seeking: false,
            seek_preview: 0.0,
            mute_solo: ChannelMuteSolo::default(),
            spectrum: SpectrumAnalyzer::new(),
            fft_scratch: [0.0; VISUALIZER_FFT_SIZE],
            smooth_peaks: [0.0; MAX_METER_CHANNELS],
            smooth_rms: [0.0; MAX_METER_CHANNELS],
            peak_hold: [0.0; MAX_METER_CHANNELS],
            lyrics_state: Arc::new(Mutex::new(LyricsState::Empty)),
            lyrics_generation: Arc::new(Mutex::new(0)),
            lyrics_offset_ms: 0,
            last_scrolled_lyric_line: None,
            lyrics_force_scroll: true,
            lyrics_reset_scroll_to_top: true,
            lyrics_last_scroll_y: 0.0,
            lyrics_programmatic_scroll: false,
            editing_lyrics: false,
            lyrics_editor_buf: String::new(),
            auto_volume_generation: Arc::new(Mutex::new(0)),
            global_hotkeys,
            show_hotkeys_modal: false,
            recording_hotkey: None,
            focus_search_requested: false,
            cleared_playlist_undo: None,
            pending_delete_playlist: None,
            pending_plugin_consent: None,
            toast: None,
            plugin_registry,
            plugins_snapshot: None,
            plugins_snapshot_dirty: true,
            plugins_snapshot_at: Instant::now(),
            new_plugin_name_buf: String::new(),
            new_plugin_kind: PluginKind::Dsp,
            show_plugin_author_spec: false,
            new_eq_freq_buf: String::new(),
            last_applied_dark: None,
            cached_sys_dark: detect_system_dark_mode(&cc.egui_ctx),
            last_sys_theme_check: Instant::now(),
            upsampler_adv_open: false,
            eq_selected_band: EqBandSelection::Core(0),
            eq_slot_is_b: false,
            eq_slot_b: EqSettings {
                enabled: true,
                preamp_db: -5.5,
                bands_db: [5.5, 4.0, 1.5, -1.0, 0.0, 0.5, 2.0, 3.5, 1.0, -1.0],
                preset_name: "Harman Over-Ear".into(),
                ..Default::default()
            },
            show_apo_modal: false,
            apo_text_buf: String::new(),
            taskbar_icon_applied: false,
            updater: UpdateManager::new(AppConfig::updates_dir()),
            show_update_modal: false,
            show_patch_notes_modal,
            patch_notes_title,
            patch_notes_body,
            update_banner_dismissed_ver: None,
            auto_update_boot_checked: false,
            app_started_at: Instant::now(),
            up_next_queue: VecDeque::new(),
        };

        // Pre-stage Track 01 of the active playlist (paused, ready to inspect or play)
        if has_tracks {
            app.load_from_playlist(&initial_pl_id, 0, false);
        }

        app
    }

    pub fn open_initial_paths(&mut self, paths: Vec<PathBuf>) {
        self.ingest_paths(paths, true);
    }

    fn show_toast(&mut self, msg: impl Into<String>, is_error: bool) {
        self.toast = Some(ToastMessage {
            text: msg.into(),
            is_error,
            expires_at: Instant::now() + Duration::from_secs(4),
            undo_clear: false,
        });
    }

    fn show_undo_clear_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some(ToastMessage {
            text: msg.into(),
            is_error: false,
            expires_at: Instant::now() + Duration::from_secs(8),
            undo_clear: true,
        });
    }

    fn undo_clear_playlist(&mut self) {
        let Some(undo) = self.cleared_playlist_undo.take() else {
            return;
        };
        let restored = undo.tracks.len();
        if let Some(pl) = self.library.get_mut(&undo.playlist_id) {
            pl.tracks = undo.tracks;
            if self.playing_playlist_id.as_deref() == Some(undo.playlist_id.as_str()) {
                self.current_index = undo.was_playing_index;
            }
            self.library.save();
            self.show_toast(
                format!(
                    "RESTORED {} TRACK{} TO {}",
                    restored,
                    if restored == 1 { "" } else { "S" },
                    undo.playlist_name.to_uppercase()
                ),
                false,
            );
        }
    }

    fn push_config(&mut self) {
        self.config.save();
        self.engine
            .send(AudioCommand::UpdateConfig(Box::new(self.config.clone())));
    }

    fn add_audio_files_dialog(&mut self) {
        let files = rfd::FileDialog::new()
            .set_title("Add Hi-Res Audio Files or Playlists")
            .add_filter("All Audio & Media Formats", SUPPORTED_AUDIO_EXTENSIONS)
            .add_filter("DSD Audio (DSF / DFF)", &["dsf", "dff"])
            .add_filter(
                "Lossless PCM (FLAC / WAV / ALAC / AIFF / WV / APE)",
                &["flac", "wav", "alac", "m4a", "aiff", "aif", "wv", "ape", "caf"],
            )
            .add_filter("Playlists (M3U / M3U8)", &["m3u", "m3u8"])
            .add_filter("All Files", &["*"])
            .pick_files();

        if let Some(paths) = files {
            self.ingest_paths(paths, false);
        }
    }

    fn add_folder_dialog(&mut self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Add Music Folder")
            .pick_folder()
        {
            self.ingest_paths(vec![folder], false);
        }
    }

    fn import_m3u_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Import Playlist (.m3u / .m3u8)")
            .add_filter("M3U Playlists", &["m3u", "m3u8"])
            .pick_file()
        {
            self.import_m3u_from_path(&path);
        }
    }

    fn import_m3u_from_path(&mut self, path: &Path) {
        match parse_m3u_file(path) {
            Ok((name, entries)) => {
                let count = entries.len();
                let id = self.library.create_playlist(&name, entries);
                self.library.save();
                self.show_toast(
                    format!("IMPORTED PLAYLIST · {} ({} TRACKS)", name.to_uppercase(), count),
                    false,
                );
                if count > 0 && self.status.state != PlaybackState::Playing {
                    self.load_from_playlist(&id, 0, false);
                }
            }
            Err(e) => self.show_toast(format!("IMPORT FAILED · {}", e), true),
        }
    }

    fn export_active_playlist_dialog(&mut self) {
        let Some(pl) = self.library.active().cloned() else {
            return;
        };
        let exportable = pl.tracks.iter().filter(|t| !t.is_demo).count();
        if exportable == 0 {
            self.show_toast(
                "NO LOCAL TRACKS TO EXPORT · ADD AUDIO FILES FIRST",
                true,
            );
            return;
        }
        let default_name = format!("{}.m3u8", pl.name);
        if let Some(dest) = rfd::FileDialog::new()
            .set_title("Export Playlist (.m3u8)")
            .set_file_name(&default_name)
            .add_filter("M3U8 Playlist", &["m3u8"])
            .save_file()
        {
            match export_m3u8(&pl, &dest) {
                Ok(()) => self.show_toast(
                    format!(
                        "EXPORTED {} TRACK{} · {}",
                        exportable,
                        if exportable == 1 { "" } else { "S" },
                        pl.name.to_uppercase()
                    ),
                    false,
                ),
                Err(e) => self.show_toast(format!("EXPORT FAILED · {}", e), true),
            }
        }
    }

    fn start_create_playlist(&mut self, copy_current: bool, seed_track: Option<PlaylistEntry>) {
        self.playlist_name_buf = format!("Playlist {:02}", self.library.playlists.len() + 1);
        self.playlist_editor = Some(PlaylistEditorMode::Create {
            copy_current,
            seed_track,
        });
        self.playlist_editor_focus = true;
    }

    fn start_rename_active_playlist(&mut self) {
        if let Some(pl) = self.library.active() {
            self.playlist_name_buf = pl.name.clone();
            self.playlist_editor = Some(PlaylistEditorMode::Rename(pl.id.clone()));
            self.playlist_editor_focus = true;
        }
    }

    fn commit_playlist_editor(&mut self) {
        let Some(mode) = self.playlist_editor.take() else {
            return;
        };
        let name = self.playlist_name_buf.trim().to_string();
        match mode {
            PlaylistEditorMode::Create {
                copy_current,
                seed_track,
            } => {
                let tracks = if let Some(track) = seed_track {
                    vec![track]
                } else if copy_current {
                    self.library
                        .active()
                        .map(|p| p.tracks.clone())
                        .unwrap_or_default()
                } else {
                    Vec::new()
                };
                let count = tracks.len();
                let new_id = self.library.create_playlist(&name, tracks);
                let final_name = self
                    .library
                    .get(&new_id)
                    .map(|p| p.name.clone())
                    .unwrap_or(name);
                self.library.save();
                self.show_toast(
                    if count > 0 {
                        format!(
                            "CREATED PLAYLIST · {} ({} TRACK{})",
                            final_name.to_uppercase(),
                            count,
                            if count == 1 { "" } else { "S" }
                        )
                    } else {
                        format!("CREATED PLAYLIST · {}", final_name.to_uppercase())
                    },
                    false,
                );
            }
            PlaylistEditorMode::Rename(id) => {
                if self.library.rename_playlist(&id, &name) {
                    self.library.save();
                    self.show_toast(
                        format!("RENAMED PLAYLIST · {}", name.to_uppercase()),
                        false,
                    );
                }
            }
        }
        self.playlist_name_buf.clear();
    }

    fn ingest_paths(&mut self, paths: Vec<PathBuf>, autoplay_if_idle: bool) {
        let mut added_audio = 0usize;
        let mut first_new_index: Option<usize> = None;
        let mut dropped_lyrics: Option<PathBuf> = None;
        let mut dropped_playlists: Vec<PathBuf> = Vec::new();

        let mut stack = paths;
        let mut collected = Vec::new();
        while let Some(p) = stack.pop() {
            if p.is_dir() {
                if let Ok(rd) = std::fs::read_dir(&p) {
                    let mut children: Vec<PathBuf> =
                        rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
                    children.sort();
                    children.reverse();
                    stack.extend(children);
                }
            } else {
                collected.push(p);
            }
        }

        let target_pl_id = self.library.active_id.clone();

        // If user is on the untouched Studio Reference playlist (all demo tracks) and drops real audio,
        // replace the demo tracks in that playlist cleanly with their real music.
        let has_real_audio_incoming = collected.iter().any(|p| is_supported_audio_file(p));
        let replace_demo_in_active = has_real_audio_incoming
            && target_pl_id == "pl-studio-reference"
            && self
                .library
                .active()
                .map(|p| !p.tracks.is_empty() && p.tracks.iter().all(|t| t.is_demo))
                .unwrap_or(false);
        if replace_demo_in_active {
            if let Some(pl) = self.library.active_mut() {
                pl.tracks.clear();
            }
            if self.playing_playlist_id.as_deref() == Some(target_pl_id.as_str()) {
                self.current_index = None;
            }
        }

        for p in collected {
            if p.file_name()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("manifest.json"))
                .unwrap_or(false)
            {
                if let Ok(raw) = std::fs::read_to_string(&p) {
                    match self.plugin_registry.import_manifest_json(&raw) {
                        Ok(m) => {
                            self.config.plugins.ensure_in_order(&m.id);
                            self.push_config();
                            self.engine.send(AudioCommand::ReloadPlugins);
                            self.show_toast(
                                format!("INSTALLED PLUGIN · {}", m.name.to_uppercase()),
                                false,
                            );
                        }
                        Err(err) => {
                            self.show_toast(format!("PLUGIN IMPORT FAILED · {}", err), true);
                        }
                    }
                }
                continue;
            }
            if is_playlist_file(&p) {
                dropped_playlists.push(p);
                continue;
            }
            if is_lyrics_file(&p) {
                dropped_lyrics = Some(p);
                continue;
            }
            if is_supported_audio_file(&p) {
                let info = probe_track_info(&p);
                if let Some(pl) = self.library.get_mut(&target_pl_id) {
                    if first_new_index.is_none() {
                        first_new_index = Some(pl.tracks.len());
                    }
                    pl.tracks.push(PlaylistEntry::from_info(info));
                    added_audio += 1;
                }
            }
        }

        for m3u in dropped_playlists {
            self.import_m3u_from_path(&m3u);
        }

        if let Some(lyrics_path) = dropped_lyrics {
            self.upload_lyrics_from_path(&lyrics_path);
        }

        if added_audio > 0 {
            self.library.save();
            let pl_name = self
                .library
                .get(&target_pl_id)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "PLAYLIST".into());
            self.show_toast(
                format!(
                    "ADDED {} TRACK{} TO {}",
                    added_audio,
                    if added_audio == 1 { "" } else { "S" },
                    pl_name.to_uppercase()
                ),
                false,
            );
            if (autoplay_if_idle || self.current_index.is_none())
                && self.status.state != PlaybackState::Playing
            {
                if let Some(idx) = first_new_index {
                    self.load_from_playlist(&target_pl_id, idx, true);
                }
            }
        }
    }

    fn load_from_playlist(&mut self, playlist_id: &str, index: usize, autoplay: bool) {
        let (entry, pl_len) = match self.library.get(playlist_id).and_then(|pl| {
            pl.tracks
                .get(index)
                .cloned()
                .map(|e| (e, pl.tracks.len()))
        }) {
            Some(pair) => pair,
            None => return,
        };

        self.playing_playlist_id = Some(playlist_id.to_string());
        self.current_index = Some(index);
        self.shuffle_deck
            .on_track_loaded(playlist_id, pl_len, index);
        self.album_art_texture = None;
        self.album_art_path = None;
        self.album_art_tint = None;
        self.editing_lyrics = false;
        self.lyrics_offset_ms = 0;
        self.last_scrolled_lyric_line = None;
        self.lyrics_force_scroll = true;
        self.lyrics_reset_scroll_to_top = true;
        self.lyrics_last_scroll_y = 0.0;
        self.mute_solo = ChannelMuteSolo::default();
        self.engine
            .send(AudioCommand::SetChannelMuteSolo(self.mute_solo.clone()));

        self.engine.send(AudioCommand::Load {
            path: entry.path.clone(),
            start_at: 0.0,
            autoplay,
        });

        self.trigger_auto_volume(Some(entry.path.clone()), false);
        let mut hook_title = entry.title.clone();
        let mut hook_artist = entry.artist.clone();
        let mut hook_album = entry.album.clone();
        self.plugin_registry.apply_metadata_rules(
            &self.config.plugins,
            &mut hook_title,
            &mut hook_artist,
            &mut hook_album,
        );
        self.load_lyrics_for_track(&entry.path, &hook_artist, &hook_title, false);
        if autoplay {
            self.plugin_registry.dispatch_playback_event(
                &self.config.plugins,
                PlaybackEventPayload {
                    event: "track_start".into(),
                    title: hook_title,
                    artist: hook_artist,
                    album: hook_album,
                    format: entry.format.clone(),
                    sample_rate: entry.sample_rate,
                    duration: entry.duration,
                    file_path: entry.path.to_string_lossy().into_owned(),
                },
            );
        }
    }

    fn collect_album_peer_paths(&self, track_path: &Path) -> Vec<PathBuf> {
        let pid = self.playback_playlist_id();
        let Some(pl) = self.library.get(&pid) else {
            return vec![track_path.to_path_buf()];
        };

        // Determine album name from playlist entry or current TrackInfo
        let entry_album = pl
            .tracks
            .iter()
            .find(|t| t.path == track_path)
            .map(|t| t.album.trim().to_string())
            .filter(|a| !a.is_empty())
            .or_else(|| {
                self.track_info
                    .as_ref()
                    .filter(|info| info.file_path == track_path)
                    .map(|info| info.album.trim().to_string())
                    .filter(|a| !a.is_empty())
            });

        let mut peers = Vec::new();
        if let Some(ref album_name) = entry_album {
            let needle = album_name.to_ascii_lowercase();
            for t in &pl.tracks {
                if t.album.trim().to_ascii_lowercase() == needle {
                    peers.push(t.path.clone());
                }
            }
        } else if demo_spec_for_path(track_path).is_none() {
            if let Some(parent) = track_path.parent() {
                for t in &pl.tracks {
                    if !t.is_demo && t.path.parent() == Some(parent) {
                        peers.push(t.path.clone());
                    }
                }
            }
        }

        if !peers.iter().any(|p| p == track_path) {
            peers.insert(0, track_path.to_path_buf());
        }
        peers
    }

    fn auto_volume_cmd_from_result(res: AutoVolumeResult) -> AudioCommand {
        let active = res.mode != AutoVolumeMode::Off;
        AudioCommand::SetAutoVolume {
            gain_db: if active { res.gain_db } else { 0.0 },
            status: AutoVolumeStatus {
                active,
                analyzing: false,
                mode: res.mode,
                applied_gain_db: if active { res.gain_db } else { 0.0 },
                measured_lufs: if active {
                    Some(res.measured_lufs)
                } else {
                    None
                },
                peak_dbfs: res.peak_dbfs,
                peak_limited: res.peak_limited,
                bypassed_for_dop: false,
                source_label: res.source_label,
            },
        }
    }

    fn trigger_auto_volume(&self, explicit_path: Option<PathBuf>, force_rescan: bool) {
        let gen = {
            let mut g = self.auto_volume_generation.lock().unwrap();
            *g += 1;
            *g
        };

        let av_cfg = self.config.auto_volume.clone();
        if av_cfg.mode == AutoVolumeMode::Off {
            self.engine.send(AudioCommand::SetAutoVolume {
                gain_db: 0.0,
                status: AutoVolumeStatus::default(),
            });
            return;
        }

        let Some(track_path) = explicit_path.or_else(|| self.current_track_path()) else {
            return;
        };

        let album_peers = if av_cfg.mode == AutoVolumeMode::Album {
            self.collect_album_peer_paths(&track_path)
        } else {
            vec![track_path.clone()]
        };

        if force_rescan {
            invalidate_cached_loudness(&album_peers);
        } else if let Some(fast_res) =
            try_resolve_auto_volume_fast(&track_path, &album_peers, &av_cfg, &self.config.dsd)
        {
            self.engine.send(Self::auto_volume_cmd_from_result(fast_res));
            return;
        }

        // Cache miss / rescan requested: run ITU-R BS.1770-4 loudness scan asynchronously
        self.engine
            .send(AudioCommand::SetAutoVolumeAnalyzing(av_cfg.mode));

        let gen_arc = Arc::clone(&self.auto_volume_generation);
        let cmd_tx = self.engine.command_sender();
        let dsd_cfg = self.config.dsd.clone();

        std::thread::spawn(move || {
            let result =
                resolve_auto_volume(&track_path, &album_peers, &av_cfg, &dsd_cfg, force_rescan);
            if *gen_arc.lock().unwrap() != gen {
                return;
            }
            match result {
                Ok(res) => {
                    let _ = cmd_tx.send(Self::auto_volume_cmd_from_result(res));
                }
                Err(e) => {
                    log::warn!("Auto volume loudness scan failed: {}", e);
                    let _ = cmd_tx.send(AudioCommand::SetAutoVolume {
                        gain_db: 0.0,
                        status: AutoVolumeStatus {
                            active: false,
                            analyzing: false,
                            mode: av_cfg.mode,
                            applied_gain_db: 0.0,
                            measured_lufs: None,
                            peak_dbfs: None,
                            peak_limited: false,
                            bypassed_for_dop: false,
                            source_label: "Measurement Unavailable".to_string(),
                        },
                    });
                }
            }
        });
    }

    fn cycle_auto_volume_mode(&mut self) {
        self.config.auto_volume.mode = match self.config.auto_volume.mode {
            AutoVolumeMode::Off => AutoVolumeMode::Song,
            AutoVolumeMode::Song => AutoVolumeMode::Album,
            AutoVolumeMode::Album => AutoVolumeMode::Off,
        };
        self.push_config();
        self.trigger_auto_volume(None, false);
        self.show_toast(
            format!(
                "AUTO ADJUST VOLUME · {}",
                self.config.auto_volume.mode.label().to_uppercase()
            ),
            false,
        );
    }

    fn playback_playlist_id(&self) -> String {
        if let Some(ref pid) = self.playing_playlist_id {
            if self.library.get(pid).is_some() {
                return pid.clone();
            }
        }
        self.library.active_id.clone()
    }

    fn queue_play_next(&mut self, playlist_id: String, entry: PlaylistEntry) {
        let title = entry.title.clone();
        self.up_next_queue.retain(|q| q.entry.path != entry.path);
        self.up_next_queue.push_front(UpNextItem { playlist_id, entry });
        self.show_toast(format!("PLAY NEXT · {}", title), false);
    }

    fn queue_add_to_up_next(&mut self, playlist_id: String, entry: PlaylistEntry) {
        let title = entry.title.clone();
        self.up_next_queue.retain(|q| q.entry.path != entry.path);
        self.up_next_queue.push_back(UpNextItem { playlist_id, entry });
        self.show_toast(
            format!("UP NEXT (#{}) · {}", self.up_next_queue.len(), title),
            false,
        );
    }

    fn play_from_up_next(&mut self, item: UpNextItem) {
        if let Some(pl) = self.library.get(&item.playlist_id) {
            if let Some(idx) = pl.tracks.iter().position(|t| t.path == item.entry.path) {
                self.load_from_playlist(&item.playlist_id, idx, true);
                return;
            }
        }
        // Fallback: check any other playlist or load the file path directly
        let found_elsewhere = self.library.playlists.iter().find_map(|pl| {
            pl.tracks
                .iter()
                .position(|t| t.path == item.entry.path)
                .map(|idx| (pl.id.clone(), idx))
        });
        if let Some((pid, idx)) = found_elsewhere {
            self.load_from_playlist(&pid, idx, true);
            return;
        }
        let path = item.entry.path.clone();
        self.album_art_texture = None;
        self.album_art_path = None;
        self.album_art_tint = None;
        self.editing_lyrics = false;
        self.lyrics_offset_ms = 0;
        self.last_scrolled_lyric_line = None;
        self.lyrics_force_scroll = true;
        self.lyrics_reset_scroll_to_top = true;
        self.lyrics_last_scroll_y = 0.0;
        self.engine.send(AudioCommand::Load {
            path: path.clone(),
            start_at: 0.0,
            autoplay: true,
        });
        self.trigger_auto_volume(Some(path), false);
    }

    fn play_next(&mut self, user_triggered: bool) {
        let pid = self.playback_playlist_id();
        let len = self.library.get(&pid).map(|p| p.tracks.len()).unwrap_or(0);
        if !user_triggered
            && matches!(self.config.repeat_mode, RepeatMode::One | RepeatMode::Once)
        {
            if self.config.repeat_mode == RepeatMode::Once {
                self.config.repeat_mode = RepeatMode::Off;
                self.config.save();
            }
            if len > 0 {
                if let Some(idx) = self.current_index {
                    self.load_from_playlist(&pid, idx.min(len - 1), true);
                    return;
                }
            }
        }

        if let Some(next_item) = self.up_next_queue.pop_front() {
            self.play_from_up_next(next_item);
            return;
        }

        if len == 0 {
            return;
        }

        if self.config.shuffle && len > 1 {
            let allow_wrap = user_triggered;
            if let Some(next) =
                self.shuffle_deck
                    .next_index(&pid, len, self.current_index, allow_wrap)
            {
                self.load_from_playlist(&pid, next, true);
            }
            return;
        }

        match self.current_index {
            Some(idx) if idx + 1 < len => self.load_from_playlist(&pid, idx + 1, true),
            Some(_) => {
                if user_triggered {
                    self.load_from_playlist(&pid, 0, true);
                }
            }
            None => self.load_from_playlist(&pid, 0, true),
        }
    }

    fn play_prev(&mut self) {
        let pid = self.playback_playlist_id();
        let len = self.library.get(&pid).map(|p| p.tracks.len()).unwrap_or(0);
        if len == 0 {
            return;
        }
        if self.status.position > 3.0 && self.status.state == PlaybackState::Playing {
            self.engine.send(AudioCommand::Seek(0.0));
            return;
        }
        if self.config.shuffle && len > 1 {
            if let Some(prev) = self.shuffle_deck.prev_index(&pid, len, self.current_index) {
                self.load_from_playlist(&pid, prev, true);
                return;
            }
        }
        let prev = match self.current_index {
            Some(idx) if idx > 0 => idx - 1,
            _ => len - 1,
        };
        self.load_from_playlist(&pid, prev, true);
    }

    fn current_track_path(&self) -> Option<PathBuf> {
        let pid = self.playback_playlist_id();
        self.current_index
            .and_then(|idx| self.library.get(&pid).and_then(|p| p.tracks.get(idx)))
            .map(|e| e.path.clone())
            .or_else(|| self.track_info.as_ref().map(|t| t.file_path.clone()))
    }

    // ── Lyrics Upload, Fetch, Save & Embed ───────────────────────────────────

    fn upload_lyrics_dialog(&mut self) {
        let files = rfd::FileDialog::new()
            .set_title("Upload Music Lyrics (.lrc, .txt, .srt, .vtt)")
            .add_filter("Lyrics & Subtitle Files", SUPPORTED_LYRICS_EXTENSIONS)
            .add_filter("All Files", &["*"])
            .pick_file();

        if let Some(lyrics_path) = files {
            self.upload_lyrics_from_path(&lyrics_path);
        }
    }

    fn upload_lyrics_from_path(&mut self, lyrics_path: &Path) {
        let Some(track_path) = self.current_track_path() else {
            match lyrics::read_text_file_auto_encoding(lyrics_path) {
                Ok(raw) => {
                    let fname = lyrics_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("lyrics");
                    let doc = lyrics::parse_lyrics(&raw, format!("Uploaded · {}", fname));
                    *self.lyrics_state.lock().unwrap() = LyricsState::Loaded(doc);
                    self.editing_lyrics = false;
                    self.show_lyrics_panel = true;
                    self.show_toast(format!("LOADED LYRICS · {}", fname), false);
                }
                Err(e) => self.show_toast(format!("READ ERROR · {}", e), true),
            }
            return;
        };

        match lyrics::upload_lyrics_for_track(&track_path, lyrics_path) {
            Ok(doc) => {
                let kind = if doc.is_synced() {
                    format!("{} SYNCED LINES", doc.synced_lines.len())
                } else {
                    format!("{} LINES", doc.plain_lines.len())
                };
                *self.lyrics_state.lock().unwrap() = LyricsState::Loaded(doc);
                self.editing_lyrics = false;
                self.lyrics_offset_ms = 0;
                self.last_scrolled_lyric_line = None;
                self.show_lyrics_panel = true;
                self.show_toast(format!("LYRICS UPLOADED · {}", kind), false);
            }
            Err(e) => {
                self.show_toast(format!("UPLOAD FAILED · {}", e), true);
            }
        }
    }

    fn load_lyrics_for_track(&self, path: &Path, artist: &str, title: &str, force_online: bool) {
        let gen = {
            let mut g = self.lyrics_generation.lock().unwrap();
            *g += 1;
            *g
        };

        if !force_online {
            if let Some(local_doc) = lyrics::load_local_lyrics(path) {
                *self.lyrics_state.lock().unwrap() = LyricsState::Loaded(local_doc);
                return;
            }
        }

        let state_arc = Arc::clone(&self.lyrics_state);
        let gen_arc = Arc::clone(&self.lyrics_generation);
        let artist_s = artist.to_string();
        let title_s = title.to_string();
        let album_s = self
            .track_info
            .as_ref()
            .map(|t| t.album.clone())
            .unwrap_or_default();
        let duration_s = self.track_info.as_ref().map(|t| t.duration).unwrap_or(0.0);
        let plugin_providers = self
            .plugin_registry
            .active_lyrics_providers(&self.config.plugins);
        *state_arc.lock().unwrap() = LyricsState::Loading;

        std::thread::spawn(move || {
            let result = plugins::fetch_lyrics_via_providers(
                &plugin_providers,
                &artist_s,
                &title_s,
                &album_s,
                duration_s,
            )
            .or_else(|| lyrics::fetch_online_lyrics(&artist_s, &title_s));
            let current_gen = *gen_arc.lock().unwrap();
            if current_gen != gen {
                return;
            }
            let mut guard = state_arc.lock().unwrap();
            *guard = match result {
                Some(doc) => LyricsState::Loaded(doc),
                None => LyricsState::NotFound,
            };
        });
    }

    fn save_edited_lyrics(&mut self) {
        let trimmed = self.lyrics_editor_buf.trim().to_string();
        if trimmed.is_empty() {
            *self.lyrics_state.lock().unwrap() = LyricsState::NotFound;
            self.editing_lyrics = false;
            return;
        }
        let doc = lyrics::parse_lyrics(&trimmed, "Custom Transcript");
        if let Some(track_path) = self.current_track_path() {
            if let Err(e) = lyrics::save_to_lyrics_store(&track_path, &doc.raw_text) {
                self.show_toast(format!("SAVE FAILED · {}", e), true);
            } else {
                self.show_toast("LYRICS SAVED TO LIBRARY", false);
            }
        }
        *self.lyrics_state.lock().unwrap() = LyricsState::Loaded(doc);
        self.editing_lyrics = false;
        self.last_scrolled_lyric_line = None;
    }

    fn save_sidecar_action(&mut self) {
        let Some(track_path) = self.current_track_path() else {
            self.show_toast("NO ACTIVE TRACK FOR SIDECAR", true);
            return;
        };
        if demo_spec_for_path(&track_path).is_some() {
            self.export_lyrics_dialog();
            return;
        }
        let doc_opt = match &*self.lyrics_state.lock().unwrap() {
            LyricsState::Loaded(d) => Some(d.clone()),
            _ => None,
        };
        if let Some(doc) = doc_opt {
            match lyrics::save_sidecar_lyrics(&track_path, &doc) {
                Ok(dest) => self.show_toast(
                    format!(
                        "SAVED SIDECAR · {}",
                        dest.file_name().and_then(|n| n.to_str()).unwrap_or("file")
                    ),
                    false,
                ),
                Err(e) => self.show_toast(format!("SIDECAR ERROR · {}", e), true),
            }
        }
    }

    fn embed_lyrics_action(&mut self) {
        let Some(track_path) = self.current_track_path() else {
            self.show_toast("NO ACTIVE TRACK TO EMBED", true);
            return;
        };
        if demo_spec_for_path(&track_path).is_some() {
            self.show_toast("EMBED AVAILABLE FOR LOCAL AUDIO FILES", true);
            return;
        }
        let raw_opt = match &*self.lyrics_state.lock().unwrap() {
            LyricsState::Loaded(d) => Some(d.raw_text.clone()),
            _ => None,
        };
        if let Some(raw) = raw_opt {
            match lyrics::embed_lyrics_in_audio_file(&track_path, &raw) {
                Ok(()) => self.show_toast("LYRICS EMBEDDED IN AUDIO TAGS", false),
                Err(e) => self.show_toast(format!("EMBED FAILED · {}", e), true),
            }
        }
    }

    fn export_lyrics_dialog(&mut self) {
        let doc_opt = match &*self.lyrics_state.lock().unwrap() {
            LyricsState::Loaded(d) => Some(d.clone()),
            _ => None,
        };
        let Some(doc) = doc_opt else {
            return;
        };
        let default_name = self
            .track_info
            .as_ref()
            .map(|t| {
                format!(
                    "{}.{}",
                    t.title,
                    if doc.is_synced() { "lrc" } else { "txt" }
                )
            })
            .unwrap_or_else(|| "lyrics.lrc".into());

        if let Some(dest) = rfd::FileDialog::new()
            .set_title("Export Lyrics")
            .set_file_name(&default_name)
            .add_filter("LRC Synced Lyrics", &["lrc"])
            .add_filter("Plain Text", &["txt"])
            .save_file()
        {
            match std::fs::write(&dest, &doc.raw_text) {
                Ok(()) => self.show_toast("LYRICS EXPORTED", false),
                Err(e) => self.show_toast(format!("EXPORT FAILED · {}", e), true),
            }
        }
    }

    // ── Visualizer & Artwork Helpers ─────────────────────────────────────────

    fn update_visualizer(&mut self) {
        if self.status.state == PlaybackState::Playing {
            let tap = self.engine.visualizer();
            tap.read_mono_window(&mut self.fft_scratch);
            let sr = self.status.source_sample_rate.clamp(44_100, 384_000);
            self.spectrum
                .analyze_with_motion(&self.fft_scratch, sr, self.reduced_motion);

            let (_active, meters) = tap.read_meters();
            let hold_step = if self.reduced_motion { 0.004 } else { 0.008 };
            for (ch, &(p, r)) in meters.iter().enumerate() {
                self.smooth_peaks[ch] = if p > self.smooth_peaks[ch] {
                    self.smooth_peaks[ch] * 0.2 + p * 0.8
                } else {
                    self.smooth_peaks[ch] * 0.82 + p * 0.18
                };
                self.smooth_rms[ch] = self.smooth_rms[ch] * 0.7 + r * 0.3;
                if self.smooth_peaks[ch] > self.peak_hold[ch] {
                    self.peak_hold[ch] = self.smooth_peaks[ch];
                } else {
                    self.peak_hold[ch] = (self.peak_hold[ch] - hold_step).max(self.smooth_peaks[ch]);
                }
            }
        } else {
            self.spectrum.decay_only_with_motion(self.reduced_motion);
            for ch in 0..MAX_METER_CHANNELS {
                self.smooth_peaks[ch] *= 0.82;
                self.smooth_rms[ch] *= 0.82;
                self.peak_hold[ch] = (self.peak_hold[ch] - 0.015).max(0.0);
            }
        }
    }

    fn update_album_art(&mut self, ctx: &egui::Context) {
        let Some(ref info) = self.track_info else {
            return;
        };
        if self.album_art_path.as_ref() == Some(&info.file_path) {
            return;
        }
        self.album_art_path = Some(info.file_path.clone());
        self.album_art_texture = None;
        self.album_art_tint = None;

        // 1. Embedded artwork from audio file tags
        if let Some(ref bytes) = info.album_art {
            if let Ok(img) = image::load_from_memory(bytes) {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                self.album_art_tint = Some(extract_cover_ambient_tint(rgba.as_raw()));
                let color_image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                self.album_art_texture = Some(ctx.load_texture(
                    "album_art",
                    color_image,
                    egui::TextureOptions::LINEAR,
                ));
                return;
            }
        }

        // 2. Bespoke procedural Swiss modernist sleeve for studio reference tracks
        if let Some(spec) = demo_spec_for_path(&info.file_path) {
            let (w, h, rgba) = generate_swiss_cover_rgba(spec.cover_variant);
            self.album_art_tint = Some(extract_cover_ambient_tint(&rgba));
            let color_image = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
            self.album_art_texture = Some(ctx.load_texture(
                "album_art",
                color_image,
                egui::TextureOptions::LINEAR,
            ));
        }
    }

    fn sync_hotkeys(&mut self) {
        self.config.save();
        self.global_hotkeys.sync(&self.config.hotkeys);
    }

    fn start_recording_hotkey(&mut self, action: HotkeyAction, scope: HotkeyScope) {
        self.recording_hotkey = Some((action, scope));
        self.global_hotkeys.set_suspended(true);
    }

    fn stop_recording_hotkey(&mut self) {
        if self.recording_hotkey.take().is_some() {
            self.global_hotkeys.set_suspended(false);
        }
    }

    fn apply_recorded_combo(
        &mut self,
        action: HotkeyAction,
        scope: HotkeyScope,
        combo: Option<HotkeyCombo>,
    ) {
        if scope == HotkeyScope::Global {
            if let Some(c) = combo {
                if !c.is_valid_global() {
                    self.show_toast(
                        "GLOBAL HOTKEYS REQUIRE CTRL/ALT/SHIFT (OR F1–F12 / MEDIA KEYS)",
                        true,
                    );
                    return;
                }
            }
        }

        let displaced = self.config.hotkeys.set_binding(action, scope, combo);
        self.stop_recording_hotkey();
        self.sync_hotkeys();

        let scope_lbl = match scope {
            HotkeyScope::Local => "IN-APP",
            HotkeyScope::Global => "GLOBAL",
        };
        match (combo, displaced) {
            (Some(c), Some(prev)) => self.show_toast(
                format!(
                    "{} HOTKEY · {} -> {} (CLEARED FROM {})",
                    scope_lbl,
                    action.label().to_uppercase(),
                    c.compact_label().to_uppercase(),
                    prev.label().to_uppercase()
                ),
                false,
            ),
            (Some(c), None) => self.show_toast(
                format!(
                    "{} HOTKEY · {} -> {}",
                    scope_lbl,
                    action.label().to_uppercase(),
                    c.compact_label().to_uppercase()
                ),
                false,
            ),
            (None, _) => self.show_toast(
                format!(
                    "{} HOTKEY CLEARED · {}",
                    scope_lbl,
                    action.label().to_uppercase()
                ),
                false,
            ),
        }
    }

    fn toggle_shuffle(&mut self, show_feedback: bool) {
        self.config.shuffle = !self.config.shuffle;
        self.shuffle_deck.reset();
        if self.config.shuffle {
            let pid = self.playback_playlist_id();
            let len = self.library.get(&pid).map(|p| p.tracks.len()).unwrap_or(0);
            if let Some(cur) = self.current_index {
                self.shuffle_deck.on_track_loaded(&pid, len, cur);
            }
        }
        self.config.save();
        if show_feedback && self.config.hotkeys.show_toast_on_hotkey {
            self.show_toast(
                if self.config.shuffle {
                    "SHUFFLE · ON (NON-REPEATING DECK)"
                } else {
                    "SHUFFLE · OFF"
                },
                false,
            );
        }
    }

    fn cycle_repeat_mode(&mut self, show_feedback: bool) {
        self.config.repeat_mode = match self.config.repeat_mode {
            RepeatMode::Off => RepeatMode::One,
            RepeatMode::One => RepeatMode::Once,
            RepeatMode::Once => RepeatMode::Off,
        };
        self.config.save();
        if show_feedback && self.config.hotkeys.show_toast_on_hotkey {
            let lbl = match self.config.repeat_mode {
                RepeatMode::Off => "REPEAT · OFF",
                RepeatMode::One => "REPEAT · TRACK (LOOP)",
                RepeatMode::Once => "REPEAT · 1 TIME",
            };
            self.show_toast(lbl, false);
        }
    }

    fn toggle_mute(&mut self, show_feedback: bool) {
        self.muted = !self.muted;
        self.engine.send(AudioCommand::SetMuted(self.muted));
        if show_feedback && self.config.hotkeys.show_toast_on_hotkey {
            self.show_toast(if self.muted { "AUDIO · MUTED" } else { "AUDIO · UNMUTED" }, false);
        }
    }

    fn adjust_volume(&mut self, delta: f32) {
        if self.status.is_dop {
            if self.config.hotkeys.show_toast_on_hotkey {
                self.show_toast("VOLUME LOCKED · BIT-EXACT DOP ACTIVE", false);
            }
            return;
        }
        self.muted = false;
        self.config.volume = (self.config.volume + delta).clamp(0.0, 1.0);
        self.engine.send(AudioCommand::SetMuted(false));
        self.engine
            .send(AudioCommand::SetVolume(self.config.volume));
        self.config.save();
    }

    fn seek_relative(&mut self, delta: f64) {
        if self.status.duration <= 0.0 {
            return;
        }
        let target = (self.status.position + delta).clamp(0.0, self.status.duration);
        self.lyrics_force_scroll = true;
        self.engine.send(AudioCommand::Seek(target));
    }

    fn toggle_eq(&mut self, show_feedback: bool) {
        self.config.eq.enabled = !self.config.eq.enabled;
        self.push_config();
        if show_feedback && self.config.hotkeys.show_toast_on_hotkey {
            self.show_toast(
                if self.config.eq.enabled {
                    format!("10-BAND EQ · ON ({})", self.config.eq.preset_name.to_uppercase())
                } else {
                    "10-BAND EQ · BYPASSED".to_string()
                },
                false,
            );
        }
    }

    fn execute_hotkey_action(&mut self, action: HotkeyAction) {
        match action {
            HotkeyAction::PlayPause => self.toggle_play_pause(),
            HotkeyAction::Stop => {
                self.engine.send(AudioCommand::Stop);
                if self.config.hotkeys.show_toast_on_hotkey {
                    self.show_toast("PLAYBACK · STOPPED", false);
                }
            }
            HotkeyAction::NextTrack => self.play_next(true),
            HotkeyAction::PrevTrack => self.play_prev(),
            HotkeyAction::SeekForward => self.seek_relative(5.0),
            HotkeyAction::SeekBackward => self.seek_relative(-5.0),
            HotkeyAction::SeekForwardLong => self.seek_relative(30.0),
            HotkeyAction::SeekBackwardLong => self.seek_relative(-30.0),
            HotkeyAction::VolumeUp => self.adjust_volume(0.05),
            HotkeyAction::VolumeDown => self.adjust_volume(-0.05),
            HotkeyAction::ToggleMute => self.toggle_mute(true),
            HotkeyAction::ToggleShuffle => self.toggle_shuffle(true),
            HotkeyAction::CycleRepeat => self.cycle_repeat_mode(true),
            HotkeyAction::CycleAutoVolume => self.cycle_auto_volume_mode(),
            HotkeyAction::ToggleEq => self.toggle_eq(true),
            HotkeyAction::OpenFiles => self.add_audio_files_dialog(),
            HotkeyAction::OpenFolder => self.add_folder_dialog(),
            HotkeyAction::NewPlaylist => self.start_create_playlist(false, None),
            HotkeyAction::FocusSearch => self.focus_search_requested = true,
            HotkeyAction::ToggleLyrics => {
                self.show_lyrics_panel = !self.show_lyrics_panel;
                if self.config.hotkeys.show_toast_on_hotkey {
                    self.show_toast(
                        if self.show_lyrics_panel {
                            "LYRICS PANEL · SHOWN"
                        } else {
                            "LYRICS PANEL · HIDDEN"
                        },
                        false,
                    );
                }
            }
            HotkeyAction::TabNowPlaying => self.active_tab = CenterTab::NowPlaying,
            HotkeyAction::TabUpsampler => self.active_tab = CenterTab::UpsamplerDsd,
            HotkeyAction::TabMultiChannel => self.active_tab = CenterTab::MultiChannel,
            HotkeyAction::TabEqualizer => self.active_tab = CenterTab::Equalizer,
            HotkeyAction::TabPlugins => self.active_tab = CenterTab::Plugins,
            HotkeyAction::ShowHotkeys => {
                self.show_hotkeys_modal = !self.show_hotkeys_modal;
                if !self.show_hotkeys_modal {
                    self.stop_recording_hotkey();
                }
            }
        }
    }

    fn handle_keyboard_shortcuts(&mut self, ctx: &egui::Context) {
        // 1. Always process OS-level global hotkeys first (works unfocused & minimized)
        let global_events = self.global_hotkeys.drain_events();
        if self.recording_hotkey.is_none() {
            for action in global_events {
                self.execute_hotkey_action(action);
            }
        }

        // 2. Active hotkey recorder mode captures the next non-modifier keystroke
        if let Some((target_action, target_scope)) = self.recording_hotkey {
            let key_events: Vec<(egui::Key, egui::Modifiers)> = ctx.input(|i| {
                i.events
                    .iter()
                    .filter_map(|ev| match *ev {
                        egui::Event::Key {
                            key,
                            pressed: true,
                            repeat: false,
                            modifiers,
                            ..
                        } => Some((key, modifiers)),
                        _ => None,
                    })
                    .collect()
            });

            for (key, mods) in key_events {
                if key == egui::Key::Escape {
                    self.stop_recording_hotkey();
                    return;
                }
                let ctrl = mods.ctrl || mods.command;
                if matches!(key, egui::Key::Backspace | egui::Key::Delete)
                    && !ctrl
                    && !mods.alt
                    && !mods.shift
                {
                    self.apply_recorded_combo(target_action, target_scope, None);
                    return;
                }
                if let Some(code) = HotkeyCode::from_egui_key(key) {
                    let combo = HotkeyCombo::new(ctrl, mods.alt, mods.shift, code);
                    self.apply_recorded_combo(target_action, target_scope, Some(combo));
                    return;
                }
            }
            return;
        }

        // 3. When the Hotkeys modal is open, only allow Escape / ShowHotkeys to close it
        if self.show_hotkeys_modal {
            let show_binding = self.config.hotkeys.binding(HotkeyAction::ShowHotkeys).local;
            let close_modal = ctx.input(|i| {
                i.events.iter().any(|ev| match *ev {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        repeat: false,
                        modifiers,
                        ..
                    } => {
                        key == egui::Key::Escape
                            || show_binding
                                .map(|c| c.matches_egui_event(key, modifiers))
                                .unwrap_or(false)
                    }
                    _ => false,
                })
            });
            if close_modal {
                self.show_hotkeys_modal = false;
                self.stop_recording_hotkey();
            }
            return;
        }

        // 3b. When the Delete Playlist confirmation modal is open, swallow playback hotkeys
        //     and allow Escape to cancel safely.
        if self.pending_delete_playlist.is_some() {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.pending_delete_playlist = None;
            }
            return;
        }

        if self.pending_plugin_consent.is_some() {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.pending_plugin_consent = None;
            }
            return;
        }

        // 4. Match in-app keyboard events against user-configured local bindings
        let typing = ctx.wants_keyboard_input();
        let mut quick_slash_search = false;
        let triggered: Vec<HotkeyAction> = ctx.input(|i| {
            let mut matched = Vec::new();
            for ev in &i.events {
                let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } = *ev
                else {
                    continue;
                };

                let mut event_matched = false;
                for &action in HotkeyAction::ALL {
                    let Some(combo) = self.config.hotkeys.binding(action).local else {
                        continue;
                    };
                    if repeat && !action.allows_key_repeat() {
                        continue;
                    }
                    if typing && !is_allowed_while_typing(combo) {
                        continue;
                    }
                    if combo.matches_egui_event(key, modifiers) {
                        matched.push(action);
                        event_matched = true;
                        break;
                    }
                }
                if !event_matched
                    && !typing
                    && !repeat
                    && !modifiers.ctrl
                    && !modifiers.command
                    && !modifiers.alt
                    && !modifiers.shift
                    && key == egui::Key::Slash
                {
                    quick_slash_search = true;
                }
            }
            matched
        });

        if quick_slash_search {
            self.focus_search_requested = true;
        }
        for action in triggered {
            self.execute_hotkey_action(action);
        }
    }

    fn toggle_play_pause(&mut self) {
        match self.status.state {
            PlaybackState::Playing => self.engine.send(AudioCommand::Pause),
            PlaybackState::Paused => self.engine.send(AudioCommand::Play),
            PlaybackState::Stopped | PlaybackState::Finished => {
                let pid = self.playback_playlist_id();
                let len = self.library.get(&pid).map(|p| p.tracks.len()).unwrap_or(0);
                if let Some(idx) = self.current_index {
                    if idx < len {
                        self.load_from_playlist(&pid, idx, true);
                        return;
                    }
                }
                let active_id = self.library.active_id.clone();
                if self
                    .library
                    .get(&active_id)
                    .map(|p| !p.tracks.is_empty())
                    .unwrap_or(false)
                {
                    self.load_from_playlist(&active_id, 0, true);
                }
            }
        }
    }
    fn sync_atelier_theme(&mut self, ctx: &egui::Context) {
        if self.config.theme_mode == ThemeMode::System
            && self.last_sys_theme_check.elapsed() >= Duration::from_secs(2)
        {
            self.cached_sys_dark = detect_system_dark_mode(ctx);
            self.last_sys_theme_check = Instant::now();
        }
        let want_dark = if let Ok(env_theme) = std::env::var("SONORA_THEME") {
            match env_theme.trim().to_ascii_lowercase().as_str() {
                "dark" => true,
                "light" => false,
                _ => match self.config.theme_mode {
                    ThemeMode::System => self.cached_sys_dark,
                    ThemeMode::Light => false,
                    ThemeMode::Dark => true,
                },
            }
        } else {
            match self.config.theme_mode {
                ThemeMode::System => self.cached_sys_dark,
                ThemeMode::Light => false,
                ThemeMode::Dark => true,
            }
        };
        set_atelier_dark(want_dark);
        if self.last_applied_dark != Some(want_dark) {
            apply_swiss_theme(ctx);
            self.last_applied_dark = Some(want_dark);
        }
    }

    fn cycle_theme_mode(&mut self, ctx: &egui::Context) {
        self.config.theme_mode = match self.config.theme_mode {
            ThemeMode::System => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Dark,
            ThemeMode::Dark => ThemeMode::System,
        };
        self.cached_sys_dark = detect_system_dark_mode(ctx);
        self.config.save();
        self.sync_atelier_theme(ctx);
        let msg = match self.config.theme_mode {
            ThemeMode::System => "THEME · AUTO (SYSTEM)",
            ThemeMode::Light => "THEME · ATELIER LIGHT",
            ThemeMode::Dark => "THEME · ATELIER DARK",
        };
        self.show_toast(msg, false);
    }
}

impl eframe::App for AudioPlayerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.sync_atelier_theme(ctx);
        if !self.taskbar_icon_applied {
            self.taskbar_icon_applied = apply_win32_taskbar_icon();
        }
        self.status = self.engine.status();
        self.track_info = self.engine.track_info();

        if self.status.state == PlaybackState::Finished {
            self.play_next(false);
        }

        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            self.ingest_paths(dropped, true);
        }

        self.handle_keyboard_shortcuts(ctx);
        self.update_album_art(ctx);
        self.update_visualizer();

        // Trigger automatic background update check 2s after launch (throttled to 6h)
        if !self.auto_update_boot_checked
            && self.app_started_at.elapsed() >= Duration::from_secs(2)
        {
            self.auto_update_boot_checked = true;
            if UpdateManager::should_auto_check(
                self.config.auto_update.enabled,
                self.config.auto_update.last_checked_unix,
            ) {
                self.updater.check_for_updates(
                    false,
                    self.config.auto_update.auto_download,
                    self.config.auto_update.skipped_version.clone(),
                );
            }
        }

        // Persist last_checked_unix when a check completes
        let upd_snap = self.updater.snapshot();
        if let UpdateState::UpToDate {
            checked_at_unix, ..
        } = &upd_snap
        {
            if *checked_at_unix > self.config.auto_update.last_checked_unix {
                self.config.auto_update.last_checked_unix = *checked_at_unix;
                self.config.save();
            }
        } else if upd_snap.release().is_some() {
            let now = now_unix_secs();
            if now.saturating_sub(self.config.auto_update.last_checked_unix) > 60 {
                self.config.auto_update.last_checked_unix = now;
                self.config.save();
            }
        }

        if self.status.state == PlaybackState::Playing
            || self.spectrum.bands.iter().any(|&v| v > 0.005)
        {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if upd_snap.is_busy() {
            ctx.request_repaint_after(Duration::from_millis(100));
        } else {
            ctx.request_repaint_after(Duration::from_millis(250));
        }

        if let Some(ref t) = self.toast {
            if Instant::now() >= t.expires_at {
                self.toast = None;
            }
        }

        self.render_window_title_bar(ctx);
        self.render_top_bar(ctx);
        self.render_bottom_transport(ctx);
        if self.show_library_panel {
            self.render_playlist_sidebar(ctx);
        }
        if self.show_lyrics_panel && self.active_tab == CenterTab::NowPlaying {
            self.render_lyrics_panel(ctx);
        }
        self.render_center_stage(ctx);

        if self.show_hotkeys_modal {
            self.render_hotkeys_modal(ctx);
        }
        if self.show_apo_modal {
            self.render_apo_import_export_modal(ctx);
        }
        if self.show_update_modal {
            self.render_update_modal(ctx);
        }
        if self.show_patch_notes_modal {
            self.render_patch_notes_modal(ctx);
        }
        if self.pending_delete_playlist.is_some() {
            self.render_delete_playlist_modal(ctx);
        }
        if self.pending_plugin_consent.is_some() {
            self.render_plugin_consent_modal(ctx);
        }

        // Minimalist Swiss drop overlay (1px dashed/crisp frame, zero blur/drop shadow)
        let hovering_files = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if hovering_files {
            let screen = ctx.screen_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("drop_overlay"),
            ));
            let c = bg_chassis();
            painter.rect_filled(
                screen,
                egui::CornerRadius::ZERO,
                egui::Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 236),
            );
            painter.rect_stroke(
                screen.shrink(32.0),
                egui::CornerRadius::ZERO,
                egui::Stroke::new(1.0_f32, accent_signal()),
                egui::StrokeKind::Inside,
            );
            painter.text(
                screen.center() - egui::vec2(0.0, 14.0),
                egui::Align2::CENTER_CENTER,
                "DROP AUDIO, PLAYLISTS, OR LYRICS",
                egui::FontId::new(22.0, egui::FontFamily::Name(EDITORIAL_FONT.into())),
                text_primary(),
            );
            painter.text(
                screen.center() + egui::vec2(0.0, 16.0),
                egui::Align2::CENTER_CENTER,
                "FLAC · DSF · DFF · WAV · ALAC · OPUS · WV · APE · M3U · M3U8 · LRC · SRT · TXT",
                egui::FontId::monospace(12.0),
                accent_signal(),
            );
        }

        self.handle_frameless_window_chrome(ctx);
    }
}

// ── UI Sections (Swiss Grid · Editorial · Tactile Minimal) ───────────────────

impl AudioPlayerApp {
    fn render_window_title_bar(&mut self, ctx: &egui::Context) {
        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let is_focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));

        let bar_fill = if atelier_is_dark() {
            if is_focused {
                egui::Color32::from_rgb(17, 17, 15)
            } else {
                egui::Color32::from_rgb(14, 14, 12)
            }
        } else if is_focused {
            egui::Color32::from_rgb(230, 227, 220)
        } else {
            egui::Color32::from_rgb(224, 221, 214)
        };
        let top_highlight = border_subtle();

        egui::TopBottomPanel::top("window_title_bar")
            .exact_height(36.0)
            .frame(
                egui::Frame::new()
                    .fill(bar_fill)
                    .inner_margin(egui::Margin::ZERO)
                    .stroke(egui::Stroke::NONE),
            )
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let painter = ui.painter();
                let cy = rect.center().y;

                // Subtle top specular hairline
                painter.line_segment(
                    [
                        egui::pos2(rect.left(), rect.top() + 0.5),
                        egui::pos2(rect.right(), rect.top() + 0.5),
                    ],
                    egui::Stroke::new(1.0_f32, top_highlight),
                );

                // ── Right: Windows-Honest Atelier R1 Caption Controls (Minimize / Maximize / Close) ──
                let btn_w = 46.0_f32;
                let caption_left = rect.right() - btn_w * 3.0;
                let min_rect = egui::Rect::from_min_max(
                    egui::pos2(caption_left, rect.top()),
                    egui::pos2(caption_left + btn_w, rect.bottom()),
                );
                let max_rect = egui::Rect::from_min_max(
                    egui::pos2(caption_left + btn_w, rect.top()),
                    egui::pos2(caption_left + btn_w * 2.0, rect.bottom()),
                );
                let close_rect = egui::Rect::from_min_max(
                    egui::pos2(caption_left + btn_w * 2.0, rect.top()),
                    egui::pos2(rect.right(), rect.bottom()),
                );

                // Drag & double-click zone (excludes right caption buttons and top resize strip)
                let top_inset = if is_maximized { 0.0 } else { 5.0 };
                let left_inset = if is_maximized { 0.0 } else { 5.0 };
                let drag_rect = egui::Rect::from_min_max(
                    egui::pos2(rect.left() + left_inset, rect.top() + top_inset),
                    egui::pos2(caption_left, rect.bottom()),
                );
                let drag_resp = ui.interact(
                    drag_rect,
                    ui.id().with("window_titlebar_drag"),
                    egui::Sense::click_and_drag(),
                );
                if drag_resp.double_clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                } else if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }

                // Windows caption button interactions
                let min_resp = ui
                    .interact(min_rect, ui.id().with("win_btn_minimize"), egui::Sense::click())
                    .on_hover_text("Minimize");
                let max_resp = ui
                    .interact(max_rect, ui.id().with("win_btn_maximize"), egui::Sense::click())
                    .on_hover_text(if is_maximized { "Restore" } else { "Maximize" });
                let close_resp = ui
                    .interact(close_rect, ui.id().with("win_btn_close"), egui::Sense::click())
                    .on_hover_text("Close");

                if min_resp.hovered() || max_resp.hovered() || close_resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }

                let idle_glyph = if is_focused {
                    text_secondary()
                } else {
                    text_muted()
                };

                // 1. Minimize
                if min_resp.is_pointer_button_down_on() {
                    painter.rect_filled(min_rect, egui::CornerRadius::ZERO, bg_control());
                } else if min_resp.hovered() {
                    painter.rect_filled(min_rect, egui::CornerRadius::ZERO, bg_control_hover());
                }
                let min_col = if min_resp.hovered() {
                    text_primary()
                } else {
                    idle_glyph
                };
                let mc = min_rect.center();
                painter.line_segment(
                    [egui::pos2(mc.x - 5.0, mc.y), egui::pos2(mc.x + 5.0, mc.y)],
                    egui::Stroke::new(1.25_f32, min_col),
                );

                // 2. Maximize / Restore
                if max_resp.is_pointer_button_down_on() {
                    painter.rect_filled(max_rect, egui::CornerRadius::ZERO, bg_control());
                } else if max_resp.hovered() {
                    painter.rect_filled(max_rect, egui::CornerRadius::ZERO, bg_control_hover());
                }
                let max_col = if max_resp.hovered() {
                    text_primary()
                } else {
                    idle_glyph
                };
                let xc = max_rect.center();
                if is_maximized {
                    // Overlapping restore squares
                    let front = egui::Rect::from_center_size(
                        egui::pos2(xc.x - 1.0, xc.y + 1.0),
                        egui::vec2(8.0, 8.0),
                    );
                    painter.rect_stroke(
                        front,
                        egui::CornerRadius::ZERO,
                        egui::Stroke::new(1.2_f32, max_col),
                        egui::StrokeKind::Inside,
                    );
                    let back_stroke = egui::Stroke::new(1.2_f32, max_col);
                    painter.line_segment(
                        [
                            egui::pos2(front.left() + 2.0, front.top() - 2.0),
                            egui::pos2(front.right() + 2.0, front.top() - 2.0),
                        ],
                        back_stroke,
                    );
                    painter.line_segment(
                        [
                            egui::pos2(front.right() + 2.0, front.top() - 2.0),
                            egui::pos2(front.right() + 2.0, front.bottom() - 2.0),
                        ],
                        back_stroke,
                    );
                } else {
                    let sq = egui::Rect::from_center_size(xc, egui::vec2(9.0, 9.0));
                    painter.rect_stroke(
                        sq,
                        egui::CornerRadius::ZERO,
                        egui::Stroke::new(1.2_f32, max_col),
                        egui::StrokeKind::Inside,
                    );
                }

                // 3. Close
                let close_active = close_resp.hovered() || close_resp.is_pointer_button_down_on();
                if close_resp.is_pointer_button_down_on() {
                    painter.rect_filled(
                        close_rect,
                        egui::CornerRadius::ZERO,
                        status_danger().linear_multiply(0.85),
                    );
                } else if close_resp.hovered() {
                    painter.rect_filled(close_rect, egui::CornerRadius::ZERO, status_danger());
                }
                let close_col = if close_active {
                    on_status_danger()
                } else {
                    idle_glyph
                };
                let cc = close_rect.center();
                let d = 4.5_f32;
                let close_stroke = egui::Stroke::new(1.3_f32, close_col);
                painter.line_segment(
                    [cc + egui::vec2(-d, -d), cc + egui::vec2(d, d)],
                    close_stroke,
                );
                painter.line_segment(
                    [cc + egui::vec2(-d, d), cc + egui::vec2(d, -d)],
                    close_stroke,
                );

                if min_resp.clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                if max_resp.clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                }
                if close_resp.clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }

                // ── Left: Atelier R1 Hardware Playback LED & Windows Window Title ──
                let title_ink = if is_focused {
                    text_primary()
                } else {
                    text_muted()
                };
                let subtitle_ink = if is_focused {
                    text_secondary()
                } else {
                    text_muted()
                };

                let title_avail_w = (caption_left - rect.left() - 120.0).max(80.0);
                let max_sub_chars = (title_avail_w / 7.0).clamp(14.0, 68.0) as usize;
                let subtitle = if let Some(ref info) = self.track_info {
                    let raw = if info.artist.is_empty() {
                        info.title.clone()
                    } else {
                        format!("{} — {}", info.artist, info.title)
                    };
                    truncate_str(&raw, max_sub_chars)
                } else {
                    "Hi-Res Audio Studio".to_string()
                };

                let mut job = egui::text::LayoutJob::default();
                job.append(
                    "Sonora",
                    0.0,
                    egui::TextFormat {
                        font_id: egui::FontId::proportional(12.5),
                        color: title_ink,
                        ..Default::default()
                    },
                );
                job.append(
                    "  —  ",
                    0.0,
                    egui::TextFormat {
                        font_id: egui::FontId::proportional(12.0),
                        color: text_muted(),
                        ..Default::default()
                    },
                );
                job.append(
                    &subtitle,
                    0.0,
                    egui::TextFormat {
                        font_id: egui::FontId::proportional(12.0),
                        color: subtitle_ink,
                        ..Default::default()
                    },
                );

                let led_col = match self.status.state {
                    PlaybackState::Playing => accent_signal(),
                    PlaybackState::Paused => text_muted(),
                    _ => border_strong(),
                };
                let led_center = egui::pos2(rect.left() + 18.0, cy);
                painter.circle_filled(led_center, 3.0, led_col);

                let galley = painter.layout_job(job);
                let text_pos = egui::pos2(rect.left() + 28.0, cy - galley.size().y * 0.5);
                if text_pos.x + 24.0 < caption_left {
                    let clipped = painter.with_clip_rect(egui::Rect::from_min_max(
                        egui::pos2(rect.left(), rect.top()),
                        egui::pos2(caption_left - 8.0, rect.bottom()),
                    ));
                    clipped.galley(text_pos, galley, title_ink);
                }
            });
    }

    fn handle_frameless_window_chrome(&self, ctx: &egui::Context) {
        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if is_maximized {
            return;
        }
        let is_focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        let screen = ctx.screen_rect();

        // Crisp 1px architectural window perimeter hairline
        let fg = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("window_perimeter_border"),
        ));
        fg.rect_stroke(
            screen,
            egui::CornerRadius::ZERO,
            egui::Stroke::new(1.0_f32, if is_focused { border_strong() } else { border_subtle() }),
            egui::StrokeKind::Inside,
        );

        // 8-direction invisible edge & corner resize handles
        if ctx.is_using_pointer() {
            return;
        }
        let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
            return;
        };

        const EDGE: f32 = 5.0;
        const CORNER: f32 = 10.0;

        let corner_l = pos.x <= screen.left() + CORNER;
        let corner_r = pos.x >= screen.right() - CORNER;
        let corner_t = pos.y <= screen.top() + CORNER;
        let corner_b = pos.y >= screen.bottom() - CORNER;

        let near_l = pos.x <= screen.left() + EDGE;
        let near_r = pos.x >= screen.right() - EDGE;
        let near_t = pos.y <= screen.top() + EDGE;
        let near_b = pos.y >= screen.bottom() - EDGE;

        let resize_dir = if corner_l && corner_t {
            Some((egui::ResizeDirection::NorthWest, egui::CursorIcon::ResizeNwSe))
        } else if corner_r && corner_t {
            Some((egui::ResizeDirection::NorthEast, egui::CursorIcon::ResizeNeSw))
        } else if corner_l && corner_b {
            Some((egui::ResizeDirection::SouthWest, egui::CursorIcon::ResizeNeSw))
        } else if corner_r && corner_b {
            Some((egui::ResizeDirection::SouthEast, egui::CursorIcon::ResizeNwSe))
        } else if near_l {
            Some((egui::ResizeDirection::West, egui::CursorIcon::ResizeHorizontal))
        } else if near_r {
            Some((egui::ResizeDirection::East, egui::CursorIcon::ResizeHorizontal))
        } else if near_t {
            Some((egui::ResizeDirection::North, egui::CursorIcon::ResizeVertical))
        } else if near_b {
            Some((egui::ResizeDirection::South, egui::CursorIcon::ResizeVertical))
        } else {
            None
        };

        if let Some((dir, cursor)) = resize_dir {
            ctx.set_cursor_icon(cursor);
            if ctx.input(|i| i.pointer.primary_pressed()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
            }
        }
    }

    fn render_top_bar(&mut self, ctx: &egui::Context) {
        let screen_w = ctx.screen_rect().width();
        let compact = screen_w < 1260.0;

        egui::TopBottomPanel::top("top_bar")
            .frame(
                egui::Frame::new()
                    .fill(bg_panel())
                    .inner_margin(egui::Margin::symmetric(18, 9))
                    .stroke(egui::Stroke::NONE),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing.x = SPACE_SM;

                ui.horizontal(|ui| {
                    // Swiss Masthead: Brand + catalog index
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = SPACE_SM;
                        let (led_rect, _) =
                            ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                        ui.painter()
                            .rect_filled(led_rect, egui::CornerRadius::same(2), accent_signal());
                        ui.label(
                            egui::RichText::new("SONORA")
                                .size(17.0)
                                .strong()
                                .color(text_primary()),
                        );
                        ui.label(
                            egui::RichText::new("ATELIER R1")
                                .size(12.0)
                                .monospace()
                                .color(text_muted()),
                        );

                        // Compact clickable version / live update status trigger
                        let upd = self.updater.snapshot();
                        let (ver_lbl, ver_col, ver_tip, ver_hi) = match &upd {
                            UpdateState::Checking => (
                                "CHK…".to_string(),
                                text_muted(),
                                "Checking GitHub Releases for updates…".to_string(),
                                false,
                            ),
                            UpdateState::Downloading {
                                release,
                                downloaded,
                                total,
                            } => {
                                let pct = total
                                    .filter(|&t| t > 0)
                                    .map(|t| ((*downloaded as f64 / t as f64) * 100.0).min(100.0))
                                    .unwrap_or(0.0);
                                (
                                    format!("↓ {:.0}%", pct),
                                    status_warn(),
                                    format!("Downloading Sonora v{} — click for details", release.version),
                                    true,
                                )
                            }
                            UpdateState::ReadyToInstall { release, .. } => (
                                format!("↑ v{}", release.version),
                                status_active(),
                                format!(
                                    "Sonora v{} is downloaded and ready to install — click to update",
                                    release.version
                                ),
                                true,
                            ),
                            UpdateState::Available(release)
                                if self.config.auto_update.skipped_version.as_deref()
                                    != Some(release.version.as_str()) =>
                            {
                                (
                                    format!("↑ v{}", release.version),
                                    accent_signal(),
                                    format!("Update available: Sonora v{} — click to view", release.version),
                                    true,
                                )
                            }
                            _ => (
                                format!("v{}", CURRENT_VERSION),
                                text_muted(),
                                format!("Sonora v{} — Click to check for updates", CURRENT_VERSION),
                                false,
                            ),
                        };
                        let ver_resp = ui.add(
                            egui::Button::new(
                                egui::RichText::new(ver_lbl)
                                    .size(12.0)
                                    .monospace()
                                    .strong()
                                    .color(ver_col),
                            )
                            .min_size(egui::vec2(0.0, 24.0))
                            .fill(if ver_hi {
                                blend_tint(bg_control(), ver_col, 0.14)
                            } else {
                                egui::Color32::TRANSPARENT
                            })
                            .stroke(egui::Stroke::new(
                                1.0_f32,
                                if ver_hi { ver_col } else { border_subtle() },
                            ))
                            .corner_radius(egui::CornerRadius::same(4)),
                        );
                        if ver_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if ver_resp.on_hover_text(ver_tip).clicked() {
                            self.show_update_modal = true;
                        }
                    });

                    // Navigation Tabs visually separated from utility controls (P1.6)
                    if !compact {
                        ui.add_space(SPACE_XS);
                        v_hairline(ui, 22.0);
                        ui.add_space(SPACE_XS);
                        self.render_nav_tabs(ui);
                    }

                    // Right-aligned Utility Controls: Output DAC selector, Refresh, Hotkeys, Lyrics
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;

                        // Lyrics toggle (shown on Playing tab so settings tabs stay wide)
                        let lyrics_active =
                            self.show_lyrics_panel && self.active_tab == CenterTab::NowPlaying;
                        let lyrics_tip = self
                            .config
                            .hotkeys
                            .tooltip_with_hotkey("Toggle Lyrics panel (Playing tab)", HotkeyAction::ToggleLyrics);
                        if self
                            .toolbar_toggle_button(
                                ui,
                                UiIcon::Lyrics,
                                "Lyrics",
                                lyrics_active,
                                if lyrics_active {
                                    Some(status_active())
                                } else {
                                    None
                                },
                                &lyrics_tip,
                            )
                            .clicked()
                        {
                            if self.active_tab != CenterTab::NowPlaying {
                                self.active_tab = CenterTab::NowPlaying;
                                self.show_lyrics_panel = true;
                            } else {
                                self.show_lyrics_panel = !self.show_lyrics_panel;
                            }
                        }

                        // Collapsible Left Library Sidebar toggle
                        if toggle_chip(
                            ui,
                            "Library",
                            self.show_library_panel,
                            accent_signal(),
                        )
                        .on_hover_text("Show or hide the Playlists & Track Library sidebar")
                        .clicked()
                        {
                            self.show_library_panel = !self.show_library_panel;
                        }

                        // Atelier R1 Live Theme Mode Pill (AUTO / LIGHT / DARK)
                        let (theme_lbl, theme_tip) = match self.config.theme_mode {
                            ThemeMode::System => (
                                "AUTO",
                                if atelier_is_dark() {
                                    "Theme: Auto (Following System Dark)\nClick to switch Auto → Light → Dark"
                                } else {
                                    "Theme: Auto (Following System Light)\nClick to switch Auto → Light → Dark"
                                },
                            ),
                            ThemeMode::Light => (
                                "LIGHT",
                                "Theme: Atelier Light\nClick to switch Auto → Light → Dark",
                            ),
                            ThemeMode::Dark => (
                                "DARK",
                                "Theme: Atelier Dark\nClick to switch Auto → Light → Dark",
                            ),
                        };
                        if secondary_button(ui, theme_lbl, None)
                            .on_hover_text(theme_tip)
                            .clicked()
                        {
                            self.cycle_theme_mode(ctx);
                        }

                        // Cohesive Hotkeys toggle
                        let hk_status = self.global_hotkeys.status();
                        let hk_has_conflict = !hk_status.failed_actions.is_empty()
                            || !hk_status.failed_media_keys.is_empty();
                        let hk_global_active = hk_status.supported
                            && (self.config.hotkeys.global_enabled
                                || self.config.hotkeys.media_keys_enabled)
                            && (!hk_status.registered_actions.is_empty()
                                || hk_status.active_media_keys > 0);
                        let hk_accent = if hk_has_conflict {
                            Some(status_danger())
                        } else if self.show_hotkeys_modal {
                            Some(accent_signal())
                        } else if hk_global_active {
                            Some(status_active())
                        } else {
                            None
                        };
                        let hk_tip = self.config.hotkeys.tooltip_with_hotkey(
                            "Hotkeys & System-Wide Shortcuts",
                            HotkeyAction::ShowHotkeys,
                        );
                        if self
                            .toolbar_toggle_button(
                                ui,
                                UiIcon::Keyboard,
                                "KEYS",
                                self.show_hotkeys_modal || hk_has_conflict || hk_global_active,
                                hk_accent,
                                &hk_tip,
                            )
                            .clicked()
                        {
                            self.show_hotkeys_modal = !self.show_hotkeys_modal;
                            if !self.show_hotkeys_modal {
                                self.stop_recording_hotkey();
                            }
                        }

                        // Refresh audio output devices (consistent vector icon)
                        if icon_button(
                            ui,
                            UiIcon::Refresh,
                            CONTROL_H_COMPACT,
                            false,
                            None,
                            "Refresh audio output devices",
                            "Refresh audio output devices",
                        )
                        .clicked()
                        {
                            self.engine.send(AudioCommand::RefreshDevices);
                        }

                        // Output DAC Selector — generous width, single ellipsis, full backend tooltip (P0.6)
                        let devices = self.engine.devices();
                        let active_dev_info = if let Some(ref sel) = self.config.selected_device {
                            devices.iter().find(|d| &d.name == sel)
                        } else {
                            devices.iter().find(|d| d.is_default).or_else(|| devices.first())
                        };
                        let disconnected = devices.is_empty()
                            || (self.config.selected_device.is_some() && active_dev_info.is_none());

                        let raw_name = if let Some(ref sel) = self.config.selected_device {
                            sel.as_str()
                        } else if let Some(dev) = active_dev_info {
                            dev.name.as_str()
                        } else if !self.status.output_device_name.is_empty() {
                            self.status.output_device_name.as_str()
                        } else {
                            "No Output Device"
                        };

                        let combo_w: f32 = if screen_w < 860.0 {
                            168.0
                        } else if compact {
                            210.0
                        } else {
                            252.0
                        };
                        // Reserve space for "OUT · " prefix, padding, and dropdown arrow so egui never double-dots
                        let max_name_chars = ((combo_w - 78.0) / 6.8).clamp(12.0, 28.0) as usize;
                        let display_name = truncate_str(raw_name, max_name_chars);

                        let dac_tooltip = if let Some(dev) = active_dev_info {
                            format!(
                                "{}\nDriver: {}\nCapabilities: {}ch · {} – {}{}",
                                dev.name,
                                dev.backend,
                                dev.max_channels,
                                format_rate(dev.min_sample_rate),
                                format_rate(dev.max_sample_rate),
                                if dev.is_default { " (System Default)" } else { "" }
                            )
                        } else if disconnected {
                            format!(
                                "Selected DAC unavailable: {}\nDriver: {}\nClick refresh or choose an active output device.",
                                raw_name, self.status.output_backend_label
                            )
                        } else {
                            format!(
                                "{}\nDriver: {}",
                                raw_name, self.status.output_backend_label
                            )
                        };

                        let mut changed_device = false;
                        let combo_resp = egui::ComboBox::from_id_salt("dac_device_picker")
                            .width(combo_w)
                            .truncate()
                            .selected_text(
                                egui::RichText::new(if disconnected {
                                    format!("OUT · ! {}", display_name)
                                } else {
                                    format!("OUT · {}", display_name)
                                })
                                .size(12.0)
                                .monospace()
                                .color(if disconnected {
                                    status_warn()
                                } else {
                                    text_primary()
                                }),
                            )
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(
                                        self.config.selected_device.is_none(),
                                        "System Default Output",
                                    )
                                    .clicked()
                                {
                                    self.config.selected_device = None;
                                    changed_device = true;
                                }
                                ui.separator();
                                if devices.is_empty() {
                                    ui.label(
                                        egui::RichText::new("No audio output devices detected")
                                            .size(12.0)
                                            .color(status_warn()),
                                    );
                                }
                                for dev in &devices {
                                    let is_sel = self.config.selected_device.as_deref()
                                        == Some(dev.name.as_str());
                                    let label = format!(
                                        "{}  [{} · {}ch · {}–{}]{}",
                                        dev.name,
                                        dev.backend,
                                        dev.max_channels,
                                        format_rate(dev.min_sample_rate),
                                        format_rate(dev.max_sample_rate),
                                        if dev.is_default { " · Default" } else { "" }
                                    );
                                    if ui.selectable_label(is_sel, label).clicked() {
                                        self.config.selected_device = Some(dev.name.clone());
                                        changed_device = true;
                                    }
                                }
                            });
                        combo_resp.response.on_hover_text(dac_tooltip);

                        if changed_device {
                            self.push_config();
                            self.show_toast("OUTPUT DEVICE UPDATED", false);
                        }
                    });
                });

                if compact {
                    ui.add_space(6.0);
                    h_hairline(ui, border_subtle());
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        self.render_nav_tabs(ui);
                    });
                }
            });
    }

    fn toolbar_toggle_button(
        &self,
        ui: &mut egui::Ui,
        icon: UiIcon,
        label: &str,
        active: bool,
        dot_accent: Option<egui::Color32>,
        tooltip: &str,
    ) -> egui::Response {
        let galley = ui.painter().layout_no_wrap(
            label.to_string(),
            egui::FontId::monospace(12.0),
            if active { text_primary() } else { text_secondary() },
        );
        let dot_w = if dot_accent.is_some() { 10.0 } else { 0.0 };
        let w = 10.0 + 13.0 + 6.0 + galley.size().x + dot_w + 10.0;
        let (rect, resp) =
            ui.allocate_exact_size(egui::vec2(w, CONTROL_H_COMPACT), egui::Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));

        let hovered = resp.hovered();
        let focused = resp.has_focus();
        let bg = if resp.is_pointer_button_down_on() {
            bg_well()
        } else if hovered || active {
            bg_control_hover()
        } else {
            bg_control()
        };
        let border = if focused {
            accent_signal()
        } else if active || hovered {
            border_strong()
        } else {
            border_subtle()
        };
        let fg = if active || hovered {
            text_primary()
        } else {
            text_secondary()
        };

        let p = ui.painter();
        p.rect(
            rect,
            egui::CornerRadius::same(RADIUS_CONTROL),
            bg,
            egui::Stroke::new(if focused { 1.5_f32 } else { 1.0_f32 }, border),
            egui::StrokeKind::Inside,
        );

        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(rect.left() + 16.0, rect.center().y),
            egui::vec2(12.0, 12.0),
        );
        paint_ui_icon(p, icon_rect, icon, fg);

        let text_x = rect.left() + 28.0;
        p.galley(
            egui::pos2(text_x, rect.center().y - galley.size().y * 0.5),
            galley,
            fg,
        );

        if let Some(col) = dot_accent {
            p.circle_filled(
                egui::pos2(rect.right() - 10.0, rect.center().y),
                2.5,
                col,
            );
        }

        if hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        resp.on_hover_text(tooltip)
    }

    fn render_nav_tabs(&mut self, ui: &mut egui::Ui) {
        let tabs = [
            (CenterTab::NowPlaying, "Playing", HotkeyAction::TabNowPlaying),
            (CenterTab::UpsamplerDsd, "Upsampler", HotkeyAction::TabUpsampler),
            (CenterTab::MultiChannel, "Multi-Channel", HotkeyAction::TabMultiChannel),
            (CenterTab::Equalizer, "EQ", HotkeyAction::TabEqualizer),
            (CenterTab::Plugins, "Plugins", HotkeyAction::TabPlugins),
        ];
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            for (tab, label, action) in tabs {
                let tip = self.config.hotkeys.tooltip_with_hotkey(label, action);
                if nav_tab_button(ui, label, self.active_tab == tab)
                    .on_hover_text(tip)
                    .clicked()
                {
                    self.active_tab = tab;
                }
            }
        });
    }

    fn render_playlist_sidebar(&mut self, ctx: &egui::Context) {
        let screen_w = ctx.screen_rect().width();
        let narrow = screen_w < 1040.0;
        let max_w = (screen_w * 0.27).clamp(216.0, 420.0);
        egui::SidePanel::left("playlist_sidebar")
            .default_width(if narrow { 246.0 } else { 310.0 })
            .min_width(216.0)
            .max_width(max_w)
            .frame(
                egui::Frame::new()
                    .fill(bg_panel())
                    .inner_margin(egui::Margin::symmetric(14, 12))
                    .stroke(egui::Stroke::NONE),
            )
            .show(ctx, |ui| {
                // ── Playlist Management & Track Import Group (P1.1, P1.6, P2.3) ──
                let active_id = self.library.active_id.clone();
                let active_name = self
                    .library
                    .active()
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| "Queue".into());
                let active_count = self
                    .library
                    .active()
                    .map(|p| p.tracks.len())
                    .unwrap_or(0);

                let mut switch_to_playlist: Option<String> = None;
                let mut do_duplicate = false;
                let mut do_clear_tracks = false;
                let mut do_delete = false;
                let mut do_import_m3u = false;
                let mut do_export_m3u = false;
                let mut do_add_refs = false;

                styled_sub_group(ui)
                    .fill(bg_card())
                    .corner_radius(egui::CornerRadius::same(RADIUS_PANEL))
                    .inner_margin(egui::Margin::symmetric(10, 9))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());

                        // Header: PLAYLISTS + [+ New] + [⋯] overflow menu (unified dark controls)
                        ui.horizontal(|ui| {
                            ui.label(swiss_kicker("PLAYLISTS", text_secondary()));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;

                                    ui.menu_button(
                                        egui::RichText::new("⋯")
                                            .size(12.0)
                                            .monospace()
                                            .strong()
                                            .color(text_secondary()),
                                        |ui| {
                                            if ui.button("Rename Playlist…").clicked() {
                                                self.start_rename_active_playlist();
                                                ui.close_menu();
                                            }
                                            if ui.button("Duplicate Playlist").clicked() {
                                                do_duplicate = true;
                                                ui.close_menu();
                                            }
                                            ui.separator();
                                            if ui
                                                .button("Import Playlist (.m3u / .m3u8)…")
                                                .clicked()
                                            {
                                                do_import_m3u = true;
                                                ui.close_menu();
                                            }
                                            if ui.button("Export Playlist (.m3u8)…").clicked() {
                                                do_export_m3u = true;
                                                ui.close_menu();
                                            }
                                            ui.separator();
                                            if ui
                                                .button("Add Studio Reference Tracks")
                                                .clicked()
                                            {
                                                do_add_refs = true;
                                                ui.close_menu();
                                            }
                                            if active_count > 0 {
                                                ui.separator();
                                                if ui
                                                    .button(
                                                        egui::RichText::new("Clear All Tracks")
                                                            .color(status_danger()),
                                                    )
                                                    .clicked()
                                                {
                                                    do_clear_tracks = true;
                                                    ui.close_menu();
                                                }
                                            }
                                            if ui
                                                .button(
                                                    egui::RichText::new("Delete Playlist…")
                                                        .color(status_danger()),
                                                )
                                                .clicked()
                                            {
                                                do_delete = true;
                                                ui.close_menu();
                                            }
                                        },
                                    );

                                    let new_pl_tip = self.config.hotkeys.tooltip_with_hotkey(
                                        "Create a new playlist",
                                        HotkeyAction::NewPlaylist,
                                    );
                                    if secondary_button(ui, "+ NEW", None)
                                        .on_hover_text(new_pl_tip)
                                        .clicked()
                                    {
                                        self.start_create_playlist(false, None);
                                    }
                                },
                            );
                        });

                        ui.add_space(6.0);

                        // Atelier R1 Visible Playlists Deck (immediately scannable rows with vermilion bar & count badge)
                        let pl_count = self.library.playlists.len();
                        egui::ScrollArea::vertical()
                            .id_salt("visible_playlists_deck")
                            .max_height(132.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 3.0;
                                let max_pl_chars =
                                    ((ui.available_width() - 62.0) / 7.0).clamp(10.0, 26.0) as usize;
                                for pl in &self.library.playlists {
                                    let is_active = pl.id == active_id;
                                    let is_playing_pl =
                                        self.playing_playlist_id.as_deref() == Some(pl.id.as_str())
                                            && self.status.state == PlaybackState::Playing;
                                    let (row_r, row_resp) = ui.allocate_exact_size(
                                        egui::vec2(ui.available_width(), 28.0),
                                        egui::Sense::click(),
                                    );
                                    let p = ui.painter();
                                    let bg = if is_active {
                                        bg_chassis()
                                    } else if row_resp.hovered() {
                                        bg_control()
                                    } else {
                                        egui::Color32::TRANSPARENT
                                    };
                                    let stroke = if is_active {
                                        egui::Stroke::new(1.0_f32, border_strong())
                                    } else {
                                        egui::Stroke::NONE
                                    };
                                    p.rect(
                                        row_r,
                                        egui::CornerRadius::same(RADIUS_CONTROL),
                                        bg,
                                        stroke,
                                        egui::StrokeKind::Inside,
                                    );
                                    if is_active {
                                        p.rect_filled(
                                            egui::Rect::from_min_max(
                                                egui::pos2(row_r.left() + 4.0, row_r.top() + 6.0),
                                                egui::pos2(row_r.left() + 7.0, row_r.bottom() - 6.0),
                                            ),
                                            egui::CornerRadius::same(2),
                                            accent_signal(),
                                        );
                                    }
                                    let name_str = format!(
                                        "{}{}",
                                        if is_playing_pl { "▶ " } else { "" },
                                        truncate_str(&pl.name, max_pl_chars)
                                    );
                                    p.text(
                                        egui::pos2(row_r.left() + 14.0, row_r.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        name_str,
                                        egui::FontId::proportional(12.0),
                                        if is_active {
                                            text_primary()
                                        } else {
                                            text_secondary()
                                        },
                                    );
                                    let badge_txt = format!("{:02}", pl.tracks.len());
                                    let badge_r = egui::Rect::from_center_size(
                                        egui::pos2(row_r.right() - 18.0, row_r.center().y),
                                        egui::vec2(24.0, 17.0),
                                    );
                                    p.rect_filled(
                                        badge_r,
                                        egui::CornerRadius::same(4),
                                        if is_active { text_primary() } else { bg_control() },
                                    );
                                    p.text(
                                        badge_r.center(),
                                        egui::Align2::CENTER_CENTER,
                                        badge_txt,
                                        egui::FontId::monospace(12.0),
                                        if is_active { bg_card() } else { text_muted() },
                                    );
                                    if row_resp.hovered() {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                    }
                                    if row_resp.clicked() {
                                        switch_to_playlist = Some(pl.id.clone());
                                    }
                                }
                                let _ = pl_count;
                            });

                        ui.add_space(6.0);

                        // Track ingestion actions live cleanly in the queue sidebar (P1.6)
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let half_w = ((ui.available_width() - 6.0) * 0.5).max(80.0);
                            let files_tip = self.config.hotkeys.tooltip_with_hotkey(
                                "Add audio files or playlists",
                                HotkeyAction::OpenFiles,
                            );
                            if ui
                                .add_sized(
                                    egui::vec2(half_w, CONTROL_H_COMPACT),
                                    egui::Button::new(
                                        egui::RichText::new("+ FILES")
                                            .size(12.0)
                                            .monospace()
                                            .strong()
                                            .color(text_primary()),
                                    )
                                    .fill(bg_control())
                                    .stroke(egui::Stroke::new(1.0_f32, border_subtle()))
                                    .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL)),
                                )
                                .on_hover_text(files_tip)
                                .clicked()
                            {
                                self.add_audio_files_dialog();
                            }

                            let folder_tip = self.config.hotkeys.tooltip_with_hotkey(
                                "Add music folder recursively",
                                HotkeyAction::OpenFolder,
                            );
                            if ui
                                .add_sized(
                                    egui::vec2(half_w, CONTROL_H_COMPACT),
                                    egui::Button::new(
                                        egui::RichText::new("+ FOLDER")
                                            .size(12.0)
                                            .monospace()
                                            .strong()
                                            .color(text_primary()),
                                    )
                                    .fill(bg_control())
                                    .stroke(egui::Stroke::new(1.0_f32, border_subtle()))
                                    .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL)),
                                )
                                .on_hover_text(folder_tip)
                                .clicked()
                            {
                                self.add_folder_dialog();
                            }
                        });

                        // Inline Create / Rename Playlist Form
                        if let Some(mut mode) = self.playlist_editor.clone() {
                            let mut commit = false;
                            let mut cancel = false;
                            ui.add_space(SPACE_SM);
                            h_hairline(ui, border_subtle());
                            ui.add_space(SPACE_SM);

                            let form_title = match &mode {
                                PlaylistEditorMode::Create {
                                    seed_track: Some(t),
                                    ..
                                } => format!(
                                    "NEW PLAYLIST WITH '{}'",
                                    truncate_str(&t.title, 18).to_uppercase()
                                ),
                                PlaylistEditorMode::Create { .. } => "NEW PLAYLIST".to_string(),
                                PlaylistEditorMode::Rename(_) => "RENAME PLAYLIST".to_string(),
                            };
                            ui.label(swiss_kicker(&form_title, accent_signal()));
                            ui.add_space(SPACE_XS);

                            let edit_resp = ui.add(
                                egui::TextEdit::singleline(&mut self.playlist_name_buf)
                                    .hint_text("Playlist name…")
                                    .margin(egui::Margin::symmetric(8, 6))
                                    .desired_width(f32::INFINITY),
                            );
                            if self.playlist_editor_focus {
                                edit_resp.request_focus();
                                self.playlist_editor_focus = false;
                            }
                            if edit_resp.lost_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                            {
                                commit = true;
                            }
                            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                cancel = true;
                            }

                            if let PlaylistEditorMode::Create {
                                ref mut copy_current,
                                seed_track: None,
                            } = mode
                            {
                                if active_count > 0 {
                                    ui.add_space(SPACE_XS);
                                    ui.checkbox(
                                        copy_current,
                                        egui::RichText::new("Copy tracks from current playlist")
                                            .size(12.0)
                                            .color(text_secondary()),
                                    );
                                }
                            }

                            ui.add_space(SPACE_SM);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = SPACE_SM;
                                let ok_lbl = match mode {
                                    PlaylistEditorMode::Create { .. } => "CREATE",
                                    PlaylistEditorMode::Rename(_) => "RENAME",
                                };
                                if secondary_button(ui, ok_lbl, Some(accent_signal())).clicked() {
                                    commit = true;
                                }
                                if ghost_button(ui, "CANCEL", None).clicked() {
                                    cancel = true;
                                }
                            });

                            if cancel {
                                self.playlist_editor = None;
                                self.playlist_name_buf.clear();
                            } else if commit {
                                self.playlist_editor = Some(mode);
                                self.commit_playlist_editor();
                            } else {
                                self.playlist_editor = Some(mode);
                            }
                        }
                    });

                // Apply deferred playlist-level actions
                if let Some(pid) = switch_to_playlist {
                    self.library.active_id = pid;
                    self.library.save();
                }
                if do_duplicate {
                    if let Some(dup_id) = self.library.duplicate_playlist(&active_id) {
                        self.library.save();
                        if let Some(pl) = self.library.get(&dup_id) {
                            self.show_toast(
                                format!("DUPLICATED PLAYLIST · {}", pl.name.to_uppercase()),
                                false,
                            );
                        }
                    }
                }
                if do_import_m3u {
                    self.import_m3u_dialog();
                }
                if do_export_m3u {
                    self.export_active_playlist_dialog();
                }
                if do_add_refs {
                    let demos: Vec<PlaylistEntry> = DEMO_CATALOG
                        .iter()
                        .map(|s| PlaylistEntry::from_info(demo_track_info(s)))
                        .collect();
                    if let Some(pl) = self.library.active_mut() {
                        pl.tracks.extend(demos);
                    }
                    self.library.save();
                    self.show_toast("ADDED STUDIO REFERENCE TRACKS", false);
                }
                if do_clear_tracks {
                    let is_playing_this =
                        self.playing_playlist_id.as_deref() == Some(active_id.as_str());
                    if let Some(pl) = self.library.active_mut() {
                        if !pl.tracks.is_empty() {
                            let saved_tracks = std::mem::take(&mut pl.tracks);
                            let cleared_count = saved_tracks.len();
                            let saved_idx = if is_playing_this {
                                self.current_index.take()
                            } else {
                                None
                            };
                            if is_playing_this {
                                self.engine.send(AudioCommand::Stop);
                            }
                            self.cleared_playlist_undo = Some(ClearedPlaylistUndo {
                                playlist_id: active_id.clone(),
                                playlist_name: active_name.clone(),
                                tracks: saved_tracks,
                                was_playing_index: saved_idx,
                            });
                            self.library.save();
                            self.show_undo_clear_toast(format!(
                                "CLEARED {} TRACK{} FROM {}",
                                cleared_count,
                                if cleared_count == 1 { "" } else { "S" },
                                active_name.to_uppercase()
                            ));
                        }
                    }
                }
                if do_delete {
                    self.pending_delete_playlist = Some(PendingPlaylistDelete {
                        playlist_id: active_id.clone(),
                        playlist_name: active_name.clone(),
                        track_count: active_count,
                    });
                }

                ui.add_space(SPACE_SM);

                // Track list summary (tabular numerals, high contrast, CLEAR moved safely to overflow menu)
                let active_id = self.library.active_id.clone();
                let is_viewing_playing_pl =
                    self.playing_playlist_id.as_deref() == Some(active_id.as_str());
                let active_tracks: Vec<PlaylistEntry> = self
                    .library
                    .active()
                    .map(|p| p.tracks.clone())
                    .unwrap_or_default();
                let active_total_dur: f64 = active_tracks.iter().map(|t| t.duration).sum();

                let query = self.search_query.trim().to_ascii_lowercase();
                let filtered_indices: Vec<usize> = active_tracks
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| {
                        if query.is_empty() {
                            return true;
                        }
                        let hay = format!(
                            "{} {} {} {}",
                            entry.title, entry.artist, entry.format, entry.codec
                        )
                        .to_ascii_lowercase();
                        hay.contains(&query)
                    })
                    .map(|(idx, _)| idx)
                    .collect();

                ui.horizontal(|ui| {
                    let summary_txt = if !query.is_empty() {
                        format!(
                            "{:02} / {:02} MATCHING · {}",
                            filtered_indices.len(),
                            active_tracks.len(),
                            format_time(active_total_dur)
                        )
                    } else {
                        format!(
                            "{:02} TRACK{} · {}",
                            active_tracks.len(),
                            if active_tracks.len() == 1 { "" } else { "S" },
                            format_time(active_total_dur)
                        )
                    };
                    ui.label(
                        egui::RichText::new(summary_txt)
                            .size(12.0)
                            .monospace()
                            .color(text_muted()),
                    );
                });

                ui.add_space(6.0);

                // Polished Track Filter Input: leading search icon + clear (×) + `/` shortcut badge (P2.5)
                let search_id = ui.id().with("playlist_filter_input");
                let search_has_focus = ctx.memory(|m| m.has_focus(search_id));
                egui::Frame::new()
                    .fill(bg_control())
                    .stroke(egui::Stroke::new(
                        if search_has_focus { 1.5_f32 } else { 1.0_f32 },
                        if search_has_focus {
                            accent_signal()
                        } else {
                            border_subtle()
                        },
                    ))
                    .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                    .inner_margin(egui::Margin::symmetric(8, 3))
                    .show(ui, |ui| {
                        ui.set_min_height(24.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (icon_r, _) = ui.allocate_exact_size(
                                egui::vec2(13.0, 13.0),
                                egui::Sense::hover(),
                            );
                            paint_ui_icon(
                                ui.painter(),
                                icon_r,
                                UiIcon::Search,
                                if search_has_focus {
                                    text_primary()
                                } else {
                                    text_muted()
                                },
                            );

                            let trail_w = if !self.search_query.is_empty() || !search_has_focus {
                                22.0
                            } else {
                                0.0
                            };
                            let edit_w = (ui.available_width() - trail_w).max(60.0);
                            let search_resp = ui.add_sized(
                                egui::vec2(edit_w, 22.0),
                                egui::TextEdit::singleline(&mut self.search_query)
                                    .id(search_id)
                                    .frame(false)
                                    .hint_text(
                                        egui::RichText::new("Filter tracks, artist, format…")
                                            .color(text_muted()),
                                    ),
                            );
                            if self.focus_search_requested {
                                search_resp.request_focus();
                                self.focus_search_requested = false;
                            }
                            if search_resp.has_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Escape))
                            {
                                search_resp.surrender_focus();
                            }

                            if !self.search_query.is_empty() {
                                let (clr_r, clr_resp) = ui.allocate_exact_size(
                                    egui::vec2(18.0, 18.0),
                                    egui::Sense::click(),
                                );
                                clr_resp.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::WidgetType::Button,
                                        true,
                                        "Clear filter",
                                    )
                                });
                                let col = if clr_resp.hovered() {
                                    text_primary()
                                } else {
                                    text_muted()
                                };
                                paint_ui_icon(ui.painter(), clr_r.shrink(3.5), UiIcon::Close, col);
                                if clr_resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if clr_resp.on_hover_text("Clear filter").clicked() {
                                    self.search_query.clear();
                                }
                            } else if !search_has_focus {
                                egui::Frame::new()
                                    .fill(bg_well())
                                    .stroke(egui::Stroke::new(1.0_f32, border_subtle()))
                                    .corner_radius(egui::CornerRadius::same(2))
                                    .inner_margin(egui::Margin::symmetric(5, 1))
                                    .show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new("/")
                                                .size(12.0)
                                                .monospace()
                                                .color(text_muted()),
                                        );
                                    });
                            }
                        });
                    });

                ui.add_space(SPACE_SM);
                h_hairline(ui, border_subtle());
                ui.add_space(6.0);

                if active_tracks.is_empty() {
                    ui.add_space(SPACE_SM);
                    styled_sub_group(ui).fill(bg_card()).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.vertical_centered(|ui| {
                            ui.label(swiss_kicker("PLAYLIST EMPTY", text_secondary()));
                            ui.add_space(SPACE_SM);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(
                                        "Add music files, drop a folder here, or right-click tracks from another playlist to add them.",
                                    )
                                    .size(12.0)
                                    .color(text_muted()),
                                )
                                .wrap(),
                            );
                            ui.add_space(SPACE_MD);
                            if secondary_button(ui, "+ ADD FILES", None).clicked() {
                                self.add_audio_files_dialog();
                            }
                            ui.add_space(SPACE_XS);
                            if secondary_button(ui, "ADD STUDIO REFERENCES", None).clicked() {
                                let demos: Vec<PlaylistEntry> = DEMO_CATALOG
                                    .iter()
                                    .map(|s| PlaylistEntry::from_info(demo_track_info(s)))
                                    .collect();
                                if let Some(pl) = self.library.active_mut() {
                                    pl.tracks.extend(demos);
                                }
                                self.library.save();
                                self.load_from_playlist(&active_id, 0, false);
                            }
                        });
                    });
                    return;
                }

                if filtered_indices.is_empty() {
                    ui.add_space(SPACE_SM);
                    styled_sub_group(ui).fill(bg_card()).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.vertical_centered(|ui| {
                            ui.label(swiss_kicker("NO MATCHING TRACKS", text_secondary()));
                            ui.add_space(SPACE_SM);
                            if secondary_button(ui, "CLEAR FILTER", None).clicked() {
                                self.search_query.clear();
                            }
                        });
                    });
                    return;
                }

                // Compact "UP NEXT" queue drawer (only shown when user has queued tracks)
                if !self.up_next_queue.is_empty() {
                    let mut play_queued_at: Option<usize> = None;
                    let mut remove_queued_at: Option<usize> = None;
                    let mut clear_queue = false;
                    let q_chars = ((ui.available_width() - 88.0) / 6.8).clamp(10.0, 32.0) as usize;

                    styled_sub_group(ui)
                        .fill(bg_card())
                        .stroke(egui::Stroke::new(1.0_f32, border_strong()))
                        .inner_margin(egui::Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "UP NEXT · {}",
                                        self.up_next_queue.len()
                                    ))
                                    .size(12.0)
                                    .monospace()
                                    .strong()
                                    .color(accent_signal()),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("CLEAR")
                                                        .size(12.0)
                                                        .monospace()
                                                        .color(text_muted()),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_text("Clear Up Next queue")
                                            .clicked()
                                        {
                                            clear_queue = true;
                                        }
                                    },
                                );
                            });
                            ui.add_space(3.0);
                            egui::ScrollArea::vertical()
                                .id_salt("up_next_queue_scroll")
                                .max_height(104.0)
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.y = 2.0;
                                    for (qi, item) in self.up_next_queue.iter().enumerate() {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            ui.label(
                                                egui::RichText::new(format!("#{}", qi + 1))
                                                    .size(12.0)
                                                    .monospace()
                                                    .strong()
                                                    .color(accent_signal()),
                                            );
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        egui::RichText::new(truncate_str(
                                                            &item.entry.title,
                                                            q_chars,
                                                        ))
                                                        .size(12.0)
                                                        .color(text_primary()),
                                                    )
                                                    .frame(false),
                                                )
                                                .on_hover_text("Click to play immediately")
                                                .clicked()
                                            {
                                                play_queued_at = Some(qi);
                                            }
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                egui::RichText::new("×")
                                                                    .size(12.0)
                                                                    .color(text_muted()),
                                                            )
                                                            .frame(false),
                                                        )
                                                        .on_hover_text("Remove from Up Next")
                                                        .clicked()
                                                    {
                                                        remove_queued_at = Some(qi);
                                                    }
                                                },
                                            );
                                        });
                                    }
                                });
                        });
                    ui.add_space(SPACE_SM);

                    if clear_queue {
                        self.up_next_queue.clear();
                        self.show_toast("UP NEXT QUEUE · CLEARED", false);
                    } else if let Some(qi) = remove_queued_at {
                        self.up_next_queue.remove(qi);
                    } else if let Some(qi) = play_queued_at {
                        if let Some(item) = self.up_next_queue.remove(qi) {
                            self.play_from_up_next(item);
                        }
                    }
                }

                let mut to_play: Option<usize> = None;
                let mut to_play_next: Option<PlaylistEntry> = None;
                let mut to_add_up_next: Option<PlaylistEntry> = None;
                let mut to_remove: Option<usize> = None;
                let mut move_up: Option<usize> = None;
                let mut move_down: Option<usize> = None;
                let mut upload_lyrics_for: Option<usize> = None;
                let mut add_to_playlist: Option<(String, PlaylistEntry)> = None;
                let mut new_playlist_with: Option<PlaylistEntry> = None;

                let all_playlists_meta: Vec<(String, String)> = self
                    .library
                    .playlists
                    .iter()
                    .map(|p| (p.id.clone(), p.name.clone()))
                    .collect();

                let panel_w = ui.available_width();
                let title_chars = ((panel_w - 86.0) / 7.2).clamp(13.0, 38.0) as usize;
                let artist_chars = ((panel_w - 156.0) / 6.6).clamp(8.0, 22.0) as usize;
                let row_h = 48.0_f32;

                // Virtualized O(visible) queue scroll for smooth 60fps performance on 140+ tracks
                let scroll_out = egui::ScrollArea::vertical()
                    .id_salt("playlist_tracks_scroll")
                    .auto_shrink([false; 2])
                    .show_rows(ui, row_h, filtered_indices.len(), |ui, row_range| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        for vis_i in row_range {
                            let idx = filtered_indices[vis_i];
                            let entry = &active_tracks[idx];
                            let is_cur = is_viewing_playing_pl && self.current_index == Some(idx);

                            let (row_rect, resp) = ui.allocate_exact_size(
                                egui::vec2(ui.available_width(), row_h),
                                egui::Sense::click(),
                            );
                            let hovered = ui.rect_contains_pointer(row_rect);
                            let mut next_btn_clicked = false;

                            let row_bg = if is_cur {
                                bg_card()
                            } else if hovered {
                                bg_control()
                            } else {
                                egui::Color32::TRANSPARENT
                            };
                            let row_stroke = if is_cur {
                                egui::Stroke::new(1.0_f32, border_strong())
                            } else {
                                egui::Stroke::NONE
                            };
                            let p = ui.painter();
                            p.rect(
                                row_rect,
                                egui::CornerRadius::same(RADIUS_CONTROL),
                                row_bg,
                                row_stroke,
                                egui::StrokeKind::Inside,
                            );

                            if is_cur {
                                p.rect_filled(
                                    egui::Rect::from_min_max(
                                        egui::pos2(row_rect.left() + 1.0, row_rect.top() + 5.0),
                                        egui::pos2(row_rect.left() + 3.0, row_rect.bottom() - 5.0),
                                    ),
                                    egui::CornerRadius::same(1),
                                    accent_signal(),
                                );
                            }

                            let mut child = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(row_rect.shrink2(egui::vec2(10.0, 6.0))),
                            );
                            let inner_sz = child.available_size();
                            child.allocate_ui_with_layout(
                                inner_sz,
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = SPACE_SM;
                                    ui.spacing_mut().interact_size.y = 14.0;
                                let is_playing_row =
                                    is_cur && self.status.state == PlaybackState::Playing;
                                let num_col = if is_playing_row {
                                    accent_signal()
                                } else if is_cur {
                                    text_primary()
                                } else {
                                    text_muted()
                                };

                                if is_playing_row {
                                    let (ic_r, _) = ui.allocate_exact_size(
                                        egui::vec2(22.0, 16.0),
                                        egui::Sense::hover(),
                                    );
                                    paint_ui_icon(
                                        ui.painter(),
                                        egui::Rect::from_center_size(
                                            ic_r.center(),
                                            egui::vec2(10.0, 10.0),
                                        ),
                                        UiIcon::Play,
                                        accent_signal(),
                                    );
                                } else {
                                    ui.add_sized(
                                        egui::vec2(22.0, 16.0),
                                        egui::Label::new(
                                            egui::RichText::new(format!("{:02}", idx + 1))
                                                .size(12.0)
                                                .monospace()
                                                .color(num_col),
                                        ),
                                    );
                                }

                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 3.0;
                                    let mut title_rt = egui::RichText::new(truncate_str(
                                        &entry.title,
                                        title_chars,
                                    ))
                                    .size(12.5)
                                    .color(if is_cur {
                                        text_primary()
                                    } else {
                                        text_secondary()
                                    });
                                    if is_cur {
                                        title_rt = title_rt.strong();
                                    }
                                    ui.label(title_rt);

                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        if !entry.artist.is_empty() {
                                            ui.label(
                                                egui::RichText::new(truncate_str(
                                                    &entry.artist,
                                                    artist_chars,
                                                ))
                                                .size(12.0)
                                                .color(text_secondary()),
                                            );
                                        }
                                        // Compact neutral monospace format badge (painted cleanly, never overflows row)
                                        let spec_galley = ui.painter().layout_no_wrap(
                                            entry.spec_code(),
                                            egui::FontId::monospace(12.0),
                                            text_muted(),
                                        );
                                        let badge_sz = spec_galley.size() + egui::vec2(8.0, 3.0);
                                        let (badge_rect, _) = ui.allocate_exact_size(
                                            badge_sz,
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().rect_filled(
                                            badge_rect,
                                            egui::CornerRadius::same(2),
                                            bg_well(),
                                        );
                                        ui.painter().galley(
                                            egui::pos2(
                                                badge_rect.left() + 4.0,
                                                badge_rect.center().y
                                                    - spec_galley.size().y * 0.5,
                                            ),
                                            spec_galley,
                                            text_muted(),
                                        );
                                    });
                                });

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 6.0;
                                        if entry.duration > 0.0 {
                                            ui.label(
                                                egui::RichText::new(format_time(entry.duration))
                                                    .size(12.0)
                                                    .monospace()
                                                    .color(text_muted()),
                                            );
                                        }
                                        let queued_pos = self
                                            .up_next_queue
                                            .iter()
                                            .position(|q| q.entry.path == entry.path);
                                        if let Some(qpos) = queued_pos {
                                            let badge_btn = egui::Button::new(
                                                egui::RichText::new(format!("#{}", qpos + 1))
                                                    .size(12.0)
                                                    .monospace()
                                                    .strong()
                                                    .color(accent_signal()),
                                            )
                                            .fill(bg_well())
                                            .stroke(egui::Stroke::new(1.0_f32, accent_signal()))
                                            .corner_radius(egui::CornerRadius::same(3));
                                            if ui
                                                .add(badge_btn)
                                                .on_hover_text("Queued in Up Next · click to move to #1")
                                                .clicked()
                                            {
                                                to_play_next = Some(entry.clone());
                                                next_btn_clicked = true;
                                            }
                                        } else if hovered && !is_cur {
                                            let next_btn = egui::Button::new(
                                                egui::RichText::new("NEXT")
                                                    .size(12.0)
                                                    .monospace()
                                                    .strong()
                                                    .color(text_primary()),
                                            )
                                            .fill(bg_card())
                                            .stroke(egui::Stroke::new(1.0_f32, border_strong()))
                                            .corner_radius(egui::CornerRadius::same(3));
                                            if ui
                                                .add(next_btn)
                                                .on_hover_text("Play this track next")
                                                .clicked()
                                            {
                                                to_play_next = Some(entry.clone());
                                                next_btn_clicked = true;
                                            }
                                        }
                                    },
                                );
                            });

                            if hovered {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if !next_btn_clicked && resp.double_clicked() {
                                to_play = Some(idx);
                            }
                            resp.context_menu(|ui| {
                                if ui.button("Play Now").clicked() {
                                    to_play = Some(idx);
                                    ui.close_menu();
                                }
                                if ui.button("Play Next").clicked() {
                                    to_play_next = Some(entry.clone());
                                    ui.close_menu();
                                }
                                if ui.button("Add to Up Next Queue").clicked() {
                                    to_add_up_next = Some(entry.clone());
                                    ui.close_menu();
                                }
                                ui.separator();
                                ui.menu_button("Add to Playlist", |ui| {
                                    for (pid, pname) in &all_playlists_meta {
                                        if ui.button(pname).clicked() {
                                            add_to_playlist = Some((pid.clone(), entry.clone()));
                                            ui.close_menu();
                                        }
                                    }
                                    ui.separator();
                                    if ui.button("+ New Playlist with Track…").clicked() {
                                        new_playlist_with = Some(entry.clone());
                                        ui.close_menu();
                                    }
                                });
                                if ui.button("Upload Lyrics for This Track…").clicked() {
                                    upload_lyrics_for = Some(idx);
                                    ui.close_menu();
                                }
                                ui.separator();
                                if idx > 0 && ui.button("Move Up").clicked() {
                                    move_up = Some(idx);
                                    ui.close_menu();
                                }
                                if idx + 1 < active_tracks.len()
                                    && ui.button("Move Down").clicked()
                                {
                                    move_down = Some(idx);
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui
                                    .button(
                                        egui::RichText::new("Remove from Playlist")
                                            .color(status_danger()),
                                    )
                                    .clicked()
                                {
                                    to_remove = Some(idx);
                                    ui.close_menu();
                                }
                            });
                        }
                    });

                apply_scroll_fade_masks_with_bg(ui, &scroll_out, bg_panel(), 18.0, 28.0);

                if let Some(idx) = to_play {
                    self.load_from_playlist(&active_id, idx, true);
                }
                if let Some(entry) = to_play_next {
                    self.queue_play_next(active_id.clone(), entry);
                }
                if let Some(entry) = to_add_up_next {
                    self.queue_add_to_up_next(active_id.clone(), entry);
                }
                if let Some((target_pid, entry)) = add_to_playlist {
                    if self.library.add_track_to(&target_pid, entry.clone()) {
                        self.library.save();
                        let pname = self
                            .library
                            .get(&target_pid)
                            .map(|p| p.name.clone())
                            .unwrap_or_else(|| "PLAYLIST".into());
                        self.show_toast(
                            format!("ADDED '{}' TO {}", entry.title, pname.to_uppercase()),
                            false,
                        );
                    }
                }
                if let Some(seed) = new_playlist_with {
                    self.start_create_playlist(false, Some(seed));
                }
                if let Some(idx) = upload_lyrics_for {
                    if let Some(entry) = active_tracks.get(idx).cloned() {
                        if let Some(lyrics_path) = rfd::FileDialog::new()
                            .set_title(format!("Upload Lyrics for '{}'", entry.title))
                            .add_filter("Lyrics Files", SUPPORTED_LYRICS_EXTENSIONS)
                            .pick_file()
                        {
                            match lyrics::upload_lyrics_for_track(&entry.path, &lyrics_path) {
                                Ok(doc) => {
                                    if is_viewing_playing_pl && self.current_index == Some(idx) {
                                        *self.lyrics_state.lock().unwrap() =
                                            LyricsState::Loaded(doc);
                                        self.lyrics_force_scroll = true;
                                        self.show_lyrics_panel = true;
                                    }
                                    self.show_toast(
                                        format!("UPLOADED LYRICS · {}", entry.title),
                                        false,
                                    );
                                }
                                Err(e) => self.show_toast(format!("UPLOAD FAILED · {}", e), true),
                            }
                        }
                    }
                }
                if let Some(idx) = move_up {
                    if let Some(pl) = self.library.active_mut() {
                        if idx > 0 && idx < pl.tracks.len() {
                            pl.tracks.swap(idx, idx - 1);
                            self.shuffle_deck.on_tracks_swapped(&active_id, idx, idx - 1);
                            if is_viewing_playing_pl {
                                if self.current_index == Some(idx) {
                                    self.current_index = Some(idx - 1);
                                } else if self.current_index == Some(idx - 1) {
                                    self.current_index = Some(idx);
                                }
                            }
                            self.library.save();
                        }
                    }
                }
                if let Some(idx) = move_down {
                    if let Some(pl) = self.library.active_mut() {
                        if idx + 1 < pl.tracks.len() {
                            pl.tracks.swap(idx, idx + 1);
                            self.shuffle_deck.on_tracks_swapped(&active_id, idx, idx + 1);
                            if is_viewing_playing_pl {
                                if self.current_index == Some(idx) {
                                    self.current_index = Some(idx + 1);
                                } else if self.current_index == Some(idx + 1) {
                                    self.current_index = Some(idx);
                                }
                            }
                            self.library.save();
                        }
                    }
                }
                if let Some(idx) = to_remove {
                    if let Some(pl) = self.library.active_mut() {
                        if idx < pl.tracks.len() {
                            pl.tracks.remove(idx);
                            if is_viewing_playing_pl {
                                if let Some(cur) = self.current_index {
                                    if idx == cur {
                                        self.current_index = None;
                                    } else if idx < cur {
                                        self.current_index = Some(cur - 1);
                                    }
                                }
                            }
                            self.library.save();
                        }
                    }
                }
            });
    }

    fn render_lyrics_panel(&mut self, ctx: &egui::Context) {
        let screen_w = ctx.screen_rect().width();
        let narrow = screen_w < 1040.0;
        let max_w = (screen_w * 0.28).clamp(232.0, 480.0);
        egui::SidePanel::right("lyrics_studio_panel")
            .default_width(if narrow { 254.0 } else { 352.0 })
            .min_width(232.0)
            .max_width(max_w)
            .frame(
                egui::Frame::new()
                    .fill(bg_panel())
                    .inner_margin(egui::Margin::symmetric(16, 12))
                    .stroke(egui::Stroke::NONE),
            )
            .show(ctx, |ui| {
                let state_snapshot = self.lyrics_state.lock().unwrap().clone();
                let loaded_doc = match &state_snapshot {
                    LyricsState::Loaded(doc) => Some(doc),
                    _ => None,
                };
                let is_synced_doc = loaded_doc.map(|d| d.is_synced()).unwrap_or(false);

                // ── Slim Collision-Free Single-Row Header (P0.1, P1.7) ──
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(swiss_kicker("LYRICS", text_primary()));

                    if let Some(doc) = loaded_doc {
                        let clean_src = clean_lyrics_source(doc);
                        let status_col = if doc.is_synced() {
                            status_active()
                        } else {
                            text_muted()
                        };
                        let avail_for_src = (ui.available_width() - 124.0).max(40.0);
                        let max_src_chars = (avail_for_src / 6.2).clamp(8.0, 22.0) as usize;
                        ui.label(
                            egui::RichText::new(truncate_str(&clean_src, max_src_chars))
                                .size(12.0)
                                .monospace()
                                .color(status_col),
                        )
                        .on_hover_text(&clean_src);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;

                        // Progressive disclosure drawer toggle (Upload / Edit / Web / Save / Font / Sync)
                        if icon_button(
                            ui,
                            UiIcon::Sliders,
                            CONTROL_H_COMPACT,
                            self.show_lyrics_tools || self.editing_lyrics,
                            Some(if self.editing_lyrics {
                                accent_signal()
                            } else {
                                text_primary()
                            }),
                            "Lyrics tools: Upload, Edit, Online Fetch, Save, Font & Sync Offset",
                            "Toggle Lyrics Tools",
                        )
                        .clicked()
                        {
                            self.show_lyrics_tools = !self.show_lyrics_tools;
                        }

                        // Follow toggle (synced lyrics only)
                        if is_synced_doc && !self.editing_lyrics {
                            let following = self.config.lyrics_auto_scroll;
                            let follow_resp = ui.add(
                                egui::Button::new(
                                    egui::RichText::new(if following {
                                        "● FOLLOW"
                                    } else {
                                        "FOLLOW"
                                    })
                                    .size(12.0)
                                    .monospace()
                                    .strong()
                                    .color(if following {
                                        status_active()
                                    } else {
                                        text_secondary()
                                    }),
                                )
                                .min_size(egui::vec2(0.0, CONTROL_H_COMPACT))
                                .fill(bg_control())
                                .stroke(egui::Stroke::new(
                                    1.0_f32,
                                    if following {
                                        status_active().linear_multiply(0.8)
                                    } else {
                                        border_subtle()
                                    },
                                ))
                                .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL)),
                            );
                            if follow_resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if follow_resp
                                .on_hover_text(if following {
                                    "Auto-scrolling with playback timestamp (click to unlock)"
                                } else {
                                    "Re-lock scroll to current playback timestamp"
                                })
                                .clicked()
                            {
                                self.config.lyrics_auto_scroll = !self.config.lyrics_auto_scroll;
                                if self.config.lyrics_auto_scroll {
                                    self.lyrics_force_scroll = true;
                                }
                                self.config.save();
                            }
                        }
                    });
                });

                // ── Collapsible Tools Drawer (Progressive Disclosure — P1.7) ──
                if self.show_lyrics_tools && !self.editing_lyrics {
                    ui.add_space(SPACE_SM);
                    styled_sub_group(ui)
                        .fill(bg_card())
                        .inner_margin(egui::Margin::symmetric(10, 9))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            // Row 1: Upload / Edit / Web / Save (all unified dark secondary controls)
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                if secondary_button(ui, "UPLOAD", None)
                                    .on_hover_text("Load local .lrc, .srt, .vtt, or .txt lyrics")
                                    .clicked()
                                {
                                    self.upload_lyrics_dialog();
                                }
                                if secondary_button(ui, "EDIT", None)
                                    .on_hover_text("Edit or timestamp lyrics inline")
                                    .clicked()
                                {
                                    self.editing_lyrics = true;
                                    let guard = self.lyrics_state.lock().unwrap();
                                    self.lyrics_editor_buf = match &*guard {
                                        LyricsState::Loaded(doc) => doc.raw_text.clone(),
                                        _ => String::new(),
                                    };
                                }
                                if secondary_button(ui, "WEB", None)
                                    .on_hover_text("Fetch synced lyrics from LRCLIB")
                                    .clicked()
                                {
                                    if let (Some(info), Some(path)) =
                                        (self.track_info.clone(), self.current_track_path())
                                    {
                                        self.load_lyrics_for_track(
                                            &path,
                                            &info.artist,
                                            &info.title,
                                            true,
                                        );
                                    } else {
                                        self.show_toast("LOAD A TRACK FIRST TO FETCH LYRICS", true);
                                    }
                                }
                                ui.menu_button(
                                    egui::RichText::new("SAVE ▾")
                                        .size(12.0)
                                        .monospace()
                                        .strong()
                                        .color(text_primary()),
                                    |ui| {
                                        if ui.button("Save Sidecar (.lrc / .txt)").clicked() {
                                            self.save_sidecar_action();
                                            ui.close_menu();
                                        }
                                        if ui.button("Embed into Audio File Tags").clicked() {
                                            self.embed_lyrics_action();
                                            ui.close_menu();
                                        }
                                        if ui.button("Export Lyrics File…").clicked() {
                                            self.export_lyrics_dialog();
                                            ui.close_menu();
                                        }
                                    },
                                );
                            });

                            ui.add_space(SPACE_SM);
                            h_hairline(ui, border_subtle());
                            ui.add_space(SPACE_SM);

                            // Row 2: Type Scale + Sync Offset
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                ui.label(swiss_kicker("TYPE", text_muted()));
                                if ghost_button(ui, "A-", None)
                                    .on_hover_text("Decrease lyrics font size")
                                    .clicked()
                                {
                                    self.config.lyrics_font_size =
                                        (self.config.lyrics_font_size - 1.5).max(12.0);
                                    self.config.save();
                                }
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{:.0}pt",
                                        self.config.lyrics_font_size
                                    ))
                                    .size(12.0)
                                    .monospace()
                                    .color(text_secondary()),
                                );
                                if ghost_button(ui, "A+", None)
                                    .on_hover_text("Increase lyrics font size")
                                    .clicked()
                                {
                                    self.config.lyrics_font_size =
                                        (self.config.lyrics_font_size + 1.5).min(28.0);
                                    self.config.save();
                                }

                                if is_synced_doc {
                                    v_hairline(ui, 16.0);
                                    ui.label(swiss_kicker("SYNC", text_muted()));
                                    if ghost_button(ui, "-0.25", None)
                                        .on_hover_text("Shift lyrics earlier by 250ms")
                                        .clicked()
                                    {
                                        self.lyrics_offset_ms -= 250;
                                        self.lyrics_force_scroll = true;
                                    }
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{:+.2}s",
                                            self.lyrics_offset_ms as f64 / 1000.0
                                        ))
                                        .size(12.0)
                                        .monospace()
                                        .color(text_primary()),
                                    );
                                    if ghost_button(ui, "+0.25", None)
                                        .on_hover_text("Shift lyrics later by 250ms")
                                        .clicked()
                                    {
                                        self.lyrics_offset_ms += 250;
                                        self.lyrics_force_scroll = true;
                                    }
                                    if self.lyrics_offset_ms != 0
                                        && ghost_button(ui, "0", None)
                                            .on_hover_text("Reset sync offset")
                                            .clicked()
                                    {
                                        self.lyrics_offset_ms = 0;
                                        self.lyrics_force_scroll = true;
                                    }
                                }
                            });
                        });
                }

                ui.add_space(SPACE_SM);
                h_hairline(ui, border_subtle());
                ui.add_space(6.0);

                if self.editing_lyrics {
                    self.render_lyrics_editor(ui);
                    return;
                }

                match state_snapshot {
                    LyricsState::Empty | LyricsState::NotFound => {
                        ui.add_space(SPACE_SM);
                        styled_sub_group(ui).fill(bg_card()).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(swiss_kicker("NO TRANSCRIPT", text_muted()));
                            ui.add_space(SPACE_SM);
                            let msg = if matches!(state_snapshot, LyricsState::NotFound) {
                                "No lyrics attached to this track."
                            } else {
                                "Attach a lyrics file or fetch synced lyrics."
                            };
                            ui.add(egui::Label::new(editorial_text(msg, 17.0, text_primary())).wrap());
                            ui.add_space(SPACE_SM);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(
                                        "Supports time-synced .lrc, .srt, .vtt, and plain .txt files. Drop a file anywhere onto Sonora.",
                                    )
                                    .size(12.0)
                                    .color(text_muted()),
                                )
                                .wrap(),
                            );
                            ui.add_space(SPACE_MD);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                if secondary_button(ui, "UPLOAD LYRICS", None).clicked() {
                                    self.upload_lyrics_dialog();
                                }
                                if secondary_button(ui, "FETCH WEB", None).clicked() {
                                    if let (Some(info), Some(path)) =
                                        (self.track_info.clone(), self.current_track_path())
                                    {
                                        self.load_lyrics_for_track(
                                            &path,
                                            &info.artist,
                                            &info.title,
                                            true,
                                        );
                                    } else {
                                        self.show_toast("LOAD A TRACK FIRST TO FETCH LYRICS", true);
                                    }
                                }
                                if ghost_button(ui, "WRITE", None).clicked() {
                                    self.lyrics_editor_buf.clear();
                                    self.editing_lyrics = true;
                                }
                            });
                        });
                    }
                    LyricsState::Loading => {
                        ui.add_space(SPACE_LG * 2.0);
                        ui.vertical_centered(|ui| {
                            ui.spinner();
                            ui.add_space(SPACE_MD);
                            ui.label(swiss_kicker("QUERYING LRCLIB…", text_secondary()));
                        });
                    }
                    LyricsState::Loaded(doc) => {
                        let base_font = self.config.lyrics_font_size;
                        let active_idx =
                            doc.active_line_index(self.status.position, self.lyrics_offset_ms);

                        // Compact "Jump to current" re-sync banner whenever Follow is disengaged (P0.4)
                        if doc.is_synced() && !self.config.lyrics_auto_scroll && active_idx.is_some()
                        {
                            ui.horizontal(|ui| {
                                let (btn_r, btn_resp) = ui.allocate_exact_size(
                                    egui::vec2(ui.available_width(), CONTROL_H_COMPACT),
                                    egui::Sense::click(),
                                );
                                btn_resp.widget_info(|| {
                                    egui::WidgetInfo::labeled(
                                        egui::WidgetType::Button,
                                        true,
                                        "Jump to current lyric line",
                                    )
                                });
                                let hov = btn_resp.hovered();
                                let p = ui.painter();
                                p.rect(
                                    btn_r,
                                    egui::CornerRadius::same(RADIUS_CONTROL),
                                    if hov { bg_control_hover() } else { bg_control() },
                                    egui::Stroke::new(1.0_f32, accent_signal().linear_multiply(0.85)),
                                    egui::StrokeKind::Inside,
                                );
                                let ic_r = egui::Rect::from_center_size(
                                    egui::pos2(btn_r.left() + 18.0, btn_r.center().y),
                                    egui::vec2(12.0, 12.0),
                                );
                                paint_ui_icon(p, ic_r, UiIcon::JumpDown, accent_signal());
                                p.text(
                                    egui::pos2(btn_r.left() + 30.0, btn_r.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    "Jump to current",
                                    egui::FontId::monospace(12.0),
                                    text_primary(),
                                );
                                p.text(
                                    egui::pos2(btn_r.right() - 10.0, btn_r.center().y),
                                    egui::Align2::RIGHT_CENTER,
                                    format_time(self.status.position),
                                    egui::FontId::monospace(12.0),
                                    accent_signal(),
                                );
                                if hov {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if btn_resp
                                    .on_hover_text("Re-enable Follow and center active lyric line")
                                    .clicked()
                                {
                                    self.config.lyrics_auto_scroll = true;
                                    self.lyrics_force_scroll = true;
                                    self.config.save();
                                }
                            });
                            ui.add_space(6.0);
                        }

                        let should_scroll = self.config.lyrics_auto_scroll
                            && active_idx.is_some()
                            && (active_idx != self.last_scrolled_lyric_line
                                || self.lyrics_force_scroll);
                        if should_scroll {
                            self.last_scrolled_lyric_line = active_idx;
                            self.lyrics_force_scroll = false;
                            self.lyrics_programmatic_scroll = true;
                        }

                        let mut seek_to: Option<f64> = None;

                        // Active-line spotlight opacities: primary 100%, upcoming ~55%, past ~35% (P0.4)
                        let col_past = egui::Color32::from_rgba_unmultiplied(
                            text_primary().r(),
                            text_primary().g(),
                            text_primary().b(),
                            96,
                        );
                        let col_upcoming = egui::Color32::from_rgba_unmultiplied(
                            text_primary().r(),
                            text_primary().g(),
                            text_primary().b(),
                            148,
                        );

                        let reset_to_top = self.lyrics_reset_scroll_to_top;
                        if reset_to_top {
                            self.lyrics_reset_scroll_to_top = false;
                            self.lyrics_last_scroll_y = 0.0;
                            self.lyrics_programmatic_scroll = true;
                        }

                        let mut lyrics_scroll = egui::ScrollArea::vertical()
                            .id_salt("lyrics_transcript_scroll")
                            .auto_shrink([false; 2]);
                        if reset_to_top {
                            lyrics_scroll = lyrics_scroll.vertical_scroll_offset(0.0);
                        }
                        let scroll_out = lyrics_scroll.show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 3.0;
                                ui.add_space(6.0);
                                if doc.is_synced() {
                                    for (idx, line) in doc.synced_lines.iter().enumerate() {
                                        let is_active = active_idx == Some(idx);
                                        let is_past = active_idx.map(|a| idx < a).unwrap_or(false);

                                        let text_display = if line.text.is_empty() {
                                            "· · ·"
                                        } else {
                                            &line.text
                                        };

                                        let frame = egui::Frame::new()
                                            .fill(if is_active {
                                                bg_card()
                                            } else {
                                                egui::Color32::TRANSPARENT
                                            })
                                            .stroke(if is_active {
                                                egui::Stroke::new(1.0_f32, border_subtle())
                                            } else {
                                                egui::Stroke::NONE
                                            })
                                            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                                            .inner_margin(egui::Margin::symmetric(12, 7));

                                        let resp = frame
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal_top(|ui| {
                                                    ui.spacing_mut().item_spacing.x = SPACE_MD;
                                                    ui.add_sized(
                                                        egui::vec2(38.0, 16.0),
                                                        egui::Label::new(
                                                            egui::RichText::new(format_time(
                                                                line.time_secs,
                                                            ))
                                                            .size(12.0)
                                                            .monospace()
                                                            .color(if is_active {
                                                                accent_signal()
                                                            } else if is_past {
                                                                text_muted().linear_multiply(0.75)
                                                            } else {
                                                                text_muted()
                                                            }),
                                                        ),
                                                    );
                                                    let rt = if is_active {
                                                        editorial_text(
                                                            text_display,
                                                            base_font + 2.0,
                                                            text_primary(),
                                                        )
                                                    } else if is_past {
                                                        editorial_text(
                                                            text_display,
                                                            base_font - 0.5,
                                                            col_past,
                                                        )
                                                    } else {
                                                        editorial_text(
                                                            text_display,
                                                            base_font,
                                                            col_upcoming,
                                                        )
                                                    };
                                                    ui.add(egui::Label::new(rt).wrap());
                                                });
                                            })
                                            .response
                                            .interact(egui::Sense::click())
                                            .on_hover_text(format!(
                                                "Seek to {}",
                                                format_time(line.time_secs)
                                            ));

                                        // 2px vermilion left spotlight indicator on active lyric line
                                        if is_active {
                                            let r = resp.rect;
                                            ui.painter().rect_filled(
                                                egui::Rect::from_min_max(
                                                    egui::pos2(r.left() + 1.0, r.top() + 4.0),
                                                    egui::pos2(r.left() + 3.0, r.bottom() - 4.0),
                                                ),
                                                egui::CornerRadius::same(1),
                                                accent_signal(),
                                            );
                                        }
                                        if resp.hovered() {
                                            ui.ctx()
                                                .set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        if resp.clicked() {
                                            seek_to = Some(
                                                (line.time_secs
                                                    - self.lyrics_offset_ms as f64 / 1000.0)
                                                    .max(0.0),
                                            );
                                        }
                                        if is_active && should_scroll {
                                            resp.scroll_to_me(Some(egui::Align::Center));
                                        }
                                    }
                                } else {
                                    for line in &doc.plain_lines {
                                        if line.trim().is_empty() {
                                            ui.add_space(SPACE_MD);
                                        } else {
                                            ui.add(
                                                egui::Label::new(editorial_text(
                                                    line,
                                                    base_font,
                                                    text_primary(),
                                                ))
                                                .wrap(),
                                            );
                                            ui.add_space(SPACE_XS);
                                        }
                                    }
                                }
                                ui.add_space(40.0);
                            });

                        // Detect manual scroll in the lyrics viewport to cleanly disengage FOLLOW (P0.4)
                        if doc.is_synced() && self.config.lyrics_auto_scroll {
                            let wheel_in_lyrics = ui.rect_contains_pointer(scroll_out.inner_rect)
                                && ctx.input(|i| {
                                    i.raw_scroll_delta.y.abs() > 0.5
                                        || i.smooth_scroll_delta.y.abs() > 0.5
                                });
                            let dragged_scrollbar = !self.lyrics_programmatic_scroll
                                && (scroll_out.state.offset.y - self.lyrics_last_scroll_y).abs()
                                    > 2.5
                                && ctx.input(|i| i.pointer.primary_down());
                            if wheel_in_lyrics || dragged_scrollbar {
                                self.config.lyrics_auto_scroll = false;
                            }
                        }
                        self.lyrics_last_scroll_y = scroll_out.state.offset.y;
                        if !should_scroll && !reset_to_top {
                            self.lyrics_programmatic_scroll = false;
                        }

                        // Smooth top & bottom fade masks to eliminate hard clipping against transport bar (P0.5)
                        apply_scroll_fade_masks_with_bg(ui, &scroll_out, bg_panel(), 24.0, 36.0);

                        if let Some(t) = seek_to {
                            self.lyrics_force_scroll = true;
                            self.engine.send(AudioCommand::Seek(t));
                        }
                    }
                }
            });
    }

    fn render_lyrics_editor(&mut self, ui: &mut egui::Ui) {
        styled_sub_group(ui)
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(
                            "Edit plain or [mm:ss.xx] LRC lyrics. Use STAMP while playing to sync lines.",
                        )
                        .size(12.0)
                        .color(text_secondary()),
                    )
                    .wrap(),
                );
                ui.add_space(SPACE_SM);

                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(SPACE_SM, SPACE_SM);
                    let stamp = lyrics::format_lrc_timestamp(self.status.position);
                    if secondary_button(ui, &format!("⏱ STAMP {}", stamp), Some(accent_signal())).clicked()
                    {
                        if !self.lyrics_editor_buf.is_empty()
                            && !self.lyrics_editor_buf.ends_with('\n')
                        {
                            self.lyrics_editor_buf.push('\n');
                        }
                        self.lyrics_editor_buf.push_str(&stamp);
                        self.lyrics_editor_buf.push(' ');
                    }
                    if secondary_button(ui, "↑ LOAD FILE", Some(status_warn())).clicked() {
                        if let Some(p) = rfd::FileDialog::new()
                            .add_filter("Lyrics Files", SUPPORTED_LYRICS_EXTENSIONS)
                            .pick_file()
                        {
                            if let Ok(raw) = lyrics::read_text_file_auto_encoding(&p) {
                                self.lyrics_editor_buf = raw;
                            }
                        }
                    }
                });
            });

        ui.add_space(SPACE_MD);
        let avail_h = (ui.available_height() - 52.0).max(120.0);
        egui::ScrollArea::vertical()
            .max_height(avail_h)
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut self.lyrics_editor_buf)
                        .desired_width(f32::INFINITY)
                        .desired_rows(18)
                        .margin(egui::Margin::symmetric(12, 10))
                        .font(egui::TextStyle::Monospace),
                );
            });

        ui.add_space(SPACE_MD);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_SM;
            if primary_button(ui, "SAVE TRANSCRIPT").clicked() {
                self.save_edited_lyrics();
            }
            if ghost_button(ui, "CANCEL", None).clicked() {
                self.editing_lyrics = false;
            }
        });
    }

    fn render_center_stage(&mut self, ctx: &egui::Context) {
        let mut do_undo_clear = false;
        let mut dismiss_toast = false;

        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(bg_chassis())
                    .inner_margin(egui::Margin::symmetric(20, 10)),
            )
            .show(ctx, |ui| {
                // Status / Error / Undo-enabled Toast banner
                if let Some(ref err) = self.status.error_message {
                    egui::Frame::new()
                        .fill(bg_card())
                        .stroke(egui::Stroke::new(1.0_f32, status_danger()))
                        .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                        .inner_margin(egui::Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(err)
                                        .size(12.0)
                                        .monospace()
                                        .color(status_danger()),
                                )
                                .wrap(),
                            );
                        });
                    ui.add_space(SPACE_SM);
                }
                if let Some(ref toast) = self.toast {
                    let accent = if toast.is_error {
                        status_danger()
                    } else if toast.undo_clear {
                        status_warn()
                    } else {
                        accent_signal()
                    };
                    egui::Frame::new()
                        .fill(bg_card())
                        .stroke(egui::Stroke::new(1.0_f32, accent))
                        .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                        .inner_margin(egui::Margin::symmetric(12, 7))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = SPACE_SM;
                                ui.label(egui::RichText::new("■").size(8.5).color(accent));
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&toast.text)
                                            .size(12.0)
                                            .monospace()
                                            .color(text_primary()),
                                    )
                                    .wrap(),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if icon_button(
                                            ui,
                                            UiIcon::Close,
                                            22.0,
                                            false,
                                            None,
                                            "Dismiss notification",
                                            "Dismiss notification",
                                        )
                                        .clicked()
                                        {
                                            dismiss_toast = true;
                                        }
                                        if toast.undo_clear
                                            && self.cleared_playlist_undo.is_some()
                                            && secondary_button(ui, "UNDO", Some(accent_signal()))
                                                .on_hover_text("Restore cleared playlist tracks")
                                                .clicked()
                                        {
                                            do_undo_clear = true;
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(SPACE_SM);
                }

                // Non-intrusive Atelier R1 Update Banner when a newer non-skipped release is available/ready
                let upd_banner_state = self.updater.snapshot();
                if let Some(rel) = upd_banner_state.release() {
                    let is_skipped = self.config.auto_update.skipped_version.as_deref()
                        == Some(rel.version.as_str());
                    let is_dismissed =
                        self.update_banner_dismissed_ver.as_deref() == Some(rel.version.as_str());
                    if !is_skipped && !is_dismissed {
                        let (accent, headline) = match &upd_banner_state {
                            UpdateState::ReadyToInstall { release, .. } => (
                                status_active(),
                                format!(
                                    "UPDATE READY · SONORA v{} DOWNLOADED — READY TO INSTALL",
                                    release.version
                                ),
                            ),
                            UpdateState::Downloading {
                                release,
                                downloaded,
                                total,
                            } => {
                                let prog = match total {
                                    Some(t) if *t > 0 => format!(
                                        "{} / {} ({:.0}%)",
                                        format_bytes(*downloaded),
                                        format_bytes(*t),
                                        (*downloaded as f64 / *t as f64 * 100.0).min(100.0)
                                    ),
                                    _ => format_bytes(*downloaded),
                                };
                                (
                                    status_warn(),
                                    format!("DOWNLOADING SONORA v{} · {}", release.version, prog),
                                )
                            }
                            _ => (
                                accent_signal(),
                                format!("UPDATE AVAILABLE · SONORA v{}", rel.version),
                            ),
                        };
                        egui::Frame::new()
                            .fill(bg_card())
                            .stroke(egui::Stroke::new(1.0_f32, accent))
                            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                            .inner_margin(egui::Margin::symmetric(12, 7))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = SPACE_SM;
                                    ui.label(egui::RichText::new("●").size(8.5).color(accent));
                                    ui.label(
                                        egui::RichText::new(headline)
                                            .size(12.0)
                                            .monospace()
                                            .strong()
                                            .color(text_primary()),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            if icon_button(
                                                ui,
                                                UiIcon::Close,
                                                22.0,
                                                false,
                                                None,
                                                "Dismiss banner for this session",
                                                "Dismiss update banner",
                                            )
                                            .clicked()
                                            {
                                                self.update_banner_dismissed_ver =
                                                    Some(rel.version.clone());
                                            }
                                            if ghost_button(ui, "DETAILS", None).clicked() {
                                                self.show_update_modal = true;
                                            }
                                            match &upd_banner_state {
                                                UpdateState::ReadyToInstall {
                                                    release,
                                                    installer_path,
                                                } => {
                                                    if secondary_button(
                                                        ui,
                                                        "INSTALL & RESTART",
                                                        Some(status_active()),
                                                    )
                                                    .clicked()
                                                    {
                                                        self.install_downloaded_update(
                                                            ctx,
                                                            installer_path,
                                                            &release.version,
                                                        );
                                                    }
                                                }
                                                UpdateState::Available(release) => {
                                                    if release.download_url.is_some()
                                                        && cfg!(target_os = "windows")
                                                    {
                                                        if secondary_button(
                                                            ui,
                                                            "DOWNLOAD",
                                                            Some(accent_signal()),
                                                        )
                                                        .clicked()
                                                        {
                                                            self.updater
                                                                .start_download(release.clone());
                                                        }
                                                    } else if secondary_button(
                                                        ui,
                                                        "OPEN RELEASE",
                                                        Some(accent_signal()),
                                                    )
                                                    .clicked()
                                                    {
                                                        open_url_in_browser(&release.html_url);
                                                    }
                                                }
                                                _ => {}
                                            }
                                        },
                                    );
                                });
                            });
                        ui.add_space(SPACE_SM);
                    }
                }

                match self.active_tab {
                    CenterTab::NowPlaying => self.render_now_playing_tab(ui),
                    CenterTab::UpsamplerDsd => self.render_upsampler_dsd_tab(ui),
                    CenterTab::MultiChannel => self.render_multichannel_tab(ui),
                    CenterTab::Equalizer => self.render_eq_tab(ui),
                    CenterTab::Plugins => self.render_plugins_tab(ui),
                }
            });

        if do_undo_clear {
            self.undo_clear_playlist();
        } else if dismiss_toast {
            self.toast = None;
        }
    }

    fn render_artwork_plate(&self, ui: &mut egui::Ui, info: &TrackInfo, art_size: f32) {
        let plate_num = self.current_index.map(|i| i + 1).unwrap_or(1);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 6.0;

            let frame_size = art_size + 8.0;
            let (outer_rect, _) = ui.allocate_exact_size(
                egui::vec2(frame_size, frame_size),
                egui::Sense::hover(),
            );

            // Subtle ~6% opacity cover-tinted ambient backdrop wash behind cover plate (P3)
            let tint = self.album_art_tint.unwrap_or(accent_signal());
            let wash_p = ui.painter();
            for (expand, alpha) in [(34.0_f32, 4u8), (22.0, 5u8), (11.0, 6u8)] {
                wash_p.rect_filled(
                    outer_rect.expand(expand),
                    egui::CornerRadius::same(18),
                    egui::Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), alpha),
                );
            }

            // Concentric recessed chassis frame: outer 10px, 4px inset, inner art 6px (6 + 4 = 10)
            wash_p.rect(
                outer_rect,
                egui::CornerRadius::same(RADIUS_PANEL),
                bg_well(),
                egui::Stroke::new(1.0_f32, border_strong()),
                egui::StrokeKind::Inside,
            );

            let art_rect = outer_rect.shrink(4.0);
            if let Some(ref tex) = self.album_art_texture {
                egui::Image::new(tex)
                    .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                    .paint_at(ui, art_rect);
            } else {
                wash_p.rect_filled(art_rect, egui::CornerRadius::same(RADIUS_CONTROL), bg_card());
                wash_p.circle_stroke(
                    art_rect.center(),
                    art_size * 0.34,
                    egui::Stroke::new(1.0_f32, border_strong()),
                );
                wash_p.circle_filled(art_rect.center(), art_size * 0.08, accent_signal());
            }

            // Neutral 1px inward edge outline directly on cover artwork (10% black light / 10% white dark)
            let art_outline = if atelier_is_dark() {
                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 26)
            } else {
                egui::Color32::from_rgba_unmultiplied(0, 0, 0, 26)
            };
            wash_p.rect_stroke(
                art_rect,
                egui::CornerRadius::same(RADIUS_CONTROL),
                egui::Stroke::new(1.0_f32, art_outline),
                egui::StrokeKind::Inside,
            );

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = SPACE_XS;
                ui.label(
                    egui::RichText::new(format!("PLATE {:02}", plate_num))
                        .size(12.0)
                        .monospace()
                        .color(text_muted()),
                );
                if demo_spec_for_path(&info.file_path).is_some() {
                    ui.label(
                        egui::RichText::new("· STUDIO REF")
                            .size(12.0)
                            .monospace()
                            .color(text_secondary()),
                    );
                }
            });
        });
    }

    fn render_track_hero_details(&mut self, ui: &mut egui::Ui, info: &TrackInfo) {
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());

            // Editorial Serif Display Title + Artist + High-Contrast Album Subtitle (P2.1)
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(SPACE_SM, 4.0);
                    ui.add(egui::Label::new(editorial_text(&info.title, 26.0, text_primary())).wrap());
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(SPACE_SM, 2.0);
                    if !info.artist.is_empty() {
                        ui.add(
                            egui::Label::new(editorial_text(&info.artist, 15.5, text_secondary()))
                                .wrap(),
                        );
                    }
                    if !info.album.is_empty() {
                        if !info.artist.is_empty() {
                            ui.label(
                                egui::RichText::new("·")
                                    .size(12.0)
                                    .monospace()
                                    .color(text_muted()),
                            );
                        }
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&info.album)
                                    .size(12.5)
                                    .color(text_muted()),
                            )
                            .wrap(),
                        );
                    }
                });
            });

            ui.add_space(10.0);

            // ── ONE Consolidated Read-Only Signal Path Strip: IN → DSP → OUT (P0.2, P0.3, P1.4, P1.5) ──
            let fmt_clean = format_codec_label(&info.format, &info.codec);
            let in_depth = if info.is_dsd {
                "1-bit DSD".to_string()
            } else {
                format!("{}-bit PCM", info.bit_depth)
            };
            let in_ch = if info.channels > 2 {
                info.channel_layout_name()
            } else {
                format!("{}CH", info.channels)
            };
            let in_summary = format!(
                "{} · {} / {} · {}",
                fmt_clean,
                format_rate(info.sample_rate),
                in_depth,
                in_ch
            );

            // Build accurate DSP segment (explicitly surfacing rate clamping when target > DAC rate)
            let eq_non_flat = self.config.eq.enabled
                && (!self.config.eq.preset_name.eq_ignore_ascii_case("Flat")
                    || self.config.eq.preamp_db.abs() > 0.05
                    || self.config.eq.bands_db.iter().any(|&g| g.abs() > 0.05)
                    || self
                        .config
                        .eq
                        .custom_bands
                        .iter()
                        .any(|b| b.gain_db.abs() > 0.05));

            let mut dsp_segments: Vec<(String, egui::Color32)> = Vec::new();
            if self.status.is_dop {
                dsp_segments.push(("DoP v1.1".to_string(), status_active()));
            } else if self.status.rate_clamped {
                dsp_segments.push((
                    format!(
                        "Target {} → Clamped {}",
                        format_rate(self.status.desired_sample_rate),
                        format_rate(self.status.output_sample_rate)
                    ),
                    status_warn(),
                ));
            } else if self.status.upsampled {
                dsp_segments.push((
                    format!("Upsampler {}", format_rate(self.status.output_sample_rate)),
                    status_active(),
                ));
            }

            if eq_non_flat {
                dsp_segments.push((
                    format!("EQ {}", self.config.eq.preset_name),
                    status_active(),
                ));
            }

            if self.config.auto_volume.mode != AutoVolumeMode::Off {
                if self.status.auto_volume.bypassed_for_dop {
                    dsp_segments.push(("AutoVol Bypass (DoP)".to_string(), text_muted()));
                } else if self.status.auto_volume.analyzing {
                    dsp_segments.push(("AutoVol Scanning…".to_string(), status_warn()));
                } else if self.status.auto_volume.active {
                    let av_col = if self.status.auto_volume.peak_limited {
                        status_warn()
                    } else {
                        status_active()
                    };
                    dsp_segments.push((
                        format!("AutoVol {:+.1} dB", self.status.auto_volume.applied_gain_db),
                        av_col,
                    ));
                } else {
                    dsp_segments.push((
                        format!("AutoVol {}", self.config.auto_volume.mode.short_label()),
                        status_active(),
                    ));
                }
            }

            if self.status.upmixed {
                dsp_segments.push((
                    format!(
                        "Upmix {}→{}CH",
                        self.status.source_channels, self.status.active_channels
                    ),
                    status_active(),
                ));
            }

            if self.status.downmixed {
                let matrix_in_ch = if self.status.active_channels > 0 {
                    self.status.active_channels
                } else {
                    self.status.source_channels
                };
                dsp_segments.push((
                    format!("Matrix {}→{}CH", matrix_in_ch, self.status.output_channels),
                    status_active(),
                ));
            }

            if dsp_segments.is_empty() {
                if self.status.signal_path.bit_perfect {
                    dsp_segments.push(("Bit-Perfect Direct".to_string(), status_active()));
                } else {
                    dsp_segments.push(("Direct Bypass".to_string(), text_muted()));
                }
            }

            let out_rate_str = if self.status.output_sample_rate > 0 {
                format_rate(self.status.output_sample_rate)
            } else {
                format_rate(info.sample_rate)
            };
            let out_fmt_str = if self.status.output_format_label.is_empty() {
                "32-bit float".to_string()
            } else {
                self.status.output_format_label.clone()
            };
            let out_ch = if self.status.output_channels > 0 {
                self.status.output_channels
            } else {
                info.channels
            };
            let out_summary = format!("{} / {} · {}CH", out_rate_str, out_fmt_str, out_ch);

            // Borderless/recessed monospace telemetry surface (3-row studio patchbay grid — P0.2, P1.4, P1.5)
            egui::Frame::new()
                .fill(bg_well())
                .stroke(egui::Stroke::new(
                    1.0_f32,
                    if self.status.rate_clamped {
                        status_warn().linear_multiply(0.55)
                    } else {
                        border_subtle()
                    },
                ))
                .corner_radius(egui::CornerRadius::same(RADIUS_PANEL))
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;

                        // Row 1: IN
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            ui.allocate_ui_with_layout(
                                egui::vec2(32.0, 18.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new("IN")
                                            .size(12.0)
                                            .monospace()
                                            .strong()
                                            .color(text_muted()),
                                    );
                                },
                            );
                            let rw = ui.available_width().max(40.0);
                            ui.vertical(|ui| {
                                ui.set_width(rw);
                                ui.set_max_width(rw);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&in_summary)
                                            .size(12.0)
                                            .monospace()
                                            .color(text_primary()),
                                    )
                                    .wrap(),
                                );
                            });
                        });

                        // Row 2: DSP
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            ui.allocate_ui_with_layout(
                                egui::vec2(32.0, 18.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new("DSP")
                                            .size(12.0)
                                            .monospace()
                                            .strong()
                                            .color(text_muted()),
                                    );
                                },
                            );
                            let rw = ui.available_width().max(40.0);
                            ui.vertical(|ui| {
                                ui.set_width(rw);
                                ui.set_max_width(rw);
                                flow_row(ui, 18.0, egui::vec2(6.0, 2.0), |ui| {
                                    for (i, (seg, col)) in dsp_segments.iter().enumerate() {
                                        if i > 0 {
                                            ui.label(
                                                egui::RichText::new("·")
                                                    .size(12.0)
                                                    .monospace()
                                                    .color(text_muted()),
                                            );
                                        }
                                        ui.label(
                                            egui::RichText::new(seg)
                                                .size(12.0)
                                                .monospace()
                                                .strong()
                                                .color(*col),
                                        );
                                    }
                                });
                            });
                        });

                        // Row 3: OUT
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 12.0;
                            ui.allocate_ui_with_layout(
                                egui::vec2(32.0, 18.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new("OUT")
                                            .size(12.0)
                                            .monospace()
                                            .strong()
                                            .color(text_muted()),
                                    );
                                },
                            );
                            let rw = ui.available_width().max(40.0);
                            ui.vertical(|ui| {
                                ui.set_width(rw);
                                ui.set_max_width(rw);
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&out_summary)
                                            .size(12.0)
                                            .monospace()
                                            .color(if self.status.rate_clamped {
                                                status_warn()
                                            } else {
                                                text_primary()
                                            }),
                                    )
                                    .wrap(),
                                );
                            });
                        });
                    });
                });

            ui.add_space(10.0);

            // ── Compact Interactive DSP Quick-Controls (unified BG_CONTROL chrome, color = meaning) ──
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);

                // Upsampler quick-jump button (reflects actual clamped state cleanly — P0.2)
                let (up_lbl, up_dot, up_tip) = if self.config.upsample_mode == UpsampleMode::Bypass
                {
                    (
                        "UPSAMPLER · BYPASS".to_string(),
                        None,
                        "Open Upsampler & DSD settings (Bypassed — Bit-Perfect)".to_string(),
                    )
                } else if self.status.rate_clamped {
                    (
                        format!(
                            "CLAMPED · {}",
                            format_rate(self.status.output_sample_rate).to_uppercase()
                        ),
                        Some(status_warn()),
                        format!(
                            "Upsampler target {} exceeds DAC maximum; clamped to {}. Click to configure.",
                            format_rate(self.status.desired_sample_rate),
                            format_rate(self.status.output_sample_rate)
                        ),
                    )
                } else {
                    (
                        format!(
                            "UPSAMPLER · {}",
                            format_rate(if self.status.output_sample_rate > 0 {
                                self.status.output_sample_rate
                            } else {
                                self.config.upsample_mode.resolve_rate(info.sample_rate)
                            })
                            .to_uppercase()
                        ),
                        Some(status_active()),
                        format!(
                            "Upsampler active ({}). Click to configure.",
                            self.config.upsample_mode.label()
                        ),
                    )
                };
                if dsp_quick_button(ui, &up_lbl, up_dot)
                    .on_hover_text(up_tip)
                    .clicked()
                {
                    self.active_tab = CenterTab::UpsamplerDsd;
                }

                // EQ quick-jump button: EQ · FLAT MUST be neutral gray, NEVER amber (P1.3)
                let (eq_lbl, eq_dot) = if eq_non_flat {
                    (
                        format!("EQ · {}", self.config.eq.preset_name.to_uppercase()),
                        Some(status_active()),
                    )
                } else {
                    ("EQ · FLAT".to_string(), None)
                };
                if dsp_quick_button(ui, &eq_lbl, eq_dot)
                    .on_hover_text("Open 10-Band 64-bit Equalizer")
                    .clicked()
                {
                    self.active_tab = CenterTab::Equalizer;
                }

                // Auto Volume quick-jump button (single source of AutoVol telemetry in center stage)
                let av_mode = self.config.auto_volume.mode;
                let (av_lbl, av_dot) = match av_mode {
                    AutoVolumeMode::Off => ("AUTO VOL · OFF".to_string(), None),
                    AutoVolumeMode::Song | AutoVolumeMode::Album => {
                        if self.status.auto_volume.bypassed_for_dop {
                            (format!("AUTO VOL · {} (DoP)", av_mode.short_label()), None)
                        } else if self.status.auto_volume.analyzing {
                            (
                                format!("AUTO VOL · {}", av_mode.short_label()),
                                Some(status_warn()),
                            )
                        } else if self.status.auto_volume.active {
                            let dot = if self.status.auto_volume.peak_limited {
                                status_warn()
                            } else {
                                status_active()
                            };
                            (
                                format!(
                                    "AUTO VOL {:+.1} dB",
                                    self.status.auto_volume.applied_gain_db
                                ),
                                Some(dot),
                            )
                        } else {
                            (
                                format!("AUTO VOL · {}", av_mode.short_label()),
                                Some(status_active()),
                            )
                        }
                    }
                };
                if dsp_quick_button(ui, &av_lbl, av_dot)
                    .on_hover_text("Configure Auto Adjust Playback Volume (AudioGate ITU-R BS.1770-4)")
                    .clicked()
                {
                    self.active_tab = CenterTab::UpsamplerDsd;
                }

                if self.config.multichannel.upmix_mode != UpmixMode::Off && !self.status.is_dop {
                    let upmix_lbl = format!(
                        "UPMIX · {}",
                        self.config.multichannel.upmix_mode.short_label()
                    );
                    if dsp_quick_button(ui, &upmix_lbl, Some(status_active()))
                        .on_hover_text(format!(
                            "Multi-Channel Upmixer active ({} · {}). Click to configure.",
                            self.config.multichannel.upmix_mode.label(),
                            self.config.multichannel.upmix_algorithm.label()
                        ))
                        .clicked()
                    {
                        self.active_tab = CenterTab::MultiChannel;
                    }
                }

                if info.channels > 2 {
                    let mc_active = self.status.downmixed
                        || self.config.multichannel.downmix_mode == DownmixMode::HeadphoneSpatial;
                    let mc_lbl = format!(
                        "MATRIX · {}",
                        self.config.multichannel.downmix_mode.label().to_uppercase()
                    );
                    if dsp_quick_button(
                        ui,
                        &mc_lbl,
                        if mc_active { Some(status_active()) } else { None },
                    )
                    .on_hover_text("Configure Multi-Channel Downmix & Channel Solo/Mute")
                    .clicked()
                    {
                        self.active_tab = CenterTab::MultiChannel;
                    }
                }

                let active_dsp_plugins = self
                    .plugin_registry
                    .active_dsp_names(&self.config.plugins);
                if !active_dsp_plugins.is_empty() {
                    let plg_lbl = format!("PLUGINS · {}", active_dsp_plugins.len());
                    let plg_tip = format!(
                        "Active DSP Plugins: {}. Click to open Plugin Rack.",
                        active_dsp_plugins.join(", ")
                    );
                    if dsp_quick_button(ui, &plg_lbl, Some(status_active()))
                        .on_hover_text(plg_tip)
                        .clicked()
                    {
                        self.active_tab = CenterTab::Plugins;
                    }
                }

                if self.status.is_exclusive {
                    let excl_lbl = if self.status.is_dop {
                        "WASAPI EXCLUSIVE · DoP"
                    } else {
                        "WASAPI EXCLUSIVE"
                    };
                    if dsp_quick_button(ui, excl_lbl, Some(accent_signal()))
                        .on_hover_text(
                            "Bit-exact Windows WASAPI Exclusive Mode active — Windows mixer bypassed. Click to configure.",
                        )
                        .clicked()
                    {
                        self.active_tab = CenterTab::UpsamplerDsd;
                    }
                }
            });
        });
    }

    fn render_now_playing_tab(&mut self, ui: &mut egui::Ui) {
        let scroll_out = egui::ScrollArea::vertical()
            .id_salt("center_now_playing_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                if let Some(info) = self.track_info.clone() {
                    let narrow_center = ui.available_width() < 560.0;

                    if narrow_center {
                        ui.vertical_centered(|ui| {
                            self.render_artwork_plate(ui, &info, 204.0);
                        });
                        ui.add_space(SPACE_MD);
                        self.render_track_hero_details(ui, &info);
                    } else {
                        ui.horizontal_top(|ui| {
                            self.render_artwork_plate(ui, &info, 224.0);
                            ui.add_space(20.0);
                            self.render_track_hero_details(ui, &info);
                        });
                    }

                    ui.add_space(SPACE_MD);

                    // 01 / Atelier R1 Real-Time Spectrum Analyzer (compact, balanced proportions)
                    swiss_module(ui, "01", "Spectrum Analyzer · 2048-pt FFT", |ui| {
                        self.paint_spectrum_analyzer(ui, 118.0);
                    });

                    ui.add_space(SPACE_MD);

                    // 02 / Multi-Channel Peak / RMS Meter Bridge (fits cleanly above the fold — P0.5)
                    let (ch_count, ch_labels, bridge_layout) = if self.status.active_channels > 0
                        && !self.status.active_channel_labels.is_empty()
                    {
                        let cnt = self
                            .status
                            .active_channels
                            .clamp(1, MAX_METER_CHANNELS as u16);
                        let mut lbl = channel_layout_label(cnt).to_uppercase();
                        if self.status.upmixed {
                            lbl.push_str(" (UPMIXED)");
                        }
                        (cnt as usize, self.status.active_channel_labels.clone(), lbl)
                    } else {
                        let target = if self.status.is_dop {
                            info.channels
                        } else {
                            self.config
                                .multichannel
                                .upmix_mode
                                .target_channels(info.channels)
                        };
                        let cnt = target.clamp(1, MAX_METER_CHANNELS as u16);
                        let labels = if target > info.channels {
                            default_channel_labels(cnt)
                        } else {
                            info.channel_labels.clone()
                        };
                        let mut lbl = channel_layout_label(cnt).to_uppercase();
                        if target > info.channels {
                            lbl.push_str(" (UPMIXED)");
                        }
                        (cnt as usize, labels, lbl)
                    };
                    swiss_module(
                        ui,
                        "02",
                        &format!("CHANNEL METER BRIDGE · {}", bridge_layout),
                        |ui| {
                            self.paint_horizontal_channel_meters(ui, ch_count, &ch_labels);
                        },
                    );

                    ui.add_space(SPACE_MD);

                    // 03 / Collapsible Audio Signal Chain (keeps Now Playing focused on art & meters)
                    if !self.status.signal_path.stages.is_empty() {
                        let chain_lbl = if self.show_signal_chain {
                            "▾ Hide Signal Chain Details"
                        } else {
                            "▸ Show Signal Chain Details"
                        };
                        if secondary_button(ui, chain_lbl, None).clicked() {
                            self.show_signal_chain = !self.show_signal_chain;
                        }
                        if self.show_signal_chain {
                            ui.add_space(SPACE_SM);
                            swiss_module(ui, "03", "Audio Signal Chain", |ui| {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 8.0;
                                    for stage in &self.status.signal_path.stages {
                                        let dot_col = if stage.lossless {
                                            status_active()
                                        } else {
                                            status_warn()
                                        };
                                        ui.horizontal_top(|ui| {
                                            ui.spacing_mut().item_spacing.x = SPACE_SM;
                                            ui.allocate_ui_with_layout(
                                                egui::vec2(14.0, 20.0),
                                                egui::Layout::left_to_right(egui::Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        egui::RichText::new("■")
                                                            .size(10.0)
                                                            .color(dot_col),
                                                    );
                                                },
                                            );
                                            ui.allocate_ui_with_layout(
                                                egui::vec2(150.0, 20.0),
                                                egui::Layout::left_to_right(egui::Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        egui::RichText::new(&stage.title)
                                                            .size(12.0)
                                                            .strong()
                                                            .color(text_primary()),
                                                    );
                                                },
                                            );
                                            let rw = ui.available_width().max(40.0);
                                            ui.vertical(|ui| {
                                                ui.set_width(rw);
                                                ui.set_max_width(rw);
                                                ui.add(
                                                    egui::Label::new(
                                                        egui::RichText::new(&stage.detail)
                                                            .size(12.0)
                                                            .color(text_secondary()),
                                                    )
                                                    .wrap(),
                                                );
                                            });
                                        });
                                    }
                                });
                            });
                        }
                    }
                    ui.add_space(20.0);
                } else {
                    ui.add_space(SPACE_LG);
                    swiss_module(ui, "00", "SONORA HI-RES MASTERING CONSOLE", |ui| {
                        ui.add(
                            egui::Label::new(editorial_text(
                                "Open local audio files or restore the studio reference catalog.",
                                22.0,
                                text_primary(),
                            ))
                            .wrap(),
                        );
                        ui.add_space(SPACE_SM);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(if self.engine.ffmpeg_available() {
                                    "ENGINE READY · SYMPHONIA NATIVE PCM + NATIVE DSD (DSF/DFF) + FFMPEG UNIVERSAL CODECS"
                                } else {
                                    "ENGINE READY · SYMPHONIA NATIVE PCM + NATIVE DSD (DSF/DFF)"
                                })
                                .size(12.0)
                                .monospace()
                                .color(status_active()),
                            )
                            .wrap(),
                        );
                        ui.add_space(SPACE_MD);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(SPACE_SM, SPACE_SM);
                            if secondary_button(ui, "+ OPEN MUSIC FILES", None).clicked() {
                                self.add_audio_files_dialog();
                            }
                            if secondary_button(ui, "+ OPEN FOLDER", None).clicked() {
                                self.add_folder_dialog();
                            }
                            if secondary_button(ui, "RESTORE STUDIO REFERENCES", None).clicked() {
                                let demos: Vec<PlaylistEntry> = DEMO_CATALOG
                                    .iter()
                                    .map(|s| PlaylistEntry::from_info(demo_track_info(s)))
                                    .collect();
                                let pid = self.library.active_id.clone();
                                if let Some(pl) = self.library.active_mut() {
                                    pl.tracks = demos;
                                }
                                self.library.save();
                                self.load_from_playlist(&pid, 0, false);
                            }
                        });
                    });
                }
            });

        // Subtle fade masks when center stage content scrolls beyond the viewport (P0.5)
        apply_scroll_fade_masks(ui, &scroll_out);
    }

    fn render_upsampler_dsd_tab(&mut self, ui: &mut egui::Ui) {
        const DSP_LBL_W: f32 = 138.0;
        let scroll_out = egui::ScrollArea::vertical()
            .id_salt("upsampler_dsd_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                let mut changed = false;
                let mut auto_vol_changed = false;
                let mut force_rescan = false;

                // ── 01 / Quick Audio Profiles (Beginner-Friendly 1-Click Presets) ──
                swiss_module(ui, "01", "QUICK AUDIO PROFILE · PICK ONE TO START", |ui| {
                    let is_bitperfect = self.config.upsample_mode == UpsampleMode::Bypass
                        && self.config.auto_volume.mode == AutoVolumeMode::Off;
                    let is_smooth = self.config.upsample_mode == UpsampleMode::Factor2x
                        && self.config.auto_volume.mode == AutoVolumeMode::Song;
                    let is_studio = self.config.upsample_mode == UpsampleMode::Fixed(384_000)
                        && self.config.resampler_quality == ResamplerQuality::Reference;

                    let profiles = [
                        (
                            "Bit-Perfect",
                            "ORIGINAL",
                            "Original studio file straight to your DAC with zero resampling.",
                            is_bitperfect,
                            0u8,
                        ),
                        (
                            "Hi-Res Smooth",
                            "RECOMMENDED",
                            "Gentle 2× upsampling + song loudness leveling for daily listening.",
                            is_smooth,
                            1u8,
                        ),
                        (
                            "Studio Max",
                            "384 KHZ",
                            "Reference 384 kHz upsampling, 352.8 kHz DSD conversion, and song leveling.",
                            is_studio,
                            2u8,
                        ),
                    ];
                    let mut chosen_profile: Option<u8> = None;
                    let draw_profile_card =
                        |ui: &mut egui::Ui,
                         title: &str,
                         tag: &str,
                         desc: &str,
                         active: bool,
                         pid: u8,
                         chosen: &mut Option<u8>| {
                            let frame = egui::Frame::new()
                                .fill(if active {
                                    blend_tint(bg_card(), accent_signal(), 0.08)
                                } else {
                                    bg_chassis()
                                })
                                .corner_radius(egui::CornerRadius::same(RADIUS_PANEL))
                                .stroke(egui::Stroke::new(
                                    if active { 1.5_f32 } else { 1.0_f32 },
                                    if active { accent_signal() } else { border_subtle() },
                                ))
                                .inner_margin(egui::Margin::symmetric(12, 10));
                            let resp = frame
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.set_min_height(78.0);
                                    ui.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(title)
                                                    .size(13.0)
                                                    .strong()
                                                    .color(text_primary()),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    stamp_tag(
                                                        ui,
                                                        tag,
                                                        if active {
                                                            accent_signal()
                                                        } else {
                                                            text_muted()
                                                        },
                                                    );
                                                },
                                            );
                                        });
                                        ui.add_space(4.0);
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(desc)
                                                    .size(12.0)
                                                    .color(text_secondary()),
                                            )
                                            .wrap(),
                                        );
                                    });
                                })
                                .response
                                .interact(egui::Sense::click());
                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.clicked() {
                                *chosen = Some(pid);
                            }
                        };

                    if ui.available_width() >= 510.0 {
                        ui.columns(3, |cols| {
                            for (col_idx, (title, tag, desc, active, pid)) in
                                profiles.into_iter().enumerate()
                            {
                                draw_profile_card(
                                    &mut cols[col_idx],
                                    title,
                                    tag,
                                    desc,
                                    active,
                                    pid,
                                    &mut chosen_profile,
                                );
                            }
                        });
                    } else {
                        for (title, tag, desc, active, pid) in profiles {
                            draw_profile_card(
                                ui,
                                title,
                                tag,
                                desc,
                                active,
                                pid,
                                &mut chosen_profile,
                            );
                            ui.add_space(SPACE_SM);
                        }
                    }

                    if let Some(pid) = chosen_profile {
                        match pid {
                            0 => {
                                self.config.upsample_mode = UpsampleMode::Bypass;
                                self.config.auto_volume.mode = AutoVolumeMode::Off;
                            }
                            1 => {
                                self.config.upsample_mode = UpsampleMode::Factor2x;
                                self.config.resampler_quality = ResamplerQuality::Audiophile;
                                self.config.dsd.output_mode = DsdOutputMode::Pcm176k;
                                self.config.auto_volume.mode = AutoVolumeMode::Song;
                            }
                            _ => {
                                self.config.upsample_mode = UpsampleMode::Fixed(384_000);
                                self.config.resampler_quality = ResamplerQuality::Reference;
                                self.config.dsd.output_mode = DsdOutputMode::Pcm352k;
                                self.config.auto_volume.mode = AutoVolumeMode::Song;
                            }
                        }
                        changed = true;
                        auto_vol_changed = true;
                    }
                });

                ui.add_space(SPACE_MD);

                // ── 02 / Plain-English Everyday Controls (Upsampling, Volume Leveling, DSD) ──
                swiss_module(ui, "02", "UPSAMPLING, AUTO-LEVEL VOLUME & DSD", |ui| {
                    settings_row(ui, DSP_LBL_W, "UPSAMPLING", |ui| {
                        flow_row(ui, CONTROL_H_COMPACT, egui::vec2(SPACE_SM, SPACE_SM), |ui| {
                            if toggle_chip(
                                ui,
                                "Off (Original)",
                                self.config.upsample_mode == UpsampleMode::Bypass,
                                accent_signal(),
                            )
                            .clicked()
                            {
                                self.config.upsample_mode = UpsampleMode::Bypass;
                                changed = true;
                            }
                            if toggle_chip(
                                ui,
                                "Smart 2×",
                                self.config.upsample_mode == UpsampleMode::Factor2x,
                                accent_signal(),
                            )
                            .clicked()
                            {
                                self.config.upsample_mode = UpsampleMode::Factor2x;
                                changed = true;
                            }
                            if toggle_chip(
                                ui,
                                "Studio 384 kHz",
                                self.config.upsample_mode == UpsampleMode::Fixed(384_000),
                                accent_signal(),
                            )
                            .clicked()
                            {
                                self.config.upsample_mode = UpsampleMode::Fixed(384_000);
                                changed = true;
                            }
                            let is_custom = !matches!(
                                self.config.upsample_mode,
                                UpsampleMode::Bypass
                                    | UpsampleMode::Factor2x
                                    | UpsampleMode::Fixed(384_000)
                            );
                            if toggle_chip(ui, "Custom Rate…", is_custom, status_warn()).clicked() {
                                self.upsampler_adv_open = true;
                            }
                        });
                    });

                    ui.add_space(SPACE_SM);

                    settings_row(ui, DSP_LBL_W, "AUTO-LEVEL", |ui| {
                        flow_row(ui, CONTROL_H_COMPACT, egui::vec2(SPACE_SM, SPACE_SM), |ui| {
                            for (mode, lbl, accent) in [
                                (AutoVolumeMode::Off, "Off", text_primary()),
                                (AutoVolumeMode::Song, "Match Songs", status_active()),
                                (AutoVolumeMode::Album, "Keep Album Feel", status_warn()),
                            ] {
                                if toggle_chip(
                                    ui,
                                    lbl,
                                    self.config.auto_volume.mode == mode,
                                    accent,
                                )
                                .clicked()
                                {
                                    self.config.auto_volume.mode = mode;
                                    changed = true;
                                    auto_vol_changed = true;
                                }
                            }
                        });
                        ui.add_space(4.0);
                        let help = match self.config.auto_volume.mode {
                            AutoVolumeMode::Off => {
                                "Plays every track at its raw mastered loudness."
                            }
                            AutoVolumeMode::Song => {
                                "Automatically evens out quiet and loud songs using broadcast loudness leveling."
                            }
                            AutoVolumeMode::Album => {
                                "Levels albums while preserving soft/loud track contrasts."
                            }
                        };
                        ui.label(egui::RichText::new(help).size(12.0).color(text_muted()));
                    });

                    ui.add_space(SPACE_SM);

                    settings_row(ui, DSP_LBL_W, "DSD PLAYBACK", |ui| {
                        flow_row(ui, CONTROL_H_COMPACT, egui::vec2(SPACE_SM, SPACE_SM), |ui| {
                            let is_pcm = self.config.dsd.output_mode != DsdOutputMode::DoP;
                            if toggle_chip(
                                ui,
                                "Hi-Res PCM (Recommended)",
                                is_pcm,
                                status_active(),
                            )
                            .clicked()
                                && !is_pcm
                            {
                                self.config.dsd.output_mode = DsdOutputMode::Pcm176k;
                                changed = true;
                                auto_vol_changed = true;
                            }
                            if toggle_chip(
                                ui,
                                "Direct DSD (DoP v1.1 DAC)",
                                !is_pcm,
                                status_warn(),
                            )
                            .clicked()
                                && is_pcm
                            {
                                self.config.dsd.output_mode = DsdOutputMode::DoP;
                                changed = true;
                                auto_vol_changed = true;
                            }
                        });
                    });

                    #[cfg(target_os = "windows")]
                    {
                        ui.add_space(SPACE_SM);
                        settings_row(ui, DSP_LBL_W, "OUTPUT MODE", |ui| {
                            flow_row(ui, CONTROL_H_COMPACT, egui::vec2(SPACE_SM, SPACE_SM), |ui| {
                                if toggle_chip(
                                    ui,
                                    "Shared (Windows Mixer)",
                                    !self.config.wasapi_exclusive,
                                    text_primary(),
                                )
                                .on_hover_text(
                                    "Mixes Sonora cleanly with browser/system audio via Windows WASAPI Shared Mode",
                                )
                                .clicked()
                                    && self.config.wasapi_exclusive
                                {
                                    self.config.wasapi_exclusive = false;
                                    changed = true;
                                }
                                if toggle_chip(
                                    ui,
                                    "WASAPI Exclusive (Bit-Exact)",
                                    self.config.wasapi_exclusive,
                                    accent_signal(),
                                )
                                .on_hover_text(
                                    "Takes direct exclusive control of your DAC for PCM & DSD, bypassing the Windows mixer and switching DAC hardware sample rates automatically",
                                )
                                .clicked()
                                    && !self.config.wasapi_exclusive
                                {
                                    self.config.wasapi_exclusive = true;
                                    changed = true;
                                }
                            });
                            ui.add_space(4.0);
                            let excl_help = if self.config.wasapi_exclusive {
                                "Bypasses the Windows mixer & switches your DAC sample rate automatically (other apps are muted while playing)."
                            } else {
                                "Plays alongside other Windows apps. Switch to WASAPI Exclusive for bit-exact hardware DAC sample-rate switching."
                            };
                            ui.label(
                                egui::RichText::new(excl_help)
                                    .size(12.0)
                                    .color(text_muted()),
                            );
                        });
                    }
                });

                ui.add_space(SPACE_MD);

                // ── Collapsible Advanced Audio Engine Drawer (All Pro Controls Preserved) ──
                let adv_lbl = if self.upsampler_adv_open {
                    "▾ HIDE ADVANCED AUDIO ENGINE (RATES, FILTER TAPS, DSD LPF, HEADROOM & LUFS)"
                } else {
                    "▸ SHOW ADVANCED AUDIO ENGINE (RATES, FILTER TAPS, DSD LPF, HEADROOM & LUFS)"
                };
                if secondary_button(ui, adv_lbl, None).clicked() {
                    self.upsampler_adv_open = !self.upsampler_adv_open;
                }

                if self.upsampler_adv_open {
                    ui.add_space(SPACE_MD);

                    swiss_module(ui, "03", "ADVANCED RESAMPLER, DSD & LOUDNESS TUNING", |ui| {
                        settings_row(ui, DSP_LBL_W, "RATIO / MODE", |ui| {
                            flow_row(ui, CONTROL_H_COMPACT, egui::vec2(SPACE_SM, SPACE_SM), |ui| {
                                for (m, lbl) in [
                                    (UpsampleMode::Bypass, "BYPASS"),
                                    (UpsampleMode::Factor2x, "2×"),
                                    (UpsampleMode::Factor4x, "4×"),
                                    (UpsampleMode::Factor8x, "8×"),
                                ] {
                                    if toggle_chip(
                                        ui,
                                        lbl,
                                        self.config.upsample_mode == m,
                                        accent_signal(),
                                    )
                                    .clicked()
                                    {
                                        self.config.upsample_mode = m;
                                        changed = true;
                                    }
                                }
                                let is_fixed =
                                    matches!(self.config.upsample_mode, UpsampleMode::Fixed(_));
                                if toggle_chip(ui, "FIXED RATE", is_fixed, status_warn()).clicked()
                                    && !is_fixed
                                {
                                    self.config.upsample_mode = UpsampleMode::Fixed(192_000);
                                    changed = true;
                                }
                            });
                        });
                        ui.add_space(SPACE_SM);

                        if let UpsampleMode::Fixed(cur_rate) = self.config.upsample_mode {
                            settings_row(ui, DSP_LBL_W, "TARGET RATE", |ui| {
                                flow_row(
                                    ui,
                                    CONTROL_H_COMPACT,
                                    egui::vec2(SPACE_SM, SPACE_SM),
                                    |ui| {
                                        for &(rate, lbl) in &STANDARD_SAMPLE_RATES {
                                            if toggle_chip(ui, lbl, cur_rate == rate, status_warn())
                                                .clicked()
                                            {
                                                self.config.upsample_mode =
                                                    UpsampleMode::Fixed(rate);
                                                changed = true;
                                            }
                                        }
                                    },
                                );
                            });
                            ui.add_space(SPACE_SM);
                        }

                        settings_row(ui, DSP_LBL_W, "FILTER & ROLL-OFF", |ui| {
                            flow_row(ui, CONTROL_H_COMPACT, egui::vec2(SPACE_SM, SPACE_SM), |ui| {
                                egui::ComboBox::from_id_salt("resampler_quality")
                                    .width(210.0)
                                    .selected_text(self.config.resampler_quality.label())
                                    .show_ui(ui, |ui| {
                                        for q in [
                                            ResamplerQuality::Fast,
                                            ResamplerQuality::High,
                                            ResamplerQuality::Audiophile,
                                            ResamplerQuality::Reference,
                                        ] {
                                            if ui
                                                .selectable_value(
                                                    &mut self.config.resampler_quality,
                                                    q,
                                                    q.label(),
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                        }
                                    });
                                egui::ComboBox::from_id_salt("filter_rolloff")
                                    .width(190.0)
                                    .selected_text(self.config.filter_rolloff.label())
                                    .show_ui(ui, |ui| {
                                        for r in [
                                            FilterRolloff::Sharp,
                                            FilterRolloff::Balanced,
                                            FilterRolloff::Gentle,
                                        ] {
                                            if ui
                                                .selectable_value(
                                                    &mut self.config.filter_rolloff,
                                                    r,
                                                    r.label(),
                                                )
                                                .changed()
                                            {
                                                changed = true;
                                            }
                                        }
                                    });
                            });
                        });
                        ui.add_space(SPACE_SM);

                        settings_row(ui, DSP_LBL_W, "HEADROOM", |ui| {
                            flow_row(ui, CONTROL_H_COMPACT, egui::vec2(SPACE_MD, SPACE_SM), |ui| {
                                if ui
                                    .add(
                                        egui::Slider::new(&mut self.config.headroom_db, -6.0..=0.0)
                                            .suffix(" dB")
                                            .fixed_decimals(1),
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                                if ui
                                    .checkbox(&mut self.config.soft_clip, "Soft-Clip Peak Limiter")
                                    .changed()
                                {
                                    changed = true;
                                }
                            });
                        });
                        ui.add_space(SPACE_SM);

                        settings_row(ui, DSP_LBL_W, "DSD OUTPUT", |ui| {
                            flow_row(ui, CONTROL_H_COMPACT, egui::vec2(SPACE_SM, SPACE_SM), |ui| {
                                for mode in [
                                    DsdOutputMode::Pcm88k,
                                    DsdOutputMode::Pcm176k,
                                    DsdOutputMode::Pcm352k,
                                    DsdOutputMode::DoP,
                                ] {
                                    if toggle_chip(
                                        ui,
                                        mode.label(),
                                        self.config.dsd.output_mode == mode,
                                        status_warn(),
                                    )
                                    .clicked()
                                    {
                                        self.config.dsd.output_mode = mode;
                                        changed = true;
                                        auto_vol_changed = true;
                                    }
                                }
                            });
                        });

                        if self.config.dsd.output_mode != DsdOutputMode::DoP {
                            ui.add_space(SPACE_SM);
                            settings_row(ui, DSP_LBL_W, "DSD LPF & GAIN", |ui| {
                                flow_row(
                                    ui,
                                    CONTROL_H_COMPACT,
                                    egui::vec2(SPACE_SM, SPACE_SM),
                                    |ui| {
                                        for &hz in &[24_000u32, 30_000, 40_000, 50_000] {
                                            let lbl = format!("{} kHz", hz / 1000);
                                            if toggle_chip(
                                                ui,
                                                &lbl,
                                                self.config.dsd.cutoff_hz == hz,
                                                accent_signal(),
                                            )
                                            .clicked()
                                            {
                                                self.config.dsd.cutoff_hz = hz;
                                                changed = true;
                                            }
                                        }
                                        if ui
                                            .checkbox(
                                                &mut self.config.dsd.gain_boost_6db,
                                                "+6 dB SACD Gain",
                                            )
                                            .changed()
                                        {
                                            changed = true;
                                            auto_vol_changed = true;
                                        }
                                    },
                                );
                            });
                        }

                        ui.add_space(SPACE_SM);
                        settings_row(ui, DSP_LBL_W, "TARGET LUFS", |ui| {
                            flow_row(ui, CONTROL_H_COMPACT, egui::vec2(SPACE_SM, SPACE_SM), |ui| {
                                if ui
                                    .add(
                                        egui::Slider::new(
                                            &mut self.config.auto_volume.target_lufs,
                                            -24.0..=-10.0,
                                        )
                                        .suffix(" LUFS")
                                        .fixed_decimals(1),
                                    )
                                    .changed()
                                {
                                    changed = true;
                                    auto_vol_changed = true;
                                }
                                if ui
                                    .checkbox(
                                        &mut self.config.auto_volume.prevent_clipping,
                                        "Prevent Clipping",
                                    )
                                    .changed()
                                {
                                    changed = true;
                                    auto_vol_changed = true;
                                }
                                if ui
                                    .checkbox(
                                        &mut self.config.auto_volume.prefer_replaygain_tags,
                                        "Prefer ReplayGain Tags",
                                    )
                                    .changed()
                                {
                                    changed = true;
                                    auto_vol_changed = true;
                                }
                                if self.config.auto_volume.mode != AutoVolumeMode::Off
                                    && self.current_track_path().is_some()
                                    && secondary_button(ui, "↻ RE-ANALYZE", None).clicked()
                                {
                                    force_rescan = true;
                                }
                            });
                        });
                    });
                }

                ui.add_space(SPACE_MD);
                if changed {
                    self.push_config();
                }
                if force_rescan {
                    self.trigger_auto_volume(None, true);
                    self.show_toast("RE-ANALYZING LOUDNESS (ITU-R BS.1770-4)", false);
                } else if auto_vol_changed {
                    self.trigger_auto_volume(None, false);
                }
            });

        apply_scroll_fade_masks(ui, &scroll_out);
    }

    fn render_multichannel_tab(&mut self, ui: &mut egui::Ui) {
        const MC_LBL_W: f32 = 186.0;
        let scroll_out = egui::ScrollArea::vertical()
            .id_salt("multichannel_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                let mut changed = false;

                swiss_module(
                    ui,
                    "01",
                    "Speaker & Headphone Mixing · Surround to Stereo",
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(
                                    "Native passthrough or normalized stereo / headphone spatial downmix across 1.0, 2.0, 3.0, 4.0, 5.0, 5.1, 6.1, and 7.1 PCM & DSD streams.",
                                )
                                .size(12.5)
                                .color(text_secondary()),
                            )
                            .wrap(),
                        );
                        ui.add_space(SPACE_MD);

                        settings_row(ui, MC_LBL_W, "ROUTING MODE", |ui| {
                            flow_row(
                                ui,
                                CONTROL_H_COMPACT,
                                egui::vec2(SPACE_SM, SPACE_SM),
                                |ui| {
                                    for mode in [
                                        DownmixMode::Auto,
                                        DownmixMode::NativePassthrough,
                                        DownmixMode::StereoItu,
                                        DownmixMode::HeadphoneSpatial,
                                    ] {
                                        if toggle_chip(
                                            ui,
                                            mode.label(),
                                            self.config.multichannel.downmix_mode == mode,
                                            accent_signal(),
                                        )
                                        .clicked()
                                        {
                                            self.config.multichannel.downmix_mode = mode;
                                            changed = true;
                                        }
                                    }
                                },
                            );
                        });
                        ui.add_space(SPACE_MD);

                        settings_row(ui, MC_LBL_W, "CENTER MIX (ITU −3 dB)", |ui| {
                            if ui
                                .add(
                                    egui::Slider::new(
                                        &mut self.config.multichannel.center_gain_db,
                                        -9.0..=3.0,
                                    )
                                    .suffix(" dB")
                                    .fixed_decimals(1),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                        });
                        ui.add_space(SPACE_MD);

                        settings_row(ui, MC_LBL_W, "SURROUND MIX (ITU −3 dB)", |ui| {
                            if ui
                                .add(
                                    egui::Slider::new(
                                        &mut self.config.multichannel.surround_gain_db,
                                        -12.0..=3.0,
                                    )
                                    .suffix(" dB")
                                    .fixed_decimals(1),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                        });
                        ui.add_space(SPACE_MD);

                        let full_w = ui.available_width();
                        if full_w < MC_LBL_W + 210.0 {
                            ui.vertical(|ui| {
                                ui.set_width(full_w);
                                ui.spacing_mut().item_spacing.y = 6.0;
                                if ui
                                    .checkbox(
                                        &mut self.config.multichannel.include_lfe_in_downmix,
                                        "Include LFE (.1 Subwoofer)",
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                                if ui
                                    .add_enabled(
                                        self.config.multichannel.include_lfe_in_downmix,
                                        egui::Slider::new(
                                            &mut self.config.multichannel.lfe_gain_db,
                                            -15.0..=0.0,
                                        )
                                        .suffix(" dB")
                                        .fixed_decimals(1),
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                            });
                        } else {
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = SPACE_LG;
                                ui.allocate_ui_with_layout(
                                    egui::vec2(MC_LBL_W, CONTROL_H_COMPACT),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.set_min_width(MC_LBL_W);
                                        ui.set_max_width(MC_LBL_W);
                                        if ui
                                            .checkbox(
                                                &mut self.config.multichannel.include_lfe_in_downmix,
                                                "Include LFE (.1 Subwoofer)",
                                            )
                                            .changed()
                                        {
                                            changed = true;
                                        }
                                    },
                                );
                                let right_w = ui.available_width().max(80.0);
                                ui.vertical(|ui| {
                                    ui.set_width(right_w);
                                    ui.set_max_width(right_w);
                                    if ui
                                        .add_enabled(
                                            self.config.multichannel.include_lfe_in_downmix,
                                            egui::Slider::new(
                                                &mut self.config.multichannel.lfe_gain_db,
                                                -15.0..=0.0,
                                            )
                                            .suffix(" dB")
                                            .fixed_decimals(1),
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                });
                            });
                        }
                        ui.add_space(SPACE_MD);

                        settings_row(ui, MC_LBL_W, "SPATIAL CROSSFEED", |ui| {
                            if ui
                                .add(
                                    egui::Slider::new(
                                        &mut self.config.multichannel.crossfeed_amount,
                                        0.0..=0.50,
                                    )
                                    .fixed_decimals(2),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                        });
                    },
                );

                ui.add_space(SPACE_LG);

                swiss_module(
                    ui,
                    "02",
                    "MULTI-CHANNEL UPMIXER · STEREO TO 4.0 / 5.1 / 7.1",
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(
                                    "Expands stereo tracks into a wider 4.0, 5.1, or 7.1 surround stage with clean center vocals, dedicated subwoofer bass split, and natural room depth.",
                                )
                                .size(12.5)
                                .color(text_secondary()),
                            )
                            .wrap(),
                        );
                        ui.add_space(SPACE_MD);

                        settings_row(ui, MC_LBL_W, "UPMIX TARGET", |ui| {
                            flow_row(
                                ui,
                                CONTROL_H_COMPACT,
                                egui::vec2(SPACE_SM, SPACE_SM),
                                |ui| {
                                    for mode in [
                                        UpmixMode::Off,
                                        UpmixMode::Quad40,
                                        UpmixMode::Surround51,
                                        UpmixMode::Surround71,
                                    ] {
                                        if toggle_chip(
                                            ui,
                                            mode.label(),
                                            self.config.multichannel.upmix_mode == mode,
                                            accent_signal(),
                                        )
                                        .clicked()
                                        {
                                            self.config.multichannel.upmix_mode = mode;
                                            changed = true;
                                        }
                                    }
                                },
                            );
                        });

                        if self.config.multichannel.upmix_mode != UpmixMode::Off {
                            let src_ch = self
                                .track_info
                                .as_ref()
                                .map(|i| i.channels)
                                .unwrap_or(2);
                            let target_ch = self
                                .config
                                .multichannel
                                .upmix_mode
                                .target_channels(src_ch);
                            let (hint_text, hint_col) = if self.status.is_dop {
                                (
                                    "Bypassed during bit-exact DoP (DSD over PCM) playback."
                                        .to_string(),
                                    status_warn(),
                                )
                            } else if target_ch <= src_ch {
                                (
                                    format!(
                                        "Current source is already {} — upmixer stays transparent until a narrower track plays.",
                                        channel_layout_label(src_ch)
                                    ),
                                    text_muted(),
                                )
                            } else if self.status.output_channels >= target_ch {
                                (
                                    format!(
                                        "Discrete {} output active on DAC ({} → {}).",
                                        channel_layout_label(target_ch),
                                        channel_layout_label(src_ch),
                                        channel_layout_label(self.status.output_channels)
                                    ),
                                    status_active(),
                                )
                            } else {
                                (
                                    format!(
                                        "Virtual {} surround stage active — folded to stereo DAC via {} (Solo/Mute & spatial ambience active).",
                                        self.config.multichannel.upmix_mode.short_label(),
                                        self.config.multichannel.downmix_mode.label()
                                    ),
                                    text_secondary(),
                                )
                            };
                            ui.add_space(SPACE_SM);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(hint_text)
                                        .size(12.0)
                                        .monospace()
                                        .color(hint_col),
                                )
                                .wrap(),
                            );
                            ui.add_space(SPACE_MD);

                            settings_row(ui, MC_LBL_W, "ALGORITHM", |ui| {
                                flow_row(
                                    ui,
                                    CONTROL_H_COMPACT,
                                    egui::vec2(SPACE_SM, SPACE_SM),
                                    |ui| {
                                        for algo in [
                                            UpmixAlgorithm::StudioSurround,
                                            UpmixAlgorithm::ConcertHall,
                                            UpmixAlgorithm::MultiStereo,
                                        ] {
                                            if toggle_chip(
                                                ui,
                                                algo.label(),
                                                self.config.multichannel.upmix_algorithm == algo,
                                                status_active(),
                                            )
                                            .clicked()
                                            {
                                                self.config.multichannel.upmix_algorithm = algo;
                                                changed = true;
                                            }
                                        }
                                    },
                                );
                            });
                            ui.add_space(SPACE_MD);

                            settings_row(ui, MC_LBL_W, "CENTER WIDTH", |ui| {
                                if ui
                                    .add(
                                        egui::Slider::new(
                                            &mut self.config.multichannel.upmix_center_width,
                                            0.0..=1.0,
                                        )
                                        .fixed_decimals(2),
                                    )
                                    .on_hover_text(
                                        "0.00 = anchored center vocals · 1.00 = wide stereo front",
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                            });
                            ui.add_space(SPACE_MD);

                            settings_row(ui, MC_LBL_W, "SURROUND LEVEL", |ui| {
                                if ui
                                    .add(
                                        egui::Slider::new(
                                            &mut self.config.multichannel.upmix_surround_level_db,
                                            -12.0..=3.0,
                                        )
                                        .suffix(" dB")
                                        .fixed_decimals(1),
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                            });
                            ui.add_space(SPACE_MD);

                            settings_row(ui, MC_LBL_W, "LFE CROSSOVER", |ui| {
                                if ui
                                    .add(
                                        egui::Slider::new(
                                            &mut self.config.multichannel.upmix_lfe_crossover_hz,
                                            40.0..=160.0,
                                        )
                                        .suffix(" Hz")
                                        .fixed_decimals(0),
                                    )
                                    .on_hover_text("24 dB/oct Linkwitz-Riley subwoofer low-pass")
                                    .changed()
                                {
                                    changed = true;
                                }
                            });
                            ui.add_space(SPACE_MD);

                            settings_row(ui, MC_LBL_W, "SURROUND DELAY", |ui| {
                                if ui
                                    .add(
                                        egui::Slider::new(
                                            &mut self.config.multichannel.upmix_surround_delay_ms,
                                            0.0..=25.0,
                                        )
                                        .suffix(" ms")
                                        .fixed_decimals(1),
                                    )
                                    .on_hover_text(
                                        "Subtle rear-channel room delay for a wider soundstage",
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                            });
                        }
                    },
                );

                ui.add_space(SPACE_LG);

                let (ch_count, labels) = if self.status.active_channels > 0
                    && !self.status.active_channel_labels.is_empty()
                {
                    (
                        self.status
                            .active_channels
                            .clamp(1, MAX_METER_CHANNELS as u16) as usize,
                        self.status.active_channel_labels.clone(),
                    )
                } else if let Some(ref info) = self.track_info {
                    let target = if self.status.is_dop {
                        info.channels
                    } else {
                        self.config
                            .multichannel
                            .upmix_mode
                            .target_channels(info.channels)
                    };
                    let cnt = target.clamp(1, MAX_METER_CHANNELS as u16);
                    let lbls = if target > info.channels {
                        default_channel_labels(cnt)
                    } else {
                        info.channel_labels.clone()
                    };
                    (cnt as usize, lbls)
                } else {
                    let preview_ch = self
                        .config
                        .multichannel
                        .upmix_mode
                        .target_channels(2)
                        .max(6)
                        .clamp(1, MAX_METER_CHANNELS as u16);
                    (preview_ch as usize, default_channel_labels(preview_ch))
                };

                let mut ms_changed = false;
                swiss_module(ui, "03", "DISCRETE CHANNEL MIXER · MUTE / SOLO", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(
                                "Isolate (S) or Mute (M) individual surround channels in real time.",
                            )
                            .size(12.0)
                            .color(text_secondary()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if secondary_button(ui, "RESET ALL", None).clicked() {
                                self.mute_solo = ChannelMuteSolo::default();
                                ms_changed = true;
                            }
                        });
                    });
                    ui.add_space(SPACE_MD);

                    styled_sub_group(ui).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::ScrollArea::horizontal()
                            .id_salt("multichannel_mixer_scroll")
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = SPACE_SM;
                                    for ch in 0..ch_count {
                                        let lbl = labels
                                            .get(ch)
                                            .cloned()
                                            .unwrap_or_else(|| format!("CH{}", ch + 1));
                                        let peak = self.smooth_peaks[ch];
                                        let rms = self.smooth_rms[ch];
                                        let hold = self.peak_hold[ch];

                                        egui::Frame::group(ui.style())
                                            .fill(bg_panel())
                                            .corner_radius(egui::CornerRadius::same(5))
                                            .stroke(egui::Stroke::new(1.0_f32, border_subtle()))
                                            .inner_margin(egui::Margin::symmetric(10, 12))
                                            .show(ui, |ui| {
                                                ui.set_width(74.0);
                                                ui.set_max_width(74.0);
                                                ui.vertical_centered(|ui| {
                                                    ui.label(
                                                        egui::RichText::new(format!(
                                                            "CH {:02}",
                                                            ch + 1
                                                        ))
                                                        .size(12.0)
                                                        .monospace()
                                                        .color(text_muted()),
                                                    );
                                                    ui.label(
                                                        egui::RichText::new(&lbl)
                                                            .size(12.5)
                                                            .strong()
                                                            .monospace()
                                                            .color(text_primary()),
                                                    );
                                                    ui.add_space(SPACE_SM);
                                                    let ch_idle = self.status.state
                                                        != PlaybackState::Playing
                                                        && peak <= 1e-4
                                                        && rms <= 1e-4
                                                        && hold <= 1e-4;
                                                    paint_vertical_vu(
                                                        ui, 24.0, 148.0, peak, rms, hold, ch_idle,
                                                    );
                                                    ui.add_space(SPACE_SM);
                                                    let db = linear_to_db(peak);
                                                    ui.label(
                                                        egui::RichText::new(if db <= -59.5 {
                                                            "-∞".into()
                                                        } else {
                                                            format!("{:.0}dB", db)
                                                        })
                                                        .size(12.0)
                                                        .monospace()
                                                        .color(text_muted()),
                                                    );
                                                    ui.add_space(SPACE_SM);
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = SPACE_XS;
                                                        let m_active = self.mute_solo.muted[ch];
                                                        if toggle_chip(ui, "M", m_active, status_danger())
                                                            .clicked()
                                                        {
                                                            self.mute_solo.muted[ch] = !m_active;
                                                            ms_changed = true;
                                                        }
                                                        let s_active = self.mute_solo.solo[ch];
                                                        if toggle_chip(ui, "S", s_active, status_warn())
                                                            .clicked()
                                                        {
                                                            self.mute_solo.solo[ch] = !s_active;
                                                            ms_changed = true;
                                                        }
                                                    });
                                                });
                                            });
                                    }
                                });
                            });
                    });
                });

                ui.add_space(SPACE_MD);
                if changed {
                    self.push_config();
                }
                if ms_changed {
                    self.engine
                        .send(AudioCommand::SetChannelMuteSolo(self.mute_solo.clone()));
                }
            });

        apply_scroll_fade_masks(ui, &scroll_out);
    }

    fn render_eq_tab(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;

        let scroll_out = egui::ScrollArea::vertical()
            .id_salt("eq_tab_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                // ── 01 / Peace Equalizer APO Command Bar ──
                swiss_module(ui, "01", "PEACE PARAMETRIC EQUALIZER · 64-BIT BIQUAD", |ui| {
                    flow_row(ui, CONTROL_H_COMPACT, egui::vec2(6.0, 6.0), |ui| {
                        // Presets ComboBox
                        egui::ComboBox::from_id_salt("eq_preset_box")
                            .width(164.0)
                            .selected_text(&self.config.eq.preset_name)
                            .show_ui(ui, |ui| {
                                for &(name, preamp, bands) in EqSettings::presets() {
                                    if ui
                                        .selectable_label(
                                            self.config.eq.preset_name == name,
                                            name,
                                        )
                                        .clicked()
                                    {
                                        self.config.eq.preset_name = name.to_string();
                                        self.config.eq.preamp_db = preamp;
                                        self.config.eq.bands_db = bands;
                                        self.config.eq.enabled = name != "Flat";
                                        changed = true;
                                    }
                                }
                                ui.separator();
                                if ui
                                    .selectable_label(
                                        self.config.eq.preset_name == "Harman Over-Ear",
                                        "Harman Over-Ear",
                                    )
                                    .clicked()
                                {
                                    self.config.eq.preset_name = "Harman Over-Ear".into();
                                    self.config.eq.preamp_db = -5.5;
                                    self.config.eq.bands_db =
                                        [5.5, 4.0, 1.5, -1.0, 0.0, 0.5, 2.0, 3.5, 1.0, -1.0];
                                    self.config.eq.enabled = true;
                                    changed = true;
                                }
                                if ui
                                    .selectable_label(
                                        self.config.eq.preset_name == "De-Ess 7.5k",
                                        "De-Ess (Sibilance Cut)",
                                    )
                                    .clicked()
                                {
                                    self.config.eq.preset_name = "De-Ess 7.5k".into();
                                    self.config.eq.preamp_db = 0.0;
                                    self.config.eq.bands_db =
                                        [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -0.5, -2.0, -5.0, -1.0];
                                    self.config.eq.enabled = true;
                                    changed = true;
                                }
                            });

                        // Instant A / B Compare
                        if toggle_chip(ui, "A", !self.eq_slot_is_b, accent_signal()).clicked()
                            && self.eq_slot_is_b
                        {
                            std::mem::swap(&mut self.config.eq, &mut self.eq_slot_b);
                            self.eq_slot_is_b = false;
                            changed = true;
                        }
                        if toggle_chip(ui, "B", self.eq_slot_is_b, accent_signal()).clicked()
                            && !self.eq_slot_is_b
                        {
                            std::mem::swap(&mut self.config.eq, &mut self.eq_slot_b);
                            self.eq_slot_is_b = true;
                            changed = true;
                        }
                        let copy_lbl = if self.eq_slot_is_b { "B→A" } else { "A→B" };
                        if secondary_button(ui, copy_lbl, None)
                            .on_hover_text("Copy current EQ slot to the other A/B compare slot")
                            .clicked()
                        {
                            self.eq_slot_b = self.config.eq.clone();
                            self.show_toast("COPIED EQ TO COMPARE SLOT", false);
                        }

                        // Auto-Limit (Prevents distortion when boosting EQ) — fixed width prevents neighbor shift
                        let noclip_lbl = if self.config.eq.prevent_clipping {
                            "Auto-Limit On"
                        } else {
                            "Auto-Limit Off"
                        };
                        if toggle_chip_fixed(
                            ui,
                            noclip_lbl,
                            self.config.eq.prevent_clipping,
                            status_active(),
                            124.0,
                        )
                        .on_hover_text(
                            "Automatically trims preamp when EQ boosts exceed 0 dB to prevent distortion",
                        )
                        .clicked()
                        {
                            self.config.eq.prevent_clipping = !self.config.eq.prevent_clipping;
                            changed = true;
                        }

                        // Equalizer APO / AutoEQ .txt Import & Export Modal
                        if secondary_button(ui, "APO .txt", None)
                            .on_hover_text("Import or export Equalizer APO / Peace / AutoEQ .txt config")
                            .clicked()
                        {
                            self.apo_text_buf = self.config.eq.export_apo_text();
                            self.show_apo_modal = true;
                        }

                        if secondary_button(ui, "Reset Flat", None).clicked() {
                            self.config.eq.preamp_db = 0.0;
                            self.config.eq.bands_db = [0.0; 10];
                            for b in &mut self.config.eq.custom_bands {
                                b.gain_db = 0.0;
                            }
                            self.config.eq.preset_name = "Flat".into();
                            changed = true;
                        }
                    });

                    ui.add_space(SPACE_SM);

                    // ── True Analytical Biquad Magnitude Curve (20 Hz – 20 kHz, with dB Grid) ──
                    self.paint_eq_response_curve(ui, 164.0);

                    ui.add_space(SPACE_SM);

                    // ── Selected Custom Band Parametric Inspector (Peace Type, Hz, Q, Channel, On/Off) ──
                    if let EqBandSelection::Custom(sel_idx) = self.eq_selected_band {
                        if sel_idx < self.config.eq.custom_bands.len() {
                            let mut delete_sel = false;
                            styled_sub_group(ui)
                                .fill(bg_chassis())
                                .inner_margin(egui::Margin::symmetric(10, 7))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    flow_row(ui, 26.0, egui::vec2(8.0, 6.0), |ui| {
                                        let band = &mut self.config.eq.custom_bands[sel_idx];
                                        ui.label(swiss_kicker(
                                            &format!("BAND {}", band.label()),
                                            accent_signal(),
                                        ));

                                        egui::ComboBox::from_id_salt("eq_band_filter_type")
                                            .width(96.0)
                                            .selected_text(band.filter_type.apo_code())
                                            .show_ui(ui, |ui| {
                                                for (ft, name) in [
                                                    (EqFilterType::Peak, "PK · Peak"),
                                                    (EqFilterType::LowShelf, "LSC · Low Shelf"),
                                                    (EqFilterType::HighShelf, "HSC · High Shelf"),
                                                    (EqFilterType::LowPass, "LP · Low Pass"),
                                                    (EqFilterType::HighPass, "HP · High Pass"),
                                                    (EqFilterType::BandPass, "BP · Band Pass"),
                                                    (EqFilterType::Notch, "NO · Notch"),
                                                ] {
                                                    if ui
                                                        .selectable_value(
                                                            &mut band.filter_type,
                                                            ft,
                                                            name,
                                                        )
                                                        .changed()
                                                    {
                                                        changed = true;
                                                    }
                                                }
                                            });

                                        if ui
                                            .add(
                                                egui::DragValue::new(&mut band.freq_hz)
                                                    .range(20.0..=20_000.0)
                                                    .speed(5.0)
                                                    .suffix(" Hz")
                                                    .fixed_decimals(0),
                                            )
                                            .changed()
                                        {
                                            changed = true;
                                        }

                                        if ui
                                            .add(
                                                egui::DragValue::new(&mut band.q)
                                                    .range(0.1..=18.0)
                                                    .speed(0.05)
                                                    .prefix("Q ")
                                                    .fixed_decimals(2),
                                            )
                                            .changed()
                                        {
                                            changed = true;
                                        }

                                        egui::ComboBox::from_id_salt("eq_band_channel")
                                            .width(66.0)
                                            .selected_text(match band.channel {
                                                EqChannelTarget::All => "L+R",
                                                EqChannelTarget::Left => "Left",
                                                EqChannelTarget::Right => "Right",
                                            })
                                            .show_ui(ui, |ui| {
                                                for (ch, lbl) in [
                                                    (EqChannelTarget::All, "L+R"),
                                                    (EqChannelTarget::Left, "Left"),
                                                    (EqChannelTarget::Right, "Right"),
                                                ] {
                                                    if ui
                                                        .selectable_value(&mut band.channel, ch, lbl)
                                                        .changed()
                                                    {
                                                        changed = true;
                                                    }
                                                }
                                            });

                                        if toggle_chip(
                                            ui,
                                            if band.enabled { "ON" } else { "OFF" },
                                            band.enabled,
                                            status_active(),
                                        )
                                        .clicked()
                                        {
                                            band.enabled = !band.enabled;
                                            changed = true;
                                        }

                                        if ghost_button(ui, "DELETE", Some(status_danger()))
                                            .clicked()
                                        {
                                            delete_sel = true;
                                        }
                                    });
                                });
                            if delete_sel {
                                self.config.eq.custom_bands.remove(sel_idx);
                                self.eq_selected_band = EqBandSelection::Core(0);
                                changed = true;
                            }
                            ui.add_space(SPACE_SM);
                        }
                    }

                    // ── Full-Width Tactile Fader Console (Preamp + 10 Core Bands + Custom Bands) ──
                    styled_sub_group(ui)
                        .inner_margin(egui::Margin::symmetric(14, 14))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            egui::ScrollArea::horizontal()
                                .id_salt("eq_fader_rack_scroll")
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 8.0;

                                        // Preamp column (±24 dB range, tactile hardware fader)
                                        ui.allocate_ui(egui::vec2(54.0, 224.0), |ui| {
                                            ui.vertical_centered(|ui| {
                                                ui.label(
                                                    egui::RichText::new(format!(
                                                        "{:+.1}",
                                                        self.config.eq.preamp_db
                                                    ))
                                                    .size(12.0)
                                                    .monospace()
                                                    .strong()
                                                    .color(status_warn()),
                                                );
                                                ui.add_space(6.0);
                                                if vertical_eq_fader(
                                                    ui,
                                                    "eq_preamp_fader",
                                                    &mut self.config.eq.preamp_db,
                                                    -24.0..=24.0,
                                                    status_warn(),
                                                    156.0,
                                                ) {
                                                    self.config.eq.preset_name = "Custom".into();
                                                    changed = true;
                                                }
                                                ui.add_space(6.0);
                                                ui.label(
                                                    egui::RichText::new("PRE")
                                                        .size(12.0)
                                                        .monospace()
                                                        .strong()
                                                        .color(status_warn()),
                                                );
                                            });
                                        });

                                        v_hairline(ui, 198.0);

                                        for (i, &freq_label) in EQ_LABELS.iter().enumerate() {
                                            let is_sel =
                                                self.eq_selected_band == EqBandSelection::Core(i);
                                            ui.allocate_ui(egui::vec2(50.0, 224.0), |ui| {
                                                ui.vertical_centered(|ui| {
                                                    let val = self.config.eq.bands_db[i];
                                                    ui.label(
                                                        egui::RichText::new(format!("{:+.1}", val))
                                                            .size(12.0)
                                                            .monospace()
                                                            .color(if val.abs() > 0.1 {
                                                                accent_signal()
                                                            } else {
                                                                text_secondary()
                                                            }),
                                                    );
                                                    ui.add_space(6.0);
                                                    if vertical_eq_fader(
                                                        ui,
                                                        ("eq_core_fader", i),
                                                        &mut self.config.eq.bands_db[i],
                                                        -24.0..=24.0,
                                                        accent_signal(),
                                                        156.0,
                                                    ) {
                                                        self.eq_selected_band =
                                                            EqBandSelection::Core(i);
                                                        self.config.eq.preset_name =
                                                            "Custom".into();
                                                        self.config.eq.enabled = true;
                                                        changed = true;
                                                    }
                                                    ui.add_space(6.0);
                                                    if ui
                                                        .add(
                                                            egui::Label::new(
                                                                egui::RichText::new(freq_label)
                                                                    .size(12.0)
                                                                    .monospace()
                                                                    .strong()
                                                                    .color(if is_sel {
                                                                        accent_signal()
                                                                    } else {
                                                                        text_secondary()
                                                                    }),
                                                            )
                                                            .sense(egui::Sense::click()),
                                                        )
                                                        .clicked()
                                                    {
                                                        self.eq_selected_band =
                                                            EqBandSelection::Core(i);
                                                    }
                                                });
                                            });
                                        }

                                        if !self.config.eq.custom_bands.is_empty() {
                                            v_hairline(ui, 198.0);
                                            for idx in 0..self.config.eq.custom_bands.len() {
                                                let lbl = self.config.eq.custom_bands[idx].label();
                                                let val = self.config.eq.custom_bands[idx].gain_db;
                                                let is_sel = self.eq_selected_band
                                                    == EqBandSelection::Custom(idx);
                                                ui.allocate_ui(egui::vec2(56.0, 224.0), |ui| {
                                                    ui.vertical_centered(|ui| {
                                                        ui.label(
                                                            egui::RichText::new(format!(
                                                                "{:+.1}",
                                                                val
                                                            ))
                                                            .size(12.0)
                                                            .monospace()
                                                            .color(if is_sel {
                                                                status_warn()
                                                            } else {
                                                                accent_signal()
                                                            }),
                                                        );
                                                        ui.add_space(6.0);
                                                        if vertical_eq_fader(
                                                            ui,
                                                            ("eq_custom_fader", idx),
                                                            &mut self
                                                                .config
                                                                .eq
                                                                .custom_bands[idx]
                                                                .gain_db,
                                                            -24.0..=24.0,
                                                            status_warn(),
                                                            156.0,
                                                        ) {
                                                            self.eq_selected_band =
                                                                EqBandSelection::Custom(idx);
                                                            self.config.eq.preset_name =
                                                                "Custom".into();
                                                            self.config.eq.enabled = true;
                                                            changed = true;
                                                        }
                                                        ui.add_space(6.0);
                                                        if ui
                                                            .add(
                                                                egui::Label::new(
                                                                    egui::RichText::new(&lbl)
                                                                        .size(12.0)
                                                                        .monospace()
                                                                        .strong()
                                                                        .color(if is_sel {
                                                                            accent_signal()
                                                                        } else {
                                                                            status_warn()
                                                                        }),
                                                                )
                                                                .sense(egui::Sense::click()),
                                                            )
                                                            .on_hover_text(
                                                                "Click to edit filter type, Hz, Q & channel",
                                                            )
                                                            .clicked()
                                                        {
                                                            self.eq_selected_band =
                                                                EqBandSelection::Custom(idx);
                                                        }
                                                    });
                                                });
                                            }
                                        }
                                    });
                                });
                        });

                    ui.add_space(SPACE_SM);

                    // ── Peace Global Stereo Effects & Add Custom Frequency Bar ──
                    styled_sub_group(ui)
                        .fill(bg_chassis())
                        .inner_margin(egui::Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            flow_row(ui, CONTROL_H_COMPACT, egui::vec2(8.0, 6.0), |ui| {
                                if toggle_chip_fixed(
                                    ui,
                                    if self.config.eq.enabled { "EQ ON" } else { "BYPASSED" },
                                    self.config.eq.enabled,
                                    accent_signal(),
                                    82.0,
                                )
                                .clicked()
                                {
                                    self.config.eq.enabled = !self.config.eq.enabled;
                                    changed = true;
                                }
                                if toggle_chip(ui, "MONO", self.config.eq.mono, status_warn())
                                    .clicked()
                                {
                                    self.config.eq.mono = !self.config.eq.mono;
                                    self.config.eq.enabled = true;
                                    changed = true;
                                }
                                if toggle_chip(
                                    ui,
                                    "SWAP L/R",
                                    self.config.eq.swap_lr,
                                    status_warn(),
                                )
                                .clicked()
                                {
                                    self.config.eq.swap_lr = !self.config.eq.swap_lr;
                                    self.config.eq.enabled = true;
                                    changed = true;
                                }

                                ui.label(swiss_kicker("BAL", text_muted()));
                                if ui
                                    .add(
                                        egui::Slider::new(&mut self.config.eq.balance, -1.0..=1.0)
                                            .show_value(false),
                                    )
                                    .changed()
                                {
                                    self.config.eq.enabled = true;
                                    changed = true;
                                }
                                let bal_txt = if self.config.eq.balance.abs() < 0.02 {
                                    "C".to_string()
                                } else if self.config.eq.balance < 0.0 {
                                    format!("L{}%", (self.config.eq.balance.abs() * 100.0) as i32)
                                } else {
                                    format!("R{}%", (self.config.eq.balance * 100.0) as i32)
                                };
                                let (bal_rect, bal_resp) = ui.allocate_exact_size(
                                    egui::vec2(46.0, CONTROL_H_COMPACT),
                                    egui::Sense::click(),
                                );
                                ui.painter().text(
                                    bal_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    bal_txt,
                                    egui::FontId::monospace(12.0),
                                    text_primary(),
                                );
                                if bal_resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if bal_resp
                                    .on_hover_text("Click to recenter L/R balance")
                                    .clicked()
                                {
                                    self.config.eq.balance = 0.0;
                                    changed = true;
                                }

                                let te = ui.add_sized(
                                    egui::vec2(114.0, CONTROL_H_COMPACT),
                                    egui::TextEdit::singleline(&mut self.new_eq_freq_buf)
                                        .vertical_align(egui::Align::Center)
                                        .margin(egui::Margin::symmetric(8, 5))
                                        .hint_text("+ Hz (e.g. 3.2k)"),
                                );
                                let submit = (te.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                                    || secondary_button(ui, "+ BAND", Some(accent_signal()))
                                        .clicked();
                                if submit {
                                    let raw = self.new_eq_freq_buf.trim().to_lowercase();
                                    let parsed = if let Some(k) = raw
                                        .strip_suffix("khz")
                                        .or_else(|| raw.strip_suffix('k'))
                                    {
                                        k.trim().parse::<f32>().ok().map(|v| v * 1000.0)
                                    } else {
                                        raw.trim_end_matches("hz").trim().parse::<f32>().ok()
                                    };
                                    if let Some(hz) = parsed {
                                        if (20.0..=20_000.0).contains(&hz) {
                                            self.config.eq.custom_bands.push(CustomEqBand::new(hz));
                                            self.config.eq.custom_bands.sort_by(|a, b| {
                                                a.freq_hz
                                                    .partial_cmp(&b.freq_hz)
                                                    .unwrap_or(std::cmp::Ordering::Equal)
                                            });
                                            if let Some(pos) = self
                                                .config
                                                .eq
                                                .custom_bands
                                                .iter()
                                                .position(|b| (b.freq_hz - hz).abs() < 1.0)
                                            {
                                                self.eq_selected_band =
                                                    EqBandSelection::Custom(pos);
                                            }
                                            self.config.eq.enabled = true;
                                            self.config.eq.preset_name = "Custom".into();
                                            self.new_eq_freq_buf.clear();
                                            changed = true;
                                        }
                                    }
                                }
                            });
                        });
                });
            });

        apply_scroll_fade_masks(ui, &scroll_out);

        if changed {
            self.push_config();
        }
    }

    fn paint_eq_response_curve(&self, ui: &mut egui::Ui, height: f32) {
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
        let p = ui.painter_at(rect);

        p.rect_filled(rect, egui::CornerRadius::same(RADIUS_CONTROL), bg_well());
        p.rect_stroke(
            rect,
            egui::CornerRadius::same(RADIUS_CONTROL),
            egui::Stroke::new(1.0_f32, border_subtle()),
            egui::StrokeKind::Inside,
        );

        let plot = egui::Rect::from_min_max(
            egui::pos2(rect.left() + 48.0, rect.top() + 26.0),
            egui::pos2(rect.right() - 12.0, rect.bottom() - 22.0),
        );
        let mid_y = plot.center().y;
        let scale_y = (plot.height() * 0.45) / 18.0;

        // Calibrated horizontal dB grid (+18, +12, +6, 0, -6, -12, -18 dB) with 12px labels
        for db in [-18.0_f32, -12.0, -6.0, 0.0, 6.0, 12.0, 18.0] {
            let y = mid_y - db * scale_y;
            if y < plot.top() - 2.0 || y > plot.bottom() + 2.0 {
                continue;
            }
            let is_zero = db == 0.0;
            p.line_segment(
                [egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)],
                egui::Stroke::new(
                    if is_zero { 1.4_f32 } else { 1.0_f32 },
                    if is_zero {
                        border_strong()
                    } else {
                        border_subtle()
                    },
                ),
            );
            if matches!(db as i32, -12 | 0 | 12) {
                let lbl = if db > 0.0 {
                    format!("+{:.0}", db)
                } else {
                    format!("{:.0}", db)
                };
                p.text(
                    egui::pos2(plot.left() - 6.0, y),
                    egui::Align2::RIGHT_CENTER,
                    lbl,
                    egui::FontId::monospace(12.0),
                    if is_zero {
                        text_secondary()
                    } else {
                        text_muted()
                    },
                );
            }
        }

        const N: usize = 96;
        let log_min = 20.0_f64.ln();
        let log_max = 20_000.0_f64.ln();
        let fs = 48_000.0_f64;

        // Subtle vertical frequency gridlines + 12px axis labels
        for &(hz, lbl) in &[
            (31.0_f64, "31"),
            (125.0, "125"),
            (500.0, "500"),
            (2_000.0, "2k"),
            (8_000.0, "8k"),
            (16_000.0, "16k"),
        ] {
            let frac = ((hz.ln() - log_min) / (log_max - log_min)) as f32;
            let x = plot.left() + plot.width() * frac.clamp(0.0, 1.0);
            p.line_segment(
                [egui::pos2(x, plot.top()), egui::pos2(x, plot.bottom())],
                egui::Stroke::new(1.0_f32, border_subtle().linear_multiply(0.65)),
            );
            p.text(
                egui::pos2(x, rect.bottom() - 4.0),
                egui::Align2::CENTER_BOTTOM,
                lbl,
                egui::FontId::monospace(12.0),
                text_muted(),
            );
        }

        let mut dbs = [0.0_f32; N];
        let mut max_boost = 0.0_f32;
        for (i, slot) in dbs.iter_mut().enumerate() {
            let f = (log_min + (log_max - log_min) * (i as f64 / (N - 1) as f64)).exp();
            let mut mag2 = 1.0_f64;
            for (idx, &g) in self.config.eq.bands_db.iter().enumerate() {
                let ft = match idx {
                    0 => EqFilterType::LowShelf,
                    9 => EqFilterType::HighShelf,
                    _ => EqFilterType::Peak,
                };
                mag2 *= eval_biquad_mag_sq(ft, fs, EQ_FREQUENCIES[idx], 1.414, g as f64, f);
            }
            for b in &self.config.eq.custom_bands {
                if b.enabled {
                    mag2 *= eval_biquad_mag_sq(
                        b.filter_type,
                        fs,
                        b.freq_hz as f64,
                        b.q as f64,
                        b.gain_db as f64,
                        f,
                    );
                }
            }
            let db = (10.0 * mag2.max(1e-12).log10()) as f32;
            *slot = db;
            if db > max_boost {
                max_boost = db;
            }
        }

        let eff_pre = if self.config.eq.prevent_clipping
            && self.config.eq.preamp_db + max_boost > 0.0
        {
            -max_boost - 0.1
        } else {
            self.config.eq.preamp_db
        };
        let final_peak = eff_pre + max_boost;

        let (peak_txt, peak_col) = if !self.config.eq.enabled {
            ("Bypassed".to_string(), text_muted())
        } else if final_peak > 0.05 {
            (
                format!("Clip Risk {:+.1} dB · Enable Auto-Limit", final_peak),
                accent_signal(),
            )
        } else if self.config.eq.prevent_clipping && max_boost > 0.1 {
            (
                format!("Auto-Limit {:.1} dB · Peak {:.1} dB", eff_pre, final_peak),
                status_active(),
            )
        } else {
            (format!("Safe · Peak {:+.1} dB", final_peak), status_active())
        };

        p.text(
            egui::pos2(rect.left() + 12.0, rect.top() + 6.0),
            egui::Align2::LEFT_TOP,
            "Frequency Response (dB)",
            egui::FontId::proportional(12.0),
            text_secondary(),
        );
        p.text(
            egui::pos2(rect.right() - 12.0, rect.top() + 6.0),
            egui::Align2::RIGHT_TOP,
            peak_txt,
            egui::FontId::monospace(12.0),
            peak_col,
        );

        let mut pts = Vec::with_capacity(N);
        for (i, &db) in dbs.iter().enumerate() {
            let x = plot.left() + plot.width() * (i as f32 / (N - 1) as f32);
            let y = (mid_y - (db + eff_pre) * scale_y).clamp(plot.top(), plot.bottom());
            pts.push(egui::pos2(x, y));
        }

        let fill_col = egui::Color32::from_rgba_unmultiplied(
            accent_signal().r(),
            accent_signal().g(),
            accent_signal().b(),
            if atelier_is_dark() { 48 } else { 36 },
        );
        for seg in pts.windows(2) {
            let a = seg[0];
            let b = seg[1];
            p.add(egui::Shape::convex_polygon(
                vec![a, b, egui::pos2(b.x, mid_y), egui::pos2(a.x, mid_y)],
                fill_col,
                egui::Stroke::NONE,
            ));
        }
        p.add(egui::Shape::line(
            pts,
            egui::Stroke::new(2.0_f32, text_primary()),
        ));

        for (i, &g) in self.config.eq.bands_db.iter().enumerate() {
            let frac = ((EQ_FREQUENCIES[i].ln() - log_min) / (log_max - log_min)) as f32;
            let x = plot.left() + plot.width() * frac.clamp(0.0, 1.0);
            let y = (mid_y - (g + eff_pre) * scale_y).clamp(plot.top(), plot.bottom());
            p.circle_filled(egui::pos2(x, y), 2.8, accent_signal());
        }
        for (i, b) in self.config.eq.custom_bands.iter().enumerate() {
            let frac = (((b.freq_hz as f64).ln() - log_min) / (log_max - log_min)) as f32;
            let x = plot.left() + plot.width() * frac.clamp(0.0, 1.0);
            let y = (mid_y - (b.gain_db + eff_pre) * scale_y).clamp(plot.top(), plot.bottom());
            let is_sel = self.eq_selected_band == EqBandSelection::Custom(i);
            p.circle_filled(
                egui::pos2(x, y),
                if is_sel { 4.2 } else { 3.2 },
                status_warn(),
            );
        }
    }

    fn render_apo_import_export_modal(&mut self, ctx: &egui::Context) {
        let mut open = self.show_apo_modal;
        let mut do_import = false;
        egui::Window::new("Equalizer APO / Peace / AutoEQ (.txt)")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size(egui::vec2(540.0, 340.0))
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(
                        "Paste any Equalizer APO / Oratory1990 / AutoEQ config to import, or copy your current Sonora EQ below.",
                    )
                    .size(12.0)
                    .color(text_secondary()),
                );
                ui.add_space(SPACE_SM);
                egui::ScrollArea::vertical()
                    .max_height(210.0)
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::multiline(&mut self.apo_text_buf)
                                .font(egui::TextStyle::Monospace)
                                .desired_width(f32::INFINITY)
                                .desired_rows(11),
                        );
                    });
                ui.add_space(SPACE_SM);
                ui.horizontal(|ui| {
                    if secondary_button(ui, "LOAD SAMPLE HD 600", None).clicked() {
                        self.apo_text_buf = "# Sennheiser HD 600 — AutoEQ Harman Target\n\
Preamp: -5.8 dB\n\
Filter 1: ON LSC Fc 105 Hz Gain 5.5 dB Q 0.71\n\
Filter 2: ON PK Fc 205 Hz Gain -1.8 dB Q 1.10\n\
Filter 3: ON PK Fc 1450 Hz Gain -1.2 dB Q 1.80\n\
Filter 4: ON PK Fc 3200 Hz Gain -2.4 dB Q 2.20\n\
Filter 5: ON PK Fc 5800 Hz Gain 1.8 dB Q 3.00\n\
Filter 6: ON HSC Fc 10000 Hz Gain 2.0 dB Q 0.71"
                            .to_string();
                    }
                    if secondary_button(ui, "COPY .TXT", None).clicked() {
                        ctx.copy_text(self.apo_text_buf.clone());
                        self.show_toast("COPIED EQUALIZER APO .TXT", false);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if primary_button(ui, "IMPORT INTO EQ").clicked() {
                            do_import = true;
                        }
                    });
                });
            });
        if do_import {
            let n = self.config.eq.import_apo_text(&self.apo_text_buf);
            if n > 0 {
                self.eq_selected_band = EqBandSelection::Custom(0);
            }
            self.push_config();
            self.show_toast(format!("IMPORTED {} APO FILTER(S)", n), false);
            open = false;
        }
        self.show_apo_modal = open;
    }

    fn install_downloaded_update(
        &mut self,
        ctx: &egui::Context,
        installer_path: &Path,
        version: &str,
    ) {
        // Persist the incoming release's notes so the upgraded Sonora opens Patch Notes automatically.
        let snap = self.updater.snapshot();
        if let Some(rel) = snap.release() {
            if !rel.notes.trim().is_empty() {
                self.config.auto_update.pending_patch_notes_version = Some(rel.version.clone());
                self.config.auto_update.pending_patch_notes_title = Some(rel.title.clone());
                self.config.auto_update.pending_patch_notes_body = Some(rel.notes.clone());
            }
        }
        self.config.save();
        self.library.save();
        self.engine.send(AudioCommand::Stop);
        match self.updater.launch_installer(installer_path, version) {
            Ok(()) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(err) => {
                self.show_toast(format!("UPDATE INSTALL FAILED · {}", err), true);
            }
        }
    }

    fn render_patch_notes_modal(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.show_patch_notes_modal = false;
            return;
        }

        let mut open = self.show_patch_notes_modal;
        let mut close_clicked = false;
        let title_str = self.patch_notes_title.clone();
        let notes_str = self.patch_notes_body.clone();
        let screen = ctx.screen_rect();
        let modal_w = (screen.width() * 0.44).clamp(540.0, 660.0);
        let modal_h = (screen.height() * 0.74).clamp(460.0, 680.0);
        let scroll_h = (modal_h - 176.0).max(260.0);

        egui::Window::new("What's New in Sonora")
            .id(egui::Id::new("sonora_patch_notes_modal"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .fixed_size(egui::vec2(modal_w, modal_h))
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("PATCH NOTES · UPDATED")
                            .size(12.5)
                            .strong()
                            .color(text_primary()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        stamp_tag(ui, &format!("v{}", CURRENT_VERSION), accent_signal());
                    });
                });

                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(editorial_text(&title_str, 19.0, text_primary())).wrap(),
                );
                ui.add_space(SPACE_SM);

                styled_sub_group(ui)
                    .fill(bg_chassis())
                    .inner_margin(egui::Margin::symmetric(16, 14))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::ScrollArea::vertical()
                            .id_salt("patch_notes_body_scroll")
                            .min_scrolled_height(scroll_h)
                            .max_height(scroll_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 7.0;
                                for raw_line in notes_str.lines() {
                                    let line = raw_line.trim();
                                    if line.is_empty() {
                                        ui.add_space(4.0);
                                        continue;
                                    }
                                    if let Some(h) = line.strip_prefix("### ") {
                                        ui.add_space(3.0);
                                        ui.label(
                                            egui::RichText::new(h.to_uppercase())
                                                .size(12.0)
                                                .monospace()
                                                .strong()
                                                .color(text_primary()),
                                        );
                                    } else if let Some(h) = line.strip_prefix("## ") {
                                        ui.add_space(4.0);
                                        ui.label(
                                            egui::RichText::new(h.to_uppercase())
                                                .size(12.0)
                                                .monospace()
                                                .strong()
                                                .color(accent_signal()),
                                        );
                                    } else if let Some(bullet) = line
                                        .strip_prefix("- ")
                                        .or_else(|| line.strip_prefix("* "))
                                    {
                                        ui.horizontal_top(|ui| {
                                            ui.spacing_mut().item_spacing.x = 7.0;
                                            ui.label(
                                                egui::RichText::new("▪")
                                                    .size(10.0)
                                                    .color(accent_signal()),
                                            );
                                            let rw = ui.available_width().max(60.0);
                                            ui.vertical(|ui| {
                                                ui.set_width(rw);
                                                ui.set_max_width(rw);
                                                if let Some((lead, rest)) =
                                                    bullet.strip_prefix("**").and_then(|s| {
                                                        s.split_once("**:")
                                                            .map(|(a, b)| (a, format!(":{}", b)))
                                                            .or_else(|| {
                                                                s.split_once("**")
                                                                    .map(|(a, b)| (a, b.to_string()))
                                                            })
                                                    })
                                                {
                                                    let mut job =
                                                        egui::text::LayoutJob::default();
                                                    job.append(
                                                        lead,
                                                        0.0,
                                                        egui::TextFormat {
                                                            font_id: egui::FontId::proportional(
                                                                12.0,
                                                            ),
                                                            color: text_primary(),
                                                            ..Default::default()
                                                        },
                                                    );
                                                    job.append(
                                                        &rest,
                                                        0.0,
                                                        egui::TextFormat {
                                                            font_id: egui::FontId::proportional(
                                                                11.8,
                                                            ),
                                                            color: text_secondary(),
                                                            ..Default::default()
                                                        },
                                                    );
                                                    ui.add(egui::Label::new(job).wrap());
                                                } else {
                                                    ui.add(
                                                        egui::Label::new(
                                                            egui::RichText::new(bullet)
                                                                .size(12.0)
                                                                .color(text_secondary()),
                                                        )
                                                        .wrap(),
                                                    );
                                                }
                                            });
                                        });
                                    } else {
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(line)
                                                    .size(12.0)
                                                    .color(text_secondary()),
                                            )
                                            .wrap(),
                                        );
                                    }
                                }
                            });
                    });

                ui.add_space(SPACE_MD);
                h_hairline(ui, border_subtle());
                ui.add_space(SPACE_SM);

                ui.horizontal(|ui| {
                    if ghost_button(ui, "VIEW ON GITHUB", None).clicked() {
                        open_url_in_browser(&format!(
                            "{}/tag/v{}",
                            GITHUB_RELEASES_PAGE, CURRENT_VERSION
                        ));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if primary_button(ui, "GOT IT").clicked() {
                            close_clicked = true;
                        }
                    });
                });
            });

        if close_clicked {
            open = false;
        }
        self.show_patch_notes_modal = open;
    }

    fn render_update_modal(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.show_update_modal = false;
            return;
        }

        let mut open = self.show_update_modal;
        let mut close_clicked = false;
        let state = self.updater.snapshot();
        let mut trigger_check = false;
        let mut trigger_download: Option<crate::updater::ReleaseInfo> = None;
        let mut trigger_install: Option<(PathBuf, String)> = None;
        let mut trigger_skip: Option<String> = None;
        let mut settings_changed = false;

        egui::Window::new("Software Updates")
            .id(egui::Id::new("sonora_update_modal"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .fixed_size(egui::vec2(500.0, 0.0))
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                // Header status strip
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("SONORA AUTO-UPDATE")
                            .size(13.0)
                            .strong()
                            .color(text_primary()),
                    );
                    let (badge_txt, badge_col) = match &state {
                        UpdateState::Idle => (format!("v{}", CURRENT_VERSION), text_muted()),
                        UpdateState::Checking => ("CHECKING…".to_string(), status_warn()),
                        UpdateState::UpToDate { .. } => ("UP TO DATE".to_string(), status_active()),
                        UpdateState::Available(r) => {
                            (format!("v{} AVAILABLE", r.version), accent_signal())
                        }
                        UpdateState::Downloading {
                            downloaded, total, ..
                        } => {
                            let pct = total
                                .filter(|&t| t > 0)
                                .map(|t| ((*downloaded as f64 / t as f64) * 100.0).min(100.0))
                                .unwrap_or(0.0);
                            (format!("DOWNLOADING {:.0}%", pct), status_warn())
                        }
                        UpdateState::ReadyToInstall { release, .. } => {
                            (format!("v{} READY", release.version), status_active())
                        }
                        UpdateState::Installing { version } => {
                            (format!("INSTALLING v{}…", version), status_active())
                        }
                        UpdateState::Error(_) => ("CHECK FAILED".to_string(), status_danger()),
                    };
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        stamp_tag(ui, &badge_txt, badge_col);
                    });
                });

                ui.add_space(SPACE_SM);

                // Current build info
                let last_checked_str = if self.config.auto_update.last_checked_unix == 0 {
                    "Never".to_string()
                } else {
                    let ago = now_unix_secs()
                        .saturating_sub(self.config.auto_update.last_checked_unix);
                    if ago < 60 {
                        "Just now".to_string()
                    } else if ago < 3600 {
                        format!("{} min ago", ago / 60)
                    } else if ago < 86_400 {
                        format!("{} hr ago", ago / 3600)
                    } else {
                        format!("{} day(s) ago", ago / 86_400)
                    }
                };
                styled_sub_group(ui)
                    .fill(bg_chassis())
                    .inner_margin(egui::Margin::symmetric(12, 9))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!(
                                    "INSTALLED · v{}",
                                    CURRENT_VERSION
                                ))
                                .size(12.0)
                                .monospace()
                                .color(text_primary()),
                            );
                            ui.label(
                                egui::RichText::new("·")
                                    .size(12.0)
                                    .color(text_muted()),
                            );
                            ui.label(
                                egui::RichText::new(GITHUB_REPO)
                                    .size(12.0)
                                    .monospace()
                                    .color(text_secondary()),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "CHECKED · {}",
                                            last_checked_str
                                        ))
                                        .size(12.0)
                                        .monospace()
                                        .color(text_muted()),
                                    );
                                },
                            );
                        });
                    });

                ui.add_space(SPACE_SM);

                // Auto-Update Preferences
                styled_sub_group(ui)
                    .fill(bg_well())
                    .inner_margin(egui::Margin::symmetric(12, 9))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        if ui
                            .checkbox(
                                &mut self.config.auto_update.enabled,
                                egui::RichText::new("Automatically check for updates on startup")
                                    .size(12.0)
                                    .color(text_primary()),
                            )
                            .changed()
                        {
                            settings_changed = true;
                        }
                        if ui
                            .add_enabled(
                                self.config.auto_update.enabled,
                                egui::Checkbox::new(
                                    &mut self.config.auto_update.auto_download,
                                    egui::RichText::new(
                                        "Download new Windows installers automatically in the background",
                                    )
                                    .size(12.0)
                                    .color(text_primary()),
                                ),
                            )
                            .changed()
                        {
                            settings_changed = true;
                        }
                    });

                ui.add_space(SPACE_SM);

                // Live State Content
                match &state {
                    UpdateState::Idle => {
                        ui.label(
                            egui::RichText::new(
                                "Click Check Now to query GitHub Releases for the latest Sonora build.",
                            )
                            .size(12.0)
                            .color(text_secondary()),
                        );
                    }
                    UpdateState::Checking => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(
                                egui::RichText::new("Querying GitHub Releases…")
                                    .size(12.0)
                                    .color(text_secondary()),
                            );
                        });
                    }
                    UpdateState::UpToDate { latest_version, .. } => {
                        ui.label(
                            egui::RichText::new(format!(
                                "You are running the latest version of Sonora (v{}).",
                                latest_version
                            ))
                            .size(12.0)
                            .color(status_active()),
                        );
                    }
                    UpdateState::Error(msg) => {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(format!("Update check error: {}", msg))
                                    .size(12.0)
                                    .color(status_danger()),
                            )
                            .wrap(),
                        );
                    }
                    UpdateState::Installing { version } => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(
                                egui::RichText::new(format!(
                                    "Launching Sonora v{} installer and restarting…",
                                    version
                                ))
                                .size(12.0)
                                .color(status_active()),
                            );
                        });
                    }
                    UpdateState::Available(release)
                    | UpdateState::Downloading { release, .. }
                    | UpdateState::ReadyToInstall { release, .. } => {
                        styled_sub_group(ui)
                            .fill(bg_chassis())
                            .stroke(egui::Stroke::new(1.0_f32, accent_signal()))
                            .inner_margin(egui::Margin::symmetric(12, 10))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(&release.title)
                                            .size(12.5)
                                            .strong()
                                            .color(text_primary()),
                                    );
                                    if !release.published_date.is_empty() {
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    egui::RichText::new(&release.published_date)
                                                        .size(12.0)
                                                        .monospace()
                                                        .color(text_muted()),
                                                );
                                            },
                                        );
                                    }
                                });
                                if !release.notes.is_empty() {
                                    ui.add_space(6.0);
                                    egui::ScrollArea::vertical()
                                        .id_salt("update_release_notes_scroll")
                                        .max_height(130.0)
                                        .show(ui, |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(&release.notes)
                                                        .size(12.0)
                                                        .color(text_secondary()),
                                                )
                                                .wrap(),
                                            );
                                        });
                                }

                                if let UpdateState::Downloading {
                                    downloaded, total, ..
                                } = &state
                                {
                                    ui.add_space(SPACE_SM);
                                    let frac = total
                                        .filter(|&t| t > 0)
                                        .map(|t| (*downloaded as f32 / t as f32).clamp(0.0, 1.0))
                                        .unwrap_or(0.0);
                                    let (bar_r, _) = ui.allocate_exact_size(
                                        egui::vec2(ui.available_width(), 6.0),
                                        egui::Sense::hover(),
                                    );
                                    let p = ui.painter();
                                    p.rect_filled(
                                        bar_r,
                                        egui::CornerRadius::same(3),
                                        bg_control(),
                                    );
                                    if frac > 0.0 {
                                        let fill_r = egui::Rect::from_min_size(
                                            bar_r.min,
                                            egui::vec2(bar_r.width() * frac, bar_r.height()),
                                        );
                                        p.rect_filled(
                                            fill_r,
                                            egui::CornerRadius::same(3),
                                            accent_signal(),
                                        );
                                    }
                                    ui.add_space(4.0);
                                    let prog_lbl = match total {
                                        Some(t) if *t > 0 => format!(
                                            "Downloading {} · {} / {} ({:.0}%)",
                                            release
                                                .asset_name
                                                .as_deref()
                                                .unwrap_or("installer"),
                                            format_bytes(*downloaded),
                                            format_bytes(*t),
                                            frac * 100.0
                                        ),
                                        _ => format!("Downloaded {}", format_bytes(*downloaded)),
                                    };
                                    ui.label(
                                        egui::RichText::new(prog_lbl)
                                            .size(12.0)
                                            .monospace()
                                            .color(text_muted()),
                                    );
                                }

                                ui.add_space(SPACE_SM);
                                ui.horizontal(|ui| {
                                    match &state {
                                        UpdateState::ReadyToInstall {
                                            release,
                                            installer_path,
                                        } => {
                                            if secondary_button(
                                                ui,
                                                "INSTALL & RESTART",
                                                Some(status_active()),
                                            )
                                            .clicked()
                                            {
                                                trigger_install = Some((
                                                    installer_path.clone(),
                                                    release.version.clone(),
                                                ));
                                            }
                                        }
                                        UpdateState::Available(release) => {
                                            if release.download_url.is_some()
                                                && cfg!(target_os = "windows")
                                            {
                                                let dl_lbl = match release.asset_size {
                                                    Some(sz) => format!(
                                                        "DOWNLOAD ({})",
                                                        format_bytes(sz)
                                                    ),
                                                    None => "DOWNLOAD UPDATE".to_string(),
                                                };
                                                if primary_button(ui, &dl_lbl).clicked() {
                                                    trigger_download = Some(release.clone());
                                                }
                                            }
                                            if ghost_button(
                                                ui,
                                                &format!("SKIP v{}", release.version),
                                                None,
                                            )
                                            .clicked()
                                            {
                                                trigger_skip = Some(release.version.clone());
                                            }
                                        }
                                        _ => {}
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ghost_button(ui, "VIEW ON GITHUB", None).clicked() {
                                                open_url_in_browser(&release.html_url);
                                            }
                                        },
                                    );
                                });
                            });
                    }
                }

                ui.add_space(SPACE_MD);
                h_hairline(ui, border_subtle());
                ui.add_space(SPACE_SM);

                // Footer Actions
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled_ui(!state.is_busy(), |ui| {
                            secondary_button(ui, "↻ CHECK NOW", Some(accent_signal()))
                        })
                        .inner
                        .clicked()
                    {
                        trigger_check = true;
                    }
                    if ghost_button(ui, "PATCH NOTES", None).clicked() {
                        self.patch_notes_title = CURRENT_RELEASE_TITLE.to_string();
                        self.patch_notes_body = CURRENT_RELEASE_NOTES.to_string();
                        self.show_patch_notes_modal = true;
                        close_clicked = true;
                    }
                    if ghost_button(ui, "ALL RELEASES", None).clicked() {
                        open_url_in_browser(GITHUB_RELEASES_PAGE);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ghost_button(ui, "CLOSE", None).clicked() {
                            close_clicked = true;
                        }
                    });
                });
            });

        if close_clicked {
            open = false;
        }

        if settings_changed {
            self.config.save();
        }
        if trigger_check {
            self.update_banner_dismissed_ver = None;
            self.updater.check_for_updates(
                true,
                self.config.auto_update.auto_download,
                self.config.auto_update.skipped_version.clone(),
            );
        }
        if let Some(rel) = trigger_download {
            self.updater.start_download(rel);
        }
        if let Some((path, ver)) = trigger_install {
            self.install_downloaded_update(ctx, &path, &ver);
        }
        if let Some(ver) = trigger_skip {
            self.config.auto_update.skipped_version = Some(ver.clone());
            self.config.save();
            self.update_banner_dismissed_ver = Some(ver.clone());
            self.show_toast(format!("SKIPPED SONORA v{}", ver), false);
            open = false;
        }

        self.show_update_modal = open;
    }

    fn import_plugin_json_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Import Sonora Plugin Manifest")
            .add_filter("Plugin Manifest", &["json"])
            .pick_file()
        {
            match std::fs::read_to_string(&path) {
                Ok(raw) => match self.plugin_registry.import_manifest_json(&raw) {
                    Ok(m) => {
                        self.config.plugins.ensure_in_order(&m.id);
                        self.push_config();
                        self.engine.send(AudioCommand::ReloadPlugins);
                        self.show_toast(
                            format!("INSTALLED PLUGIN · {}", m.name.to_uppercase()),
                            false,
                        );
                    }
                    Err(err) => self.show_toast(format!("PLUGIN IMPORT FAILED · {}", err), true),
                },
                Err(err) => self.show_toast(format!("READ FAILED · {}", err), true),
            }
        }
    }

    fn import_plugin_folder_dialog(&mut self) {
        if let Some(dir) = rfd::FileDialog::new()
            .set_title("Install Plugin Folder (containing manifest.json)")
            .pick_folder()
        {
            match self.plugin_registry.import_plugin_folder(&dir) {
                Ok(m) => {
                    self.config.plugins.ensure_in_order(&m.id);
                    self.push_config();
                    self.engine.send(AudioCommand::ReloadPlugins);
                    self.show_toast(
                        format!("INSTALLED PLUGIN · {}", m.name.to_uppercase()),
                        false,
                    );
                }
                Err(err) => self.show_toast(format!("FOLDER INSTALL FAILED · {}", err), true),
            }
        }
    }

    fn open_plugins_folder(&mut self) {
        let dir = self.plugin_registry.plugins_dir().to_path_buf();
        let _ = std::fs::create_dir_all(&dir);
        #[cfg(target_os = "windows")]
        let res = std::process::Command::new("explorer").arg(&dir).spawn();
        #[cfg(target_os = "macos")]
        let res = std::process::Command::new("open").arg(&dir).spawn();
        #[cfg(all(unix, not(target_os = "macos")))]
        let res = std::process::Command::new("xdg-open").arg(&dir).spawn();
        if let Err(err) = res {
            self.show_toast(format!("OPEN FOLDER FAILED · {}", err), true);
        }
    }

    fn render_plugins_tab(&mut self, ui: &mut egui::Ui) {
        if self.plugins_snapshot.is_none()
            || self.plugins_snapshot_dirty
            || self.plugins_snapshot_at.elapsed() >= Duration::from_secs(2)
        {
            self.plugins_snapshot = Some(self.plugin_registry.ui_snapshot(&self.config.plugins));
            self.plugins_snapshot_dirty = false;
            self.plugins_snapshot_at = Instant::now();
        }
        let snap = self.plugins_snapshot.take().unwrap();
        let mut config_changed = false;
        let mut reload_audio = false;
        let mut delete_id: Option<String> = None;
        let mut move_req: Option<(String, i32)> = None;
        let mut reset_id: Option<String> = None;
        let mut do_reload = false;
        let mut do_install_pack = false;
        let mut do_import_json = false;
        let mut do_import_folder = false;
        let mut do_open_folder = false;
        let mut do_scaffold = false;

        let scroll_out = egui::ScrollArea::vertical()
            .id_salt("plugins_tab_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                // ── 01 / Plugin Host Control Bar ──
                swiss_module(
                    ui,
                    "01",
                    "CUSTOM PLUGIN HOST · 64-BIT DSP RACK & EXTENSIONS",
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(
                                    "Load plugin folders (manifest.json) to add custom audio effects, native .dll plugins, lyrics sources, or playback hooks. Automatically bypassed during Direct DSD playback.",
                                )
                                .size(12.0)
                                .color(text_secondary()),
                            )
                            .wrap(),
                        );
                        ui.add_space(SPACE_SM);

                        // Status telemetry strip
                        flow_row(
                            ui,
                            22.0,
                            egui::vec2(SPACE_SM, SPACE_XS),
                            |ui| {
                                stamp_tag(
                                    ui,
                                    &format!("INSTALLED · {}", snap.plugins.len()),
                                    text_secondary(),
                                );
                                stamp_tag(
                                    ui,
                                    &format!("ACTIVE DSP · {}", snap.active_dsp_count),
                                    if snap.active_dsp_count > 0 {
                                        status_active()
                                    } else {
                                        text_muted()
                                    },
                                );
                                stamp_tag(
                                    ui,
                                    &format!("ACTIVE EXT · {}", snap.active_ext_count),
                                    if snap.active_ext_count > 0 {
                                        status_active()
                                    } else {
                                        text_muted()
                                    },
                                );
                            },
                        );

                        ui.add_space(SPACE_MD);

                        // Action toolbar
                        flow_row(
                            ui,
                            CONTROL_H_COMPACT,
                            egui::vec2(SPACE_SM, SPACE_SM),
                            |ui| {
                                if secondary_button(ui, "↻ RELOAD", None)
                                    .on_hover_text("Hot-reload all plugins from disk")
                                    .clicked()
                                {
                                    do_reload = true;
                                }
                                if secondary_button(ui, "+ STUDIO PACK", Some(status_active()))
                                    .on_hover_text(
                                        "Install 3 editable example plugins (Tube Warmth, Analog Master Bus, Now-Playing Bridge)",
                                    )
                                    .clicked()
                                {
                                    do_install_pack = true;
                                }
                                if secondary_button(ui, "+ IMPORT FOLDER", None)
                                    .on_hover_text("Install a plugin folder containing manifest.json (+ optional .dll/.so)")
                                    .clicked()
                                {
                                    do_import_folder = true;
                                }
                                if secondary_button(ui, "+ IMPORT JSON", None)
                                    .on_hover_text("Import a single plugin manifest.json file")
                                    .clicked()
                                {
                                    do_import_json = true;
                                }
                                if ghost_button(ui, "OPEN FOLDER", None)
                                    .on_hover_text(&snap.plugins_dir)
                                    .clicked()
                                {
                                    do_open_folder = true;
                                }
                            },
                        );

                        ui.add_space(SPACE_MD);
                        h_hairline(ui, border_subtle());
                        ui.add_space(SPACE_MD);

                        // Quick Scaffold Row
                        settings_row(ui, 118.0, "NEW TEMPLATE", |ui| {
                            flow_row(
                                ui,
                                CONTROL_H_COMPACT,
                                egui::vec2(SPACE_SM, SPACE_SM),
                                |ui| {
                                    let edit_w = ui.available_width().clamp(120.0, 200.0);
                                    let resp = ui.add_sized(
                                        egui::vec2(edit_w, CONTROL_H_COMPACT),
                                        egui::TextEdit::singleline(&mut self.new_plugin_name_buf)
                                            .vertical_align(egui::Align::Center)
                                            .margin(egui::Margin::symmetric(8, 5))
                                            .hint_text("e.g. Warm Vinyl EQ"),
                                    );
                                    if resp.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                        && !self.new_plugin_name_buf.trim().is_empty()
                                    {
                                        do_scaffold = true;
                                    }

                                    for (k, lbl) in [
                                        (PluginKind::Dsp, "DSP"),
                                        (PluginKind::Extension, "EXT"),
                                        (PluginKind::Hybrid, "HYBRID"),
                                    ] {
                                        if toggle_chip(ui, lbl, self.new_plugin_kind == k, accent_signal())
                                            .clicked()
                                        {
                                            self.new_plugin_kind = k;
                                        }
                                    }

                                    let can_create = !self.new_plugin_name_buf.trim().is_empty();
                                    if ui
                                        .add_enabled_ui(can_create, |ui| {
                                            secondary_button(ui, "+ CREATE", Some(accent_signal()))
                                        })
                                        .inner
                                        .clicked()
                                    {
                                        do_scaffold = true;
                                    }
                                },
                            );
                        });
                    },
                );

                ui.add_space(SPACE_LG);

                // ── 02 / Installed Plugin Rack ──
                swiss_module(ui, "02", "INSTALLED PLUGINS · SIGNAL INSERT ORDER", |ui| {
                    if snap.plugins.is_empty() {
                        styled_sub_group(ui).fill(bg_well()).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(
                                        "No custom plugins installed yet. Click '+ STUDIO PACK' above for 3 ready-to-use editable plugins, or scaffold a new template.",
                                    )
                                    .size(12.0)
                                    .color(text_secondary()),
                                )
                                .wrap(),
                            );
                        });
                    } else {
                        let total = snap.plugins.len();
                        for (idx, plugin) in snap.plugins.iter().enumerate() {
                            let is_err = plugin.error.is_some();
                            let border_col = if is_err {
                                status_danger()
                            } else if plugin.enabled {
                                status_active()
                            } else {
                                border_subtle()
                            };

                            styled_sub_group(ui)
                                .fill(bg_well())
                                .stroke(egui::Stroke::new(1.0_f32, border_col))
                                .inner_margin(egui::Margin::symmetric(14, 12))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());

                                    // Header row
                                    flow_row(
                                        ui,
                                        CONTROL_H_COMPACT,
                                        egui::vec2(SPACE_SM, SPACE_XS),
                                        |ui| {
                                            ui.label(
                                                egui::RichText::new(format!("{:02}", idx + 1))
                                                    .size(12.0)
                                                    .monospace()
                                                    .color(text_muted()),
                                            );
                                            ui.label(
                                                egui::RichText::new(&plugin.name)
                                                    .size(13.5)
                                                    .strong()
                                                    .color(text_primary()),
                                            );
                                            stamp_tag(
                                                ui,
                                                plugin.kind.badge(),
                                                if plugin.enabled {
                                                    status_active()
                                                } else {
                                                    text_secondary()
                                                },
                                            );
                                            if let Some(rt) = plugin.dsp_runtime {
                                                let rt_lbl = match rt {
                                                    DspRuntime::Graph => "GRAPH",
                                                    DspRuntime::Native => "NATIVE",
                                                };
                                                stamp_tag(ui, rt_lbl, text_muted());
                                            }
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "v{} · {}",
                                                    plugin.version, plugin.author
                                                ))
                                                .size(12.0)
                                                .monospace()
                                                .color(text_muted()),
                                            );
                                        },
                                    );

                                    if !plugin.description.is_empty() {
                                        ui.add_space(4.0);
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&plugin.description)
                                                    .size(12.0)
                                                    .color(text_secondary()),
                                            )
                                            .wrap(),
                                        );
                                    }

                                    ui.add_space(6.0);
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&plugin.capabilities_summary)
                                                .size(12.0)
                                                .color(text_muted()),
                                        )
                                        .wrap(),
                                    );

                                    if plugin.requires_consent && !plugin.consent_ok {
                                        ui.add_space(6.0);
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(
                                                    "Confirmation required before this plugin can run (uses native code, commands, or webhooks).",
                                                )
                                                .size(12.0)
                                                .color(status_warn()),
                                            )
                                            .wrap(),
                                        );
                                    }

                                    if let Some(ref err) = plugin.error {
                                        ui.add_space(6.0);
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(format!("Error · {}", err))
                                                    .size(12.0)
                                                    .color(status_danger()),
                                            )
                                            .wrap(),
                                        );
                                    }

                                    ui.add_space(SPACE_SM);

                                    // Plugin controls row
                                    flow_row(
                                        ui,
                                        CONTROL_H_COMPACT,
                                        egui::vec2(SPACE_SM, SPACE_XS),
                                        |ui| {
                                            let toggle_lbl = if plugin.enabled {
                                                "Active"
                                            } else if plugin.requires_consent && !plugin.consent_ok
                                            {
                                                "Review & Enable"
                                            } else {
                                                "Bypassed"
                                            };
                                            if ui
                                                .add_enabled_ui(!is_err, |ui| {
                                                    toggle_chip(
                                                        ui,
                                                        toggle_lbl,
                                                        plugin.enabled,
                                                        status_active(),
                                                    )
                                                })
                                                .inner
                                                .clicked()
                                            {
                                                if plugin.enabled {
                                                    self.config.plugins.set_enabled(&plugin.id, false);
                                                    config_changed = true;
                                                    reload_audio = true;
                                                } else if plugin.requires_consent && !plugin.consent_ok
                                                {
                                                    self.pending_plugin_consent =
                                                        Some(PendingPluginConsent {
                                                            plugin_id: plugin.id.clone(),
                                                            plugin_name: plugin.name.clone(),
                                                            explanation: plugin
                                                                .consent_explanation
                                                                .clone(),
                                                            fingerprint: plugin
                                                                .capability_fingerprint
                                                                .clone(),
                                                        });
                                                } else {
                                                    self.config
                                                        .plugins
                                                        .set_enabled(&plugin.id, true);
                                                    config_changed = true;
                                                    reload_audio = true;
                                                }
                                            }
                                            if idx > 0
                                                && ghost_button(ui, "↑ UP", None)
                                                    .on_hover_text("Move earlier in signal chain")
                                                    .clicked()
                                            {
                                                move_req = Some((plugin.id.clone(), -1));
                                            }
                                            if idx + 1 < total
                                                && ghost_button(ui, "↓ DOWN", None)
                                                    .on_hover_text("Move later in signal chain")
                                                    .clicked()
                                            {
                                                move_req = Some((plugin.id.clone(), 1));
                                            }
                                            if !plugin.parameters.is_empty()
                                                && ghost_button(ui, "RESET", None)
                                                    .on_hover_text("Reset parameters to defaults")
                                                    .clicked()
                                            {
                                                reset_id = Some(plugin.id.clone());
                                            }
                                            if ghost_button(ui, "REMOVE", Some(status_danger()))
                                                .on_hover_text("Delete plugin folder from disk")
                                                .clicked()
                                            {
                                                delete_id = Some(plugin.id.clone());
                                            }
                                        },
                                    );

                                    // Parameter sliders
                                    if !plugin.parameters.is_empty() && !is_err {
                                        ui.add_space(SPACE_SM);
                                        h_hairline(ui, border_subtle());
                                        ui.add_space(SPACE_SM);
                                        for param in &plugin.parameters {
                                            let mut val = param.value;
                                            let suffix = if param.unit.is_empty() {
                                                String::new()
                                            } else {
                                                format!(" {}", param.unit)
                                            };
                                            settings_row(ui, 136.0, &param.label.to_uppercase(), |ui| {
                                                let mut slider = egui::Slider::new(
                                                    &mut val,
                                                    param.min..=param.max,
                                                )
                                                .suffix(suffix);
                                                if param.step > 0.0 {
                                                    slider = slider.step_by(param.step as f64);
                                                }
                                                if ui.add(slider).changed() {
                                                    self.config.plugins.set_param(
                                                        &plugin.id,
                                                        &param.id,
                                                        val,
                                                    );
                                                    config_changed = true;
                                                }
                                            });
                                            ui.add_space(SPACE_XS);
                                        }
                                    }
                                });

                            if idx + 1 < total {
                                ui.add_space(SPACE_MD);
                            }
                        }
                    }
                });

                ui.add_space(SPACE_LG);

                // ── 03 / Hook Log & Authoring Quick-Spec ──
                swiss_module(ui, "03", "EXTENSION HOOK LOG & AUTHORING SPEC", |ui| {
                    if !snap.hook_logs.is_empty() {
                        styled_sub_group(ui).fill(bg_well()).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(swiss_kicker("RECENT EXTENSION ACTIVITY", text_muted()));
                            ui.add_space(4.0);
                            for line in snap.hook_logs.iter().rev().take(8) {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(line)
                                            .size(12.0)
                                            .monospace()
                                            .color(text_secondary()),
                                    )
                                    .wrap(),
                                );
                            }
                        });
                        ui.add_space(SPACE_SM);
                    }

                    if ghost_button(
                        ui,
                        if self.show_plugin_author_spec {
                            "▾ HIDE AUTHORING SPEC"
                        } else {
                            "▸ Show Plugin Developer Guide"
                        },
                        None,
                    )
                    .clicked()
                    {
                        self.show_plugin_author_spec = !self.show_plugin_author_spec;
                    }

                    if self.show_plugin_author_spec {
                        ui.add_space(SPACE_SM);
                        styled_sub_group(ui).fill(bg_well()).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let spec_txt = format!(
                                "PLUGINS DIR: {}\n\n\
                                 DSP GRAPH OPS: gain, biquad (low_pass/high_pass/band_pass/notch/peaking/low_shelf/high_shelf), tube_saturate, tape_saturate, stereo_width, compressor, delay, dc_block, dry_wet\n\n\
                                 NATIVE C-ABI (API v1, runtime: \"native\", entry: \"my_fx.dll\" / \"libmy_fx.so\"):\n\
                                 • extern \"C\" fn sonora_dsp_api_version() -> u32  // returns 1\n\
                                 • extern \"C\" fn sonora_dsp_create(sample_rate: u32, channels: u16) -> *mut c_void\n\
                                 • extern \"C\" fn sonora_dsp_set_param(ctx: *mut c_void, index: u32, value: f32)\n\
                                 • extern \"C\" fn sonora_dsp_process(ctx: *mut c_void, interleaved: *mut f32, frames: u32, channels: u16)\n\
                                 • extern \"C\" fn sonora_dsp_reset(ctx: *mut c_void)\n\
                                 • extern \"C\" fn sonora_dsp_destroy(ctx: *mut c_void)\n\n\
                                 EXTENSION HOOKS: lyrics_provider (url_template with {{artist}}/{{title}}/{{album}}), hooks.now_playing_file, hooks.webhook_url, hooks.command, metadata_rules",
                                snap.plugins_dir
                            );
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(spec_txt)
                                        .size(12.0)
                                        .monospace()
                                        .color(text_secondary()),
                                )
                                .wrap(),
                            );
                        });
                    }
                });

                ui.add_space(SPACE_MD);
            });

        apply_scroll_fade_masks(ui, &scroll_out);
        self.plugins_snapshot = Some(snap);

        let mut invalidate_snapshot = config_changed || reload_audio;
        if do_reload {
            self.plugin_registry.reload();
            self.engine.send(AudioCommand::ReloadPlugins);
            invalidate_snapshot = true;
            self.show_toast(
                format!("RELOADED {} PLUGIN(S)", self.plugin_registry.plugins().len()),
                false,
            );
        }
        if do_install_pack {
            let n = self.plugin_registry.install_starter_plugins();
            self.engine.send(AudioCommand::ReloadPlugins);
            invalidate_snapshot = true;
            self.show_toast(
                if n > 0 {
                    format!("INSTALLED {} STUDIO PACK PLUGIN(S)", n)
                } else {
                    "STUDIO PACK ALREADY INSTALLED".into()
                },
                false,
            );
        }
        if do_import_json {
            self.import_plugin_json_dialog();
            invalidate_snapshot = true;
        }
        if do_import_folder {
            self.import_plugin_folder_dialog();
            invalidate_snapshot = true;
        }
        if do_open_folder {
            self.open_plugins_folder();
        }
        if do_scaffold {
            let name = self.new_plugin_name_buf.trim().to_string();
            match self
                .plugin_registry
                .scaffold_new_plugin(&name, self.new_plugin_kind)
            {
                Ok(folder) => {
                    self.new_plugin_name_buf.clear();
                    self.engine.send(AudioCommand::ReloadPlugins);
                    invalidate_snapshot = true;
                    self.show_toast(
                        format!("CREATED TEMPLATE · {}", folder.display()),
                        false,
                    );
                }
                Err(err) => self.show_toast(format!("CREATE FAILED · {}", err), true),
            }
        }
        if let Some((pid, dir)) = move_req {
            self.config.plugins.move_plugin(&pid, dir);
            config_changed = true;
            reload_audio = true;
            invalidate_snapshot = true;
        }
        if let Some(pid) = reset_id {
            self.config.plugins.reset_params(&pid);
            config_changed = true;
            invalidate_snapshot = true;
            self.show_toast("PLUGIN PARAMETERS RESET", false);
        }
        if let Some(pid) = delete_id {
            match self.plugin_registry.delete_plugin(&pid) {
                Ok(()) => {
                    self.config.plugins.remove_plugin(&pid);
                    config_changed = true;
                    reload_audio = true;
                    invalidate_snapshot = true;
                    self.show_toast("PLUGIN REMOVED", false);
                }
                Err(err) => self.show_toast(format!("REMOVE FAILED · {}", err), true),
            }
        }
        if config_changed {
            self.push_config();
        }
        if reload_audio {
            self.engine.send(AudioCommand::ReloadPlugins);
        }
        if invalidate_snapshot {
            self.plugins_snapshot_dirty = true;
        }
    }

    fn render_bottom_transport(&mut self, ctx: &egui::Context) {
        let screen_w = ctx.screen_rect().width();
        let compact = screen_w < 1040.0;
        let side_margin: i8 = if screen_w > 1280.0 { 36 } else { 14 };

        // Variant D: Floating Minimal Hardware Command Dock over generous Atelier R1 chassis margins
        egui::TopBottomPanel::bottom("transport_deck")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(bg_chassis())
                    .inner_margin(egui::Margin {
                        left: side_margin,
                        right: side_margin,
                        top: 10,
                        bottom: 14,
                    })
                    .stroke(egui::Stroke::NONE),
            )
            .show(ctx, |ui| {
                let shadow_alpha = if atelier_is_dark() { 110 } else { 22 };
                egui::Frame::new()
                    .fill(bg_card())
                    .corner_radius(egui::CornerRadius::same(12))
                    .stroke(egui::Stroke::new(1.0_f32, border_strong()))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 4],
                        blur: 16,
                        spread: 0,
                        color: egui::Color32::from_rgba_unmultiplied(12, 12, 10, shadow_alpha),
                    })
                    .inner_margin(egui::Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        let dock_h = 38.0_f32;
                        ui.allocate_ui_with_layout(
                            egui::vec2(ui.available_width(), dock_h),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;

                            // Left Cluster: Prev | Vermilion Circular Play/Pause | Next | Stop | Shuffle | Repeat
                            let prev_tip = self
                                .config
                                .hotkeys
                                .tooltip_with_hotkey("Previous Track", HotkeyAction::PrevTrack);
                            if icon_button(
                                ui,
                                UiIcon::Prev,
                                CONTROL_H_STD,
                                false,
                                None,
                                &prev_tip,
                                "Previous track",
                            )
                            .clicked()
                            {
                                self.play_prev();
                            }

                            let playing = self.status.state == PlaybackState::Playing;
                            let play_tip = self
                                .config
                                .hotkeys
                                .tooltip_with_hotkey("Play / Pause", HotkeyAction::PlayPause);
                            if primary_play_button(ui, playing, &play_tip).clicked() {
                                self.toggle_play_pause();
                            }

                            let next_tip = self
                                .config
                                .hotkeys
                                .tooltip_with_hotkey("Next Track", HotkeyAction::NextTrack);
                            if icon_button(
                                ui,
                                UiIcon::Next,
                                CONTROL_H_STD,
                                false,
                                None,
                                &next_tip,
                                "Next track",
                            )
                            .clicked()
                            {
                                self.play_next(true);
                            }

                            let stop_tip = self
                                .config
                                .hotkeys
                                .tooltip_with_hotkey("Stop Playback", HotkeyAction::Stop);
                            if icon_button(
                                ui,
                                UiIcon::Stop,
                                CONTROL_H_STD,
                                false,
                                None,
                                &stop_tip,
                                "Stop playback",
                            )
                            .clicked()
                            {
                                self.engine.send(AudioCommand::Stop);
                            }

                            let shuf_tip = self.config.hotkeys.tooltip_with_hotkey(
                                "Shuffle (Non-Repeating Deck)",
                                HotkeyAction::ToggleShuffle,
                            );
                            if icon_button(
                                ui,
                                UiIcon::Shuffle,
                                CONTROL_H_STD,
                                self.config.shuffle,
                                Some(status_warn()),
                                &shuf_tip,
                                "Toggle shuffle",
                            )
                            .clicked()
                            {
                                self.toggle_shuffle(false);
                            }

                            let (rep_icon, rep_active, rep_accent, rep_desc) =
                                match self.config.repeat_mode {
                                    RepeatMode::Off => (
                                        UiIcon::Repeat,
                                        false,
                                        status_warn(),
                                        "Repeat: Off (click to cycle)",
                                    ),
                                    RepeatMode::One => (
                                        UiIcon::Repeat,
                                        true,
                                        status_warn(),
                                        "Repeat: Loop Track",
                                    ),
                                    RepeatMode::Once => (
                                        UiIcon::RepeatOnce,
                                        true,
                                        accent_signal(),
                                        "Repeat: 1 Time (plays once more, then turns off)",
                                    ),
                                };
                            let rep_tip = self
                                .config
                                .hotkeys
                                .tooltip_with_hotkey(rep_desc, HotkeyAction::CycleRepeat);
                            if icon_button(
                                ui,
                                rep_icon,
                                CONTROL_H_STD,
                                rep_active,
                                Some(rep_accent),
                                &rep_tip,
                                rep_desc,
                            )
                            .clicked()
                            {
                                self.cycle_repeat_mode(false);
                            }

                            ui.add_space(6.0);

                            // Center: Precision Seek Rail with Vermilion Circular Playhead Pip
                            let pos = if self.seeking {
                                self.seek_preview
                            } else {
                                self.status.position
                            };
                            let dur = self.status.duration.max(0.0);

                            let (pos_rect, _) = ui.allocate_exact_size(
                                egui::vec2(50.0, CONTROL_H_STD),
                                egui::Sense::hover(),
                            );
                            ui.painter().text(
                                egui::pos2(pos_rect.right(), pos_rect.center().y),
                                egui::Align2::RIGHT_CENTER,
                                format_time(pos),
                                egui::FontId::monospace(12.0),
                                text_primary(),
                            );

                            let right_reserve = if compact { 264.0 } else { 356.0 };
                            let rail_w = (ui.available_width() - right_reserve).max(90.0);
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(rail_w, 26.0),
                                egui::Sense::click_and_drag(),
                            );
                            let hovered = resp.hovered();
                            if hovered || resp.dragged() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }

                            let frac = if dur > 0.0 {
                                (pos / dur).clamp(0.0, 1.0) as f32
                            } else {
                                0.0
                            };
                            let cy = rect.center().y;
                            let p = ui.painter();

                            p.line_segment(
                                [egui::pos2(rect.left(), cy), egui::pos2(rect.right(), cy)],
                                egui::Stroke::new(2.5_f32, border_subtle()),
                            );
                            let head_x = rect.left() + rect.width() * frac;
                            if frac > 0.0 {
                                p.line_segment(
                                    [egui::pos2(rect.left(), cy), egui::pos2(head_x, cy)],
                                    egui::Stroke::new(2.5_f32, text_primary()),
                                );
                            }
                            if let Some(hpos) = resp.hover_pos() {
                                if dur > 0.0 && !resp.dragged() {
                                    let h_frac =
                                        ((hpos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
                                    let hx = rect.left() + rect.width() * h_frac;
                                    p.line_segment(
                                        [egui::pos2(hx, cy - 5.0), egui::pos2(hx, cy + 5.0)],
                                        egui::Stroke::new(1.0_f32, text_muted()),
                                    );
                                }
                            }
                            let pip_r = if hovered || resp.dragged() { 6.5 } else { 5.5 };
                            p.circle_filled(egui::pos2(head_x, cy), pip_r, accent_signal());

                            if let Some(pointer) = resp.interact_pointer_pos() {
                                let new_frac =
                                    ((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0)
                                        as f64;
                                let target_sec = new_frac * dur;
                                if resp.dragged() {
                                    self.seeking = true;
                                    self.seek_preview = target_sec;
                                } else if resp.clicked() && dur > 0.0 {
                                    self.lyrics_force_scroll = true;
                                    self.engine.send(AudioCommand::Seek(target_sec));
                                }
                            }
                            if resp.drag_stopped() {
                                self.seeking = false;
                                if dur > 0.0 {
                                    self.lyrics_force_scroll = true;
                                    self.engine.send(AudioCommand::Seek(self.seek_preview));
                                }
                            }
                            if let Some(hpos) = resp.hover_pos() {
                                if dur > 0.0 {
                                    let h_frac =
                                        ((hpos.x - rect.left()) / rect.width()).clamp(0.0, 1.0)
                                            as f64;
                                    resp.on_hover_text(format!(
                                        "Seek to {}",
                                        format_time(h_frac * dur)
                                    ));
                                }
                            }

                            let (dur_rect, _) = ui.allocate_exact_size(
                                egui::vec2(50.0, CONTROL_H_STD),
                                egui::Sense::hover(),
                            );
                            ui.painter().text(
                                egui::pos2(dur_rect.left(), dur_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                format_time(dur),
                                egui::FontId::monospace(12.0),
                                text_secondary(),
                            );

                            ui.add_space(6.0);

                            // Right Cluster: Mute | Linear Volume Slider | dB | Auto-Vol | DSP Pill
                            let vol_icon = if self.muted || self.config.volume <= 0.001 {
                                UiIcon::VolumeMuted
                            } else if self.config.volume < 0.45 {
                                UiIcon::VolumeLow
                            } else {
                                UiIcon::VolumeHigh
                            };
                            let mute_tip = self
                                .config
                                .hotkeys
                                .tooltip_with_hotkey("Mute / Unmute", HotkeyAction::ToggleMute);
                            if icon_button(
                                ui,
                                vol_icon,
                                CONTROL_H_STD,
                                self.muted,
                                Some(status_danger()),
                                &mute_tip,
                                "Toggle mute",
                            )
                            .clicked()
                            {
                                self.toggle_mute(false);
                            }

                            let vol_w = if compact { 68.0 } else { 88.0 };
                            let vol_enabled = !self.status.is_dop;
                            let (vrect, vresp) = ui.allocate_exact_size(
                                egui::vec2(vol_w, 24.0),
                                if vol_enabled {
                                    egui::Sense::click_and_drag()
                                } else {
                                    egui::Sense::hover()
                                },
                            );
                            if vol_enabled && (vresp.hovered() || vresp.dragged()) {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            let vcy = vrect.center().y;
                            let vp = ui.painter();
                            let vfrac = if self.muted {
                                0.0
                            } else {
                                self.config.volume.clamp(0.0, 1.0)
                            };
                            vp.line_segment(
                                [egui::pos2(vrect.left(), vcy), egui::pos2(vrect.right(), vcy)],
                                egui::Stroke::new(2.0_f32, border_subtle()),
                            );
                            let vx = vrect.left() + vrect.width() * vfrac;
                            if vfrac > 0.0 {
                                vp.line_segment(
                                    [egui::pos2(vrect.left(), vcy), egui::pos2(vx, vcy)],
                                    egui::Stroke::new(
                                        2.0_f32,
                                        if vol_enabled { text_primary() } else { text_muted() },
                                    ),
                                );
                            }
                            vp.circle_filled(
                                egui::pos2(vx, vcy),
                                if vresp.hovered() || vresp.dragged() { 5.5 } else { 4.5 },
                                if vol_enabled { text_primary() } else { text_muted() },
                            );

                            if vol_enabled {
                                let mut vol_changed = false;
                                if let Some(ptr) = vresp.interact_pointer_pos() {
                                    if vresp.clicked() || vresp.dragged() {
                                        self.config.volume = ((ptr.x - vrect.left())
                                            / vrect.width())
                                        .clamp(0.0, 1.0);
                                        vol_changed = true;
                                    }
                                }
                                if vresp.hovered() {
                                    let wheel = ui.input(|i| i.smooth_scroll_delta.y);
                                    if wheel.abs() > 0.5 {
                                        self.config.volume = (self.config.volume
                                            + wheel.signum() * 0.03)
                                            .clamp(0.0, 1.0);
                                        vol_changed = true;
                                    }
                                }
                                if vol_changed {
                                    self.muted = false;
                                    self.engine.send(AudioCommand::SetMuted(false));
                                    self.engine
                                        .send(AudioCommand::SetVolume(self.config.volume));
                                    self.config.save();
                                }
                            }

                            let vol_text = if self.status.is_dop {
                                "DoP 0.0".to_string()
                            } else if self.muted || self.config.volume <= 0.001 {
                                "-∞ dB".to_string()
                            } else {
                                let db = 20.0 * self.config.volume.log10();
                                format!("{:+.1} dB", db)
                            };
                            let (vol_rect, _) = ui.allocate_exact_size(
                                egui::vec2(60.0, CONTROL_H_STD),
                                egui::Sense::hover(),
                            );
                            ui.painter().text(
                                egui::pos2(vol_rect.right(), vol_rect.center().y),
                                egui::Align2::RIGHT_CENTER,
                                vol_text,
                                egui::FontId::monospace(12.0),
                                text_primary(),
                            );

                            // Unified DSP / Engine Status Pill (click opens Upsampler tab)
                            let dsp_active = self.config.upsample_mode != UpsampleMode::Bypass
                                || self.config.eq.enabled
                                || self.config.auto_volume.mode != AutoVolumeMode::Off
                                || !self
                                    .plugin_registry
                                    .active_dsp_names(&self.config.plugins)
                                    .is_empty();
                            let dsp_lbl = if self.status.is_dop {
                                "DoP 1.1"
                            } else if self.status.rate_clamped {
                                "CLAMPED"
                            } else if self.status.is_exclusive && dsp_active {
                                "EXCL · DSP"
                            } else if self.status.is_exclusive {
                                "EXCL · DIRECT"
                            } else if dsp_active {
                                "DSP ON"
                            } else {
                                "DIRECT"
                            };
                            if !compact {
                                let pill = egui::Frame::new()
                                    .fill(bg_chassis())
                                    .corner_radius(egui::CornerRadius::same(6))
                                    .stroke(egui::Stroke::new(1.0_f32, border_strong()))
                                    .inner_margin(egui::Margin::symmetric(9, 6));
                                let resp = pill
                                    .show(ui, |ui| {
                                        ui.spacing_mut().interact_size.y = 20.0;
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            let (dr, _) = ui.allocate_exact_size(
                                                egui::vec2(7.0, 7.0),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().circle_filled(
                                                dr.center(),
                                                3.2,
                                                if self.status.rate_clamped {
                                                    status_warn()
                                                } else if self.status.is_exclusive {
                                                    accent_signal()
                                                } else if dsp_active || self.status.is_dop {
                                                    status_active()
                                                } else {
                                                    text_muted()
                                                },
                                            );
                                            ui.label(
                                                egui::RichText::new(dsp_lbl)
                                                    .size(12.0)
                                                    .monospace()
                                                    .strong()
                                                    .color(text_primary()),
                                            );
                                        });
                                    })
                                    .response
                                    .interact(egui::Sense::click())
                                    .on_hover_text("Open Audio Engine & Upsampler");
                                if resp.hovered() {
                                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if resp.clicked() {
                                    self.active_tab = CenterTab::UpsamplerDsd;
                                }
                            }
                        });
                    });
            });
    }

    // ── Precision Painted Instruments (P2.4) ─────────────────────────────────

    fn paint_spectrum_analyzer(&self, ui: &mut egui::Ui, height: f32) {
        let width = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
        let p = ui.painter_at(rect);

        let grid_col = border_subtle();
        let axis_col = text_muted();

        p.rect_filled(rect, egui::CornerRadius::same(RADIUS_CONTROL), bg_well());
        p.rect_stroke(
            rect,
            egui::CornerRadius::same(RADIUS_CONTROL),
            egui::Stroke::new(1.0_f32, border_subtle()),
            egui::StrokeKind::Inside,
        );

        if self.status.is_dop {
            let c = rect.center();
            p.circle_filled(egui::pos2(c.x, c.y - 26.0), 4.0, accent_signal());
            p.text(
                egui::pos2(c.x, c.y - 8.0),
                egui::Align2::CENTER_CENTER,
                "DIRECT DSD · DoP v1.1 BIT-EXACT PASSTHROUGH",
                egui::FontId::monospace(12.0),
                text_primary(),
            );
            let spec = format!(
                "{} · {} · {} · {}CH",
                self.status.output_backend_label,
                format_rate(self.status.output_sample_rate),
                self.status.output_format_label,
                self.status.output_channels
            );
            p.text(
                egui::pos2(c.x, c.y + 12.0),
                egui::Align2::CENTER_CENTER,
                spec,
                egui::FontId::monospace(12.0),
                status_active(),
            );
            p.text(
                egui::pos2(c.x, c.y + 30.0),
                egui::Align2::CENTER_CENTER,
                "Software DSP, EQ, Volume & FFT Bypassed for Bit-Exact Hardware DSD Lock",
                egui::FontId::proportional(12.0),
                text_muted(),
            );
            return;
        }

        let left_gutter = 42.0_f32;
        let top_pad = 22.0_f32;
        let bot_pad = 22.0_f32;
        let right_pad = 12.0_f32;
        let plot = egui::Rect::from_min_max(
            egui::pos2(rect.left() + left_gutter, rect.top() + top_pad),
            egui::pos2(rect.right() - right_pad, rect.bottom() - bot_pad),
        );
        let max_h = plot.height().max(12.0);

        // Calibrated dBFS axis + horizontal grid (12px minimum)
        p.text(
            egui::pos2(plot.left() - 6.0, rect.top() + 4.0),
            egui::Align2::RIGHT_TOP,
            "dBFS",
            egui::FontId::monospace(12.0),
            axis_col,
        );
        let db_ticks: [i32; 4] = [0, -20, -40, -60];
        for (i, &db) in db_ticks.iter().enumerate() {
            let frac = i as f32 / (db_ticks.len() - 1) as f32;
            let y = plot.top() + frac * max_h;
            p.line_segment(
                [egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)],
                egui::Stroke::new(1.0_f32, grid_col),
            );
            if matches!(db, 0 | -30 | -60) || i == 0 || i == 3 {
                p.text(
                    egui::pos2(plot.left() - 6.0, y),
                    egui::Align2::RIGHT_CENTER,
                    format!("{}", db),
                    egui::FontId::monospace(12.0),
                    axis_col,
                );
            }
        }

        let bar_slot = (plot.width() / SPECTRUM_BANDS as f32).max(2.0);
        let hovered_band = resp.hover_pos().and_then(|pos| {
            if plot.contains(pos) {
                let idx = ((pos.x - plot.left()) / bar_slot).floor() as isize;
                if idx >= 0 && (idx as usize) < SPECTRUM_BANDS {
                    Some(idx as usize)
                } else {
                    None
                }
            } else {
                None
            }
        });

        // Ink Curve spectrum trace with subtle vermilion fill wash & peak-hold ticks
        let mut pts = Vec::with_capacity(SPECTRUM_BANDS);
        for (i, &band_val) in self.spectrum.bands.iter().enumerate() {
            let x = plot.left() + plot.width() * (i as f32 / (SPECTRUM_BANDS - 1) as f32);
            let y = plot.bottom() - band_val.clamp(0.0, 1.0) * max_h;
            pts.push(egui::pos2(x, y));
        }
        let wash = egui::Color32::from_rgba_unmultiplied(
            accent_signal().r(),
            accent_signal().g(),
            accent_signal().b(),
            if atelier_is_dark() { 54 } else { 38 },
        );
        for seg in pts.windows(2) {
            let a = seg[0];
            let b = seg[1];
            p.add(egui::Shape::convex_polygon(
                vec![
                    a,
                    b,
                    egui::pos2(b.x, plot.bottom()),
                    egui::pos2(a.x, plot.bottom()),
                ],
                wash,
                egui::Stroke::NONE,
            ));
        }
        p.add(egui::Shape::line(
            pts,
            egui::Stroke::new(1.8_f32, text_primary()),
        ));
        for i in (0..SPECTRUM_BANDS).step_by(2) {
            let pk = self.spectrum.peaks[i].clamp(0.0, 1.0);
            if pk > 0.02 {
                let x = plot.left() + plot.width() * (i as f32 / (SPECTRUM_BANDS - 1) as f32);
                let py = (plot.bottom() - pk * max_h).clamp(plot.top(), plot.bottom());
                p.rect_filled(
                    egui::Rect::from_center_size(egui::pos2(x, py), egui::vec2(3.5, 2.0)),
                    egui::CornerRadius::ZERO,
                    accent_signal(),
                );
            }
        }

        // Exact logarithmic frequency axis ticks
        let freq_ticks: [(f32, &str); 6] = [
            (30.0, "30Hz"),
            (100.0, "100Hz"),
            (300.0, "300Hz"),
            (1_000.0, "1kHz"),
            (5_000.0, "5kHz"),
            (20_000.0, "20kHz"),
        ];
        for (hz, lbl) in freq_ticks {
            let frac = self.spectrum.freq_to_norm(hz);
            let tx =
                (plot.left() + plot.width() * frac).clamp(plot.left() + 14.0, plot.right() - 18.0);
            p.text(
                egui::pos2(tx, rect.bottom() - 4.0),
                egui::Align2::CENTER_BOTTOM,
                lbl,
                egui::FontId::monospace(12.0),
                axis_col,
            );
        }

        let spectrum_standby = self.status.state != PlaybackState::Playing
            && self.spectrum.bands.iter().all(|&v| v <= 0.005)
            && self.spectrum.peaks.iter().all(|&v| v <= 0.02);

        if spectrum_standby {
            let cap_galley = p.layout_no_wrap(
                "Standby · Press Play for live spectrum".to_string(),
                egui::FontId::proportional(12.0),
                text_muted(),
            );
            let pill_size = cap_galley.size() + egui::vec2(26.0, 10.0);
            let pill_rect = egui::Rect::from_center_size(plot.center(), pill_size);
            p.rect_filled(
                pill_rect,
                egui::CornerRadius::same(4),
                bg_card(),
            );
            p.rect_stroke(
                pill_rect,
                egui::CornerRadius::same(4),
                egui::Stroke::new(1.0_f32, border_subtle()),
                egui::StrokeKind::Inside,
            );
            p.circle_filled(
                egui::pos2(pill_rect.left() + 10.0, pill_rect.center().y),
                2.5,
                text_muted(),
            );
            p.galley(
                egui::pos2(
                    pill_rect.left() + 18.0,
                    pill_rect.center().y - cap_galley.size().y * 0.5,
                ),
                cap_galley,
                text_muted(),
            );
        }

        if let Some(band) = hovered_band {
            let hz = self.spectrum.band_center_hz(band);
            let hz_str = if hz >= 1000.0 {
                format!("{:.2} kHz", hz / 1000.0)
            } else {
                format!("{:.0} Hz", hz)
            };
            let db = self.spectrum.band_db(band);
            let pk_db = self.spectrum.peak_db(band);
            let readout = format!("{} · {:+.1} dBFS (PK {:+.1})", hz_str, db, pk_db);
            p.text(
                egui::pos2(rect.right() - 10.0, rect.top() + 4.0),
                egui::Align2::RIGHT_TOP,
                readout,
                egui::FontId::monospace(12.0),
                text_primary(),
            );
        }
    }

    fn paint_horizontal_channel_meters(
        &self,
        ui: &mut egui::Ui,
        ch_count: usize,
        labels: &[String],
    ) {
        let meters_idle = self.status.state != PlaybackState::Playing
            && (0..ch_count).all(|ch| {
                self.smooth_peaks[ch] <= 1e-4
                    && self.smooth_rms[ch] <= 1e-4
                    && self.peak_hold[ch] <= 1e-4
            });

        ui.spacing_mut().item_spacing.y = 5.0;
        for ch in 0..ch_count {
            let lbl = labels
                .get(ch)
                .cloned()
                .unwrap_or_else(|| format!("CH{}", ch + 1));
            let peak = self.smooth_peaks[ch];
            let rms = self.smooth_rms[ch];
            let hold = self.peak_hold[ch];

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = SPACE_SM;
                ui.add_sized(
                    egui::vec2(34.0, 14.0),
                    egui::Label::new(
                        egui::RichText::new(format!("{:<4}", lbl))
                            .size(12.0)
                            .monospace()
                            .strong()
                            .color(text_secondary()),
                    ),
                );
                let meter_w = (ui.available_width() - 62.0).max(80.0);
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(meter_w, 10.0), egui::Sense::hover());
                let p = ui.painter_at(rect);
                p.rect_filled(rect, egui::CornerRadius::same(2), bg_well());
                p.rect_stroke(
                    rect,
                    egui::CornerRadius::same(2),
                    egui::Stroke::new(1.0_f32, border_subtle()),
                    egui::StrokeKind::Inside,
                );
                // Calibrated dB reference scale ticks (-48, -36, -24, -12, -6 dBFS)
                for &tick_db in &[-48.0_f32, -36.0, -24.0, -12.0, -6.0] {
                    let tx = rect.left() + 1.0 + (rect.width() - 2.0) * db_to_meter_norm(tick_db);
                    p.line_segment(
                        [
                            egui::pos2(tx, rect.top() + 1.0),
                            egui::pos2(tx, rect.bottom() - 1.0),
                        ],
                        egui::Stroke::new(1.0_f32, border_subtle()),
                    );
                }

                let peak_norm = db_to_meter_norm(linear_to_db(peak));
                let rms_norm = db_to_meter_norm(linear_to_db(rms));
                let hold_norm = db_to_meter_norm(linear_to_db(hold));

                if peak_norm > 0.005 {
                    let col = if peak_norm > 0.94 {
                        status_danger()
                    } else if peak_norm > 0.78 {
                        status_warn()
                    } else {
                        text_secondary()
                    };
                    p.rect_filled(
                        egui::Rect::from_min_max(
                            egui::pos2(rect.left() + 1.0, rect.top() + 1.0),
                            egui::pos2(
                                rect.left() + 1.0 + (rect.width() - 2.0) * peak_norm,
                                rect.bottom() - 1.0,
                            ),
                        ),
                        egui::CornerRadius::same(1),
                        col.linear_multiply(0.50),
                    );
                }

                if rms_norm > 0.005 {
                    p.rect_filled(
                        egui::Rect::from_min_max(
                            egui::pos2(rect.left() + 1.0, rect.top() + 2.0),
                            egui::pos2(
                                rect.left() + 1.0 + (rect.width() - 2.0) * rms_norm,
                                rect.bottom() - 2.0,
                            ),
                        ),
                        egui::CornerRadius::same(1),
                        status_active(),
                    );
                }

                if hold_norm > 0.01 {
                    let hx = rect.left() + 1.0 + (rect.width() - 2.0) * hold_norm;
                    p.line_segment(
                        [
                            egui::pos2(hx, rect.top() + 1.0),
                            egui::pos2(hx, rect.bottom() - 1.0),
                        ],
                        egui::Stroke::new(2.0_f32, text_primary()),
                    );
                }

                let db = linear_to_db(peak);
                ui.add_sized(
                    egui::vec2(48.0, 14.0),
                    egui::Label::new(
                        egui::RichText::new(if db <= -59.5 {
                            "  -∞ ".to_string()
                        } else {
                            format!("{:>4.0} dB", db)
                        })
                        .size(12.0)
                        .monospace()
                        .color(text_muted()),
                    ),
                );
            });
        }

        if meters_idle {
            ui.add_space(2.0);
            let w = ui.available_width();
            let (cap_rect, _) = ui.allocate_exact_size(egui::vec2(w, 16.0), egui::Sense::hover());
            let cp = ui.painter_at(cap_rect);
            cp.text(
                cap_rect.center(),
                egui::Align2::CENTER_CENTER,
                "IDLE · -∞ dBFS · STANDBY",
                egui::FontId::monospace(12.0),
                text_muted(),
            );
        }
    }

    fn render_delete_playlist_modal(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.pending_delete_playlist.clone() else {
            return;
        };

        let screen = ctx.screen_rect();
        let modal_w = (screen.width() - 48.0).clamp(340.0, 440.0);

        let mut cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut confirm = false;

        // Matte backdrop scrim — clicking outside cancels deletion
        egui::Area::new(egui::Id::new("delete_playlist_modal_scrim"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(
                    rect,
                    egui::CornerRadius::ZERO,
                    egui::Color32::from_rgba_unmultiplied(6, 6, 8, 192),
                );
                if resp.clicked() {
                    cancel = true;
                }
            });

        egui::Window::new("delete_playlist_modal")
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .min_width(modal_w)
            .max_width(modal_w)
            .frame(
                egui::Frame::new()
                    .fill(bg_card())
                    .stroke(egui::Stroke::new(1.0_f32, border_strong()))
                    .corner_radius(egui::CornerRadius::same(RADIUS_PANEL))
                    .inner_margin(egui::Margin::same(18)),
            )
            .show(ctx, |ui| {
                // Header
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_SM;
                    let (led, _) =
                        ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(led, egui::CornerRadius::same(2), status_danger());
                    ui.label(
                        egui::RichText::new("DELETE PLAYLIST")
                            .size(13.0)
                            .strong()
                            .color(text_primary()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ghost_button(ui, "✕", None)
                            .on_hover_text("Cancel (Esc)")
                            .clicked()
                        {
                            cancel = true;
                        }
                    });
                });

                ui.add_space(SPACE_SM);
                h_hairline(ui, border_subtle());
                ui.add_space(SPACE_MD);

                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!(
                            "Permanently delete \"{}\"?",
                            pending.playlist_name
                        ))
                        .size(13.0)
                        .strong()
                        .color(text_primary()),
                    )
                    .wrap(),
                );
                ui.add_space(SPACE_SM);

                let detail = if pending.track_count > 0 {
                    format!(
                        "This removes the playlist and its {} track entr{} from Sonora. Your local audio files on disk will not be deleted. This action cannot be undone.",
                        pending.track_count,
                        if pending.track_count == 1 { "y" } else { "ies" }
                    )
                } else {
                    "This permanently removes the empty playlist from Sonora. This action cannot be undone."
                        .to_string()
                };
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(detail)
                            .size(12.0)
                            .color(text_secondary()),
                    )
                    .wrap(),
                );

                ui.add_space(SPACE_LG);
                h_hairline(ui, border_subtle());
                ui.add_space(SPACE_MD);

                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = SPACE_SM;
                        let del_resp = ui.add(
                            egui::Button::new(
                                egui::RichText::new("DELETE PLAYLIST")
                                    .size(12.0)
                                    .monospace()
                                    .strong()
                                    .color(on_status_danger()),
                            )
                            .min_size(egui::vec2(0.0, CONTROL_H_COMPACT))
                            .fill(status_danger())
                            .stroke(egui::Stroke::new(1.0_f32, status_danger()))
                            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL)),
                        );
                        if del_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if del_resp.clicked() {
                            confirm = true;
                        }
                        if ghost_button(ui, "CANCEL", None).clicked() {
                            cancel = true;
                        }
                    });
                });
            });

        if confirm {
            self.pending_delete_playlist = None;
            if self.library.delete_playlist(&pending.playlist_id) {
                if self.playing_playlist_id.as_deref() == Some(pending.playlist_id.as_str()) {
                    self.playing_playlist_id = None;
                    self.current_index = None;
                }
                self.library.save();
                self.show_toast(
                    format!(
                        "DELETED PLAYLIST · {}",
                        pending.playlist_name.to_uppercase()
                    ),
                    false,
                );
            }
        } else if cancel {
            self.pending_delete_playlist = None;
        }
    }

    fn render_plugin_consent_modal(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.pending_plugin_consent.clone() else {
            return;
        };

        let screen = ctx.screen_rect();
        let modal_w = (screen.width() - 48.0).clamp(360.0, 480.0);
        let mut cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut confirm = false;

        egui::Area::new(egui::Id::new("plugin_consent_modal_scrim"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(
                    rect,
                    egui::CornerRadius::ZERO,
                    egui::Color32::from_rgba_unmultiplied(6, 6, 8, 192),
                );
                if resp.clicked() {
                    cancel = true;
                }
            });

        egui::Window::new("plugin_consent_modal")
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .min_width(modal_w)
            .max_width(modal_w)
            .frame(
                egui::Frame::new()
                    .fill(bg_card())
                    .stroke(egui::Stroke::new(1.0_f32, border_strong()))
                    .corner_radius(egui::CornerRadius::same(RADIUS_PANEL))
                    .inner_margin(egui::Margin::same(18)),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("ENABLE PLUGIN")
                        .size(13.0)
                        .strong()
                        .color(text_primary()),
                );
                ui.add_space(SPACE_SM);
                h_hairline(ui, border_subtle());
                ui.add_space(SPACE_MD);
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&pending.explanation)
                            .size(12.0)
                            .color(text_secondary()),
                    )
                    .wrap(),
                );
                ui.add_space(SPACE_LG);
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let enable_resp = ui.add(
                            egui::Button::new(
                                egui::RichText::new("Enable Plugin")
                                    .size(12.0)
                                    .strong()
                                    .color(on_accent_signal()),
                            )
                            .min_size(egui::vec2(0.0, CONTROL_H_COMPACT))
                            .fill(accent_signal())
                            .stroke(egui::Stroke::new(1.0_f32, accent_signal()))
                            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL)),
                        );
                        if enable_resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if enable_resp.clicked() {
                            confirm = true;
                        }
                        if ghost_button(ui, "Cancel", None).clicked() {
                            cancel = true;
                        }
                    });
                });
            });

        if confirm {
            self.config
                .plugins
                .record_consent(&pending.plugin_id, &pending.fingerprint);
            self.config.plugins.set_enabled(&pending.plugin_id, true);
            self.config.save();
            self.engine.send(AudioCommand::ReloadPlugins);
            self.plugins_snapshot_dirty = true;
            self.pending_plugin_consent = None;
            self.show_toast(
                format!("ENABLED PLUGIN · {}", pending.plugin_name.to_uppercase()),
                false,
            );
        } else if cancel {
            self.pending_plugin_consent = None;
        }
    }

    fn render_hotkeys_modal(&mut self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        let modal_w = (screen.width() - 48.0).clamp(620.0, 790.0);
        let modal_h = (screen.height() - 80.0).clamp(420.0, 660.0);

        let status = self.global_hotkeys.status();
        let recording = self.recording_hotkey;

        let mut close_modal = false;
        let mut reset_defaults = false;
        let mut hotkeys_changed = false;
        let mut start_record: Option<(HotkeyAction, HotkeyScope)> = None;
        let mut clear_slot: Option<(HotkeyAction, HotkeyScope)> = None;
        let mut quick_media: Option<(HotkeyAction, HotkeyScope, HotkeyCode)> = None;
        let mut cancel_record = false;

        // Full-viewport matte backdrop scrim — clicking outside closes the modal when not recording
        egui::Area::new(egui::Id::new("hotkeys_modal_scrim"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(
                    rect,
                    egui::CornerRadius::ZERO,
                    egui::Color32::from_rgba_unmultiplied(6, 6, 8, 192),
                );
                if resp.clicked() && recording.is_none() {
                    close_modal = true;
                }
            });

        egui::Window::new("hotkeys_modal")
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .fixed_size(egui::vec2(modal_w, modal_h))
            .frame(
                egui::Frame::new()
                    .fill(bg_card())
                    .stroke(egui::Stroke::new(1.0_f32, border_strong()))
                    .corner_radius(egui::CornerRadius::same(RADIUS_PANEL))
                    .inner_margin(egui::Margin::same(18)),
            )
            .show(ctx, |ui| {
                // ── Modal Header ──
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = SPACE_SM;
                    let (led, _) =
                        ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(led, egui::CornerRadius::same(2), accent_signal());
                    ui.label(
                        egui::RichText::new("HOTKEYS & SHORTCUTS")
                            .size(13.5)
                            .strong()
                            .color(text_primary()),
                    );

                    // Live Global Engine Status Stamp
                    let total_conflicts =
                        status.failed_actions.len() + status.failed_media_keys.len();
                    let (pill_txt, pill_col) = if !status.supported {
                        ("IN-APP ONLY".to_string(), text_muted())
                    } else if status.suspended {
                        ("RECORDING · PAUSED".to_string(), status_warn())
                    } else if total_conflicts > 0 {
                        (
                            format!(
                                "GLOBAL: {} ACTIVE · {} CONFLICT",
                                status.registered_actions.len() + status.active_media_keys,
                                total_conflicts
                            ),
                            status_danger(),
                        )
                    } else if self.config.hotkeys.global_enabled
                        || self.config.hotkeys.media_keys_enabled
                    {
                        (
                            format!(
                                "GLOBAL: {} ACTIVE",
                                status.registered_actions.len() + status.active_media_keys
                            ),
                            status_active(),
                        )
                    } else {
                        ("GLOBAL: OFF".to_string(), text_muted())
                    };
                    stamp_tag(ui, &pill_txt, pill_col);

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ghost_button(ui, "✕", None)
                            .on_hover_text("Close (Esc)")
                            .clicked()
                        {
                            close_modal = true;
                        }
                        if ghost_button(ui, "RESET DEFAULTS", None)
                            .on_hover_text("Restore all default in-app and global hotkeys")
                            .clicked()
                        {
                            reset_defaults = true;
                        }
                    });
                });

                ui.add_space(SPACE_SM);
                h_hairline(ui, border_subtle());
                ui.add_space(SPACE_SM);

                // ── Global Hotkeys & Hardware Media Keys Settings Strip ──
                styled_sub_group(ui).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(SPACE_MD, SPACE_XS);
                        if ui
                            .checkbox(
                                &mut self.config.hotkeys.global_enabled,
                                egui::RichText::new("Global System-Wide Hotkeys")
                                    .size(12.0)
                                    .color(text_primary()),
                            )
                            .on_hover_text(
                                "Control Sonora while minimized or using other apps/games",
                            )
                            .changed()
                        {
                            hotkeys_changed = true;
                        }

                        if ui
                            .checkbox(
                                &mut self.config.hotkeys.media_keys_enabled,
                                egui::RichText::new("Hardware Media Keys (Play · Next · Prev · Stop)")
                                    .size(12.0)
                                    .color(text_primary()),
                            )
                            .on_hover_text(
                                "Bind keyboard & headset dedicated media keys system-wide",
                            )
                            .changed()
                        {
                            hotkeys_changed = true;
                        }

                        if ui
                            .checkbox(
                                &mut self.config.hotkeys.show_toast_on_hotkey,
                                egui::RichText::new("Toast Feedback")
                                    .size(12.0)
                                    .color(text_secondary()),
                            )
                            .on_hover_text("Show status notification when toggling modes via hotkey")
                            .changed()
                        {
                            hotkeys_changed = true;
                        }
                    });

                    if !status.supported {
                        ui.add_space(SPACE_XS);
                        ui.label(
                            egui::RichText::new(
                                "System-wide global hotkeys are active on Windows builds; in-app shortcuts work everywhere.",
                            )
                            .size(12.0)
                            .color(text_muted()),
                        );
                    } else if !status.failed_actions.is_empty()
                        || !status.failed_media_keys.is_empty()
                    {
                        ui.add_space(SPACE_XS);
                        let mut parts: Vec<String> = status
                            .failed_actions
                            .iter()
                            .map(|(a, c)| format!("{} ({})", a.label(), c.compact_label()))
                            .collect();
                        for mk in &status.failed_media_keys {
                            parts.push(mk.label().to_string());
                        }
                        ui.label(
                            egui::RichText::new(format!(
                                "OS CONFLICT (CLAIMED BY ANOTHER APP): {}",
                                parts.join(" · ")
                            ))
                            .size(12.0)
                            .monospace()
                            .color(status_danger()),
                        );
                    }
                });

                // ── Active Key Recorder Banner ──
                if let Some((rec_action, rec_scope)) = recording {
                    ui.add_space(SPACE_SM);
                    egui::Frame::new()
                        .fill(bg_well())
                        .stroke(egui::Stroke::new(1.0_f32, accent_signal()))
                        .corner_radius(egui::CornerRadius::same(4))
                        .inner_margin(egui::Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                let scope_txt = match rec_scope {
                                    HotkeyScope::Local => "IN-APP",
                                    HotkeyScope::Global => "GLOBAL",
                                };
                                ui.label(
                                    egui::RichText::new(format!(
                                        "RECORDING {} · {}",
                                        scope_txt,
                                        rec_action.label().to_uppercase()
                                    ))
                                    .size(12.0)
                                    .monospace()
                                    .strong()
                                    .color(accent_signal()),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ghost_button(ui, "CANCEL (ESC)", None).clicked() {
                                            cancel_record = true;
                                        }
                                    },
                                );
                            });
                            ui.add_space(2.0);
                            ui.label(
                                egui::RichText::new(
                                    if rec_scope == HotkeyScope::Global {
                                        "Press a key combination (Ctrl/Alt/Shift + key, or F1–F12) · Backspace to unbind · Esc to cancel"
                                    } else {
                                        "Press any key or combination · Backspace to unbind · Esc to cancel"
                                    },
                                )
                                .size(12.0)
                                .color(text_secondary()),
                            );
                            if rec_scope == HotkeyScope::Global {
                                ui.add_space(SPACE_XS);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(swiss_kicker("OR PICK MEDIA KEY:", text_muted()));
                                    for code in [
                                        HotkeyCode::MediaPlayPause,
                                        HotkeyCode::MediaNextTrack,
                                        HotkeyCode::MediaPrevTrack,
                                        HotkeyCode::MediaStop,
                                    ] {
                                        if ghost_button(ui, code.label(), Some(status_warn())).clicked() {
                                            quick_media = Some((rec_action, rec_scope, code));
                                        }
                                    }
                                });
                            }
                        });
                }

                ui.add_space(SPACE_SM);

                // ── Table Column Header ──
                let col_action_w = (ui.available_width() - 372.0).max(165.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.allocate_ui_with_layout(
                        egui::vec2(col_action_w, 16.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.label(swiss_kicker("ACTION", text_muted()));
                        },
                    );
                    ui.allocate_ui_with_layout(
                        egui::vec2(162.0, 16.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.label(swiss_kicker("IN-APP SHORTCUT", text_muted()));
                        },
                    );
                    ui.allocate_ui_with_layout(
                        egui::vec2(196.0, 16.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.label(swiss_kicker("GLOBAL (SYSTEM-WIDE)", text_muted()));
                        },
                    );
                });
                ui.add_space(SPACE_XS);
                h_hairline(ui, border_subtle());

                // ── Scrollable Categorized Keymap Rows ──
                let scroll_h = (ui.available_height() - 46.0).max(160.0);
                egui::ScrollArea::vertical()
                    .id_salt("hotkeys_table_scroll")
                    .max_height(scroll_h)
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        for &cat in HotkeyCategory::ALL {
                            ui.add_space(SPACE_SM);
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(cat.index_label())
                                        .size(12.0)
                                        .monospace()
                                        .strong()
                                        .color(accent_signal()),
                                );
                                ui.label(swiss_kicker(cat.title(), text_secondary()));
                            });
                            ui.add_space(SPACE_XS);

                            for &action in HotkeyAction::ALL {
                                if action.category() != cat {
                                    continue;
                                }
                                let binding = self.config.hotkeys.binding(action);
                                let rec_local = recording == Some((action, HotkeyScope::Local));
                                let rec_global = recording == Some((action, HotkeyScope::Global));

                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;

                                    ui.allocate_ui_with_layout(
                                        egui::vec2(col_action_w, 26.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(action.label())
                                                        .size(12.0)
                                                        .color(text_primary()),
                                                )
                                                .truncate(),
                                            );
                                        },
                                    );

                                    // In-App keycap + clear
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(162.0, 26.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            let label = if rec_local {
                                                "PRESS KEY…".to_string()
                                            } else {
                                                binding
                                                    .local
                                                    .map(|c| c.display_label())
                                                    .unwrap_or_else(|| "—".to_string())
                                            };
                                            if hotkey_cap_button(
                                                ui,
                                                &label,
                                                130.0,
                                                rec_local,
                                                binding.local.is_some(),
                                                None,
                                            )
                                            .on_hover_text("Click to rebind in-app shortcut")
                                            .clicked()
                                            {
                                                if rec_local {
                                                    cancel_record = true;
                                                } else {
                                                    start_record =
                                                        Some((action, HotkeyScope::Local));
                                                }
                                            }
                                            if binding.local.is_some()
                                                && ghost_button(ui, "×", None)
                                                    .on_hover_text("Unbind in-app shortcut")
                                                    .clicked()
                                            {
                                                clear_slot = Some((action, HotkeyScope::Local));
                                            }
                                        },
                                    );

                                    // Global keycap + clear + live OS registration indicator
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(196.0, 26.0),
                                        egui::Layout::left_to_right(egui::Align::Center),
                                        |ui| {
                                            let label = if rec_global {
                                                "PRESS COMBO…".to_string()
                                            } else {
                                                binding
                                                    .global
                                                    .map(|c| c.display_label())
                                                    .unwrap_or_else(|| "—".to_string())
                                            };
                                            let glob_accent = if rec_global {
                                                Some(accent_signal())
                                            } else if !self.config.hotkeys.global_enabled
                                                || !status.supported
                                            {
                                                None
                                            } else if status.is_action_failed(action) {
                                                Some(status_danger())
                                            } else if status.is_action_registered(action) {
                                                Some(status_active())
                                            } else {
                                                None
                                            };
                                            let cap_tip = if !self.config.hotkeys.global_enabled {
                                                "Global hotkeys are paused above. Click to assign."
                                            } else if status.is_action_failed(action) {
                                                "Conflict: another Windows application has already registered this global hotkey. Click to rebind."
                                            } else if status.is_action_registered(action) {
                                                "Active system-wide global hotkey. Click to rebind."
                                            } else {
                                                "Click to assign a system-wide global hotkey"
                                            };
                                            if hotkey_cap_button(
                                                ui,
                                                &label,
                                                154.0,
                                                rec_global,
                                                binding.global.is_some(),
                                                glob_accent,
                                            )
                                            .on_hover_text(cap_tip)
                                            .clicked()
                                            {
                                                if rec_global {
                                                    cancel_record = true;
                                                } else {
                                                    start_record =
                                                        Some((action, HotkeyScope::Global));
                                                }
                                            }
                                            if binding.global.is_some()
                                                && ghost_button(ui, "×", None)
                                                    .on_hover_text("Unbind global shortcut")
                                                    .clicked()
                                            {
                                                clear_slot = Some((action, HotkeyScope::Global));
                                            }
                                        },
                                    );
                                });
                                h_hairline(ui, border_subtle());
                            }
                        }
                    });

                ui.add_space(SPACE_SM);
                h_hairline(ui, border_subtle());
                ui.add_space(SPACE_SM);

                // ── Footer ──
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(
                            "Click any keycap to rebind · Green accent = registered globally with OS",
                        )
                        .size(12.0)
                        .color(text_muted()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if primary_button(ui, "DONE").clicked() {
                            close_modal = true;
                        }
                    });
                });
            });

        // Apply deferred actions cleanly outside UI closures
        if cancel_record {
            self.stop_recording_hotkey();
        }
        if let Some((act, sc, code)) = quick_media {
            self.apply_recorded_combo(act, sc, Some(HotkeyCombo::plain(code)));
        }
        if let Some((act, sc)) = start_record {
            self.start_recording_hotkey(act, sc);
        }
        if let Some((act, sc)) = clear_slot {
            self.apply_recorded_combo(act, sc, None);
        }
        if reset_defaults {
            self.stop_recording_hotkey();
            self.config.hotkeys.reset_defaults();
            self.sync_hotkeys();
            self.show_toast("HOTKEYS RESTORED TO DEFAULTS", false);
        } else if hotkeys_changed {
            self.sync_hotkeys();
        }
        if close_modal {
            self.show_hotkeys_modal = false;
            self.stop_recording_hotkey();
        }
    }
}

// ── Font Pairing & Swiss Theme Configuration ─────────────────────────────────

fn install_editorial_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    let serif_candidates = [
        r"C:\Windows\Fonts\georgia.ttf",
        r"C:\Windows\Fonts\georgiab.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSerif-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf",
    ];
    let mut serif_chain = Vec::new();
    for path in serif_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("sys_serif".to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
            serif_chain.push("sys_serif".to_owned());
            break;
        }
    }
    if let Some(default_prop) = fonts.families.get(&egui::FontFamily::Proportional) {
        serif_chain.extend(default_prop.iter().cloned());
    }
    fonts
        .families
        .insert(egui::FontFamily::Name(EDITORIAL_FONT.into()), serif_chain);

    let sans_candidates = [
        r"C:\Windows\Fonts\bahnschrift.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];
    for path in sans_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("sys_sans".to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "sys_sans".to_owned());
            break;
        }
    }

    let mono_candidates = [
        r"C:\Windows\Fonts\CascadiaMono.ttf",
        r"C:\Windows\Fonts\consola.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    ];
    for path in mono_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("sys_mono".to_owned(), Arc::new(egui::FontData::from_owned(bytes)));
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .insert(0, "sys_mono".to_owned());
            break;
        }
    }

    ctx.set_fonts(fonts);
}

fn apply_swiss_theme(ctx: &egui::Context) {
    let mut visuals = if atelier_is_dark() {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = bg_panel();
    visuals.window_fill = bg_card();
    visuals.extreme_bg_color = bg_well();
    visuals.faint_bg_color = bg_card();
    visuals.window_shadow = egui::epaint::Shadow::NONE;
    visuals.popup_shadow = egui::epaint::Shadow::NONE;
    visuals.window_stroke = egui::Stroke::new(1.0_f32, border_strong());
    visuals.window_corner_radius = egui::CornerRadius::same(RADIUS_PANEL);

    visuals.widgets.noninteractive.bg_fill = bg_panel();
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, border_subtle());
    visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(RADIUS_CONTROL);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, text_secondary());

    visuals.widgets.inactive.bg_fill = bg_control();
    visuals.widgets.inactive.weak_bg_fill = bg_control();
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, border_subtle());
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(RADIUS_CONTROL);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, text_primary());

    visuals.widgets.hovered.bg_fill = bg_control_hover();
    visuals.widgets.hovered.weak_bg_fill = bg_control_hover();
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, border_strong());
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(RADIUS_CONTROL);
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, text_primary());

    visuals.widgets.open.bg_fill = bg_control_hover();
    visuals.widgets.open.weak_bg_fill = bg_control_hover();
    visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0_f32, border_strong());
    visuals.widgets.open.corner_radius = egui::CornerRadius::same(RADIUS_CONTROL);
    visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0_f32, text_primary());

    visuals.widgets.active.bg_fill = bg_control_hover();
    visuals.widgets.active.weak_bg_fill = bg_control_hover();
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.5_f32, accent_signal());
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(RADIUS_CONTROL);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, text_primary());

    let sig = accent_signal();
    visuals.selection.bg_fill = egui::Color32::from_rgba_unmultiplied(sig.r(), sig.g(), sig.b(), 48);
    visuals.selection.stroke = egui::Stroke::new(1.5_f32, sig);
    visuals.override_text_color = Some(text_primary());
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(SPACE_SM, SPACE_SM);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size.y = CONTROL_H_COMPACT;
    style.visuals.text_cursor.stroke = egui::Stroke::new(1.5_f32, accent_signal());
    ctx.set_style(style);
}

#[cfg(target_os = "windows")]
fn detect_system_dark_mode(ctx: &egui::Context) -> bool {
    const HKEY_CURRENT_USER: isize = -2147483647; // 0x80000001
    const RRF_RT_REG_DWORD: u32 = 0x00000010;
    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(
            hkey: isize,
            lp_sub_key: *const u16,
            lp_value: *const u16,
            dw_flags: u32,
            pdw_type: *mut u32,
            pv_data: *mut u32,
            pcb_data: *mut u32,
        ) -> i32;
    }
    let subkey: Vec<u16> =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
            .encode_utf16()
            .collect();
    let val_name: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
    let mut data: u32 = 1;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            val_name.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut data,
            &mut size,
        )
    };
    if status == 0 {
        data == 0
    } else {
        ctx.system_theme() == Some(egui::Theme::Dark)
    }
}

#[cfg(not(target_os = "windows"))]
fn detect_system_dark_mode(ctx: &egui::Context) -> bool {
    ctx.system_theme() == Some(egui::Theme::Dark)
}

// ── Unified Vector Icon Set (Consistent 1.5px Stroke Geometry) ───────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UiIcon {
    Play,
    Pause,
    Stop,
    Prev,
    Next,
    Shuffle,
    Repeat,
    RepeatOnce,
    VolumeHigh,
    VolumeLow,
    VolumeMuted,
    Search,
    Close,
    Refresh,
    Sliders,
    Lyrics,
    Keyboard,
    JumpDown,
}

fn paint_ui_icon(painter: &egui::Painter, rect: egui::Rect, icon: UiIcon, color: egui::Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.44;
    let stroke = egui::Stroke::new(1.5_f32, color);

    match icon {
        UiIcon::Play => {
            // Optically centered right-pointing play triangle: geometric centroid sits dead-on `c.x`
            let pts = vec![
                egui::pos2(c.x - s * 0.46, c.y - s * 0.85),
                egui::pos2(c.x + s * 0.92, c.y),
                egui::pos2(c.x - s * 0.46, c.y + s * 0.85),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, egui::Stroke::NONE));
        }
        UiIcon::Pause => {
            let bar_w = (s * 0.44).max(2.5);
            let gap = (s * 0.24).max(1.5);
            let h = s * 0.82;
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(c.x - gap - bar_w, c.y - h),
                    egui::pos2(c.x - gap, c.y + h),
                ),
                egui::CornerRadius::same(1),
                color,
            );
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(c.x + gap, c.y - h),
                    egui::pos2(c.x + gap + bar_w, c.y + h),
                ),
                egui::CornerRadius::same(1),
                color,
            );
        }
        UiIcon::Stop => {
            let half = s * 0.58;
            painter.rect_filled(
                egui::Rect::from_center_size(c, egui::vec2(half * 2.0, half * 2.0)),
                egui::CornerRadius::same(1),
                color,
            );
        }
        UiIcon::Prev => {
            let bar_x = c.x - s * 0.72;
            painter.line_segment(
                [egui::pos2(bar_x, c.y - s * 0.75), egui::pos2(bar_x, c.y + s * 0.75)],
                egui::Stroke::new(1.7_f32, color),
            );
            let pts = vec![
                egui::pos2(c.x + s * 0.72, c.y - s * 0.75),
                egui::pos2(c.x - s * 0.42, c.y),
                egui::pos2(c.x + s * 0.72, c.y + s * 0.75),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, egui::Stroke::NONE));
        }
        UiIcon::Next => {
            let bar_x = c.x + s * 0.72;
            painter.line_segment(
                [egui::pos2(bar_x, c.y - s * 0.75), egui::pos2(bar_x, c.y + s * 0.75)],
                egui::Stroke::new(1.7_f32, color),
            );
            let pts = vec![
                egui::pos2(c.x - s * 0.72, c.y - s * 0.75),
                egui::pos2(c.x + s * 0.42, c.y),
                egui::pos2(c.x - s * 0.72, c.y + s * 0.75),
            ];
            painter.add(egui::Shape::convex_polygon(pts, color, egui::Stroke::NONE));
        }
        UiIcon::Shuffle => {
            let l = c.x - s * 0.85;
            let r = c.x + s * 0.85;
            let t = c.y - s * 0.55;
            let b = c.y + s * 0.55;
            let m1 = c.x - s * 0.20;
            let m2 = c.x + s * 0.22;
            // Top-left to bottom-right path
            painter.line_segment([egui::pos2(l, t), egui::pos2(m1, t)], stroke);
            painter.line_segment([egui::pos2(m1, t), egui::pos2(m2, b)], stroke);
            painter.line_segment([egui::pos2(m2, b), egui::pos2(r, b)], stroke);
            // Bottom-left to top-right path
            painter.line_segment([egui::pos2(l, b), egui::pos2(m1, b)], stroke);
            painter.line_segment([egui::pos2(m1, b), egui::pos2(m2, t)], stroke);
            painter.line_segment([egui::pos2(m2, t), egui::pos2(r, t)], stroke);
            // Arrowheads
            let ah = s * 0.30;
            painter.line_segment([egui::pos2(r - ah, t - ah), egui::pos2(r, t)], stroke);
            painter.line_segment([egui::pos2(r - ah, t + ah), egui::pos2(r, t)], stroke);
            painter.line_segment([egui::pos2(r - ah, b - ah), egui::pos2(r, b)], stroke);
            painter.line_segment([egui::pos2(r - ah, b + ah), egui::pos2(r, b)], stroke);
        }
        UiIcon::Repeat | UiIcon::RepeatOnce => {
            let l = c.x - s * 0.82;
            let r = c.x + s * 0.82;
            let t = c.y - s * 0.56;
            let b = c.y + s * 0.56;
            let ah = s * 0.28;
            // Top segment pointing right
            painter.line_segment([egui::pos2(l, t + s * 0.35), egui::pos2(l, t)], stroke);
            painter.line_segment([egui::pos2(l, t), egui::pos2(r, t)], stroke);
            painter.line_segment([egui::pos2(r - ah, t - ah), egui::pos2(r, t)], stroke);
            painter.line_segment([egui::pos2(r - ah, t + ah), egui::pos2(r, t)], stroke);
            // Bottom segment pointing left
            painter.line_segment([egui::pos2(r, b - s * 0.35), egui::pos2(r, b)], stroke);
            painter.line_segment([egui::pos2(r, b), egui::pos2(l, b)], stroke);
            painter.line_segment([egui::pos2(l + ah, b - ah), egui::pos2(l, b)], stroke);
            painter.line_segment([egui::pos2(l + ah, b + ah), egui::pos2(l, b)], stroke);
            if matches!(icon, UiIcon::RepeatOnce) {
                painter.text(
                    egui::pos2(c.x, c.y + 0.5),
                    egui::Align2::CENTER_CENTER,
                    "1",
                    egui::FontId::monospace(8.5),
                    color,
                );
            }
        }
        UiIcon::VolumeHigh | UiIcon::VolumeLow | UiIcon::VolumeMuted => {
            // Speaker body
            let cone = vec![
                egui::pos2(c.x - s * 0.85, c.y - s * 0.32),
                egui::pos2(c.x - s * 0.42, c.y - s * 0.32),
                egui::pos2(c.x + s * 0.02, c.y - s * 0.72),
                egui::pos2(c.x + s * 0.02, c.y + s * 0.72),
                egui::pos2(c.x - s * 0.42, c.y + s * 0.32),
                egui::pos2(c.x - s * 0.85, c.y + s * 0.32),
            ];
            painter.add(egui::Shape::convex_polygon(cone, color, egui::Stroke::NONE));
            match icon {
                UiIcon::VolumeMuted => {
                    let x0 = c.x + s * 0.30;
                    let x1 = c.x + s * 0.85;
                    let dy = s * 0.30;
                    painter.line_segment([egui::pos2(x0, c.y - dy), egui::pos2(x1, c.y + dy)], stroke);
                    painter.line_segment([egui::pos2(x0, c.y + dy), egui::pos2(x1, c.y - dy)], stroke);
                }
                UiIcon::VolumeLow => {
                    let x1 = c.x + s * 0.38;
                    painter.line_segment([egui::pos2(x1, c.y - s * 0.34), egui::pos2(x1 + s * 0.12, c.y)], stroke);
                    painter.line_segment([egui::pos2(x1 + s * 0.12, c.y), egui::pos2(x1, c.y + s * 0.34)], stroke);
                }
                UiIcon::VolumeHigh => {
                    let x1 = c.x + s * 0.34;
                    painter.line_segment([egui::pos2(x1, c.y - s * 0.32), egui::pos2(x1 + s * 0.12, c.y)], stroke);
                    painter.line_segment([egui::pos2(x1 + s * 0.12, c.y), egui::pos2(x1, c.y + s * 0.32)], stroke);
                    let x2 = c.x + s * 0.68;
                    painter.line_segment([egui::pos2(x2, c.y - s * 0.62), egui::pos2(x2 + s * 0.16, c.y)], stroke);
                    painter.line_segment([egui::pos2(x2 + s * 0.16, c.y), egui::pos2(x2, c.y + s * 0.62)], stroke);
                }
                _ => {}
            }
        }
        UiIcon::Search => {
            let cc = egui::pos2(c.x - s * 0.18, c.y - s * 0.18);
            let r = s * 0.56;
            painter.circle_stroke(cc, r, stroke);
            painter.line_segment(
                [
                    egui::pos2(cc.x + r * 0.72, cc.y + r * 0.72),
                    egui::pos2(c.x + s * 0.82, c.y + s * 0.82),
                ],
                stroke,
            );
        }
        UiIcon::Close => {
            let d = s * 0.58;
            painter.line_segment([egui::pos2(c.x - d, c.y - d), egui::pos2(c.x + d, c.y + d)], stroke);
            painter.line_segment([egui::pos2(c.x - d, c.y + d), egui::pos2(c.x + d, c.y - d)], stroke);
        }
        UiIcon::Refresh => {
            let r = s * 0.66;
            let segs = 14;
            let mut pts = Vec::with_capacity(segs + 1);
            for i in 0..=segs {
                let ang = -0.35 + (i as f32 / segs as f32) * std::f32::consts::TAU * 0.76;
                pts.push(egui::pos2(c.x + r * ang.cos(), c.y + r * ang.sin()));
            }
            painter.add(egui::Shape::line(pts, stroke));
            let tip = egui::pos2(c.x + r * (-0.35_f32).cos(), c.y + r * (-0.35_f32).sin());
            painter.line_segment([tip, tip + egui::vec2(-s * 0.36, -s * 0.12)], stroke);
            painter.line_segment([tip, tip + egui::vec2(-s * 0.05, -s * 0.38)], stroke);
        }
        UiIcon::Sliders => {
            // 3 well-separated horizontal mixer tracks with crisp vertical fader caps (zero overlap)
            let row_gap = (s * 0.62).max(4.5);
            let track_stroke = egui::Stroke::new(1.25_f32, color.linear_multiply(0.75));
            for (row, knob_x) in [(-1.0_f32, -0.32_f32), (0.0, 0.34), (1.0, -0.14)] {
                let y = (c.y + row * row_gap).round() + 0.5;
                let lx = c.x - s * 0.82;
                let rx = c.x + s * 0.82;
                let kx = (c.x + s * knob_x).round();
                painter.line_segment([egui::pos2(lx, y), egui::pos2(rx, y)], track_stroke);
                painter.rect_filled(
                    egui::Rect::from_center_size(egui::pos2(kx, y), egui::vec2(2.6, 3.6)),
                    egui::CornerRadius::same(1),
                    color,
                );
            }
        }
        UiIcon::Lyrics => {
            let lines = [(-0.52_f32, 0.80_f32), (0.0, 0.56), (0.52, 0.72)];
            for (yf, len) in lines {
                let y = c.y + s * yf;
                painter.line_segment(
                    [egui::pos2(c.x - s * 0.78, y), egui::pos2(c.x - s * 0.78 + s * 1.56 * len, y)],
                    stroke,
                );
            }
        }
        UiIcon::Keyboard => {
            let r = egui::Rect::from_center_size(c, egui::vec2(s * 1.72, s * 1.18));
            painter.rect_stroke(r, egui::CornerRadius::same(2), stroke, egui::StrokeKind::Inside);
            for kx in [-0.45_f32, 0.0, 0.45] {
                painter.circle_filled(egui::pos2(c.x + s * kx, c.y - s * 0.18), 1.1, color);
            }
            painter.line_segment(
                [egui::pos2(c.x - s * 0.42, c.y + s * 0.24), egui::pos2(c.x + s * 0.42, c.y + s * 0.24)],
                stroke,
            );
        }
        UiIcon::JumpDown => {
            let ah = s * 0.38;
            painter.line_segment([egui::pos2(c.x, c.y - s * 0.65), egui::pos2(c.x, c.y + s * 0.55)], stroke);
            painter.line_segment([egui::pos2(c.x - ah, c.y + s * 0.18), egui::pos2(c.x, c.y + s * 0.58)], stroke);
            painter.line_segment([egui::pos2(c.x + ah, c.y + s * 0.18), egui::pos2(c.x, c.y + s * 0.58)], stroke);
        }
    }
}

/// Blend a subtle percentage of semantic accent color into a neutral control surface.
fn blend_tint(base: egui::Color32, accent: egui::Color32, amount: f32) -> egui::Color32 {
    let t = amount.clamp(0.0, 1.0);
    let mix = |a: u8, b: u8| -> u8 { ((a as f32 * (1.0 - t)) + (b as f32 * t)).round() as u8 };
    egui::Color32::from_rgb(
        mix(base.r(), accent.r()),
        mix(base.g(), accent.g()),
        mix(base.b(), accent.b()),
    )
}

/// Unified dark outlined vector icon button with hover/focus/active indicator, tooltip, and a11y label.
fn icon_button(
    ui: &mut egui::Ui,
    icon: UiIcon,
    size: f32,
    active: bool,
    accent: Option<egui::Color32>,
    tooltip: &str,
    a11y_label: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, a11y_label));

    let hovered = resp.hovered();
    let focused = resp.has_focus();
    let active_col = accent.unwrap_or(status_active());

    let bg = if resp.is_pointer_button_down_on() {
        bg_well()
    } else if active {
        blend_tint(if hovered { bg_control_hover() } else { bg_control() }, active_col, 0.12)
    } else if hovered {
        bg_control_hover()
    } else {
        bg_control()
    };
    let border = if focused {
        accent_signal()
    } else if active {
        active_col.linear_multiply(0.85)
    } else if hovered {
        border_strong()
    } else {
        border_subtle()
    };
    let fg = if active {
        active_col
    } else if hovered {
        text_primary()
    } else {
        text_secondary()
    };

    let p = ui.painter();
    p.rect(
        rect,
        egui::CornerRadius::same(RADIUS_CONTROL),
        bg,
        egui::Stroke::new(if focused { 1.5_f32 } else { 1.0_f32 }, border),
        egui::StrokeKind::Inside,
    );
    let icon_rect = rect.shrink((size * 0.20).clamp(4.5, 6.5));
    paint_ui_icon(p, icon_rect, icon, fg);

    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(tooltip)
}

/// Atelier R1 Braun signature circular vermilion Play / Pause control.
fn primary_play_button(ui: &mut egui::Ui, playing: bool, tooltip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(38.0, 38.0), egui::Sense::click());
    let label = if playing { "PAUSE" } else { "PLAY" };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));

    let hovered = resp.hovered();
    let pressed = resp.is_pointer_button_down_on();
    let focused = resp.has_focus();
    let fill = if pressed {
        if atelier_is_dark() {
            accent_signal().linear_multiply(0.84)
        } else {
            accent_signal_hover().linear_multiply(0.88)
        }
    } else if hovered {
        accent_signal_hover()
    } else {
        accent_signal()
    };

    let p = ui.painter();
    let radius = if pressed { 17.4 } else { 18.0 };
    p.circle_filled(rect.center(), radius, fill);
    if focused {
        p.circle_stroke(rect.center(), 18.5, egui::Stroke::new(1.5_f32, text_primary()));
    }

    // Optically align Play triangle ~1.8px toward its apex inside the fixed circular hit area
    let icon_center = if playing {
        rect.center()
    } else {
        rect.center() + egui::vec2(0.5, 0.0)
    };
    let icon_rect = egui::Rect::from_center_size(icon_center, egui::vec2(14.0, 14.0));
    paint_ui_icon(
        p,
        icon_rect,
        if playing { UiIcon::Pause } else { UiIcon::Play },
        on_accent_signal(),
    );

    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(tooltip)
}

/// Paint GPU-interpolated vertical fade masks over top/bottom edges of a scroll region.
/// Extends solid opaque caps across `clip_rect_margin` so scrolled content never peeks out
/// past `scroll_out.inner_rect`.
fn paint_vertical_fade_mask(
    ui: &egui::Ui,
    rect: egui::Rect,
    bg: egui::Color32,
    top_fade_h: f32,
    bottom_fade_h: f32,
) {
    let painter = ui.painter();
    let overshoot = ui.visuals().clip_rect_margin.max(0.0) + 2.0;
    let x0 = rect.left() - overshoot;
    let x1 = rect.right() + overshoot;
    if x1 - x0 <= 0.5 || rect.height() <= 0.5 {
        return;
    }

    // Exact sRGB premultiplied alpha so `Src + Dst * (1 - a) == bg` over `bg` in both Light & Dark modes
    let rgba = |alpha: u8| {
        let a = alpha as u16;
        egui::Color32::from_rgba_premultiplied(
            ((bg.r() as u16 * a + 127) / 255) as u8,
            ((bg.g() as u16 * a + 127) / 255) as u8,
            ((bg.b() as u16 * a + 127) / 255) as u8,
            alpha,
        )
    };
    let opaque = rgba(255);

    // Smooth 4-stop quadratic ease-in gradient strip (from `y_clear` alpha=0 to `y_opaque` alpha=255)
    let paint_smooth_fade = |y_clear: f32, y_opaque: f32| {
        if (y_opaque - y_clear).abs() <= 0.5 {
            return;
        }
        const STOPS: [(f32, u8); 4] = [(0.0, 0), (0.35, 31), (0.70, 125), (1.0, 255)];
        let uv = egui::epaint::WHITE_UV;
        let mut mesh = egui::epaint::Mesh::default();
        for &(t, a) in &STOPS {
            let y = y_clear + (y_opaque - y_clear) * t;
            let c = rgba(a);
            mesh.vertices.push(egui::epaint::Vertex { pos: egui::pos2(x0, y), uv, color: c });
            mesh.vertices.push(egui::epaint::Vertex { pos: egui::pos2(x1, y), uv, color: c });
        }
        for seg in 0..(STOPS.len() as u32 - 1) {
            let i0 = seg * 2;
            let i1 = i0 + 1;
            let i2 = i0 + 2;
            let i3 = i0 + 3;
            mesh.indices.extend_from_slice(&[i0, i1, i3, i0, i3, i2]);
        }
        painter.add(egui::Shape::mesh(mesh));
    };

    if top_fade_h > 0.5 {
        let cap_r = egui::Rect::from_min_max(
            egui::pos2(x0, rect.top() - overshoot),
            egui::pos2(x1, rect.top()),
        );
        painter.rect_filled(cap_r, egui::CornerRadius::ZERO, opaque);
        let y_clear = (rect.top() + top_fade_h).min(rect.bottom());
        paint_smooth_fade(y_clear, rect.top());
    }
    if bottom_fade_h > 0.5 {
        let y_clear = (rect.bottom() - bottom_fade_h).max(rect.top());
        paint_smooth_fade(y_clear, rect.bottom());
        let cap_r = egui::Rect::from_min_max(
            egui::pos2(x0, rect.bottom()),
            egui::pos2(x1, rect.bottom() + overshoot),
        );
        painter.rect_filled(cap_r, egui::CornerRadius::ZERO, opaque);
    }
}

/// Extract a restrained cover-art accent tint for the ~6% ambient backdrop wash.
fn extract_cover_ambient_tint(rgba: &[u8]) -> egui::Color32 {
    let mut r_sum = 0.0_f64;
    let mut g_sum = 0.0_f64;
    let mut b_sum = 0.0_f64;
    let mut w_sum = 0.0_f64;

    let step = (rgba.len() / (4 * 400)).max(1) * 4;
    let mut i = 0;
    while i + 3 < rgba.len() {
        let a = rgba[i + 3] as f64 / 255.0;
        if a > 0.25 {
            let r = rgba[i] as f64;
            let g = rgba[i + 1] as f64;
            let b = rgba[i + 2] as f64;
            let max_c = r.max(g).max(b);
            let min_c = r.min(g).min(b);
            let sat = if max_c > 1.0 { (max_c - min_c) / max_c } else { 0.0 };
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let weight = a * (0.15 + sat * 2.2) * if (22.0..=235.0).contains(&luma) { 1.0 } else { 0.25 };
            r_sum += r * weight;
            g_sum += g * weight;
            b_sum += b * weight;
            w_sum += weight;
        }
        i += step;
    }

    if w_sum > 0.01 {
        egui::Color32::from_rgb(
            (r_sum / w_sum).clamp(40.0, 240.0) as u8,
            (g_sum / w_sum).clamp(40.0, 240.0) as u8,
            (b_sum / w_sum).clamp(40.0, 240.0) as u8,
        )
    } else {
        accent_signal()
    }
}

/// Deduplicate identical container & codec names (e.g. `FLAC · FLAC` -> `FLAC`).
fn format_codec_label(format: &str, codec: &str) -> String {
    let f = format.trim().to_uppercase();
    let c = codec.trim().to_uppercase();
    if c.is_empty() || f == c {
        f
    } else if f.is_empty() {
        c
    } else {
        format!("{} · {}", f, c)
    }
}

/// Deduplicate lyrics source strings (e.g. `SYNCED · LRCLIB (SYNCED)` -> `Synced · LRCLIB`).
fn clean_lyrics_source(doc: &LyricsDocument) -> String {
    let raw = doc.source.trim();
    let stripped = raw
        .trim_end_matches("(Synced)")
        .trim_end_matches("(synced)")
        .trim_end_matches("(SYNCED)")
        .trim_end_matches("(Plain)")
        .trim_end_matches("(plain)")
        .trim_end_matches("(PLAIN)")
        .trim();
    let mode = if doc.is_synced() { "Synced" } else { "Plain" };
    if stripped.is_empty() {
        mode.to_string()
    } else {
        format!("{} · {}", mode, stripped)
    }
}

/// Explicitly bind the embedded Win32 `.ico` resource (ID 1) as both `ICON_BIG` (taskbar / Alt-Tab)
/// and `ICON_SMALL` on the borderless `eframe` window so Windows 10/11 always displays Sonora's icon.
#[cfg(target_os = "windows")]
fn apply_win32_taskbar_icon() -> bool {
    use std::ffi::c_void;

    const IMAGE_ICON: u32 = 1;
    const LR_DEFAULTSIZE: u32 = 0x0040;
    const LR_SHARED: u32 = 0x8000;
    const WM_SETICON: u32 = 0x0080;
    const ICON_SMALL: usize = 0;
    const ICON_BIG: usize = 1;
    const GCLP_HICON: i32 = -14;
    const GCLP_HICONSM: i32 = -34;
    const SM_CXSMICON: i32 = 49;
    const SM_CYSMICON: i32 = 50;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(lpModuleName: *const u16) -> *mut c_void;
        fn GetCurrentProcessId() -> u32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn LoadImageW(
            hInst: *mut c_void,
            name: *const u16,
            img_type: u32,
            cx: i32,
            cy: i32,
            fuLoad: u32,
        ) -> *mut c_void;
        fn GetSystemMetrics(nIndex: i32) -> i32;
        fn EnumWindows(
            lpEnumFunc: extern "system" fn(*mut c_void, isize) -> i32,
            lParam: isize,
        ) -> i32;
        fn GetWindowThreadProcessId(hWnd: *mut c_void, lpdwProcessId: *mut u32) -> u32;
        fn IsWindowVisible(hWnd: *mut c_void) -> i32;
        fn SendMessageW(hWnd: *mut c_void, msg: u32, wParam: usize, lParam: isize) -> isize;
        fn SetClassLongPtrW(hWnd: *mut c_void, nIndex: i32, dwNewLong: isize) -> usize;
    }

    struct SearchCtx {
        pid: u32,
        hwnd: *mut c_void,
    }

    extern "system" fn enum_cb(hwnd: *mut c_void, lparam: isize) -> i32 {
        unsafe {
            let ctx = &mut *(lparam as *mut SearchCtx);
            let mut win_pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut win_pid);
            if win_pid == ctx.pid && IsWindowVisible(hwnd) != 0 {
                ctx.hwnd = hwnd;
                return 0;
            }
            1
        }
    }

    unsafe {
        let mut search = SearchCtx {
            pid: GetCurrentProcessId(),
            hwnd: std::ptr::null_mut(),
        };
        EnumWindows(enum_cb, (&mut search as *mut SearchCtx) as isize);
        if search.hwnd.is_null() {
            return false;
        }

        let hinst = GetModuleHandleW(std::ptr::null());
        let res_id = std::ptr::without_provenance::<u16>(1);
        let big = LoadImageW(
            hinst,
            res_id,
            IMAGE_ICON,
            0,
            0,
            LR_DEFAULTSIZE | LR_SHARED,
        );
        let sm_w = GetSystemMetrics(SM_CXSMICON).max(16);
        let sm_h = GetSystemMetrics(SM_CYSMICON).max(16);
        let small = LoadImageW(hinst, res_id, IMAGE_ICON, sm_w, sm_h, LR_SHARED);

        if !big.is_null() {
            SendMessageW(search.hwnd, WM_SETICON, ICON_BIG, big as isize);
            SetClassLongPtrW(search.hwnd, GCLP_HICON, big as isize);
        }
        if !small.is_null() {
            SendMessageW(search.hwnd, WM_SETICON, ICON_SMALL, small as isize);
            SetClassLongPtrW(search.hwnd, GCLP_HICONSM, small as isize);
        }
        true
    }
}

#[cfg(not(target_os = "windows"))]
fn apply_win32_taskbar_icon() -> bool {
    true
}

fn prefers_reduced_motion() -> bool {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "user32")]
        extern "system" {
            fn SystemParametersInfoW(
                ui_action: u32,
                ui_param: u32,
                pv_param: *mut i32,
                f_win_ini: u32,
            ) -> i32;
        }
        const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
        let mut enabled: i32 = 1;
        // SAFETY: Queries Windows client-area animation preference into a valid stack i32.
        let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &mut enabled, 0) };
        ok != 0 && enabled == 0
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

// ── Reusable Styled Groups, Typography & Button Hierarchy ────────────────────

fn editorial_text(text: &str, size: f32, color: egui::Color32) -> egui::RichText {
    egui::RichText::new(text)
        .font(egui::FontId::new(
            size,
            egui::FontFamily::Name(EDITORIAL_FONT.into()),
        ))
        .color(color)
}

fn swiss_kicker(text: &str, color: egui::Color32) -> egui::RichText {
    egui::RichText::new(text)
        .size(12.0)
        .strong()
        .color(color)
}

/// Primary elevated module card: BG_CARD, 1px hairline border, 6px panel radius.
fn styled_group(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::group(ui.style())
        .fill(bg_card())
        .stroke(egui::Stroke::new(1.0_f32, border_subtle()))
        .corner_radius(egui::CornerRadius::same(RADIUS_PANEL))
        .inner_margin(egui::Margin::symmetric(16, 12))
}

/// Nested recessed control/instrument well: BG_WELL, 1px hairline border, concentric 6px inner radius.
fn styled_sub_group(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::group(ui.style())
        .fill(bg_well())
        .stroke(egui::Stroke::new(1.0_f32, border_subtle()))
        .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(egui::Margin::symmetric(12, 10))
}

fn swiss_module(
    ui: &mut egui::Ui,
    index: &str,
    title: &str,
    add_body: impl FnOnce(&mut egui::Ui),
) {
    styled_group(ui).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_SM;
            ui.label(
                egui::RichText::new(index)
                    .size(12.0)
                    .monospace()
                    .strong()
                    .color(accent_signal()),
            );
            ui.label(
                egui::RichText::new("/")
                    .size(12.0)
                    .monospace()
                    .color(text_muted()),
            );
            ui.label(swiss_kicker(title, text_secondary()));
        });
        ui.add_space(6.0);
        h_hairline(ui, border_subtle());
        ui.add_space(10.0);
        add_body(ui);
    });
}

/// Flow-wrapped horizontal row with exact per-line height (never inherits multi-line Grid heights).
fn flow_row<R>(
    ui: &mut egui::Ui,
    line_height: f32,
    spacing: egui::Vec2,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let w = ui.available_width().max(1.0);
    let max_rect = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(w, line_height));
    ui.allocate_new_ui(
        egui::UiBuilder::new()
            .max_rect(max_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(true)),
        |ui| {
            ui.spacing_mut().item_spacing = spacing;
            add_contents(ui)
        },
    )
    .inner
}

/// Two-column responsive settings row: aligned label column on left, constrained body on right.
fn settings_row(
    ui: &mut egui::Ui,
    label_w: f32,
    label: &str,
    add_body: impl FnOnce(&mut egui::Ui),
) {
    let full_w = ui.available_width();
    if full_w < label_w + 210.0 {
        ui.vertical(|ui| {
            ui.set_width(full_w);
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(swiss_kicker(label, text_muted()));
            add_body(ui);
        });
    } else {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = SPACE_LG;
            ui.allocate_ui_with_layout(
                egui::vec2(label_w, CONTROL_H_COMPACT),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_width(label_w);
                    ui.set_max_width(label_w);
                    ui.label(swiss_kicker(label, text_muted()));
                },
            );
            let right_w = ui.available_width().max(80.0);
            ui.vertical(|ui| {
                ui.set_width(right_w);
                ui.set_max_width(right_w);
                add_body(ui);
            });
        });
    }
}

/// Top/bottom scroll fade masks with proportional ramp matching `bg` when ScrollArea overflows.
fn apply_scroll_fade_masks_with_bg<R>(
    ui: &egui::Ui,
    scroll_out: &egui::scroll_area::ScrollAreaOutput<R>,
    bg: egui::Color32,
    max_top_fade: f32,
    max_bot_fade: f32,
) {
    let max_scroll = (scroll_out.content_size.y - scroll_out.inner_rect.height()).max(0.0);
    let rem_top = scroll_out.state.offset.y.max(0.0);
    let rem_bot = (max_scroll - scroll_out.state.offset.y).max(0.0);
    let top_fade = if rem_top > 1.0 {
        (rem_top / 20.0).clamp(0.25, 1.0) * max_top_fade
    } else {
        0.0
    };
    let bot_fade = if rem_bot > 1.0 {
        (rem_bot / 20.0).clamp(0.25, 1.0) * max_bot_fade
    } else {
        0.0
    };
    paint_vertical_fade_mask(ui, scroll_out.inner_rect, bg, top_fade, bot_fade);
}

/// Top/bottom scroll fade masks matching `bg_chassis()` when ScrollArea overflows.
fn apply_scroll_fade_masks<R>(
    ui: &egui::Ui,
    scroll_out: &egui::scroll_area::ScrollAreaOutput<R>,
) {
    apply_scroll_fade_masks_with_bg(ui, scroll_out, bg_chassis(), 18.0, 26.0);
}

/// Confirm / commit action button (used only inside dialogs/forms; Play/Pause is the sole solid orange CTA).
fn primary_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    secondary_button(ui, text, Some(accent_signal()))
}

/// Unified dark outlined secondary button: BG_CONTROL fill, 1px hairline, 3px radius, 28px height.
fn secondary_button(
    ui: &mut egui::Ui,
    text: &str,
    accent: Option<egui::Color32>,
) -> egui::Response {
    let fg = accent.unwrap_or(text_primary());
    let border = accent.map(|c| c.linear_multiply(0.8)).unwrap_or(border_subtle());
    let resp = ui.add(
        egui::Button::new(
            egui::RichText::new(text)
                .size(12.0)
                .strong()
                .color(fg),
        )
        .min_size(egui::vec2(0.0, CONTROL_H_COMPACT))
        .fill(bg_control())
        .stroke(egui::Stroke::new(1.0_f32, border))
        .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL)),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Unified dark outlined DSP quick-jump button with restrained semantic status dot (P1.2, P1.3, P1.4).
fn dsp_quick_button(
    ui: &mut egui::Ui,
    text: &str,
    dot_accent: Option<egui::Color32>,
) -> egui::Response {
    let fg = if dot_accent.is_some() {
        text_primary()
    } else {
        text_secondary()
    };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), egui::FontId::proportional(12.0), fg);
    let dot_w = if dot_accent.is_some() { 12.0 } else { 0.0 };
    let w = 10.0 + dot_w + galley.size().x + 10.0;
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(w, CONTROL_H_COMPACT), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));

    let hovered = resp.hovered();
    let focused = resp.has_focus();
    let bg = if resp.is_pointer_button_down_on() {
        bg_well()
    } else if hovered {
        bg_control_hover()
    } else {
        bg_control()
    };
    let border = if focused {
        accent_signal()
    } else if let Some(col) = dot_accent {
        if hovered {
            col
        } else {
            col.linear_multiply(0.55)
        }
    } else if hovered {
        border_strong()
    } else {
        border_subtle()
    };

    let p = ui.painter();
    p.rect(
        rect,
        egui::CornerRadius::same(RADIUS_CONTROL),
        bg,
        egui::Stroke::new(if focused { 1.5_f32 } else { 1.0_f32 }, border),
        egui::StrokeKind::Inside,
    );
    if let Some(col) = dot_accent {
        p.circle_filled(egui::pos2(rect.left() + 11.0, rect.center().y), 2.8, col);
    }
    p.galley(
        egui::pos2(
            rect.left() + 10.0 + dot_w,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        if hovered { text_primary() } else { fg },
    );
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Compact dark utility button: consistent 3px control radius and 28px height.
fn ghost_button(
    ui: &mut egui::Ui,
    text: &str,
    accent: Option<egui::Color32>,
) -> egui::Response {
    let fg = accent.unwrap_or(text_secondary());
    let border = accent.map(|c| c.linear_multiply(0.7)).unwrap_or(border_subtle());
    let resp = ui.add(
        egui::Button::new(egui::RichText::new(text).size(12.0).color(fg))
            .min_size(egui::vec2(0.0, CONTROL_H_COMPACT))
            .fill(bg_control())
            .stroke(egui::Stroke::new(1.0_f32, border))
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL)),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Atelier R1 minimal architectural text navigation tab with crisp 2px active underline.
fn nav_tab_button(ui: &mut egui::Ui, label: &str, active: bool) -> egui::Response {
    let fg = if active { text_primary() } else { text_secondary() };
    let mut rt = egui::RichText::new(label).size(13.0).color(fg);
    if active {
        rt = rt.strong();
    }
    let resp = ui.add(
        egui::Button::new(rt)
            .min_size(egui::vec2(0.0, CONTROL_H_COMPACT))
            .fill(egui::Color32::TRANSPARENT)
            .stroke(egui::Stroke::NONE),
    );
    if active {
        let r = resp.rect;
        ui.painter().line_segment(
            [
                egui::pos2(r.left() + 4.0, r.bottom() - 1.0),
                egui::pos2(r.right() - 4.0, r.bottom() - 1.0),
            ],
            egui::Stroke::new(2.0_f32, text_primary()),
        );
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Cohesive option chip using restrained tinted surface + 1px semantic border (never border-colliding pips).
fn toggle_chip(
    ui: &mut egui::Ui,
    text: &str,
    selected: bool,
    accent: egui::Color32,
) -> egui::Response {
    toggle_chip_fixed(ui, text, selected, accent, 0.0)
}

/// Option chip with a guaranteed minimum width so toggling state labels (e.g. `NO-CLIP ON` / `NO-CLIP OFF`,
/// `EQ ON` / `BYPASSED`) never shifts neighboring controls horizontally.
fn toggle_chip_fixed(
    ui: &mut egui::Ui,
    text: &str,
    selected: bool,
    accent: egui::Color32,
    min_width: f32,
) -> egui::Response {
    let (fg, fill, border) = if selected {
        (text_primary(), blend_tint(bg_control_hover(), accent, 0.12), accent)
    } else {
        (text_secondary(), bg_control(), border_subtle())
    };
    let mut rt = egui::RichText::new(text).size(12.0).color(fg);
    if selected {
        rt = rt.strong();
    }
    let resp = ui.add(
        egui::Button::new(rt)
            .wrap_mode(egui::TextWrapMode::Extend)
            .min_size(egui::vec2(min_width, CONTROL_H_COMPACT))
            .fill(fill)
            .stroke(egui::Stroke::new(1.0_f32, border))
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL)),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Tactile hardware vertical EQ fader with visible 4px recessed track, center-out active fill,
/// calibrated dB ticks, brushed 30×14px handle cap, and double-click to reset to 0.0 dB.
fn vertical_eq_fader(
    ui: &mut egui::Ui,
    id_source: impl std::hash::Hash,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    accent: egui::Color32,
    height: f32,
) -> bool {
    let min_v = *range.start();
    let max_v = *range.end();
    let span = (max_v - min_v).max(1e-3);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(38.0, height), egui::Sense::click_and_drag());
    let _ = ui.make_persistent_id(id_source);

    let mut changed = false;
    let pad_y = 12.0_f32;
    let top_y = rect.top() + pad_y;
    let bot_y = rect.bottom() - pad_y;
    let track_h = (bot_y - top_y).max(1.0);

    if resp.double_clicked() {
        let zero = 0.0_f32.clamp(min_v, max_v);
        if (*value - zero).abs() > 1e-4 {
            *value = zero;
            changed = true;
        }
    } else if resp.dragged() || resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let norm = (1.0 - ((pos.y - top_y) / track_h)).clamp(0.0, 1.0);
            let raw = min_v + norm * span;
            let snapped = (raw * 2.0).round() * 0.5;
            if (*value - snapped).abs() > 1e-4 {
                *value = snapped;
                changed = true;
            }
        }
    }

    if resp.hovered() || resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }

    let p = ui.painter_at(rect);
    let cx = rect.center().x;
    let zero_norm = ((0.0 - min_v) / span).clamp(0.0, 1.0);
    let mid_y = bot_y - zero_norm * track_h;

    // Calibrated scale ticks (+24, +12, 0, -12, -24 dB)
    for step in -2..=2 {
        let frac = (step + 2) as f32 / 4.0;
        let ty = bot_y - frac * track_h;
        let half_w = if step == 0 { 13.0 } else { 8.0 };
        p.line_segment(
            [egui::pos2(cx - half_w, ty), egui::pos2(cx + half_w, ty)],
            egui::Stroke::new(
                if step == 0 { 1.6_f32 } else { 1.0_f32 },
                if step == 0 {
                    border_strong()
                } else {
                    border_subtle()
                },
            ),
        );
    }

    // High-contrast recessed track slot (4px wide)
    let track_rect = egui::Rect::from_center_size(
        egui::pos2(cx, (top_y + bot_y) * 0.5),
        egui::vec2(5.0, track_h),
    );
    p.rect_filled(track_rect, egui::CornerRadius::same(2), bg_chassis());
    p.rect_stroke(
        track_rect,
        egui::CornerRadius::same(2),
        egui::Stroke::new(1.0_f32, border_strong()),
        egui::StrokeKind::Inside,
    );

    // Active fill from 0 dB center to handle position
    let norm = ((*value - min_v) / span).clamp(0.0, 1.0);
    let knob_y = bot_y - norm * track_h;
    if (knob_y - mid_y).abs() > 1.0 {
        let fill_rect = egui::Rect::from_min_max(
            egui::pos2(cx - 2.0, knob_y.min(mid_y)),
            egui::pos2(cx + 2.0, knob_y.max(mid_y)),
        );
        p.rect_filled(fill_rect, egui::CornerRadius::same(2), accent);
    }

    // Tactile brushed hardware fader cap (30×14 px)
    let cap_rect = egui::Rect::from_center_size(egui::pos2(cx, knob_y), egui::vec2(30.0, 14.0));
    let is_hot = resp.hovered() || resp.dragged();
    let is_non_zero = value.abs() > 0.1;
    p.rect_filled(
        cap_rect,
        egui::CornerRadius::same(3),
        if is_hot { bg_control_hover() } else { bg_card() },
    );
    p.rect_stroke(
        cap_rect,
        egui::CornerRadius::same(3),
        egui::Stroke::new(
            if is_hot { 1.6_f32 } else { 1.3_f32 },
            if is_hot || is_non_zero {
                accent
            } else {
                border_strong()
            },
        ),
        egui::StrokeKind::Inside,
    );
    p.line_segment(
        [
            egui::pos2(cx - 8.0, knob_y),
            egui::pos2(cx + 8.0, knob_y),
        ],
        egui::Stroke::new(1.8_f32, text_primary()),
    );

    resp.on_hover_text("Drag to adjust · Double-click to reset to 0.0 dB");
    changed
}

/// Borderless / recessed read-only telemetry stamp — visually distinct from interactive buttons.
fn stamp_tag(ui: &mut egui::Ui, text: &str, fg: egui::Color32) {
    egui::Frame::new()
        .fill(bg_well())
        .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
        .stroke(egui::Stroke::NONE)
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(text)
                    .size(12.0)
                    .strong()
                    .color(fg),
            );
        });
}

fn h_hairline(ui: &mut egui::Ui, color: egui::Color32) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 1.0), egui::Sense::hover());
    ui.painter().line_segment(
        [
            egui::pos2(rect.left(), rect.center().y),
            egui::pos2(rect.right(), rect.center().y),
        ],
        egui::Stroke::new(1.0_f32, color),
    );
}

fn v_hairline(ui: &mut egui::Ui, height: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(1.0, height), egui::Sense::hover());
    ui.painter().line_segment(
        [
            egui::pos2(rect.center().x, rect.top()),
            egui::pos2(rect.center().x, rect.bottom()),
        ],
        egui::Stroke::new(1.0_f32, border_subtle()),
    );
}

fn paint_vertical_vu(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    peak: f32,
    rms: f32,
    hold: f32,
    idle: bool,
) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, egui::CornerRadius::same(3), bg_well());
    p.rect_stroke(
        rect,
        egui::CornerRadius::same(3),
        egui::Stroke::new(1.0_f32, border_subtle()),
        egui::StrokeKind::Inside,
    );

    let peak_n = db_to_meter_norm(linear_to_db(peak));
    let rms_n = db_to_meter_norm(linear_to_db(rms));
    let hold_n = db_to_meter_norm(linear_to_db(hold));
    let inner_h = (rect.height() - 2.0).max(1.0);

    // Calibrated horizontal dB ticks (-48, -36, -24, -12, -6 dBFS)
    for &tick_db in &[-48.0_f32, -36.0, -24.0, -12.0, -6.0] {
        let ty = rect.bottom() - 1.0 - inner_h * db_to_meter_norm(tick_db);
        p.line_segment(
            [
                egui::pos2(rect.left() + 2.0, ty),
                egui::pos2(rect.right() - 2.0, ty),
            ],
            egui::Stroke::new(1.0_f32, border_subtle()),
        );
    }

    if peak_n > 0.005 {
        let col = if peak_n > 0.92 {
            status_danger()
        } else if peak_n > 0.75 {
            accent_signal()
        } else {
            status_warn()
        };
        let top = rect.bottom() - 1.0 - inner_h * peak_n;
        p.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(rect.left() + 2.0, top),
                egui::pos2(rect.right() - 2.0, rect.bottom() - 1.0),
            ),
            egui::CornerRadius::same(1),
            col.linear_multiply(0.55),
        );
    }

    if rms_n > 0.005 {
        let top = rect.bottom() - 1.0 - inner_h * rms_n;
        p.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(rect.left() + 5.0, top),
                egui::pos2(rect.right() - 5.0, rect.bottom() - 1.0),
            ),
            egui::CornerRadius::same(1),
            status_active(),
        );
    }

    if hold_n > 0.01 {
        let y = rect.bottom() - 1.0 - inner_h * hold_n;
        p.line_segment(
            [
                egui::pos2(rect.left() + 2.0, y),
                egui::pos2(rect.right() - 2.0, y),
            ],
            egui::Stroke::new(2.0_f32, text_primary()),
        );
    }

    if idle && peak_n <= 0.005 && rms_n <= 0.005 && hold_n <= 0.01 {
        p.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "IDLE",
            egui::FontId::monospace(7.5),
            text_muted(),
        );
    }
}

fn linear_to_db(v: f32) -> f32 {
    if v <= 1e-5 {
        -60.0
    } else {
        (20.0 * v.log10()).clamp(-60.0, 0.0)
    }
}

fn db_to_meter_norm(db: f32) -> f32 {
    ((db + 60.0) / 60.0).clamp(0.0, 1.0)
}

fn format_time(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "00:00".to_string();
    }
    let total = seconds.round() as u64;
    let hrs = total / 3600;
    let mins = (total % 3600) / 60;
    let secs = total % 60;
    if hrs > 0 {
        format!("{}:{:02}:{:02}", hrs, mins, secs)
    } else {
        format!("{:02}:{:02}", mins, secs)
    }
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn hotkey_cap_button(
    ui: &mut egui::Ui,
    text: &str,
    width: f32,
    recording: bool,
    bound: bool,
    accent: Option<egui::Color32>,
) -> egui::Response {
    let fg = if recording {
        accent_signal()
    } else if let Some(col) = accent {
        col
    } else if bound {
        text_primary()
    } else {
        text_muted()
    };
    let bg = if recording {
        blend_tint(bg_card(), accent_signal(), 0.14)
    } else if bound {
        bg_well()
    } else {
        bg_control()
    };
    let border = if recording {
        accent_signal()
    } else if let Some(col) = accent {
        col.linear_multiply(0.75)
    } else if bound {
        border_strong()
    } else {
        border_subtle()
    };
    ui.add_sized(
        egui::vec2(width, 28.0),
        egui::Button::new(
            egui::RichText::new(text)
                .size(12.0)
                .monospace()
                .strong()
                .color(fg),
        )
        .fill(bg)
        .stroke(egui::Stroke::new(1.0_f32, border))
        .corner_radius(egui::CornerRadius::same(3)),
    )
}

fn is_allowed_while_typing(combo: HotkeyCombo) -> bool {
    if matches!(
        combo.key,
        HotkeyCode::F1
            | HotkeyCode::F2
            | HotkeyCode::F3
            | HotkeyCode::F4
            | HotkeyCode::F5
            | HotkeyCode::F6
            | HotkeyCode::F7
            | HotkeyCode::F8
            | HotkeyCode::F9
            | HotkeyCode::F10
            | HotkeyCode::F11
            | HotkeyCode::F12
    ) {
        return true;
    }
    if !combo.ctrl && !combo.alt {
        return false;
    }
    // Preserve standard text-editing combos when a text field has keyboard focus
    if combo.ctrl && !combo.alt && !combo.shift {
        let is_std_edit = matches!(
            combo.key,
            HotkeyCode::A
                | HotkeyCode::C
                | HotkeyCode::V
                | HotkeyCode::X
                | HotkeyCode::Z
                | HotkeyCode::Y
                | HotkeyCode::Backspace
                | HotkeyCode::Delete
                | HotkeyCode::ArrowLeft
                | HotkeyCode::ArrowRight
                | HotkeyCode::Home
                | HotkeyCode::End
        );
        if is_std_edit {
            return false;
        }
    }
    true
}

/// Analytical RBJ biquad magnitude squared |H(e^{jw})|^2 evaluated at `eval_hz`.
fn eval_biquad_mag_sq(
    ft: EqFilterType,
    fs: f64,
    center_hz: f64,
    q: f64,
    gain_db: f64,
    eval_hz: f64,
) -> f64 {
    if center_hz >= fs * 0.48 {
        return 1.0;
    }
    let w0 = 2.0 * std::f64::consts::PI * center_hz / fs;
    let cw = w0.cos();
    let sw = w0.sin();
    let q_clamped = q.clamp(0.1, 18.0);
    let alpha = sw / (2.0 * q_clamped);
    let a = 10.0_f64.powf(gain_db.clamp(-24.0, 24.0) / 40.0);

    let (b0, b1, b2, a0, a1, a2) = match ft {
        EqFilterType::Peak => {
            if gain_db.abs() < 0.01 {
                return 1.0;
            }
            (
                1.0 + alpha * a,
                -2.0 * cw,
                1.0 - alpha * a,
                1.0 + alpha / a,
                -2.0 * cw,
                1.0 - alpha / a,
            )
        }
        EqFilterType::LowShelf => {
            if gain_db.abs() < 0.01 {
                return 1.0;
            }
            let tsa = 2.0 * a.sqrt() * alpha;
            (
                a * ((a + 1.0) - (a - 1.0) * cw + tsa),
                2.0 * a * ((a - 1.0) - (a + 1.0) * cw),
                a * ((a + 1.0) - (a - 1.0) * cw - tsa),
                (a + 1.0) + (a - 1.0) * cw + tsa,
                -2.0 * ((a - 1.0) + (a + 1.0) * cw),
                (a + 1.0) + (a - 1.0) * cw - tsa,
            )
        }
        EqFilterType::HighShelf => {
            if gain_db.abs() < 0.01 {
                return 1.0;
            }
            let tsa = 2.0 * a.sqrt() * alpha;
            (
                a * ((a + 1.0) + (a - 1.0) * cw + tsa),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * cw),
                a * ((a + 1.0) + (a - 1.0) * cw - tsa),
                (a + 1.0) - (a - 1.0) * cw + tsa,
                2.0 * ((a - 1.0) - (a + 1.0) * cw),
                (a + 1.0) - (a - 1.0) * cw - tsa,
            )
        }
        EqFilterType::LowPass => (
            (1.0 - cw) * 0.5,
            1.0 - cw,
            (1.0 - cw) * 0.5,
            1.0 + alpha,
            -2.0 * cw,
            1.0 - alpha,
        ),
        EqFilterType::HighPass => (
            (1.0 + cw) * 0.5,
            -(1.0 + cw),
            (1.0 + cw) * 0.5,
            1.0 + alpha,
            -2.0 * cw,
            1.0 - alpha,
        ),
        EqFilterType::BandPass => (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * cw, 1.0 - alpha),
        EqFilterType::Notch => (1.0, -2.0 * cw, 1.0, 1.0 + alpha, -2.0 * cw, 1.0 - alpha),
    };

    let inv_a0 = 1.0 / a0.max(1e-12);
    let nb0 = b0 * inv_a0;
    let nb1 = b1 * inv_a0;
    let nb2 = b2 * inv_a0;
    let na1 = a1 * inv_a0;
    let na2 = a2 * inv_a0;

    let w = 2.0 * std::f64::consts::PI * eval_hz / fs;
    let c1 = w.cos();
    let s1 = w.sin();
    let c2 = (2.0 * w).cos();
    let s2 = (2.0 * w).sin();
    let nr = nb0 + nb1 * c1 + nb2 * c2;
    let ni = -(nb1 * s1 + nb2 * s2);
    let dr = 1.0 + na1 * c1 + na2 * c2;
    let di = -(na1 * s1 + na2 * s2);
    (nr * nr + ni * ni) / (dr * dr + di * di).max(1e-24)
}

#[cfg(test)]
mod ui_helpers_tests {
    use super::*;

    #[test]
    fn format_codec_label_deduplicates_matching_container_and_codec() {
        assert_eq!(format_codec_label("FLAC", "FLAC"), "FLAC");
        assert_eq!(format_codec_label("flac", "FLAC"), "FLAC");
        assert_eq!(format_codec_label("M4A", "ALAC"), "M4A · ALAC");
        assert_eq!(format_codec_label("DSF", "DSD128"), "DSF · DSD128");
        assert_eq!(format_codec_label("WAV", ""), "WAV");
    }

    #[test]
    fn clean_lyrics_source_deduplicates_synced_and_plain_suffixes() {
        let synced = lyrics::parse_lyrics("[00:10.00] Hello world", "LRCLIB (Synced)");
        assert_eq!(clean_lyrics_source(&synced), "Synced · LRCLIB");

        let synced_clean = lyrics::parse_lyrics("[00:10.00] Hello world", "LRCLIB");
        assert_eq!(clean_lyrics_source(&synced_clean), "Synced · LRCLIB");

        let plain = lyrics::parse_lyrics("Plain text line", "LRCLIB (Plain)");
        assert_eq!(clean_lyrics_source(&plain), "Plain · LRCLIB");
    }
}
