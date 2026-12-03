use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;

use crate::audio::decoder::{
    is_supported_audio_file, probe_track_info, TrackInfo, SUPPORTED_AUDIO_EXTENSIONS,
};
use crate::audio::demo::{
    demo_spec_for_path, demo_track_info, generate_swiss_cover_rgba, DEMO_CATALOG,
};
use crate::audio::dsp::{ChannelMuteSolo, SpectrumAnalyzer, SPECTRUM_BANDS};
use crate::audio::loudness::{
    invalidate_cached_loudness, resolve_auto_volume, try_resolve_auto_volume_fast, AutoVolumeResult,
};
use crate::audio::ringbuf::{MAX_METER_CHANNELS, VISUALIZER_FFT_SIZE};
use crate::audio::{AudioCommand, AudioEngine, AutoVolumeStatus, PlaybackState, PlaybackStatus};
use crate::config::{
    format_rate, AppConfig, AutoVolumeMode, DownmixMode, DsdOutputMode, EqSettings, FilterRolloff,
    RepeatMode, ResamplerQuality, UpsampleMode, EQ_LABELS, STANDARD_SAMPLE_RATES,
};
use crate::hotkeys::manager::GlobalHotkeyManager;
use crate::hotkeys::{HotkeyAction, HotkeyCategory, HotkeyCode, HotkeyCombo, HotkeyScope};
use crate::lyrics::{self, is_lyrics_file, LyricsDocument, SUPPORTED_LYRICS_EXTENSIONS};
use crate::playlists::{
    export_m3u8, is_playlist_file, parse_m3u_file, PlaylistEntry, PlaylistLibrary, ShuffleDeck,
};
use crate::wrapped::{
    format_duration_editorial, resolve_top_playlist_entries, TrackSnapshotInput, WrappedEngine,
    WrappedPeriod, WrappedReport, WrappedSyncStatus,
};

// ── Centralized Sonora Design Tokens (P3 · Industrial Hi-Fi Studio) ──────────
// Surfaces
const BG_CHASSIS: egui::Color32 = egui::Color32::from_rgb(11, 11, 13); // #0B0B0D app canvas
const BG_PANEL: egui::Color32 = egui::Color32::from_rgb(17, 17, 20); // #111114 sidebars / bars
const BG_CARD: egui::Color32 = egui::Color32::from_rgb(22, 22, 27); // #16161B elevated modules
const BG_CONTROL: egui::Color32 = egui::Color32::from_rgb(28, 28, 34); // #1C1C22 unified controls
const BG_CONTROL_HOVER: egui::Color32 = egui::Color32::from_rgb(36, 36, 44); // #24242C hover lift
const BG_WELL: egui::Color32 = egui::Color32::from_rgb(8, 8, 10); // #08080A recessed meter well
// Hairline Borders
const BORDER_SUBTLE: egui::Color32 = egui::Color32::from_rgb(38, 38, 46); // #26262E
const BORDER_STRONG: egui::Color32 = egui::Color32::from_rgb(58, 58, 70); // #3A3A46
// Typography (WCAG AA >= 4.5:1 on chassis & panel)
const TEXT_PRIMARY: egui::Color32 = egui::Color32::from_rgb(242, 239, 233); // #F2EFE9 (~17:1)
const TEXT_SECONDARY: egui::Color32 = egui::Color32::from_rgb(171, 170, 182); // #ABAAB6 (~8.3:1)
const TEXT_MUTED: egui::Color32 = egui::Color32::from_rgb(132, 132, 144); // #848490 (~5.1:1)
// Semantic Signal & Status Colors (Color = Meaning)
const ACCENT_SIGNAL: egui::Color32 = egui::Color32::from_rgb(240, 90, 40); // #F05A28 vermilion
const ACCENT_SIGNAL_HOVER: egui::Color32 = egui::Color32::from_rgb(248, 108, 58);
const STATUS_ACTIVE: egui::Color32 = egui::Color32::from_rgb(52, 211, 153); // #34D399 emerald
const STATUS_WARN: egui::Color32 = egui::Color32::from_rgb(234, 179, 8); // #EAB308 amber
const STATUS_DANGER: egui::Color32 = egui::Color32::from_rgb(239, 68, 68); // #EF4444 red
// Geometry & Control Metrics
const RADIUS_CONTROL: u8 = 3; // 3px controls, inputs, pills
const RADIUS_PANEL: u8 = 6; // 6px cards, panels, modals
const CONTROL_H_COMPACT: f32 = 28.0;
const CONTROL_H_STD: f32 = 32.0;

// Semantic aliases wired directly to the centralized token table
const GROUND: egui::Color32 = BG_CHASSIS;
const SURFACE: egui::Color32 = BG_PANEL;
const SURFACE_ALT: egui::Color32 = BG_CONTROL;
const WELL: egui::Color32 = BG_WELL;
const RULE: egui::Color32 = BORDER_SUBTLE;
const RULE_STRONG: egui::Color32 = BORDER_STRONG;
const INK: egui::Color32 = TEXT_PRIMARY;
const INK_DIM: egui::Color32 = TEXT_SECONDARY;
const INK_MUTE: egui::Color32 = TEXT_MUTED;
const SIGNAL: egui::Color32 = ACCENT_SIGNAL;
const BRASS: egui::Color32 = STATUS_WARN;
const MINT: egui::Color32 = STATUS_ACTIVE;
const ALERT: egui::Color32 = STATUS_DANGER;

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
    Wrapped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WrappedViewMode {
    StoryFolio,
    LedgerSync,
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
    show_lyrics_panel: bool,
    show_lyrics_tools: bool,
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
    toast: Option<ToastMessage>,

    // Sonora Wrapped & Cross-Device Archive Sync
    wrapped: Arc<WrappedEngine>,
    wrapped_period: WrappedPeriod,
    wrapped_view: WrappedViewMode,
    wrapped_slide: usize,
    wrapped_auto_advance: bool,
    wrapped_slide_started: Instant,
    wrapped_sample_preview: bool,
    wrapped_manual_peer_buf: String,
    last_tick_instant: Instant,
    wrapped_top_art_cache: Option<(PathBuf, egui::TextureHandle)>,
}

impl AudioPlayerApp {
    pub fn new(cc: &eframe::CreationContext) -> Self {
        install_editorial_fonts(&cc.egui_ctx);
        apply_swiss_theme(&cc.egui_ctx);

        let config = AppConfig::load();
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
        let wrapped = WrappedEngine::new();
        let wrapped_edition_active = wrapped.is_edition_active();
        let initial_tab = match std::env::var("SONORA_INITIAL_TAB")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "wrapped" if wrapped_edition_active => CenterTab::Wrapped,
            "upsampler" => CenterTab::UpsamplerDsd,
            "multichannel" => CenterTab::MultiChannel,
            "eq" | "equalizer" => CenterTab::Equalizer,
            _ => CenterTab::NowPlaying,
        };
        let wrapped_view = match std::env::var("SONORA_WRAPPED_VIEW")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "ledger" | "sync" => WrappedViewMode::LedgerSync,
            _ => WrappedViewMode::StoryFolio,
        };
        let wrapped_sample_preview = std::env::var("SONORA_WRAPPED_PREVIEW")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        let wrapped_slide = std::env::var("SONORA_WRAPPED_SLIDE")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .map(|i| i.min(5))
            .unwrap_or(0);
        let wrapped_auto_advance = if wrapped_sample_preview {
            false
        } else {
            !reduced_motion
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
            show_lyrics_panel: true,
            show_lyrics_tools: false,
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
            toast: None,
            wrapped,
            wrapped_period: WrappedPeriod::default_now(),
            wrapped_view,
            wrapped_slide,
            wrapped_auto_advance,
            wrapped_slide_started: Instant::now(),
            wrapped_sample_preview,
            wrapped_manual_peer_buf: String::new(),
            last_tick_instant: Instant::now(),
            wrapped_top_art_cache: None,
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
            .send(AudioCommand::UpdateConfig(self.config.clone()));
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
            if WrappedEngine::looks_like_sync_bundle_file(&p) {
                if let Ok(raw) = std::fs::read_to_string(&p) {
                    match self.wrapped.import_bundle_json(&raw) {
                        Ok(sum) => {
                            self.wrapped_sample_preview = false;
                            self.show_toast(
                                format!(
                                    "MERGED {} SESSIONS FROM {}",
                                    sum.added_events + sum.updated_events,
                                    sum.peer_name.to_uppercase()
                                ),
                                false,
                            );
                        }
                        Err(err) => {
                            self.show_toast(format!("SYNC IMPORT FAILED · {}", err), true);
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
        self.wrapped.flush();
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
        self.load_lyrics_for_track(&entry.path, &entry.artist, &entry.title, false);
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

    fn play_next(&mut self, user_triggered: bool) {
        let pid = self.playback_playlist_id();
        let len = self.library.get(&pid).map(|p| p.tracks.len()).unwrap_or(0);
        if len == 0 {
            return;
        }
        if !user_triggered && self.config.repeat_mode == RepeatMode::One {
            if let Some(idx) = self.current_index {
                self.load_from_playlist(&pid, idx.min(len - 1), true);
                return;
            }
        }

        if self.config.shuffle && len > 1 {
            let allow_wrap = user_triggered || self.config.repeat_mode == RepeatMode::All;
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
                if user_triggered || self.config.repeat_mode == RepeatMode::All {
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
        *state_arc.lock().unwrap() = LyricsState::Loading;

        std::thread::spawn(move || {
            let result = lyrics::fetch_online_lyrics(&artist_s, &title_s);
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
            RepeatMode::Off => RepeatMode::All,
            RepeatMode::All => RepeatMode::One,
            RepeatMode::One => RepeatMode::Off,
        };
        self.config.save();
        if show_feedback && self.config.hotkeys.show_toast_on_hotkey {
            let lbl = match self.config.repeat_mode {
                RepeatMode::Off => "REPEAT · OFF",
                RepeatMode::All => "REPEAT · ALL",
                RepeatMode::One => "REPEAT · ONE TRACK",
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
                self.wrapped.flush();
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
            HotkeyAction::TabWrapped => {
                if self.wrapped.is_edition_active() {
                    self.active_tab = CenterTab::Wrapped;
                }
            }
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

        // 4. Match in-app keyboard events against user-configured local bindings
        let edition_active = self.wrapped.is_edition_active();
        let typing = ctx.wants_keyboard_input();
        let mut quick_slash_search = false;
        let mut wrapped_slide_step: i32 = 0;
        let on_wrapped_folio = edition_active
            && self.active_tab == CenterTab::Wrapped
            && self.wrapped_view == WrappedViewMode::StoryFolio;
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
                    if action == HotkeyAction::TabWrapped && !edition_active {
                        continue;
                    }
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
                {
                    if key == egui::Key::Slash {
                        quick_slash_search = true;
                    } else if on_wrapped_folio && key == egui::Key::OpenBracket {
                        wrapped_slide_step = -1;
                    } else if on_wrapped_folio && key == egui::Key::CloseBracket {
                        wrapped_slide_step = 1;
                    }
                }
            }
            matched
        });

        if quick_slash_search {
            self.focus_search_requested = true;
        }
        if wrapped_slide_step != 0 {
            let next_i = (self.wrapped_slide as i32 + wrapped_slide_step).clamp(0, 5) as usize;
            if next_i != self.wrapped_slide {
                self.wrapped_slide = next_i;
                self.wrapped_slide_started = Instant::now();
            }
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
}

impl eframe::App for AudioPlayerApp {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.wrapped.flush();
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.status = self.engine.status();
        self.track_info = self.engine.track_info();

        let now_tick = Instant::now();
        let dt_secs = now_tick
            .saturating_duration_since(self.last_tick_instant)
            .as_secs_f64()
            .clamp(0.0, 1.0);
        self.last_tick_instant = now_tick;
        let snapshot_in = self.track_info.as_ref().map(|info| {
            TrackSnapshotInput::from_track_info(
                info,
                self.status.output_sample_rate,
                self.status.signal_path.bit_perfect,
                self.status.upsampled,
                self.config.eq.enabled,
                &self.status.output_device_name,
            )
        });
        self.wrapped.tick_playback(
            self.status.state,
            self.status.position,
            dt_secs,
            snapshot_in.as_ref(),
        );

        if self.active_tab == CenterTab::Wrapped && !self.wrapped.is_edition_active() {
            self.active_tab = CenterTab::NowPlaying;
        }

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

        let wrapped_folio_animating = self.active_tab == CenterTab::Wrapped
            && self.wrapped_view == WrappedViewMode::StoryFolio
            && self.wrapped_auto_advance;
        if self.status.state == PlaybackState::Playing
            || self.spectrum.bands.iter().any(|&v| v > 0.005)
        {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if wrapped_folio_animating {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else {
            ctx.request_repaint_after(Duration::from_millis(120));
        }

        if let Some(ref t) = self.toast {
            if Instant::now() >= t.expires_at {
                self.toast = None;
            }
        }

        self.render_macos_title_bar(ctx);
        self.render_top_bar(ctx);
        self.render_bottom_transport(ctx);
        self.render_playlist_sidebar(ctx);
        if self.show_lyrics_panel {
            self.render_lyrics_panel(ctx);
        }
        self.render_center_stage(ctx);

        if self.show_hotkeys_modal {
            self.render_hotkeys_modal(ctx);
        }

        // Minimalist Swiss drop overlay (1px dashed/crisp frame, zero blur/drop shadow)
        let hovering_files = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if hovering_files {
            let screen = ctx.screen_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("drop_overlay"),
            ));
            painter.rect_filled(
                screen,
                egui::CornerRadius::ZERO,
                egui::Color32::from_rgba_unmultiplied(9, 9, 11, 232),
            );
            painter.rect_stroke(
                screen.shrink(32.0),
                egui::CornerRadius::ZERO,
                egui::Stroke::new(1.0_f32, SIGNAL),
                egui::StrokeKind::Inside,
            );
            painter.text(
                screen.center() - egui::vec2(0.0, 14.0),
                egui::Align2::CENTER_CENTER,
                "DROP AUDIO, PLAYLISTS, OR LYRICS",
                egui::FontId::new(22.0, egui::FontFamily::Name(EDITORIAL_FONT.into())),
                INK,
            );
            painter.text(
                screen.center() + egui::vec2(0.0, 16.0),
                egui::Align2::CENTER_CENTER,
                "FLAC · DSF · DFF · WAV · ALAC · OPUS · WV · APE · M3U · M3U8 · LRC · SRT · TXT",
                egui::FontId::monospace(11.0),
                SIGNAL,
            );
        }

        self.handle_frameless_window_chrome(ctx);
    }
}

// ── UI Sections (Swiss Grid · Editorial · Tactile Minimal) ───────────────────

impl AudioPlayerApp {
    fn render_macos_title_bar(&mut self, ctx: &egui::Context) {
        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let is_focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));

        let bar_fill = if is_focused {
            egui::Color32::from_rgb(20, 20, 24)
        } else {
            egui::Color32::from_rgb(14, 14, 17)
        };
        let top_highlight = if is_focused {
            egui::Color32::from_rgb(42, 42, 50)
        } else {
            egui::Color32::from_rgb(26, 26, 32)
        };

        egui::TopBottomPanel::top("macos_title_bar")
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

                // Subtle macOS dark-mode top specular hairline
                painter.line_segment(
                    [
                        egui::pos2(rect.left(), rect.top() + 0.5),
                        egui::pos2(rect.right(), rect.top() + 0.5),
                    ],
                    egui::Stroke::new(1.0_f32, top_highlight),
                );

                // ── Left: Authentic macOS Traffic Lights (Close / Minimize / Zoom) ──
                let x0 = rect.left() + 20.0;
                let spacing = 20.0;
                let c_close = egui::pos2(x0, cy);
                let c_min = egui::pos2(x0 + spacing, cy);
                let c_zoom = egui::pos2(x0 + spacing * 2.0, cy);

                let cluster_rect = egui::Rect::from_min_max(
                    egui::pos2(rect.left() + 10.0, cy - 10.0),
                    egui::pos2(x0 + spacing * 2.0 + 10.0, cy + 10.0),
                );
                let cluster_hovered = ui.rect_contains_pointer(cluster_rect);
                let show_color = is_focused || cluster_hovered;

                // Drag & double-click zone (excludes traffic lights and top resize strip)
                let top_inset = if is_maximized { 0.0 } else { 5.0 };
                let drag_rect = egui::Rect::from_min_max(
                    egui::pos2(cluster_rect.right() + 4.0, rect.top() + top_inset),
                    egui::pos2(
                        rect.right() - if is_maximized { 0.0 } else { 5.0 },
                        rect.bottom(),
                    ),
                );
                let drag_resp = ui.interact(
                    drag_rect,
                    ui.id().with("macos_titlebar_drag"),
                    egui::Sense::click_and_drag(),
                );
                if drag_resp.double_clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                } else if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }

                // Helper interaction rects for the 3 traffic-light buttons
                let close_resp = ui
                    .interact(
                        egui::Rect::from_center_size(c_close, egui::vec2(16.0, 16.0)),
                        ui.id().with("macos_btn_close"),
                        egui::Sense::click(),
                    )
                    .on_hover_text("Close");
                let min_resp = ui
                    .interact(
                        egui::Rect::from_center_size(c_min, egui::vec2(16.0, 16.0)),
                        ui.id().with("macos_btn_minimize"),
                        egui::Sense::click(),
                    )
                    .on_hover_text("Minimize");
                let zoom_resp = ui
                    .interact(
                        egui::Rect::from_center_size(c_zoom, egui::vec2(16.0, 16.0)),
                        ui.id().with("macos_btn_zoom"),
                        egui::Sense::click(),
                    )
                    .on_hover_text(if is_maximized { "Restore" } else { "Zoom" });

                if close_resp.hovered() || min_resp.hovered() || zoom_resp.hovered() {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }

                let unfocused_fill = egui::Color32::from_rgb(56, 56, 62);
                let unfocused_rim = egui::Color32::from_rgb(74, 74, 82);
                let r = 6.0_f32;

                // 1. Close button (#FF5F57)
                let close_fill = if !show_color {
                    unfocused_fill
                } else if close_resp.is_pointer_button_down_on() {
                    egui::Color32::from_rgb(191, 73, 67)
                } else {
                    egui::Color32::from_rgb(255, 95, 87)
                };
                let close_rim = if !show_color {
                    unfocused_rim
                } else {
                    egui::Color32::from_rgb(224, 68, 62)
                };
                painter.circle(c_close, r, close_fill, egui::Stroke::new(0.75_f32, close_rim));
                if cluster_hovered {
                    let g = egui::Stroke::new(1.35_f32, egui::Color32::from_rgb(90, 0, 0));
                    let d = 2.6_f32;
                    painter.line_segment(
                        [c_close + egui::vec2(-d, -d), c_close + egui::vec2(d, d)],
                        g,
                    );
                    painter.line_segment(
                        [c_close + egui::vec2(-d, d), c_close + egui::vec2(d, -d)],
                        g,
                    );
                }

                // 2. Minimize button (#FEBC2E)
                let min_fill = if !show_color {
                    unfocused_fill
                } else if min_resp.is_pointer_button_down_on() {
                    egui::Color32::from_rgb(191, 142, 34)
                } else {
                    egui::Color32::from_rgb(254, 188, 46)
                };
                let min_rim = if !show_color {
                    unfocused_rim
                } else {
                    egui::Color32::from_rgb(222, 161, 35)
                };
                painter.circle(c_min, r, min_fill, egui::Stroke::new(0.75_f32, min_rim));
                if cluster_hovered {
                    let g = egui::Stroke::new(1.45_f32, egui::Color32::from_rgb(107, 69, 0));
                    painter.line_segment(
                        [c_min + egui::vec2(-3.2, 0.0), c_min + egui::vec2(3.2, 0.0)],
                        g,
                    );
                }

                // 3. Zoom / Maximize button (#28C840)
                let zoom_fill = if !show_color {
                    unfocused_fill
                } else if zoom_resp.is_pointer_button_down_on() {
                    egui::Color32::from_rgb(31, 154, 49)
                } else {
                    egui::Color32::from_rgb(40, 200, 64)
                };
                let zoom_rim = if !show_color {
                    unfocused_rim
                } else {
                    egui::Color32::from_rgb(26, 171, 41)
                };
                painter.circle(c_zoom, r, zoom_fill, egui::Stroke::new(0.75_f32, zoom_rim));
                if cluster_hovered {
                    let g_col = egui::Color32::from_rgb(0, 77, 0);
                    if is_maximized {
                        // Inward opposing triangles (restore)
                        painter.add(egui::Shape::convex_polygon(
                            vec![
                                c_zoom + egui::vec2(0.5, -0.5),
                                c_zoom + egui::vec2(3.2, -0.5),
                                c_zoom + egui::vec2(0.5, -3.2),
                            ],
                            g_col,
                            egui::Stroke::NONE,
                        ));
                        painter.add(egui::Shape::convex_polygon(
                            vec![
                                c_zoom + egui::vec2(-0.5, 0.5),
                                c_zoom + egui::vec2(-3.2, 0.5),
                                c_zoom + egui::vec2(-0.5, 3.2),
                            ],
                            g_col,
                            egui::Stroke::NONE,
                        ));
                    } else {
                        // Outward opposing triangles (macOS Zoom / Full-size)
                        painter.add(egui::Shape::convex_polygon(
                            vec![
                                c_zoom + egui::vec2(2.7, -2.7),
                                c_zoom + egui::vec2(-0.4, -2.7),
                                c_zoom + egui::vec2(2.7, 0.4),
                            ],
                            g_col,
                            egui::Stroke::NONE,
                        ));
                        painter.add(egui::Shape::convex_polygon(
                            vec![
                                c_zoom + egui::vec2(-2.7, 2.7),
                                c_zoom + egui::vec2(0.4, 2.7),
                                c_zoom + egui::vec2(-2.7, -0.4),
                            ],
                            g_col,
                            egui::Stroke::NONE,
                        ));
                    }
                }

                if close_resp.clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if min_resp.clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                if zoom_resp.clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                }

                // ── Center: True Geometrically Centered macOS Unified Window Title ──
                let title_ink = if is_focused {
                    egui::Color32::from_rgb(232, 232, 236)
                } else {
                    INK_MUTE
                };
                let subtitle_ink = if is_focused { INK_DIM } else { INK_MUTE };

                let max_sub_chars = ((rect.width() - 360.0) / 7.2).clamp(14.0, 56.0) as usize;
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
                        color: INK_MUTE,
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

                let galley = painter.layout_job(job);
                let title_w = galley.size().x;
                let text_pos = egui::pos2(
                    rect.center().x - title_w * 0.5,
                    cy - galley.size().y * 0.5,
                );
                let title_right = text_pos.x + title_w;
                // Small live playback status LED immediately left of the centered title
                let led_col = match self.status.state {
                    PlaybackState::Playing => ACCENT_SIGNAL,
                    PlaybackState::Paused => TEXT_MUTED,
                    _ => BORDER_STRONG,
                };
                if text_pos.x > cluster_rect.right() + 18.0 {
                    painter.circle_filled(egui::pos2(text_pos.x - 10.0, cy), 3.0, led_col);
                    painter.galley(text_pos, galley, title_ink);
                }

                // ── Right: Minimal Read-Only Engine Mode Indicator (no redundant rate duplication) ──
                if rect.width() >= 760.0 {
                    let (pill_text, pill_col) = if self.track_info.is_some() {
                        if self.status.is_dop {
                            ("DoP v1.1".to_string(), STATUS_ACTIVE)
                        } else if self.status.rate_clamped {
                            (
                                format!(
                                    "CLAMPED · {}",
                                    format_rate(self.status.output_sample_rate).to_uppercase()
                                ),
                                STATUS_WARN,
                            )
                        } else if self.status.signal_path.bit_perfect {
                            ("BIT-PERFECT".to_string(), STATUS_ACTIVE)
                        } else if self.status.upsampled
                            || self.config.eq.enabled
                            || self.config.auto_volume.mode != AutoVolumeMode::Off
                        {
                            ("DSP ACTIVE".to_string(), STATUS_ACTIVE)
                        } else {
                            (self.status.output_backend_label.to_uppercase(), TEXT_MUTED)
                        }
                    } else {
                        (
                            format!("{} · READY", self.status.output_backend_label.to_uppercase()),
                            TEXT_MUTED,
                        )
                    };

                    let pill_galley = painter.layout_no_wrap(
                        pill_text,
                        egui::FontId::monospace(9.5),
                        if is_focused { pill_col } else { TEXT_MUTED },
                    );
                    let pill_size = pill_galley.size() + egui::vec2(14.0, 5.0);
                    let pill_rect = egui::Rect::from_center_size(
                        egui::pos2(rect.right() - 14.0 - pill_size.x * 0.5, cy),
                        pill_size,
                    );
                    if pill_rect.left() > title_right + 16.0 {
                        painter.rect_filled(
                            pill_rect,
                            egui::CornerRadius::same(RADIUS_CONTROL),
                            BG_WELL,
                        );
                        painter.galley(
                            egui::pos2(
                                pill_rect.center().x - pill_galley.size().x * 0.5,
                                pill_rect.center().y - pill_galley.size().y * 0.5,
                            ),
                            pill_galley,
                            pill_col,
                        );
                    }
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
            egui::Stroke::new(1.0_f32, if is_focused { RULE_STRONG } else { RULE }),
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
                    .fill(BG_PANEL)
                    .inner_margin(egui::Margin::symmetric(18, 9))
                    .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE)),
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
                            .rect_filled(led_rect, egui::CornerRadius::same(2), ACCENT_SIGNAL);
                        ui.label(
                            egui::RichText::new("SONORA")
                                .size(14.0)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                        ui.label(
                            egui::RichText::new("NO. 01")
                                .size(10.0)
                                .monospace()
                                .color(TEXT_MUTED),
                        );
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

                        // Cohesive subtle Lyrics toggle (no competing solid cream fill — P1.1)
                        let lyrics_tip = self
                            .config
                            .hotkeys
                            .tooltip_with_hotkey("Toggle Lyrics panel", HotkeyAction::ToggleLyrics);
                        if self
                            .toolbar_toggle_button(
                                ui,
                                UiIcon::Lyrics,
                                "LYRICS",
                                self.show_lyrics_panel,
                                if self.show_lyrics_panel {
                                    Some(STATUS_ACTIVE)
                                } else {
                                    None
                                },
                                &lyrics_tip,
                            )
                            .clicked()
                        {
                            self.show_lyrics_panel = !self.show_lyrics_panel;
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
                            Some(STATUS_DANGER)
                        } else if self.show_hotkeys_modal {
                            Some(ACCENT_SIGNAL)
                        } else if hk_global_active {
                            Some(STATUS_ACTIVE)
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
                                .size(10.5)
                                .monospace()
                                .color(if disconnected {
                                    STATUS_WARN
                                } else {
                                    TEXT_PRIMARY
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
                                            .size(11.0)
                                            .color(STATUS_WARN),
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
                    h_hairline(ui, BORDER_SUBTLE);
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
            egui::FontId::monospace(10.5),
            if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
        );
        let dot_w = if dot_accent.is_some() { 10.0 } else { 0.0 };
        let w = 10.0 + 13.0 + 6.0 + galley.size().x + dot_w + 10.0;
        let (rect, resp) =
            ui.allocate_exact_size(egui::vec2(w, CONTROL_H_COMPACT), egui::Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));

        let hovered = resp.hovered();
        let focused = resp.has_focus();
        let bg = if resp.is_pointer_button_down_on() {
            BG_WELL
        } else if hovered || active {
            BG_CONTROL_HOVER
        } else {
            BG_CONTROL
        };
        let border = if focused {
            ACCENT_SIGNAL
        } else if active || hovered {
            BORDER_STRONG
        } else {
            BORDER_SUBTLE
        };
        let fg = if active || hovered {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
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
        let mut tabs = vec![
            (CenterTab::NowPlaying, "01 · PLAYING", HotkeyAction::TabNowPlaying),
            (CenterTab::UpsamplerDsd, "02 · UPSAMPLER & DSD", HotkeyAction::TabUpsampler),
            (CenterTab::MultiChannel, "03 · MULTI-CHANNEL", HotkeyAction::TabMultiChannel),
            (CenterTab::Equalizer, "04 · EQUALIZER", HotkeyAction::TabEqualizer),
        ];
        if self.wrapped.is_edition_active() {
            tabs.push((CenterTab::Wrapped, "05 · WRAPPED", HotkeyAction::TabWrapped));
        }
        egui::Frame::new()
            .fill(BG_WELL)
            .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(egui::Margin::same(2))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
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
                    .fill(BG_PANEL)
                    .inner_margin(egui::Margin::symmetric(14, 12))
                    .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE)),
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
                    .fill(BG_CARD)
                    .inner_margin(egui::Margin::symmetric(10, 9))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());

                        // Header: PLAYLISTS + [+ New] + [⋯] overflow menu (unified dark controls)
                        ui.horizontal(|ui| {
                            ui.label(swiss_kicker("PLAYLISTS", TEXT_SECONDARY));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;

                                    ui.menu_button(
                                        egui::RichText::new("⋯")
                                            .size(12.0)
                                            .monospace()
                                            .strong()
                                            .color(TEXT_SECONDARY),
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
                                                            .color(STATUS_DANGER),
                                                    )
                                                    .clicked()
                                                {
                                                    do_clear_tracks = true;
                                                    ui.close_menu();
                                                }
                                            }
                                            if ui
                                                .button(
                                                    egui::RichText::new("Delete Playlist")
                                                        .color(STATUS_DANGER),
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

                        // Full-width Playlist Switcher ComboBox (unified BG_CONTROL surface)
                        let combo_w = ui.available_width();
                        let max_pl_chars = ((combo_w - 64.0) / 7.2).clamp(10.0, 26.0) as usize;
                        egui::ComboBox::from_id_salt("active_playlist_switcher")
                            .width(combo_w)
                            .truncate()
                            .selected_text(
                                egui::RichText::new(format!(
                                    "{} ({:02})",
                                    truncate_str(&active_name, max_pl_chars),
                                    active_count
                                ))
                                .size(11.5)
                                .monospace()
                                .strong()
                                .color(TEXT_PRIMARY),
                            )
                            .show_ui(ui, |ui| {
                                for pl in &self.library.playlists {
                                    let is_active = pl.id == active_id;
                                    let is_playing_pl =
                                        self.playing_playlist_id.as_deref() == Some(pl.id.as_str())
                                            && self.status.state == PlaybackState::Playing;
                                    let label = format!(
                                        "{}{} ({:02} · {})",
                                        if is_playing_pl { "▶ " } else { "" },
                                        pl.name,
                                        pl.tracks.len(),
                                        format_time(pl.total_duration())
                                    );
                                    if ui.selectable_label(is_active, label).clicked() {
                                        switch_to_playlist = Some(pl.id.clone());
                                    }
                                }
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
                                            .size(10.5)
                                            .monospace()
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    )
                                    .fill(BG_CONTROL)
                                    .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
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
                                            .size(10.5)
                                            .monospace()
                                            .strong()
                                            .color(TEXT_PRIMARY),
                                    )
                                    .fill(BG_CONTROL)
                                    .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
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
                            h_hairline(ui, BORDER_SUBTLE);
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
                            ui.label(swiss_kicker(&form_title, ACCENT_SIGNAL));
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
                                            .size(11.0)
                                            .color(TEXT_SECONDARY),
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
                                if secondary_button(ui, ok_lbl, Some(ACCENT_SIGNAL)).clicked() {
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
                    let deleted_name = active_name.clone();
                    if self.library.delete_playlist(&active_id) {
                        if self.playing_playlist_id.as_deref() == Some(active_id.as_str()) {
                            self.playing_playlist_id = None;
                            self.current_index = None;
                        }
                        self.library.save();
                        self.show_toast(
                            format!("DELETED PLAYLIST · {}", deleted_name.to_uppercase()),
                            false,
                        );
                    }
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
                            .size(10.0)
                            .monospace()
                            .color(TEXT_MUTED),
                    );
                });

                ui.add_space(6.0);

                // Polished Track Filter Input: leading search icon + clear (×) + `/` shortcut badge (P2.5)
                let search_id = ui.id().with("playlist_filter_input");
                let search_has_focus = ctx.memory(|m| m.has_focus(search_id));
                egui::Frame::new()
                    .fill(BG_CONTROL)
                    .stroke(egui::Stroke::new(
                        if search_has_focus { 1.5_f32 } else { 1.0_f32 },
                        if search_has_focus {
                            ACCENT_SIGNAL
                        } else {
                            BORDER_SUBTLE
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
                                    TEXT_PRIMARY
                                } else {
                                    TEXT_MUTED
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
                                            .color(TEXT_MUTED),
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
                                    TEXT_PRIMARY
                                } else {
                                    TEXT_MUTED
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
                                    .fill(BG_WELL)
                                    .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                                    .corner_radius(egui::CornerRadius::same(2))
                                    .inner_margin(egui::Margin::symmetric(5, 1))
                                    .show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new("/")
                                                .size(9.5)
                                                .monospace()
                                                .color(TEXT_MUTED),
                                        );
                                    });
                            }
                        });
                    });

                ui.add_space(SPACE_SM);
                h_hairline(ui, BORDER_SUBTLE);
                ui.add_space(6.0);

                if active_tracks.is_empty() {
                    ui.add_space(SPACE_SM);
                    styled_sub_group(ui).fill(BG_CARD).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.vertical_centered(|ui| {
                            ui.label(swiss_kicker("PLAYLIST EMPTY", TEXT_SECONDARY));
                            ui.add_space(SPACE_SM);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(
                                        "Add music files, drop a folder here, or right-click tracks from another playlist to add them.",
                                    )
                                    .size(12.0)
                                    .color(TEXT_MUTED),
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
                    styled_sub_group(ui).fill(BG_CARD).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.vertical_centered(|ui| {
                            ui.label(swiss_kicker("NO MATCHING TRACKS", TEXT_SECONDARY));
                            ui.add_space(SPACE_SM);
                            if secondary_button(ui, "CLEAR FILTER", None).clicked() {
                                self.search_query.clear();
                            }
                        });
                    });
                    return;
                }

                let mut to_play: Option<usize> = None;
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
                            let hovered = resp.hovered();

                            let row_bg = if is_cur {
                                BG_CARD
                            } else if hovered {
                                egui::Color32::from_rgb(20, 20, 25)
                            } else {
                                egui::Color32::TRANSPARENT
                            };
                            let row_stroke = if is_cur {
                                egui::Stroke::new(1.0_f32, BORDER_STRONG)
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
                                    ACCENT_SIGNAL,
                                );
                            }

                            let mut child = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(row_rect.shrink2(egui::vec2(10.0, 6.0))),
                            );
                            child.spacing_mut().interact_size.y = 14.0;
                            child.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = SPACE_SM;
                                let is_playing_row =
                                    is_cur && self.status.state == PlaybackState::Playing;
                                let num_col = if is_playing_row {
                                    ACCENT_SIGNAL
                                } else if is_cur {
                                    TEXT_PRIMARY
                                } else {
                                    TEXT_MUTED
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
                                        ACCENT_SIGNAL,
                                    );
                                } else {
                                    ui.add_sized(
                                        egui::vec2(22.0, 16.0),
                                        egui::Label::new(
                                            egui::RichText::new(format!("{:02}", idx + 1))
                                                .size(10.5)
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
                                        TEXT_PRIMARY
                                    } else {
                                        egui::Color32::from_rgb(220, 218, 212)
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
                                                .size(11.0)
                                                .color(TEXT_SECONDARY),
                                            );
                                        }
                                        // Compact neutral monospace format badge (painted cleanly, never overflows row)
                                        let spec_galley = ui.painter().layout_no_wrap(
                                            entry.spec_code(),
                                            egui::FontId::monospace(9.0),
                                            TEXT_MUTED,
                                        );
                                        let badge_sz = spec_galley.size() + egui::vec2(8.0, 3.0);
                                        let (badge_rect, _) = ui.allocate_exact_size(
                                            badge_sz,
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().rect_filled(
                                            badge_rect,
                                            egui::CornerRadius::same(2),
                                            BG_WELL,
                                        );
                                        ui.painter().galley(
                                            egui::pos2(
                                                badge_rect.left() + 4.0,
                                                badge_rect.center().y
                                                    - spec_galley.size().y * 0.5,
                                            ),
                                            spec_galley,
                                            TEXT_MUTED,
                                        );
                                    });
                                });

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if entry.duration > 0.0 {
                                            ui.label(
                                                egui::RichText::new(format_time(entry.duration))
                                                    .size(10.5)
                                                    .monospace()
                                                    .color(TEXT_MUTED),
                                            );
                                        }
                                    },
                                );
                            });

                            if hovered {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.double_clicked() {
                                to_play = Some(idx);
                            }
                            resp.context_menu(|ui| {
                                if ui.button("Play Now").clicked() {
                                    to_play = Some(idx);
                                    ui.close_menu();
                                }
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
                                            .color(STATUS_DANGER),
                                    )
                                    .clicked()
                                {
                                    to_remove = Some(idx);
                                    ui.close_menu();
                                }
                            });
                        }
                    });

                let max_scroll =
                    (scroll_out.content_size.y - scroll_out.inner_rect.height()).max(0.0);
                let top_fade = if scroll_out.state.offset.y > 4.0 { 16.0 } else { 0.0 };
                let bot_fade = if max_scroll - scroll_out.state.offset.y > 4.0 {
                    22.0
                } else {
                    0.0
                };
                paint_vertical_fade_mask(
                    ui.painter(),
                    scroll_out.inner_rect,
                    BG_PANEL,
                    top_fade,
                    bot_fade,
                );

                if let Some(idx) = to_play {
                    self.load_from_playlist(&active_id, idx, true);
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
                    .fill(BG_PANEL)
                    .inner_margin(egui::Margin::symmetric(16, 12))
                    .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE)),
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
                    ui.label(swiss_kicker("LYRICS", TEXT_PRIMARY));

                    if let Some(doc) = loaded_doc {
                        let clean_src = clean_lyrics_source(doc);
                        let status_col = if doc.is_synced() {
                            STATUS_ACTIVE
                        } else {
                            TEXT_MUTED
                        };
                        let avail_for_src = (ui.available_width() - 124.0).max(40.0);
                        let max_src_chars = (avail_for_src / 6.2).clamp(8.0, 22.0) as usize;
                        ui.label(
                            egui::RichText::new(truncate_str(&clean_src, max_src_chars))
                                .size(10.0)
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
                                ACCENT_SIGNAL
                            } else {
                                TEXT_PRIMARY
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
                                    .size(9.5)
                                    .monospace()
                                    .strong()
                                    .color(if following {
                                        STATUS_ACTIVE
                                    } else {
                                        TEXT_SECONDARY
                                    }),
                                )
                                .min_size(egui::vec2(0.0, CONTROL_H_COMPACT))
                                .fill(BG_CONTROL)
                                .stroke(egui::Stroke::new(
                                    1.0_f32,
                                    if following {
                                        STATUS_ACTIVE.linear_multiply(0.8)
                                    } else {
                                        BORDER_SUBTLE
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
                        .fill(BG_CARD)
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
                                        .size(10.0)
                                        .monospace()
                                        .strong()
                                        .color(TEXT_PRIMARY),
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
                            h_hairline(ui, BORDER_SUBTLE);
                            ui.add_space(SPACE_SM);

                            // Row 2: Type Scale + Sync Offset
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                ui.label(swiss_kicker("TYPE", TEXT_MUTED));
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
                                    .size(10.0)
                                    .monospace()
                                    .color(TEXT_SECONDARY),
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
                                    ui.label(swiss_kicker("SYNC", TEXT_MUTED));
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
                                        .size(10.0)
                                        .monospace()
                                        .color(TEXT_PRIMARY),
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
                h_hairline(ui, BORDER_SUBTLE);
                ui.add_space(6.0);

                if self.editing_lyrics {
                    self.render_lyrics_editor(ui);
                    return;
                }

                match state_snapshot {
                    LyricsState::Empty | LyricsState::NotFound => {
                        ui.add_space(SPACE_SM);
                        styled_sub_group(ui).fill(BG_CARD).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(swiss_kicker("NO TRANSCRIPT", TEXT_MUTED));
                            ui.add_space(SPACE_SM);
                            let msg = if matches!(state_snapshot, LyricsState::NotFound) {
                                "No lyrics attached to this track."
                            } else {
                                "Attach a lyrics file or fetch synced lyrics."
                            };
                            ui.add(egui::Label::new(editorial_text(msg, 17.0, TEXT_PRIMARY)).wrap());
                            ui.add_space(SPACE_SM);
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(
                                        "Supports time-synced .lrc, .srt, .vtt, and plain .txt files. Drop a file anywhere onto Sonora.",
                                    )
                                    .size(11.5)
                                    .color(TEXT_MUTED),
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
                            ui.label(swiss_kicker("QUERYING LRCLIB…", TEXT_SECONDARY));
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
                                    if hov { BG_CONTROL_HOVER } else { BG_CONTROL },
                                    egui::Stroke::new(1.0_f32, ACCENT_SIGNAL.linear_multiply(0.85)),
                                    egui::StrokeKind::Inside,
                                );
                                let ic_r = egui::Rect::from_center_size(
                                    egui::pos2(btn_r.left() + 18.0, btn_r.center().y),
                                    egui::vec2(12.0, 12.0),
                                );
                                paint_ui_icon(p, ic_r, UiIcon::JumpDown, ACCENT_SIGNAL);
                                p.text(
                                    egui::pos2(btn_r.left() + 30.0, btn_r.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    "Jump to current",
                                    egui::FontId::monospace(10.5),
                                    TEXT_PRIMARY,
                                );
                                p.text(
                                    egui::pos2(btn_r.right() - 10.0, btn_r.center().y),
                                    egui::Align2::RIGHT_CENTER,
                                    format_time(self.status.position),
                                    egui::FontId::monospace(10.0),
                                    ACCENT_SIGNAL,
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
                            TEXT_PRIMARY.r(),
                            TEXT_PRIMARY.g(),
                            TEXT_PRIMARY.b(),
                            96,
                        );
                        let col_upcoming = egui::Color32::from_rgba_unmultiplied(
                            TEXT_PRIMARY.r(),
                            TEXT_PRIMARY.g(),
                            TEXT_PRIMARY.b(),
                            148,
                        );

                        let scroll_out = egui::ScrollArea::vertical()
                            .id_salt("lyrics_transcript_scroll")
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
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
                                                BG_CARD
                                            } else {
                                                egui::Color32::TRANSPARENT
                                            })
                                            .stroke(if is_active {
                                                egui::Stroke::new(1.0_f32, BORDER_SUBTLE)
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
                                                            .size(10.0)
                                                            .monospace()
                                                            .color(if is_active {
                                                                ACCENT_SIGNAL
                                                            } else if is_past {
                                                                TEXT_MUTED.linear_multiply(0.75)
                                                            } else {
                                                                TEXT_MUTED
                                                            }),
                                                        ),
                                                    );
                                                    let rt = if is_active {
                                                        editorial_text(
                                                            text_display,
                                                            base_font + 2.0,
                                                            TEXT_PRIMARY,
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
                                                ACCENT_SIGNAL,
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
                                                    TEXT_PRIMARY,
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
                        if !should_scroll {
                            self.lyrics_programmatic_scroll = false;
                        }

                        // Smooth top & bottom fade masks to eliminate hard clipping against transport bar (P0.5)
                        let max_scroll =
                            (scroll_out.content_size.y - scroll_out.inner_rect.height()).max(0.0);
                        let top_fade = if scroll_out.state.offset.y > 4.0 {
                            24.0
                        } else {
                            0.0
                        };
                        let bot_fade = if max_scroll - scroll_out.state.offset.y > 4.0 {
                            36.0
                        } else {
                            0.0
                        };
                        paint_vertical_fade_mask(
                            ui.painter(),
                            scroll_out.inner_rect,
                            BG_PANEL,
                            top_fade,
                            bot_fade,
                        );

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
                        .size(11.5)
                        .color(INK_DIM),
                    )
                    .wrap(),
                );
                ui.add_space(SPACE_SM);

                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(SPACE_SM, SPACE_SM);
                    let stamp = lyrics::format_lrc_timestamp(self.status.position);
                    if secondary_button(ui, &format!("⏱ STAMP {}", stamp), Some(SIGNAL)).clicked()
                    {
                        if !self.lyrics_editor_buf.is_empty()
                            && !self.lyrics_editor_buf.ends_with('\n')
                        {
                            self.lyrics_editor_buf.push('\n');
                        }
                        self.lyrics_editor_buf.push_str(&stamp);
                        self.lyrics_editor_buf.push(' ');
                    }
                    if secondary_button(ui, "↑ LOAD FILE", Some(BRASS)).clicked() {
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
                    .fill(BG_CHASSIS)
                    .inner_margin(egui::Margin::symmetric(20, 10)),
            )
            .show(ctx, |ui| {
                // Status / Error / Undo-enabled Toast banner
                if let Some(ref err) = self.status.error_message {
                    egui::Frame::new()
                        .fill(BG_CARD)
                        .stroke(egui::Stroke::new(1.0_f32, STATUS_DANGER))
                        .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                        .inner_margin(egui::Margin::symmetric(12, 8))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(err)
                                        .size(11.0)
                                        .monospace()
                                        .color(STATUS_DANGER),
                                )
                                .wrap(),
                            );
                        });
                    ui.add_space(SPACE_SM);
                }
                if let Some(ref toast) = self.toast {
                    let accent = if toast.is_error {
                        STATUS_DANGER
                    } else if toast.undo_clear {
                        STATUS_WARN
                    } else {
                        ACCENT_SIGNAL
                    };
                    egui::Frame::new()
                        .fill(BG_CARD)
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
                                            .size(10.5)
                                            .monospace()
                                            .color(TEXT_PRIMARY),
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
                                            && secondary_button(ui, "UNDO", Some(ACCENT_SIGNAL))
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

                match self.active_tab {
                    CenterTab::NowPlaying => self.render_now_playing_tab(ui),
                    CenterTab::UpsamplerDsd => self.render_upsampler_dsd_tab(ui),
                    CenterTab::MultiChannel => self.render_multichannel_tab(ui),
                    CenterTab::Equalizer => self.render_eq_tab(ui),
                    CenterTab::Wrapped => self.render_wrapped_tab(ctx, ui),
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

            let frame_size = art_size + 6.0;
            let (outer_rect, _) = ui.allocate_exact_size(
                egui::vec2(frame_size, frame_size),
                egui::Sense::hover(),
            );

            // Subtle ~6% opacity cover-tinted ambient backdrop wash behind cover plate (P3)
            let tint = self.album_art_tint.unwrap_or(ACCENT_SIGNAL);
            let wash_p = ui.painter();
            for (expand, alpha) in [(34.0_f32, 4u8), (22.0, 5u8), (11.0, 6u8)] {
                wash_p.rect_filled(
                    outer_rect.expand(expand),
                    egui::CornerRadius::same(18),
                    egui::Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), alpha),
                );
            }

            // Outer recessed chassis frame (6px panel radius, 1px hairline border)
            wash_p.rect(
                outer_rect,
                egui::CornerRadius::same(RADIUS_PANEL),
                BG_WELL,
                egui::Stroke::new(1.0_f32, BORDER_STRONG),
                egui::StrokeKind::Inside,
            );

            let art_rect = outer_rect.shrink(3.0);
            if let Some(ref tex) = self.album_art_texture {
                egui::Image::new(tex)
                    .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                    .paint_at(ui, art_rect);
            } else {
                wash_p.rect_filled(art_rect, egui::CornerRadius::same(RADIUS_CONTROL), BG_CARD);
                wash_p.circle_stroke(
                    art_rect.center(),
                    art_size * 0.34,
                    egui::Stroke::new(1.0_f32, BORDER_STRONG),
                );
                wash_p.circle_filled(art_rect.center(), art_size * 0.08, ACCENT_SIGNAL);
            }

            // Crisp 1px inner hairline bezel around cover artwork (P3)
            wash_p.rect_stroke(
                art_rect,
                egui::CornerRadius::same(RADIUS_CONTROL),
                egui::Stroke::new(
                    1.0_f32,
                    egui::Color32::from_rgba_unmultiplied(242, 239, 233, 30),
                ),
                egui::StrokeKind::Inside,
            );

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = SPACE_XS;
                ui.label(
                    egui::RichText::new(format!("PLATE {:02}", plate_num))
                        .size(10.0)
                        .monospace()
                        .color(TEXT_MUTED),
                );
                if demo_spec_for_path(&info.file_path).is_some() {
                    ui.label(
                        egui::RichText::new("· STUDIO REF")
                            .size(10.0)
                            .monospace()
                            .color(TEXT_SECONDARY),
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
                    ui.add(egui::Label::new(editorial_text(&info.title, 26.0, TEXT_PRIMARY)).wrap());
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(SPACE_SM, 2.0);
                    if !info.artist.is_empty() {
                        ui.add(
                            egui::Label::new(editorial_text(&info.artist, 15.5, TEXT_SECONDARY))
                                .wrap(),
                        );
                    }
                    if !info.album.is_empty() {
                        if !info.artist.is_empty() {
                            ui.label(
                                egui::RichText::new("·")
                                    .size(12.0)
                                    .monospace()
                                    .color(TEXT_MUTED),
                            );
                        }
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(info.album.to_uppercase())
                                    .size(10.5)
                                    .monospace()
                                    .color(TEXT_MUTED),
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
                info.channel_layout_name().to_string()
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
                    || self.config.eq.bands_db.iter().any(|&g| g.abs() > 0.05));

            let mut dsp_segments: Vec<(String, egui::Color32)> = Vec::new();
            if self.status.is_dop {
                dsp_segments.push(("DoP v1.1".to_string(), STATUS_ACTIVE));
            } else if self.status.rate_clamped {
                dsp_segments.push((
                    format!(
                        "Target {} → Clamped {}",
                        format_rate(self.status.desired_sample_rate),
                        format_rate(self.status.output_sample_rate)
                    ),
                    STATUS_WARN,
                ));
            } else if self.status.upsampled {
                dsp_segments.push((
                    format!("Upsampler {}", format_rate(self.status.output_sample_rate)),
                    STATUS_ACTIVE,
                ));
            }

            if eq_non_flat {
                dsp_segments.push((
                    format!("EQ {}", self.config.eq.preset_name),
                    STATUS_ACTIVE,
                ));
            }

            if self.config.auto_volume.mode != AutoVolumeMode::Off {
                if self.status.auto_volume.bypassed_for_dop {
                    dsp_segments.push(("AutoVol Bypass (DoP)".to_string(), TEXT_MUTED));
                } else if self.status.auto_volume.analyzing {
                    dsp_segments.push(("AutoVol Scanning…".to_string(), STATUS_WARN));
                } else if self.status.auto_volume.active {
                    let av_col = if self.status.auto_volume.peak_limited {
                        STATUS_WARN
                    } else {
                        STATUS_ACTIVE
                    };
                    dsp_segments.push((
                        format!("AutoVol {:+.1} dB", self.status.auto_volume.applied_gain_db),
                        av_col,
                    ));
                } else {
                    dsp_segments.push((
                        format!("AutoVol {}", self.config.auto_volume.mode.short_label()),
                        STATUS_ACTIVE,
                    ));
                }
            }

            if self.status.downmixed {
                dsp_segments.push((
                    format!(
                        "Matrix {}→{}CH",
                        self.status.source_channels, self.status.output_channels
                    ),
                    STATUS_ACTIVE,
                ));
            }

            if dsp_segments.is_empty() {
                if self.status.signal_path.bit_perfect {
                    dsp_segments.push(("Bit-Perfect Direct".to_string(), STATUS_ACTIVE));
                } else {
                    dsp_segments.push(("Direct Bypass".to_string(), TEXT_MUTED));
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
                .fill(BG_WELL)
                .stroke(egui::Stroke::new(
                    1.0_f32,
                    if self.status.rate_clamped {
                        STATUS_WARN.linear_multiply(0.55)
                    } else {
                        BORDER_SUBTLE
                    },
                ))
                .corner_radius(egui::CornerRadius::same(RADIUS_PANEL))
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::Grid::new("hero_signal_strip_grid")
                        .num_columns(2)
                        .spacing([12.0, 4.0])
                        .min_col_width(28.0)
                        .show(ui, |ui| {
                            // Row 1: IN
                            ui.label(
                                egui::RichText::new("IN")
                                    .size(9.5)
                                    .monospace()
                                    .strong()
                                    .color(TEXT_MUTED),
                            );
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&in_summary)
                                        .size(10.5)
                                        .monospace()
                                        .color(TEXT_PRIMARY),
                                )
                                .wrap(),
                            );
                            ui.end_row();

                            // Row 2: DSP
                            ui.label(
                                egui::RichText::new("DSP")
                                    .size(9.5)
                                    .monospace()
                                    .strong()
                                    .color(TEXT_MUTED),
                            );
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(6.0, 2.0);
                                for (i, (seg, col)) in dsp_segments.iter().enumerate() {
                                    if i > 0 {
                                        ui.label(
                                            egui::RichText::new("·")
                                                .size(10.0)
                                                .monospace()
                                                .color(TEXT_MUTED),
                                        );
                                    }
                                    ui.label(
                                        egui::RichText::new(seg)
                                            .size(10.5)
                                            .monospace()
                                            .strong()
                                            .color(*col),
                                    );
                                }
                            });
                            ui.end_row();

                            // Row 3: OUT
                            ui.label(
                                egui::RichText::new("OUT")
                                    .size(9.5)
                                    .monospace()
                                    .strong()
                                    .color(TEXT_MUTED),
                            );
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&out_summary)
                                        .size(10.5)
                                        .monospace()
                                        .color(if self.status.rate_clamped {
                                            STATUS_WARN
                                        } else {
                                            TEXT_PRIMARY
                                        }),
                                )
                                .wrap(),
                            );
                            ui.end_row();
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
                        Some(STATUS_WARN),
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
                        Some(STATUS_ACTIVE),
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
                        Some(STATUS_ACTIVE),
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
                                Some(STATUS_WARN),
                            )
                        } else if self.status.auto_volume.active {
                            let dot = if self.status.auto_volume.peak_limited {
                                STATUS_WARN
                            } else {
                                STATUS_ACTIVE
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
                                Some(STATUS_ACTIVE),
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
                        if mc_active { Some(STATUS_ACTIVE) } else { None },
                    )
                    .on_hover_text("Configure Multi-Channel Downmix & Channel Solo/Mute")
                    .clicked()
                    {
                        self.active_tab = CenterTab::MultiChannel;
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
                    let narrow_center = ui.available_width() < 540.0;

                    if narrow_center {
                        ui.vertical_centered(|ui| {
                            self.render_artwork_plate(ui, &info, 154.0);
                        });
                        ui.add_space(SPACE_MD);
                        self.render_track_hero_details(ui, &info);
                    } else {
                        ui.horizontal_top(|ui| {
                            self.render_artwork_plate(ui, &info, 166.0);
                            ui.add_space(18.0);
                            self.render_track_hero_details(ui, &info);
                        });
                    }

                    ui.add_space(SPACE_MD);

                    // 01 / Calibrated Real-Time 48-Band FFT Spectrum Analyzer (P2.4)
                    swiss_module(ui, "01", "REAL-TIME SPECTRUM ANALYZER · 2048-PT FFT", |ui| {
                        self.paint_spectrum_analyzer(ui, 124.0);
                    });

                    ui.add_space(SPACE_MD);

                    // 02 / Multi-Channel Peak / RMS Meter Bridge (fits cleanly above the fold — P0.5)
                    let ch_count = info.channels.clamp(1, MAX_METER_CHANNELS as u16) as usize;
                    let ch_labels = info.channel_labels.clone();
                    swiss_module(
                        ui,
                        "02",
                        &format!(
                            "CHANNEL METER BRIDGE · {}",
                            info.channel_layout_name().to_uppercase()
                        ),
                        |ui| {
                            self.paint_horizontal_channel_meters(ui, ch_count, &ch_labels);
                        },
                    );

                    ui.add_space(SPACE_MD);

                    // 03 / Detailed Audio Signal Chain (below the fold, scrollable with fade mask)
                    if !self.status.signal_path.stages.is_empty() {
                        swiss_module(ui, "03", "AUDIO SIGNAL CHAIN", |ui| {
                            egui::Grid::new("signal_path_grid")
                                .num_columns(3)
                                .spacing([SPACE_MD, 6.0])
                                .show(ui, |ui| {
                                    for stage in &self.status.signal_path.stages {
                                        let dot_col = if stage.lossless {
                                            STATUS_ACTIVE
                                        } else {
                                            STATUS_WARN
                                        };
                                        ui.label(egui::RichText::new("■").size(8.0).color(dot_col));
                                        ui.label(
                                            egui::RichText::new(stage.title.to_uppercase())
                                                .size(10.5)
                                                .strong()
                                                .monospace()
                                                .color(TEXT_PRIMARY),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&stage.detail)
                                                    .size(11.0)
                                                    .monospace()
                                                    .color(TEXT_SECONDARY),
                                            )
                                            .wrap(),
                                        );
                                        ui.end_row();
                                    }
                                });
                        });
                    }
                    ui.add_space(20.0);
                } else {
                    ui.add_space(SPACE_LG);
                    swiss_module(ui, "00", "SONORA HI-RES MASTERING CONSOLE", |ui| {
                        ui.add(
                            egui::Label::new(editorial_text(
                                "Open local audio files or restore the studio reference catalog.",
                                22.0,
                                TEXT_PRIMARY,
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
                                .size(10.5)
                                .monospace()
                                .color(STATUS_ACTIVE),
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
        let max_scroll = (scroll_out.content_size.y - scroll_out.inner_rect.height()).max(0.0);
        let top_fade = if scroll_out.state.offset.y > 4.0 { 16.0 } else { 0.0 };
        let bot_fade = if max_scroll - scroll_out.state.offset.y > 4.0 {
            24.0
        } else {
            0.0
        };
        paint_vertical_fade_mask(
            ui.painter(),
            scroll_out.inner_rect,
            BG_CHASSIS,
            top_fade,
            bot_fade,
        );
    }

    fn render_upsampler_dsd_tab(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                let mut changed = false;
                let mut auto_vol_changed = false;
                let mut force_rescan = false;

                swiss_module(
                    ui,
                    "01",
                    "HI-RES SINC UPSAMPLER · 64-BIT FLOATING-POINT INTERNAL",
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(
                                    "Select oversampling ratio or fixed target rate. Changes engage seamlessly at the current playhead.",
                                )
                                .size(12.5)
                                .color(INK_DIM),
                            )
                            .wrap(),
                        );
                        ui.add_space(SPACE_MD);

                        egui::Grid::new("upsampler_controls_grid")
                            .num_columns(2)
                            .spacing([SPACE_LG, SPACE_MD])
                            .show(ui, |ui| {
                                ui.label(swiss_kicker("MODE", INK_MUTE));
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(SPACE_SM, SPACE_SM);
                                    let modes = [
                                        (UpsampleMode::Bypass, "BYPASS (BIT-PERFECT)"),
                                        (UpsampleMode::Factor2x, "2× INTEGER"),
                                        (UpsampleMode::Factor4x, "4× INTEGER"),
                                        (UpsampleMode::Factor8x, "8× INTEGER"),
                                    ];
                                    for (m, lbl) in modes {
                                        if toggle_chip(
                                            ui,
                                            lbl,
                                            self.config.upsample_mode == m,
                                            SIGNAL,
                                        )
                                        .clicked()
                                        {
                                            self.config.upsample_mode = m;
                                            changed = true;
                                        }
                                    }
                                    let is_fixed = matches!(
                                        self.config.upsample_mode,
                                        UpsampleMode::Fixed(_)
                                    );
                                    if toggle_chip(ui, "FIXED RATE", is_fixed, BRASS).clicked()
                                        && !is_fixed
                                    {
                                        self.config.upsample_mode = UpsampleMode::Fixed(192_000);
                                        changed = true;
                                    }
                                });
                                ui.end_row();

                                if let UpsampleMode::Fixed(cur_rate) = self.config.upsample_mode {
                                    ui.label(swiss_kicker("TARGET RATE", INK_MUTE));
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing =
                                            egui::vec2(SPACE_SM, SPACE_SM);
                                        for &(rate, lbl) in &STANDARD_SAMPLE_RATES {
                                            if toggle_chip(ui, lbl, cur_rate == rate, BRASS)
                                                .clicked()
                                            {
                                                self.config.upsample_mode =
                                                    UpsampleMode::Fixed(rate);
                                                changed = true;
                                            }
                                        }
                                    });
                                    ui.end_row();
                                }

                                ui.label(swiss_kicker("FILTER QUALITY", INK_MUTE));
                                egui::ComboBox::from_id_salt("resampler_quality")
                                    .width(250.0)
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
                                ui.end_row();

                                ui.label(swiss_kicker("ROLL-OFF", INK_MUTE));
                                egui::ComboBox::from_id_salt("filter_rolloff")
                                    .width(250.0)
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
                                ui.end_row();

                                ui.label(swiss_kicker("HEADROOM", INK_MUTE));
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(SPACE_MD, SPACE_SM);
                                    if ui
                                        .add(
                                            egui::Slider::new(
                                                &mut self.config.headroom_db,
                                                -6.0..=0.0,
                                            )
                                            .suffix(" dB")
                                            .fixed_decimals(1),
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                    if ui
                                        .checkbox(
                                            &mut self.config.soft_clip,
                                            "Soft-Clip Peak Limiter",
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                });
                                ui.end_row();
                            });
                    },
                );

                ui.add_space(SPACE_LG);

                swiss_module(
                    ui,
                    "02",
                    "NATIVE DSD ENGINE · DSF / DFF · DSD64 – DSD512",
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(
                                    "Byte-LUT linear-phase Blackman-Harris FIR decimator or bit-exact DoP v1.1 output.",
                                )
                                .size(12.5)
                                .color(INK_DIM),
                            )
                            .wrap(),
                        );
                        ui.add_space(SPACE_MD);

                        egui::Grid::new("dsd_controls_grid")
                            .num_columns(2)
                            .spacing([SPACE_LG, SPACE_MD])
                            .show(ui, |ui| {
                                ui.label(swiss_kicker("OUTPUT MODE", INK_MUTE));
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(SPACE_SM, SPACE_SM);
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
                                            BRASS,
                                        )
                                        .clicked()
                                        {
                                            self.config.dsd.output_mode = mode;
                                            changed = true;
                                            auto_vol_changed = true;
                                        }
                                    }
                                });
                                ui.end_row();

                                if self.config.dsd.output_mode != DsdOutputMode::DoP {
                                    ui.label(swiss_kicker("ULTRASONIC LPF", INK_MUTE));
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing =
                                            egui::vec2(SPACE_SM, SPACE_SM);
                                        for &hz in &[24_000u32, 30_000, 40_000, 50_000] {
                                            let lbl = format!("{} kHz", hz / 1000);
                                            if toggle_chip(
                                                ui,
                                                &lbl,
                                                self.config.dsd.cutoff_hz == hz,
                                                SIGNAL,
                                            )
                                            .clicked()
                                            {
                                                self.config.dsd.cutoff_hz = hz;
                                                changed = true;
                                            }
                                        }
                                    });
                                    ui.end_row();

                                    ui.label(swiss_kicker("SACD GAIN", INK_MUTE));
                                    if ui
                                        .checkbox(
                                            &mut self.config.dsd.gain_boost_6db,
                                            "+6 dB SACD Gain Compensation (matches PCM 0 dBFS reference level)",
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                        auto_vol_changed = true;
                                    }
                                    ui.end_row();
                                }
                            });

                        if self.config.dsd.output_mode == DsdOutputMode::DoP {
                            ui.add_space(SPACE_MD);
                            styled_sub_group(ui)
                                .stroke(egui::Stroke::new(1.0_f32, BRASS))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(
                                                "DoP v1.1 packs raw 1-bit DSD frames with 0x05/0xFA markers into bit-exact 24-bit PCM (176.4 kHz for DSD64, 352.8 kHz for DSD128). Volume, EQ, Auto Volume, and upsampling are automatically bypassed.",
                                            )
                                            .size(11.5)
                                            .color(BRASS),
                                        )
                                        .wrap(),
                                    );
                                });
                        }
                    },
                );

                ui.add_space(SPACE_LG);

                swiss_module(
                    ui,
                    "03",
                    "AUTO ADJUST PLAYBACK VOLUME · AUDIOGATE LOUDNESS ENGINE",
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(
                                    "Non-destructive real-time loudness normalization across PCM and DSD tracks (ITU-R BS.1770-4 / EBU R128 + ReplayGain tags). Song mode levels every track individually; Album mode preserves relative dynamics across an album.",
                                )
                                .size(12.5)
                                .color(INK_DIM),
                            )
                            .wrap(),
                        );
                        ui.add_space(SPACE_MD);

                        egui::Grid::new("auto_volume_controls_grid")
                            .num_columns(2)
                            .spacing([SPACE_LG, SPACE_MD])
                            .show(ui, |ui| {
                                ui.label(swiss_kicker("MODE", INK_MUTE));
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(SPACE_SM, SPACE_SM);
                                    for (mode, lbl, accent) in [
                                        (AutoVolumeMode::Off, "OFF", INK),
                                        (AutoVolumeMode::Song, "SONG (PER TRACK)", MINT),
                                        (
                                            AutoVolumeMode::Album,
                                            "ALBUM (PRESERVE DYNAMICS)",
                                            BRASS,
                                        ),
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
                                ui.end_row();

                                ui.label(swiss_kicker("TARGET LEVEL", INK_MUTE));
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = SPACE_SM;
                                    ui.horizontal_wrapped(|ui| {
                                        ui.spacing_mut().item_spacing =
                                            egui::vec2(SPACE_SM, SPACE_SM);
                                        for &(lufs, lbl) in &[
                                            (-23.0_f32, "-23 LUFS (EBU R128)"),
                                            (-18.0_f32, "-18 LUFS (REPLAYGAIN)"),
                                            (-16.0_f32, "-16 LUFS (AUDIOPHILE)"),
                                            (-14.0_f32, "-14 LUFS (STREAMING)"),
                                        ] {
                                            let is_sel =
                                                (self.config.auto_volume.target_lufs - lufs).abs()
                                                    < 0.15;
                                            if toggle_chip(ui, lbl, is_sel, SIGNAL).clicked() {
                                                self.config.auto_volume.target_lufs = lufs;
                                                changed = true;
                                                auto_vol_changed = true;
                                            }
                                        }
                                    });
                                    ui.horizontal(|ui| {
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
                                    });
                                });
                                ui.end_row();

                                ui.label(swiss_kicker("PROTECTION", INK_MUTE));
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = SPACE_XS;
                                    if ui
                                        .checkbox(
                                            &mut self.config.auto_volume.prevent_clipping,
                                            "Prevent Clipping (cap positive boost at -1.0 dBFS peak ceiling)",
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                        auto_vol_changed = true;
                                    }
                                    if ui
                                        .checkbox(
                                            &mut self.config.auto_volume.prefer_replaygain_tags,
                                            "Prefer Embedded ReplayGain / R128 Tags when available",
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                        auto_vol_changed = true;
                                    }
                                });
                                ui.end_row();
                            });

                        ui.add_space(SPACE_MD);

                        // Live Loudness Analysis Telemetry Group
                        let av = self.status.auto_volume.clone();
                        let mode = self.config.auto_volume.mode;
                        styled_sub_group(ui)
                            .fill(GROUND)
                            .inner_margin(egui::Margin::symmetric(14, 12))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.label(swiss_kicker("LIVE LOUDNESS TELEMETRY", BRASS));
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if mode != AutoVolumeMode::Off
                                                && self.current_track_path().is_some()
                                                && secondary_button(ui, "↻ RE-ANALYZE", None)
                                                    .on_hover_text(
                                                        "Clear cached loudness and freshly scan current track / album",
                                                    )
                                                    .clicked()
                                            {
                                                force_rescan = true;
                                            }
                                        },
                                    );
                                });
                                ui.add_space(SPACE_SM);

                                let (status_txt, status_col) = if mode == AutoVolumeMode::Off {
                                    ("OFF · ORIGINAL MASTER LEVEL".to_string(), INK_MUTE)
                                } else if av.bypassed_for_dop {
                                    ("BYPASSED · BIT-EXACT DoP ACTIVE".to_string(), BRASS)
                                } else if av.analyzing {
                                    (
                                        format!(
                                            "ANALYZING {} LOUDNESS…",
                                            mode.short_label()
                                        ),
                                        SIGNAL,
                                    )
                                } else if av.active {
                                    (
                                        format!("ACTIVE · {} MODE", mode.short_label()),
                                        MINT,
                                    )
                                } else {
                                    ("READY · LOAD A TRACK".to_string(), INK_MUTE)
                                };

                                let meas_txt = match (av.measured_lufs, av.peak_dbfs) {
                                    (Some(lufs), Some(pk)) => {
                                        format!("{:.1} LUFS · PEAK {:.1} dBFS", lufs, pk)
                                    }
                                    (Some(lufs), None) => format!("{:.1} LUFS", lufs),
                                    _ => "—".to_string(),
                                };

                                let (gain_txt, gain_col) = if mode == AutoVolumeMode::Off
                                    || av.bypassed_for_dop
                                    || !av.active
                                {
                                    ("0.0 dB".to_string(), INK_MUTE)
                                } else if av.peak_limited {
                                    (
                                        format!("{:+.1} dB (PEAK SAFE)", av.applied_gain_db),
                                        SIGNAL,
                                    )
                                } else if av.applied_gain_db > 0.05 {
                                    (format!("{:+.1} dB", av.applied_gain_db), BRASS)
                                } else {
                                    (format!("{:+.1} dB", av.applied_gain_db), MINT)
                                };

                                egui::Grid::new("auto_vol_telemetry_grid")
                                    .num_columns(2)
                                    .spacing([SPACE_LG, SPACE_XS])
                                    .show(ui, |ui| {
                                        ui.label(swiss_kicker("STATUS", INK_MUTE));
                                        ui.label(
                                            egui::RichText::new(status_txt)
                                                .size(11.0)
                                                .monospace()
                                                .strong()
                                                .color(status_col),
                                        );
                                        ui.end_row();

                                        ui.label(swiss_kicker("MEASURED", INK_MUTE));
                                        ui.label(
                                            egui::RichText::new(meas_txt)
                                                .size(11.0)
                                                .monospace()
                                                .color(INK),
                                        );
                                        ui.end_row();

                                        ui.label(swiss_kicker("APPLIED GAIN", INK_MUTE));
                                        ui.label(
                                            egui::RichText::new(gain_txt)
                                                .size(11.5)
                                                .monospace()
                                                .strong()
                                                .color(gain_col),
                                        );
                                        ui.end_row();

                                        ui.label(swiss_kicker("SOURCE", INK_MUTE));
                                        ui.label(
                                            egui::RichText::new(&av.source_label)
                                                .size(11.0)
                                                .monospace()
                                                .color(INK_DIM),
                                        );
                                        ui.end_row();
                                    });
                            });
                    },
                );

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
    }

    fn render_multichannel_tab(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                let mut changed = false;

                swiss_module(
                    ui,
                    "01",
                    "MULTI-CHANNEL ROUTING & ITU-R BS.775 DOWNMIX MATRIX",
                    |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(
                                    "Native passthrough or normalized stereo / headphone spatial downmix across 1.0, 2.0, 3.0, 4.0, 5.0, 5.1, 6.1, and 7.1 PCM & DSD streams.",
                                )
                                .size(12.5)
                                .color(INK_DIM),
                            )
                            .wrap(),
                        );
                        ui.add_space(SPACE_MD);

                        egui::Grid::new("downmix_grid")
                            .num_columns(2)
                            .spacing([SPACE_LG, SPACE_MD])
                            .show(ui, |ui| {
                                ui.label(swiss_kicker("ROUTING MODE", INK_MUTE));
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(SPACE_SM, SPACE_SM);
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
                                            SIGNAL,
                                        )
                                        .clicked()
                                        {
                                            self.config.multichannel.downmix_mode = mode;
                                            changed = true;
                                        }
                                    }
                                });
                                ui.end_row();

                                ui.label(swiss_kicker("CENTER MIX (ITU −3 dB)", INK_MUTE));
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
                                ui.end_row();

                                ui.label(swiss_kicker("SURROUND MIX (ITU −3 dB)", INK_MUTE));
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
                                ui.end_row();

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
                                ui.end_row();

                                ui.label(swiss_kicker("SPATIAL CROSSFEED", INK_MUTE));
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
                                ui.end_row();
                            });
                    },
                );

                ui.add_space(SPACE_LG);

                let (ch_count, labels) = if let Some(ref info) = self.track_info {
                    (
                        info.channels.clamp(1, MAX_METER_CHANNELS as u16) as usize,
                        info.channel_labels.clone(),
                    )
                } else {
                    (
                        6,
                        vec![
                            "FL".into(),
                            "FR".into(),
                            "FC".into(),
                            "LFE".into(),
                            "SL".into(),
                            "SR".into(),
                        ],
                    )
                };

                let mut ms_changed = false;
                swiss_module(ui, "02", "DISCRETE CHANNEL MIXER · MUTE / SOLO", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(
                                "Isolate (S) or Mute (M) individual surround channels in real time.",
                            )
                            .size(12.0)
                            .color(INK_DIM),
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
                                            .fill(SURFACE)
                                            .corner_radius(egui::CornerRadius::same(5))
                                            .stroke(egui::Stroke::new(1.0_f32, RULE))
                                            .inner_margin(egui::Margin::symmetric(12, 12))
                                            .show(ui, |ui| {
                                                ui.set_min_width(68.0);
                                                ui.vertical_centered(|ui| {
                                                    ui.label(
                                                        egui::RichText::new(format!(
                                                            "CH {:02}",
                                                            ch + 1
                                                        ))
                                                        .size(9.0)
                                                        .monospace()
                                                        .color(INK_MUTE),
                                                    );
                                                    ui.label(
                                                        egui::RichText::new(&lbl)
                                                            .size(12.5)
                                                            .strong()
                                                            .monospace()
                                                            .color(INK),
                                                    );
                                                    ui.add_space(SPACE_SM);
                                                    paint_vertical_vu(
                                                        ui, 24.0, 148.0, peak, rms, hold,
                                                    );
                                                    ui.add_space(SPACE_SM);
                                                    let db = linear_to_db(peak);
                                                    ui.label(
                                                        egui::RichText::new(if db <= -59.5 {
                                                            "-∞".into()
                                                        } else {
                                                            format!("{:.0}dB", db)
                                                        })
                                                        .size(10.0)
                                                        .monospace()
                                                        .color(INK_MUTE),
                                                    );
                                                    ui.add_space(SPACE_SM);
                                                    ui.horizontal(|ui| {
                                                        ui.spacing_mut().item_spacing.x = SPACE_XS;
                                                        let m_active = self.mute_solo.muted[ch];
                                                        if toggle_chip(ui, "M", m_active, ALERT)
                                                            .clicked()
                                                        {
                                                            self.mute_solo.muted[ch] = !m_active;
                                                            ms_changed = true;
                                                        }
                                                        let s_active = self.mute_solo.solo[ch];
                                                        if toggle_chip(ui, "S", s_active, BRASS)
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
    }

    fn render_eq_tab(&mut self, ui: &mut egui::Ui) {
        let mut changed = false;

        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                swiss_module(ui, "01", "10-BAND 64-BIT BIQUAD EQUALIZER", |ui| {
                    egui::Grid::new("eq_controls_grid")
                        .num_columns(2)
                        .spacing([SPACE_LG, SPACE_SM])
                        .show(ui, |ui| {
                            ui.label(swiss_kicker("MASTER EQ", INK_MUTE));
                            let eq_on = self.config.eq.enabled;
                            if ui
                                .checkbox(
                                    &mut self.config.eq.enabled,
                                    egui::RichText::new(if eq_on {
                                        "ENGAGED (64-BIT BIQUAD ACTIVE)"
                                    } else {
                                        "BYPASSED (BIT-TRANSPARENT)"
                                    })
                                    .size(11.0)
                                    .monospace()
                                    .strong()
                                    .color(if eq_on { SIGNAL } else { INK_DIM }),
                                )
                                .changed()
                            {
                                changed = true;
                            }
                            ui.end_row();

                            ui.label(swiss_kicker("PRESET", INK_MUTE));
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(SPACE_SM, SPACE_SM);
                                egui::ComboBox::from_id_salt("eq_preset_box")
                                    .width(185.0)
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
                                    });
                                if secondary_button(ui, "RESET FLAT", None).clicked() {
                                    self.config.eq.preamp_db = 0.0;
                                    self.config.eq.bands_db = [0.0; 10];
                                    self.config.eq.preset_name = "Flat".into();
                                    changed = true;
                                }
                            });
                            ui.end_row();
                        });

                    ui.add_space(SPACE_MD);

                    styled_sub_group(ui)
                        .inner_margin(egui::Margin::symmetric(16, 18))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            egui::ScrollArea::horizontal()
                                .id_salt("eq_fader_rack_scroll")
                                .auto_shrink([false, true])
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = SPACE_SM;

                                        // Preamp column
                                        ui.allocate_ui(egui::vec2(50.0, 206.0), |ui| {
                                            ui.vertical_centered(|ui| {
                                                ui.label(
                                                    egui::RichText::new(format!(
                                                        "{:+.1}",
                                                        self.config.eq.preamp_db
                                                    ))
                                                    .size(10.5)
                                                    .monospace()
                                                    .color(BRASS),
                                                );
                                                ui.add_space(SPACE_SM);
                                                if ui
                                                    .add(
                                                        egui::Slider::new(
                                                            &mut self.config.eq.preamp_db,
                                                            -12.0..=12.0,
                                                        )
                                                        .vertical()
                                                        .show_value(false),
                                                    )
                                                    .changed()
                                                {
                                                    self.config.eq.preset_name = "Custom".into();
                                                    changed = true;
                                                }
                                                ui.add_space(SPACE_SM);
                                                ui.label(
                                                    egui::RichText::new("PRE")
                                                        .size(10.5)
                                                        .monospace()
                                                        .strong()
                                                        .color(BRASS),
                                                );
                                            });
                                        });

                                        v_hairline(ui, 186.0);

                                        for (i, &freq_label) in EQ_LABELS.iter().enumerate() {
                                            ui.allocate_ui(egui::vec2(48.0, 206.0), |ui| {
                                                ui.vertical_centered(|ui| {
                                                    let val = self.config.eq.bands_db[i];
                                                    ui.label(
                                                        egui::RichText::new(format!("{:+.1}", val))
                                                            .size(10.5)
                                                            .monospace()
                                                            .color(if val.abs() > 0.1 {
                                                                SIGNAL
                                                            } else {
                                                                INK_MUTE
                                                            }),
                                                    );
                                                    ui.add_space(SPACE_SM);
                                                    if ui
                                                        .add(
                                                            egui::Slider::new(
                                                                &mut self.config.eq.bands_db[i],
                                                                -12.0..=12.0,
                                                            )
                                                            .vertical()
                                                            .show_value(false),
                                                        )
                                                        .changed()
                                                    {
                                                        self.config.eq.preset_name =
                                                            "Custom".into();
                                                        self.config.eq.enabled = true;
                                                        changed = true;
                                                    }
                                                    ui.add_space(SPACE_SM);
                                                    ui.label(
                                                        egui::RichText::new(freq_label)
                                                            .size(10.5)
                                                            .monospace()
                                                            .color(INK_DIM),
                                                    );
                                                });
                                            });
                                        }
                                    });
                                });
                        });
                });
            });

        if changed {
            self.push_config();
        }
    }

    fn create_wrapped_top_playlist(&mut self, report: &WrappedReport) {
        let entries = resolve_top_playlist_entries(report, &self.library);
        if entries.is_empty() {
            let msg = if report.is_sample {
                "NO LOCAL TRACKS MATCH ILLUSTRATIVE SAMPLE — PLAY YOUR MUSIC TO BUILD A TOP PLAYLIST"
            } else {
                "NO MATCHING LOCAL FILES FOUND IN PLAYLISTS FOR THESE ARCHIVE TRACKS"
            };
            self.show_toast(msg, true);
            return;
        }
        let target_name = format!("Wrapped · {} Top {}", report.period_label, entries.len());
        let existing_id = self
            .library
            .playlists
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(&target_name))
            .map(|p| p.id.clone());
        let count = entries.len();
        if let Some(pid) = existing_id {
            if let Some(pl) = self.library.get_mut(&pid) {
                pl.tracks = entries;
            }
            self.library.active_id = pid;
        } else {
            self.library.create_playlist(&target_name, entries);
        }
        self.library.save();
        self.show_toast(
            format!("SAVED PLAYLIST · {} ({} TRACKS)", target_name.to_uppercase(), count),
            false,
        );
    }

    fn export_wrapped_bundle_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Export Sonora Wrapped Sync Archive")
            .set_file_name("sonora-wrapped-sync.json")
            .add_filter("Sonora Sync Archive", &["json"])
            .save_file()
        {
            let json = self.wrapped.export_bundle_json();
            match std::fs::write(&path, json) {
                Ok(_) => self.show_toast(
                    format!(
                        "EXPORTED SYNC ARCHIVE · {}",
                        path.file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("sonora-wrapped-sync.json")
                    ),
                    false,
                ),
                Err(e) => self.show_toast(format!("EXPORT FAILED · {}", e), true),
            }
        }
    }

    fn import_wrapped_bundle_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Import & Merge Sonora Wrapped Archive")
            .add_filter("Sonora Sync Archive", &["json"])
            .pick_file()
        {
            match std::fs::read_to_string(&path) {
                Ok(raw) => match self.wrapped.import_bundle_json(&raw) {
                    Ok(sum) => {
                        self.wrapped_sample_preview = false;
                        self.show_toast(
                            format!(
                                "MERGED {} (+{} ADDED / {} UPDATED)",
                                sum.peer_name.to_uppercase(),
                                sum.added_events,
                                sum.updated_events
                            ),
                            false,
                        );
                    }
                    Err(err) => self.show_toast(format!("IMPORT FAILED · {}", err), true),
                },
                Err(e) => self.show_toast(format!("READ FAILED · {}", e), true),
            }
        }
    }

    fn resolve_wrapped_top_art(
        &mut self,
        ctx: &egui::Context,
        report: &WrappedReport,
    ) -> Option<egui::TextureHandle> {
        let top0 = report.top_tracks.first()?;
        let t_key = top0.title.trim().to_ascii_lowercase();
        let a_key = top0.artist.trim().to_ascii_lowercase();

        let matched_path = self.library.playlists.iter().find_map(|pl| {
            pl.tracks.iter().find_map(|tr| {
                if tr.title.trim().eq_ignore_ascii_case(&t_key)
                    && (a_key.is_empty() || tr.artist.trim().eq_ignore_ascii_case(&a_key))
                {
                    Some(tr.path.clone())
                } else {
                    None
                }
            })
        })?;

        if let Some((ref cached_p, ref tex)) = self.wrapped_top_art_cache {
            if cached_p == &matched_path {
                return Some(tex.clone());
            }
        }

        let info = probe_track_info(&matched_path);
        if let Some(bytes) = info.album_art {
            if let Ok(img) = image::load_from_memory(&bytes) {
                let rgba = img.to_rgba8();
                let color_image = egui::ColorImage::from_rgba_unmultiplied(
                    [rgba.width() as usize, rgba.height() as usize],
                    rgba.as_raw(),
                );
                let tex = ctx.load_texture(
                    "wrapped_top_art",
                    color_image,
                    egui::TextureOptions::LINEAR,
                );
                self.wrapped_top_art_cache = Some((matched_path, tex.clone()));
                return Some(tex);
            }
        }

        if let Some(spec) = demo_spec_for_path(&matched_path) {
            let (w, h, rgba) = generate_swiss_cover_rgba(spec.cover_variant);
            let color_image = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
            let tex = ctx.load_texture(
                "wrapped_top_art",
                color_image,
                egui::TextureOptions::LINEAR,
            );
            self.wrapped_top_art_cache = Some((matched_path, tex.clone()));
            return Some(tex);
        }

        None
    }

    fn render_wrapped_tab(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let year = chrono::Datelike::year(&chrono::Local::now());
        let edition = self.wrapped.edition_window();
        let report = self
            .wrapped
            .report(self.wrapped_period, self.wrapped_sample_preview);
        let sync_status = self.wrapped.sync_status_snapshot();
        let peers_online = !sync_status.discovered_peers.is_empty();

        let avail_w = ui.available_width();
        let col_w = avail_w.min(840.0);
        let side_pad = ((avail_w - col_w) * 0.5).max(0.0);

        let scroll_out = egui::ScrollArea::vertical()
            .id_salt("wrapped_center_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if side_pad > 0.5 {
                        ui.add_space(side_pad);
                    }
                    ui.allocate_ui(egui::vec2(col_w, 0.0), |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(col_w);
                            ui.spacing_mut().item_spacing.y = 12.0;

                            // ── Period & View Mode Header Strip ──────────────────────────────
                            let narrow_header = col_w < 560.0;
                            let render_periods = |ui: &mut egui::Ui, app: &mut Self| {
                                for p in [
                                    WrappedPeriod::Last90Days,
                                    WrappedPeriod::CurrentYear,
                                    WrappedPeriod::AllTime,
                                ] {
                                    if toggle_chip(
                                        ui,
                                        &p.chip_label(year),
                                        app.wrapped_period == p,
                                        ACCENT_SIGNAL,
                                    )
                                    .clicked()
                                    {
                                        app.wrapped_period = p;
                                        app.wrapped_slide_started = Instant::now();
                                    }
                                }
                            };
                            let render_views = |ui: &mut egui::Ui, app: &mut Self| {
                                if toggle_chip(
                                    ui,
                                    "STORY FOLIO",
                                    app.wrapped_view == WrappedViewMode::StoryFolio,
                                    ACCENT_SIGNAL,
                                )
                                .clicked()
                                {
                                    app.wrapped_view = WrappedViewMode::StoryFolio;
                                    app.wrapped_slide_started = Instant::now();
                                }

                                if toggle_chip(
                                    ui,
                                    if peers_online {
                                        "LEDGER & SYNC · ONLINE"
                                    } else {
                                        "LEDGER & SYNC"
                                    },
                                    app.wrapped_view == WrappedViewMode::LedgerSync,
                                    if peers_online {
                                        STATUS_ACTIVE
                                    } else {
                                        ACCENT_SIGNAL
                                    },
                                )
                                .clicked()
                                {
                                    app.wrapped_view = WrappedViewMode::LedgerSync;
                                }

                                if icon_button(
                                    ui,
                                    UiIcon::Sync,
                                    CONTROL_H_COMPACT,
                                    sync_status.sync_in_progress || peers_online,
                                    Some(if sync_status.sync_in_progress {
                                        ACCENT_SIGNAL
                                    } else {
                                        STATUS_ACTIVE
                                    }),
                                    "Scan local Wi-Fi and sync with paired Sonora devices",
                                    "Scan and sync Wrapped history",
                                )
                                .clicked()
                                {
                                    app.wrapped.trigger_sync(None);
                                }
                            };

                            if narrow_header {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                    render_periods(ui, self);
                                });
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                                    render_views(ui, self);
                                });
                            } else {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    render_periods(ui, self);
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            if icon_button(
                                                ui,
                                                UiIcon::Sync,
                                                CONTROL_H_COMPACT,
                                                sync_status.sync_in_progress || peers_online,
                                                Some(if sync_status.sync_in_progress {
                                                    ACCENT_SIGNAL
                                                } else {
                                                    STATUS_ACTIVE
                                                }),
                                                "Scan local Wi-Fi and sync with paired Sonora devices",
                                                "Scan and sync Wrapped history",
                                            )
                                            .clicked()
                                            {
                                                self.wrapped.trigger_sync(None);
                                            }
                                            if toggle_chip(
                                                ui,
                                                if peers_online {
                                                    "LEDGER & SYNC · ONLINE"
                                                } else {
                                                    "LEDGER & SYNC"
                                                },
                                                self.wrapped_view == WrappedViewMode::LedgerSync,
                                                if peers_online {
                                                    STATUS_ACTIVE
                                                } else {
                                                    ACCENT_SIGNAL
                                                },
                                            )
                                            .clicked()
                                            {
                                                self.wrapped_view = WrappedViewMode::LedgerSync;
                                            }
                                            if toggle_chip(
                                                ui,
                                                "STORY FOLIO",
                                                self.wrapped_view == WrappedViewMode::StoryFolio,
                                                ACCENT_SIGNAL,
                                            )
                                            .clicked()
                                            {
                                                self.wrapped_view = WrappedViewMode::StoryFolio;
                                                self.wrapped_slide_started = Instant::now();
                                            }
                                        },
                                    );
                                });
                            }

                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
                                ui.label(swiss_kicker("QUARTERLY EDITION", STATUS_ACTIVE));
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} · {}",
                                        edition.edition_code, edition.window_badge
                                    ))
                                    .size(10.0)
                                    .monospace()
                                    .color(TEXT_MUTED),
                                );
                            });

                            h_hairline(ui, BORDER_SUBTLE);

                            match self.wrapped_view {
                                WrappedViewMode::StoryFolio => {
                                    if report.total_sessions == 0 {
                                        self.render_wrapped_empty_state(ui, &report, &sync_status);
                                    } else {
                                        self.render_wrapped_story_folio(ctx, ui, &report);
                                    }
                                }
                                WrappedViewMode::LedgerSync => {
                                    self.render_wrapped_ledger_sync(ui, &report, &sync_status);
                                }
                            }

                            ui.add_space(12.0);
                        });
                    });
                });
            });

        let max_scroll = (scroll_out.content_size.y - scroll_out.inner_rect.height()).max(0.0);
        let top_fade = if scroll_out.state.offset.y > 4.0 { 14.0 } else { 0.0 };
        let bot_fade = if max_scroll - scroll_out.state.offset.y > 4.0 {
            18.0
        } else {
            0.0
        };
        paint_vertical_fade_mask(
            ui.painter(),
            scroll_out.inner_rect,
            BG_CHASSIS,
            top_fade,
            bot_fade,
        );
    }

    fn render_wrapped_empty_state(
        &mut self,
        ui: &mut egui::Ui,
        report: &WrappedReport,
        sync: &WrappedSyncStatus,
    ) {
        let resp = styled_group(ui)
            .inner_margin(egui::Margin::symmetric(24, 24))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 10.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.label(swiss_kicker("SONORA ARCHIVE · STANDBY", ACCENT_SIGNAL));
                        ui.label(swiss_kicker(&report.period_label, TEXT_MUTED));
                    });
                    ui.add(
                        egui::Label::new(editorial_text(
                            "No listening sessions recorded in this period",
                            26.0,
                            TEXT_PRIMARY,
                        ))
                        .wrap(),
                    );
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(
                                "Tracks played for 10+ seconds are logged locally on this deck and merged automatically with paired Sonora Android or Desktop devices on your Wi-Fi network.",
                            )
                            .size(12.0)
                            .color(TEXT_SECONDARY),
                        )
                        .wrap(),
                    );

                    if let Some(ref ep) = sync.lan_endpoint {
                        egui::Frame::new()
                            .fill(BG_WELL)
                            .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                            .inner_margin(egui::Margin::symmetric(12, 8))
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(10.0, 4.0);
                                    ui.label(
                                        egui::RichText::new(format!("THIS DECK · {}", sync.local_device_name))
                                            .size(10.5)
                                            .monospace()
                                            .color(TEXT_PRIMARY),
                                    );
                                    ui.label(
                                        egui::RichText::new(format!("LAN ENDPOINT · {}", ep))
                                            .size(10.5)
                                            .monospace()
                                            .color(STATUS_ACTIVE),
                                    );
                                });
                            });
                    }

                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                        if secondary_button(ui, "PREVIEW SAMPLE FOLIO", Some(ACCENT_SIGNAL))
                            .on_hover_text("Inspect the 6-plate editorial Wrapped layout using an illustrative studio fixture")
                            .clicked()
                        {
                            self.wrapped_sample_preview = true;
                            self.wrapped_slide = 0;
                            self.wrapped_slide_started = Instant::now();
                        }
                        if secondary_button(ui, "SYNC DEVICES", None)
                            .on_hover_text("Open Wi-Fi LAN & file sync settings to pull listening history from Android or Desktop")
                            .clicked()
                        {
                            self.wrapped_view = WrappedViewMode::LedgerSync;
                            self.wrapped.trigger_sync(None);
                        }
                        if secondary_button(ui, "IMPORT SYNC FILE…", None)
                            .on_hover_text("Merge a sonora-wrapped-sync.json archive exported from another device")
                            .clicked()
                        {
                            self.import_wrapped_bundle_dialog();
                        }
                    });
                });
            });
        paint_registration_ticks(ui.painter(), resp.response.rect.shrink(6.0), BORDER_STRONG);
    }

    fn render_wrapped_story_folio(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        report: &WrappedReport,
    ) {
        if report.is_sample {
            egui::Frame::new()
                .fill(blend_tint(BG_WELL, STATUS_WARN, 0.08))
                .stroke(egui::Stroke::new(1.0_f32, STATUS_WARN.linear_multiply(0.7)))
                .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                .inner_margin(egui::Margin::symmetric(12, 7))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let banner_txt = if ui.available_width() < 500.0 {
                            "SAMPLE PREVIEW · NOT PERSONAL DATA"
                        } else {
                            "ILLUSTRATIVE SAMPLE DATA · NOT YOUR PERSONAL HISTORY"
                        };
                        ui.label(
                            egui::RichText::new(banner_txt)
                                .size(10.0)
                                .monospace()
                                .strong()
                                .color(STATUS_WARN),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ghost_button(ui, "EXIT SAMPLE", None).clicked() {
                                self.wrapped_sample_preview = false;
                            }
                        });
                    });
                });
        }

        // Advance Story Folio timing when auto-advance is engaged
        const SLIDE_DURATION_SECS: f32 = 7.0;
        let active_progress = if self.wrapped_auto_advance {
            let elapsed = self.wrapped_slide_started.elapsed().as_secs_f32();
            if elapsed >= SLIDE_DURATION_SECS {
                if self.wrapped_slide < 5 {
                    self.wrapped_slide += 1;
                    self.wrapped_slide_started = Instant::now();
                    0.0
                } else {
                    self.wrapped_auto_advance = false;
                    1.0
                }
            } else {
                (elapsed / SLIDE_DURATION_SECS).clamp(0.0, 1.0)
            }
        } else {
            1.0
        };

        let plate_kickers = [
            "CHRONOLOGY // TIME ON DECK",
            "ROTATION // TOP RECORDINGS",
            "INDEX // PRIMARY ARTISTS",
            "CATALOG // RECORD PRESSINGS",
            "TELEMETRY // SIGNAL FIDELITY",
            "COLOPHON // ARCHIVE SUMMARY",
        ];
        let short_kickers = [
            "CHRONOLOGY",
            "TOP RECORDINGS",
            "PRIMARY ARTISTS",
            "PRESSINGS",
            "SIGNAL FIDELITY",
            "COLOPHON",
        ];
        let slide_idx = self.wrapped_slide.min(5);
        let top_art_tex = if slide_idx == 1 {
            self.resolve_wrapped_top_art(ctx, report)
        } else {
            None
        };

        let card_pad_x = if ui.available_width() < 520.0 { 14 } else { 24 };
        let card_resp = egui::Frame::new()
            .fill(BG_CARD)
            .stroke(egui::Stroke::new(1.0_f32, BORDER_STRONG))
            .corner_radius(egui::CornerRadius::same(RADIUS_PANEL))
            .inner_margin(egui::Margin::symmetric(card_pad_x, 16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let compact_meta = ui.available_width() < 540.0;

                // ── Top 6-Segment Progress Rail ─────────────────────────────────────────
                let seg_gap = 4.0_f32;
                let rail_w = ui.available_width();
                let seg_w = ((rail_w - seg_gap * 5.0) / 6.0).max(16.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = seg_gap;
                    for (i, kicker) in plate_kickers.iter().enumerate() {
                        let (r, resp) =
                            ui.allocate_exact_size(egui::vec2(seg_w, 16.0), egui::Sense::click());
                        let bar_r = egui::Rect::from_center_size(
                            r.center(),
                            egui::vec2(r.width(), 3.0),
                        );
                        let p = ui.painter();
                        if i < slide_idx {
                            p.rect_filled(bar_r, egui::CornerRadius::same(1), TEXT_PRIMARY);
                        } else if i == slide_idx {
                            p.rect_filled(bar_r, egui::CornerRadius::same(1), BORDER_SUBTLE);
                            let fill_w = (bar_r.width() * active_progress).max(2.0);
                            let active_r = egui::Rect::from_min_size(
                                bar_r.min,
                                egui::vec2(fill_w, bar_r.height()),
                            );
                            p.rect_filled(active_r, egui::CornerRadius::same(1), ACCENT_SIGNAL);
                        } else {
                            p.rect_filled(bar_r, egui::CornerRadius::same(1), BORDER_SUBTLE);
                        }
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp
                            .on_hover_text(format!("Jump to Folio 0{} · {}", i + 1, kicker))
                            .clicked()
                        {
                            self.wrapped_slide = i;
                            self.wrapped_slide_started = Instant::now();
                        }
                    }
                });

                ui.add_space(6.0);

                // ── Plate Meta Header & Transport Controls ───────────────────────────────
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(
                        egui::RichText::new(format!("FOLIO {:02} / 06", slide_idx + 1))
                            .size(10.5)
                            .monospace()
                            .strong()
                            .color(ACCENT_SIGNAL),
                    );
                    if compact_meta {
                        ui.label(
                            egui::RichText::new(format!("·  {}", short_kickers[slide_idx]))
                                .size(10.0)
                                .monospace()
                                .color(TEXT_SECONDARY),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new(format!("·  {}", plate_kickers[slide_idx]))
                                .size(10.5)
                                .monospace()
                                .color(TEXT_SECONDARY),
                        );
                        ui.label(
                            egui::RichText::new(format!("·  {}", report.period_label))
                                .size(10.0)
                                .monospace()
                                .color(TEXT_MUTED),
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if icon_button(
                            ui,
                            UiIcon::ChevronRight,
                            CONTROL_H_COMPACT,
                            false,
                            None,
                            "Next Plate  ·  Shortcut: ]",
                            "Next Folio Plate",
                        )
                        .clicked()
                        {
                            self.wrapped_slide = (slide_idx + 1).min(5);
                            self.wrapped_slide_started = Instant::now();
                        }
                        if icon_button(
                            ui,
                            UiIcon::ChevronLeft,
                            CONTROL_H_COMPACT,
                            false,
                            None,
                            "Previous Plate  ·  Shortcut: [",
                            "Previous Folio Plate",
                        )
                        .clicked()
                        {
                            self.wrapped_slide = slide_idx.saturating_sub(1);
                            self.wrapped_slide_started = Instant::now();
                        }
                        if toggle_chip(
                            ui,
                            if self.wrapped_auto_advance { "AUTO" } else { "MANUAL" },
                            self.wrapped_auto_advance,
                            ACCENT_SIGNAL,
                        )
                        .on_hover_text("Toggle 7-second automatic plate advance")
                        .clicked()
                        {
                            self.wrapped_auto_advance = !self.wrapped_auto_advance;
                            self.wrapped_slide_started = Instant::now();
                        }
                    });
                });

                ui.add_space(10.0);
                h_hairline(ui, BORDER_SUBTLE);
                ui.add_space(16.0);

                // ── 6 Distinct Architectural Folio Plates ───────────────────────────────
                match slide_idx {
                    0 => self.render_plate_chronology(ui, report),
                    1 => self.render_plate_top_tracks(ui, report, top_art_tex.as_ref()),
                    2 => self.render_plate_top_artists(ui, report),
                    3 => self.render_plate_top_albums(ui, report),
                    4 => self.render_plate_signal_fidelity(ui, report),
                    _ => self.render_plate_colophon(ui, report),
                }
            });

        // Restrained architectural registration ticks & top-left 4% signal corner wash
        let r = card_resp.response.rect;
        paint_registration_ticks(ui.painter(), r.shrink(7.0), BORDER_STRONG);
    }

    fn render_plate_chronology(&self, ui: &mut egui::Ui, report: &WrappedReport) {
        let (hero_val, hero_unit) = if report.total_seconds >= 7200.0 {
            (format!("{:.1}", report.total_seconds / 3600.0), "HOURS ON DECK")
        } else {
            (format!("{:.0}", (report.total_seconds / 60.0).max(1.0)), "MINUTES ON DECK")
        };

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            ui.label(editorial_text(&hero_val, 52.0, TEXT_PRIMARY));
            ui.vertical(|ui| {
                ui.add_space(12.0);
                ui.label(swiss_kicker(hero_unit, ACCENT_SIGNAL));
                ui.label(
                    egui::RichText::new(format!(
                        "{} total · {} recordings · {} active days",
                        format_duration_editorial(report.total_seconds),
                        report.unique_tracks,
                        report.active_days
                    ))
                    .size(11.5)
                    .monospace()
                    .color(TEXT_SECONDARY),
                );
            });
        });

        ui.add_space(14.0);

        // Responsive Chronology Ledger (3-column wide / 2+1 compact)
        if ui.available_width() < 520.0 {
            ui.columns(2, |cols| {
                wrapped_stat_cell(
                    &mut cols[0],
                    "SESSIONS LOGGED",
                    &format!("{}", report.qualifying_plays),
                    &format!("{} captures", report.total_sessions),
                    TEXT_PRIMARY,
                );
                wrapped_stat_cell(
                    &mut cols[1],
                    "LONGEST STREAK",
                    &format!(
                        "{} {}",
                        report.longest_streak_days,
                        if report.longest_streak_days == 1 { "DAY" } else { "DAYS" }
                    ),
                    &format!("Peak · {}", report.peak_weekday_label),
                    TEXT_PRIMARY,
                );
            });
            ui.add_space(6.0);
            wrapped_stat_cell(
                ui,
                "PEAK LISTENING WINDOW",
                &format!("{:02}:00", report.peak_hour),
                &report.chronology_tag,
                ACCENT_SIGNAL,
            );
        } else {
            ui.columns(3, |cols| {
                wrapped_stat_cell(
                    &mut cols[0],
                    "SESSIONS LOGGED",
                    &format!("{}", report.qualifying_plays),
                    &format!("{} total captures", report.total_sessions),
                    TEXT_PRIMARY,
                );
                wrapped_stat_cell(
                    &mut cols[1],
                    "LONGEST STREAK",
                    &format!(
                        "{} {}",
                        report.longest_streak_days,
                        if report.longest_streak_days == 1 { "DAY" } else { "DAYS" }
                    ),
                    &format!("Peak day · {}", report.peak_weekday_label),
                    TEXT_PRIMARY,
                );
                wrapped_stat_cell(
                    &mut cols[2],
                    "PEAK LISTENING WINDOW",
                    &format!("{:02}:00", report.peak_hour),
                    &report.chronology_tag,
                    ACCENT_SIGNAL,
                );
            });
        }

        ui.add_space(16.0);
        ui.label(swiss_kicker("24-HOUR STUDIO ACTIVITY HORIZON (LOCAL CLOCK)", TEXT_MUTED));
        ui.add_space(6.0);

        // Bespoke Painted 24-Hour Studio Histogram
        egui::Frame::new()
            .fill(BG_WELL)
            .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(egui::Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let max_h = report
                    .hourly_seconds
                    .iter()
                    .copied()
                    .fold(1.0_f64, f64::max);

                let (rect, resp) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 96.0),
                    egui::Sense::hover(),
                );
                let p = ui.painter_at(rect);
                let baseline_y = rect.bottom() - 18.0;
                let plot_top = rect.top() + 6.0;
                let plot_h = (baseline_y - plot_top).max(12.0);

                p.line_segment(
                    [egui::pos2(rect.left(), baseline_y), egui::pos2(rect.right(), baseline_y)],
                    egui::Stroke::new(1.0_f32, BORDER_SUBTLE),
                );

                let slot_w = rect.width() / 24.0;
                let bar_w = (slot_w - 4.0).max(4.0);
                let mut hovered_hr: Option<(usize, f64)> = None;

                for (h, &secs) in report.hourly_seconds.iter().enumerate() {
                    let bx = rect.left() + h as f32 * slot_w + (slot_w - bar_w) * 0.5;
                    let norm = (secs / max_h) as f32;
                    let col = if h as u8 == report.peak_hour && secs > 0.0 {
                        ACCENT_SIGNAL
                    } else if secs > 0.0 {
                        TEXT_PRIMARY.linear_multiply(0.85)
                    } else {
                        BORDER_SUBTLE
                    };
                    let bh = if secs > 0.0 {
                        (norm * plot_h).max(4.0)
                    } else {
                        2.0
                    };
                    let bar_r = egui::Rect::from_min_max(
                        egui::pos2(bx, baseline_y - bh),
                        egui::pos2(bx + bar_w, baseline_y),
                    );
                    p.rect_filled(bar_r, egui::CornerRadius::same(1), col);

                    if let Some(pos) = resp.hover_pos() {
                        if pos.x >= rect.left() + h as f32 * slot_w
                            && pos.x < rect.left() + (h + 1) as f32 * slot_w
                        {
                            hovered_hr = Some((h, secs));
                        }
                    }

                    if matches!(h, 0 | 6 | 12 | 18 | 23) {
                        let align = if h == 0 {
                            egui::Align2::LEFT_TOP
                        } else if h == 23 {
                            egui::Align2::RIGHT_TOP
                        } else {
                            egui::Align2::CENTER_TOP
                        };
                        let lx = if h == 0 {
                            rect.left()
                        } else if h == 23 {
                            rect.right()
                        } else {
                            bx + bar_w * 0.5
                        };
                        p.text(
                            egui::pos2(lx, baseline_y + 4.0),
                            align,
                            format!("{:02}:00", h),
                            egui::FontId::monospace(9.5),
                            TEXT_MUTED,
                        );
                    }
                }

                if let Some((hr, secs)) = hovered_hr {
                    resp.on_hover_text(format!(
                        "{:02}:00 – {:02}:59 · {}",
                        hr,
                        hr,
                        format_duration_editorial(secs)
                    ));
                }
            });
    }

    fn render_plate_top_tracks(
        &mut self,
        ui: &mut egui::Ui,
        report: &WrappedReport,
        top_art: Option<&egui::TextureHandle>,
    ) {
        let Some(top0) = report.top_tracks.first() else {
            ui.label(swiss_kicker("NO TRACKS RECORDED YET", TEXT_MUTED));
            return;
        };

        // Featured № 01 Recording Hero Card
        egui::Frame::new()
            .fill(BG_WELL)
            .stroke(egui::Stroke::new(1.0_f32, BORDER_STRONG))
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(egui::Margin::symmetric(14, 14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    // Recessed 74x74 cover plate
                    let (art_r, _) =
                        ui.allocate_exact_size(egui::vec2(74.0, 74.0), egui::Sense::hover());
                    let p = ui.painter();
                    p.rect(
                        art_r,
                        egui::CornerRadius::same(RADIUS_CONTROL),
                        BG_CARD,
                        egui::Stroke::new(1.0_f32, BORDER_STRONG),
                        egui::StrokeKind::Inside,
                    );
                    if let Some(tex) = top_art {
                        egui::Image::new(tex)
                            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                            .paint_at(ui, art_r.shrink(2.0));
                    } else {
                        p.circle_stroke(
                            art_r.center(),
                            22.0,
                            egui::Stroke::new(1.0_f32, BORDER_STRONG),
                        );
                        p.circle_filled(art_r.center(), 5.0, ACCENT_SIGNAL);
                    }

                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.label(swiss_kicker("NO. 01 · MOST PLAYED RECORDING", ACCENT_SIGNAL));
                        ui.add(
                            egui::Label::new(editorial_text(&top0.title, 24.0, TEXT_PRIMARY)).wrap(),
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
                            ui.label(
                                egui::RichText::new(&top0.artist)
                                    .size(12.0)
                                    .color(TEXT_SECONDARY),
                            );
                            if !top0.spec_badge.is_empty() {
                                stamp_tag(ui, &top0.spec_badge, TEXT_MUTED, BORDER_SUBTLE);
                            }
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} PLAYS · {} ({:.1}%)",
                                    top0.play_count,
                                    format_duration_editorial(top0.seconds),
                                    top0.share_pct
                                ))
                                .size(10.5)
                                .monospace()
                                .strong()
                                .color(TEXT_PRIMARY),
                            );
                        });
                    });
                });
            });

        ui.add_space(10.0);

        // Ranked Rows 02..=05
        let max_secs = top0.seconds.max(1.0);
        for tr in report.top_tracks.iter().skip(1).take(4) {
            let (row_r, _) =
                ui.allocate_exact_size(egui::vec2(ui.available_width(), 40.0), egui::Sense::hover());
            let fill_frac = (tr.seconds / max_secs).clamp(0.04, 1.0) as f32;
            let bar_r = egui::Rect::from_min_size(
                row_r.min,
                egui::vec2(row_r.width() * fill_frac, row_r.height()),
            );
            let p = ui.painter();
            p.rect_filled(
                bar_r,
                egui::CornerRadius::same(RADIUS_CONTROL),
                blend_tint(BG_CARD, TEXT_PRIMARY, 0.04),
            );
            p.line_segment(
                [row_r.left_bottom(), row_r.right_bottom()],
                egui::Stroke::new(1.0_f32, BORDER_SUBTLE),
            );

            let mut child =
                ui.new_child(egui::UiBuilder::new().max_rect(row_r.shrink2(egui::vec2(10.0, 6.0))));
            child.spacing_mut().interact_size.y = 14.0;
            child.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.label(
                    egui::RichText::new(format!("{:02}", tr.rank))
                        .size(11.0)
                        .monospace()
                        .strong()
                        .color(TEXT_MUTED),
                );
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(
                        egui::RichText::new(truncate_str(&tr.title, 44))
                            .size(12.5)
                            .strong()
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "{}{}",
                            truncate_str(&tr.artist, 28),
                            if tr.spec_badge.is_empty() {
                                String::new()
                            } else {
                                format!(" · {}", tr.spec_badge)
                            }
                        ))
                        .size(10.0)
                        .monospace()
                        .color(TEXT_SECONDARY),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "{}x · {}",
                            tr.play_count,
                            format_duration_editorial(tr.seconds)
                        ))
                        .size(10.5)
                        .monospace()
                        .color(TEXT_SECONDARY),
                    );
                });
            });
        }

        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if secondary_button(ui, "+ CREATE TOP TRACKS PLAYLIST", Some(ACCENT_SIGNAL))
                .on_hover_text("Create or update a local Sonora playlist with your top recordings from this archive")
                .clicked()
            {
                self.create_wrapped_top_playlist(report);
            }
        });
    }

    fn render_plate_top_artists(&self, ui: &mut egui::Ui, report: &WrappedReport) {
        let Some(top0) = report.top_artists.first() else {
            ui.label(swiss_kicker("NO ARTISTS RECORDED YET", TEXT_MUTED));
            return;
        };

        // Typographic Concert-Bill Lead Artist Frame
        egui::Frame::new()
            .fill(BG_WELL)
            .stroke(egui::Stroke::new(1.0_f32, BORDER_STRONG))
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(egui::Margin::symmetric(18, 16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.label(swiss_kicker("01 · PRIMARY ARTIST IN ROTATION", ACCENT_SIGNAL));
                ui.add(egui::Label::new(editorial_text(&top0.name, 34.0, TEXT_PRIMARY)).wrap());

                let (bar_r, _) =
                    ui.allocate_exact_size(egui::vec2(ui.available_width(), 4.0), egui::Sense::hover());
                let p = ui.painter();
                p.rect_filled(bar_r, egui::CornerRadius::same(1), BORDER_SUBTLE);
                let fill_w = (bar_r.width() * (top0.share_pct / 100.0)).max(8.0);
                p.rect_filled(
                    egui::Rect::from_min_size(bar_r.min, egui::vec2(fill_w, 4.0)),
                    egui::CornerRadius::same(1),
                    ACCENT_SIGNAL,
                );

                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(12.0, 4.0);
                    ui.label(
                        egui::RichText::new(format!("{:.1}% OF RUNTIME", top0.share_pct))
                            .size(10.5)
                            .monospace()
                            .strong()
                            .color(ACCENT_SIGNAL),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "{} · {} TRACKS",
                            format_duration_editorial(top0.seconds),
                            top0.distinct_tracks
                        ))
                        .size(10.5)
                        .monospace()
                        .color(TEXT_PRIMARY),
                    );
                    if !top0.top_track.is_empty() {
                        ui.label(
                            egui::RichText::new(format!("SIGNATURE · {}", top0.top_track))
                                .size(10.5)
                                .monospace()
                                .color(TEXT_SECONDARY),
                        );
                    }
                });
            });

        ui.add_space(12.0);

        // 2x2 Architectural Grid for #02..#05
        let rest: Vec<_> = report.top_artists.iter().skip(1).take(4).collect();
        if !rest.is_empty() {
            let narrow = ui.available_width() < 520.0;
            if narrow {
                for a in rest {
                    render_artist_grid_cell(ui, a);
                    ui.add_space(6.0);
                }
            } else {
                for pair in rest.chunks(2) {
                    ui.columns(2, |cols| {
                        render_artist_grid_cell(&mut cols[0], pair[0]);
                        if let Some(b) = pair.get(1) {
                            render_artist_grid_cell(&mut cols[1], b);
                        }
                    });
                    ui.add_space(6.0);
                }
            }
        }
    }

    fn render_plate_top_albums(&self, ui: &mut egui::Ui, report: &WrappedReport) {
        if report.top_albums.is_empty() {
            ui.label(swiss_kicker("NO ALBUMS RECORDED YET", TEXT_MUTED));
            return;
        }

        ui.horizontal(|ui| {
            ui.label(swiss_kicker("PRESSING / RELEASE CATALOG", TEXT_MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(swiss_kicker(
                    &format!("{} UNIQUE RELEASES", report.unique_albums),
                    TEXT_SECONDARY,
                ));
            });
        });
        ui.add_space(6.0);

        for alb in report.top_albums.iter().take(5) {
            let is_top = alb.rank == 1;
            egui::Frame::new()
                .fill(BG_WELL)
                .stroke(egui::Stroke::new(
                    1.0_f32,
                    if is_top { BORDER_STRONG } else { BORDER_SUBTLE },
                ))
                .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        ui.label(
                            egui::RichText::new(format!("{:02}", alb.rank))
                                .size(12.0)
                                .monospace()
                                .strong()
                                .color(if is_top { ACCENT_SIGNAL } else { TEXT_MUTED }),
                        );
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.add(
                                egui::Label::new(editorial_text(
                                    &alb.title,
                                    if is_top { 19.0 } else { 15.5 },
                                    TEXT_PRIMARY,
                                ))
                                .wrap(),
                            );
                            ui.label(
                                egui::RichText::new(&alb.artist)
                                    .size(10.5)
                                    .monospace()
                                    .color(TEXT_SECONDARY),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} · {:.1}%",
                                    format_duration_editorial(alb.seconds),
                                    alb.share_pct
                                ))
                                .size(10.5)
                                .monospace()
                                .strong()
                                .color(if is_top { TEXT_PRIMARY } else { TEXT_SECONDARY }),
                            );
                            stamp_tag(
                                ui,
                                &format!(
                                    "{} {}",
                                    alb.distinct_tracks,
                                    if alb.distinct_tracks == 1 { "TRK" } else { "TRKS" }
                                ),
                                TEXT_MUTED,
                                BORDER_SUBTLE,
                            );
                        });
                    });
                });
            ui.add_space(4.0);
        }
    }

    fn render_plate_signal_fidelity(&self, ui: &mut egui::Ui, report: &WrappedReport) {
        let fid = &report.fidelity;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            ui.label(editorial_text(
                &format!("{:.0}%", fid.lossless_total_pct),
                44.0,
                TEXT_PRIMARY,
            ));
            ui.vertical(|ui| {
                ui.add_space(10.0);
                ui.label(swiss_kicker("LOSSLESS SIGNAL RATIO", STATUS_ACTIVE));
                ui.label(
                    egui::RichText::new(
                        "Distribution across 1-bit DSD, Hi-Res PCM, CD Redbook, and standard codecs.",
                    )
                    .size(11.0)
                    .color(TEXT_SECONDARY),
                );
            });
        });

        ui.add_space(10.0);

        // Segmented Master Format Meter
        let segments = [
            ("DSD 1-BIT", fid.dsd_pct, fid.dsd_secs, STATUS_WARN),
            ("HI-RES PCM", fid.hires_pct, fid.hires_lossless_secs, ACCENT_SIGNAL),
            ("CD LOSSLESS", fid.cd_pct, fid.cd_lossless_secs, STATUS_ACTIVE),
            ("STANDARD", fid.lossy_pct, fid.standard_lossy_secs, TEXT_MUTED),
        ];

        egui::Frame::new()
            .fill(BG_WELL)
            .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(egui::Margin::symmetric(12, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let (bar_rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 18.0),
                    egui::Sense::hover(),
                );
                let p = ui.painter();
                p.rect_filled(bar_rect, egui::CornerRadius::same(2), BG_CHASSIS);

                let active_segs: Vec<_> = segments
                    .iter()
                    .filter(|(_, pct_v, _, _)| *pct_v > 0.2)
                    .collect();
                if !active_segs.is_empty() {
                    let gap = 2.0_f32;
                    let total_gaps = gap * (active_segs.len().saturating_sub(1) as f32);
                    let usable_w = (bar_rect.width() - total_gaps).max(1.0);
                    let pct_sum: f32 = active_segs.iter().map(|s| s.1).sum::<f32>().max(1.0);
                    let mut x = bar_rect.left();
                    for (idx, (_, pct_v, _, col)) in active_segs.iter().enumerate() {
                        let seg_w = if idx + 1 == active_segs.len() {
                            (bar_rect.right() - x).max(2.0)
                        } else {
                            (usable_w * (*pct_v / pct_sum)).max(4.0)
                        };
                        p.rect_filled(
                            egui::Rect::from_min_size(
                                egui::pos2(x, bar_rect.top()),
                                egui::vec2(seg_w, bar_rect.height()),
                            ),
                            egui::CornerRadius::same(1),
                            *col,
                        );
                        x += seg_w + gap;
                    }
                }

                ui.add_space(10.0);
                for pair in segments.chunks(2) {
                    ui.columns(2, |cols| {
                        for (c_idx, (lbl, pct_v, secs, col)) in pair.iter().enumerate() {
                            cols[c_idx].horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let (sq, _) = ui.allocate_exact_size(
                                    egui::vec2(8.0, 8.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().rect_filled(sq, egui::CornerRadius::same(1), *col);
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} {:.0}% ({})",
                                        lbl,
                                        pct_v,
                                        format_duration_editorial(*secs)
                                    ))
                                    .size(10.0)
                                    .monospace()
                                    .color(if *pct_v > 0.1 { TEXT_PRIMARY } else { TEXT_MUTED }),
                                );
                            });
                        }
                    });
                    ui.add_space(4.0);
                }
            });

        ui.add_space(12.0);

        // 2x2 Hardware Telemetry Matrix
        ui.columns(2, |cols| {
            wrapped_stat_cell(
                &mut cols[0],
                "PEAK SOURCE MASTER",
                &fid.peak_source_spec,
                "Highest native source specification logged",
                TEXT_PRIMARY,
            );
            cols[0].add_space(8.0);
            wrapped_stat_cell(
                &mut cols[0],
                "SIGNAL PATH PURITY",
                &format!("{:.0}% BIT-PERFECT", fid.bit_perfect_pct),
                &format!(
                    "Upsampled {:.0}% · EQ {:.0}%",
                    fid.upsampled_pct, fid.eq_active_pct
                ),
                STATUS_ACTIVE,
            );

            wrapped_stat_cell(
                &mut cols[1],
                "PEAK DAC CLOCK RATE",
                &fid.peak_output_label,
                "Maximum hardware stage output sample rate",
                ACCENT_SIGNAL,
            );
            cols[1].add_space(8.0);
            wrapped_stat_cell(
                &mut cols[1],
                "PRIMARY OUTPUT DEVICE",
                &truncate_str(&fid.primary_dac, 32),
                "Most utilized DAC / endpoint",
                TEXT_PRIMARY,
            );
        });
    }

    fn render_plate_colophon(&mut self, ui: &mut egui::Ui, report: &WrappedReport) {
        egui::Frame::new()
            .fill(BG_WELL)
            .stroke(egui::Stroke::new(1.0_f32, BORDER_STRONG))
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(egui::Margin::symmetric(16, 11))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.label(swiss_kicker(&report.archetype_code, ACCENT_SIGNAL));
                ui.add(
                    egui::Label::new(editorial_text(&report.archetype_title, 24.0, TEXT_PRIMARY))
                        .wrap(),
                );
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(&report.archetype_note)
                            .size(11.0)
                            .monospace()
                            .color(TEXT_SECONDARY),
                    )
                    .wrap(),
                );
            });

        ui.add_space(8.0);

        let top_artist = report
            .top_artists
            .first()
            .map(|a| a.name.as_str())
            .unwrap_or("—");
        let top_track = report
            .top_tracks
            .first()
            .map(|t| t.title.as_str())
            .unwrap_or("—");
        let top_album = report
            .top_albums
            .first()
            .map(|a| a.title.as_str())
            .unwrap_or("—");
        let dev_summary = if report.devices_merged.is_empty() {
            "Local Deck Only".to_string()
        } else {
            report
                .devices_merged
                .iter()
                .map(|d| format!("{} ({})", d.platform.to_uppercase(), d.event_count))
                .collect::<Vec<_>>()
                .join(" + ")
        };

        egui::Frame::new()
            .fill(BG_WELL)
            .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
            .inner_margin(egui::Margin::symmetric(14, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                egui::Grid::new("wrapped_colophon_spec_grid")
                    .num_columns(2)
                    .spacing([16.0, 4.0])
                    .show(ui, |ui| {
                        colophon_row(
                            ui,
                            "TOTAL RUNTIME",
                            &format!(
                                "{} ({} sessions)",
                                format_duration_editorial(report.total_seconds),
                                report.qualifying_plays
                            ),
                        );
                        colophon_row(ui, "TOP ARTIST", top_artist);
                        colophon_row(ui, "TOP RECORDING", top_track);
                        colophon_row(ui, "TOP PRESSING", top_album);
                        colophon_row(
                            ui,
                            "SIGNAL FIDELITY",
                            &format!(
                                "{:.0}% Lossless · Peak {}",
                                report.fidelity.lossless_total_pct, report.fidelity.peak_source_spec
                            ),
                        );
                        colophon_row(ui, "DEVICES MERGED", &dev_summary);
                    });
            });

        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
            if secondary_button(ui, "+ SAVE TOP TRACKS PLAYLIST", Some(ACCENT_SIGNAL)).clicked() {
                self.create_wrapped_top_playlist(report);
            }
            if secondary_button(ui, "OPEN SYNC & LEDGER", None).clicked() {
                self.wrapped_view = WrappedViewMode::LedgerSync;
            }
        });
    }

    fn render_wrapped_ledger_sync(
        &mut self,
        ui: &mut egui::Ui,
        report: &WrappedReport,
        sync: &WrappedSyncStatus,
    ) {
        // Module 01: Desktop <-> Android Cross-Device Sync
        swiss_module(ui, "01", "CROSS-DEVICE SYNC · DESKTOP & ANDROID", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 6.0);
                stamp_tag(
                    ui,
                    &format!("DECK · {}", sync.local_device_name.to_uppercase()),
                    TEXT_PRIMARY,
                    BORDER_SUBTLE,
                );
                if let Some(ref ep) = sync.lan_endpoint {
                    stamp_tag(ui, &format!("WI-FI ENDPOINT · {}", ep), STATUS_ACTIVE, BORDER_SUBTLE);
                } else {
                    stamp_tag(ui, "WI-FI LISTENER STANDBY", TEXT_MUTED, BORDER_SUBTLE);
                }
                stamp_tag(
                    ui,
                    &format!("{} STORED SESSIONS", sync.total_stored_events),
                    TEXT_SECONDARY,
                    BORDER_SUBTLE,
                );
            });

            if !report.devices_merged.is_empty() {
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
                    ui.label(swiss_kicker("MERGED SOURCES", TEXT_MUTED));
                    for dev in &report.devices_merged {
                        stamp_tag(
                            ui,
                            &format!(
                                "{} · {} ({})",
                                dev.device_name.to_uppercase(),
                                format_duration_editorial(dev.seconds),
                                dev.event_count
                            ),
                            TEXT_SECONDARY,
                            BORDER_SUBTLE,
                        );
                    }
                });
            }

            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 8.0);
                if toggle_chip(
                    ui,
                    if sync.auto_sync_lan {
                        "AUTO-SYNC ON WI-FI · ON"
                    } else {
                        "AUTO-SYNC ON WI-FI · OFF"
                    },
                    sync.auto_sync_lan,
                    STATUS_ACTIVE,
                )
                .clicked()
                {
                    self.wrapped.set_auto_sync_lan(!sync.auto_sync_lan);
                }

                if secondary_button(
                    ui,
                    if sync.sync_in_progress {
                        "SYNCING…"
                    } else {
                        "SCAN & SYNC NOW"
                    },
                    Some(ACCENT_SIGNAL),
                )
                .clicked()
                {
                    self.wrapped.trigger_sync(None);
                }

                if secondary_button(ui, "EXPORT JSON…", None)
                    .on_hover_text("Save portable Wrapped archive file to merge on Android")
                    .clicked()
                {
                    self.export_wrapped_bundle_dialog();
                }

                if secondary_button(ui, "IMPORT & MERGE JSON…", None)
                    .on_hover_text("Merge a sync archive exported from Sonora Android or another PC")
                    .clicked()
                {
                    self.import_wrapped_bundle_dialog();
                }
            });

            if let Some(ref msg) = sync.last_sync_message {
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(msg)
                        .size(10.5)
                        .monospace()
                        .color(if msg.contains("FAILED") {
                            STATUS_WARN
                        } else {
                            STATUS_ACTIVE
                        }),
                );
            }

            if !sync.discovered_peers.is_empty() {
                ui.add_space(10.0);
                ui.label(swiss_kicker("DISCOVERED SONORA PEERS ON LAN", STATUS_ACTIVE));
                ui.add_space(4.0);
                for peer in &sync.discovered_peers {
                    egui::Frame::new()
                        .fill(BG_WELL)
                        .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
                        .inner_margin(egui::Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(&peer.device_name)
                                        .size(11.5)
                                        .strong()
                                        .color(TEXT_PRIMARY),
                                );
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} · {} · {} sessions",
                                        peer.platform.to_uppercase(),
                                        peer.addr,
                                        peer.event_count
                                    ))
                                    .size(10.5)
                                    .monospace()
                                    .color(TEXT_SECONDARY),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if secondary_button(ui, "SYNC", Some(STATUS_ACTIVE))
                                            .clicked()
                                        {
                                            self.wrapped.trigger_sync(Some(&peer.addr));
                                        }
                                    },
                                );
                            });
                        });
                    ui.add_space(4.0);
                }
            }

            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                ui.label(swiss_kicker("DIRECT IP:PORT", TEXT_MUTED));
                let edit_w = (ui.available_width() - 160.0).clamp(140.0, 260.0);
                let resp = ui.add_sized(
                    egui::vec2(edit_w, CONTROL_H_COMPACT),
                    egui::TextEdit::singleline(&mut self.wrapped_manual_peer_buf).hint_text(
                        egui::RichText::new("192.168.1.42:45872")
                            .monospace()
                            .color(TEXT_MUTED),
                    ),
                );
                let enter_pressed =
                    resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (secondary_button(ui, "CONNECT & MERGE", None).clicked() || enter_pressed)
                    && !self.wrapped_manual_peer_buf.trim().is_empty()
                {
                    let addr = self.wrapped_manual_peer_buf.trim().to_string();
                    self.wrapped.trigger_sync(Some(&addr));
                }
            });
        });

        ui.add_space(12.0);

        // Module 02: Complete Archive Ledger
        swiss_module(ui, "02", &format!("COMPLETE ARCHIVE LEDGER · {}", report.period_label), |ui| {
            if report.total_sessions == 0 {
                ui.label(
                    egui::RichText::new(
                        "No local or synced playback sessions yet. Play tracks for 10+ seconds or import/sync from Android.",
                    )
                    .size(11.5)
                    .color(TEXT_SECONDARY),
                );
                return;
            }

            let narrow = ui.available_width() < 540.0;
            if narrow {
                render_ledger_tracks_block(ui, report);
                ui.add_space(12.0);
                render_ledger_artists_block(ui, report);
            } else {
                ui.columns(2, |cols| {
                    render_ledger_tracks_block(&mut cols[0], report);
                    render_ledger_artists_block(&mut cols[1], report);
                });
            }

            if !report.recent_sessions.is_empty() {
                ui.add_space(12.0);
                h_hairline(ui, BORDER_SUBTLE);
                ui.add_space(8.0);
                ui.label(swiss_kicker("RECENT PLAYBACK SESSIONS", TEXT_MUTED));
                ui.add_space(6.0);
                for row in report.recent_sessions.iter().take(12) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.label(
                            egui::RichText::new(&row.date_time)
                                .size(10.0)
                                .monospace()
                                .color(TEXT_MUTED),
                        );
                        stamp_tag(ui, &row.platform, TEXT_SECONDARY, BORDER_SUBTLE);
                        ui.label(
                            egui::RichText::new(format!(
                                "{} — {}",
                                truncate_str(&row.title, 32),
                                truncate_str(&row.artist, 20)
                            ))
                            .size(11.0)
                            .color(TEXT_PRIMARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(format_duration_editorial(row.duration_secs))
                                    .size(10.0)
                                    .monospace()
                                    .color(TEXT_SECONDARY),
                            );
                        });
                    });
                    ui.add_space(3.0);
                }
            }
        });
    }
}

fn paint_registration_ticks(painter: &egui::Painter, rect: egui::Rect, color: egui::Color32) {
    let tick = 7.0_f32;
    let stroke = egui::Stroke::new(1.0_f32, color);
    // Top-left
    painter.line_segment([rect.left_top(), rect.left_top() + egui::vec2(tick, 0.0)], stroke);
    painter.line_segment([rect.left_top(), rect.left_top() + egui::vec2(0.0, tick)], stroke);
    // Top-right
    painter.line_segment([rect.right_top(), rect.right_top() - egui::vec2(tick, 0.0)], stroke);
    painter.line_segment([rect.right_top(), rect.right_top() + egui::vec2(0.0, tick)], stroke);
    // Bottom-left
    painter.line_segment([rect.left_bottom(), rect.left_bottom() + egui::vec2(tick, 0.0)], stroke);
    painter.line_segment([rect.left_bottom(), rect.left_bottom() - egui::vec2(0.0, tick)], stroke);
    // Bottom-right
    painter.line_segment([rect.right_bottom(), rect.right_bottom() - egui::vec2(tick, 0.0)], stroke);
    painter.line_segment([rect.right_bottom(), rect.right_bottom() - egui::vec2(0.0, tick)], stroke);
}

fn wrapped_stat_cell(
    ui: &mut egui::Ui,
    kicker: &str,
    value: &str,
    sub: &str,
    value_col: egui::Color32,
) {
    egui::Frame::new()
        .fill(BG_WELL)
        .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.label(swiss_kicker(kicker, TEXT_MUTED));
            ui.add(
                egui::Label::new(
                    egui::RichText::new(value)
                        .size(15.5)
                        .monospace()
                        .strong()
                        .color(value_col),
                )
                .wrap(),
            );
            ui.add(
                egui::Label::new(
                    egui::RichText::new(sub)
                        .size(10.0)
                        .monospace()
                        .color(TEXT_SECONDARY),
                )
                .wrap(),
            );
        });
}

fn render_artist_grid_cell(ui: &mut egui::Ui, a: &crate::wrapped::RankedArtist) {
    egui::Frame::new()
        .fill(BG_WELL)
        .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("{:02}", a.rank))
                        .size(10.5)
                        .monospace()
                        .strong()
                        .color(ACCENT_SIGNAL),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!("{:.1}%", a.share_pct))
                            .size(10.5)
                            .monospace()
                            .color(TEXT_SECONDARY),
                    );
                });
            });
            ui.add(egui::Label::new(editorial_text(&a.name, 16.5, TEXT_PRIMARY)).wrap());
            ui.label(
                egui::RichText::new(format!(
                    "{} · {} tracks",
                    format_duration_editorial(a.seconds),
                    a.distinct_tracks
                ))
                .size(10.0)
                .monospace()
                .color(TEXT_MUTED),
            );
        });
}

fn colophon_row(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.label(swiss_kicker(label, TEXT_MUTED));
    ui.add(
        egui::Label::new(
            egui::RichText::new(value)
                .size(11.0)
                .monospace()
                .strong()
                .color(TEXT_PRIMARY),
        )
        .wrap(),
    );
    ui.end_row();
}

fn render_ledger_tracks_block(ui: &mut egui::Ui, report: &WrappedReport) {
    ui.label(swiss_kicker("TOP RECORDINGS", TEXT_MUTED));
    ui.add_space(6.0);
    for tr in report.top_tracks.iter().take(12) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(
                egui::RichText::new(format!("{:02}", tr.rank))
                    .size(10.0)
                    .monospace()
                    .color(if tr.rank == 1 { ACCENT_SIGNAL } else { TEXT_MUTED }),
            );
            ui.label(
                egui::RichText::new(truncate_str(&tr.title, 26))
                    .size(11.5)
                    .color(TEXT_PRIMARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "{}x · {}",
                        tr.play_count,
                        format_duration_editorial(tr.seconds)
                    ))
                    .size(10.0)
                    .monospace()
                    .color(TEXT_SECONDARY),
                );
            });
        });
        ui.add_space(3.0);
    }
}

fn render_ledger_artists_block(ui: &mut egui::Ui, report: &WrappedReport) {
    ui.label(swiss_kicker("TOP ARTISTS", TEXT_MUTED));
    ui.add_space(6.0);
    for art in report.top_artists.iter().take(10) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(
                egui::RichText::new(format!("{:02}", art.rank))
                    .size(10.0)
                    .monospace()
                    .color(if art.rank == 1 { ACCENT_SIGNAL } else { TEXT_MUTED }),
            );
            ui.label(
                egui::RichText::new(truncate_str(&art.name, 26))
                    .size(11.5)
                    .color(TEXT_PRIMARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "{:.1}% · {}",
                        art.share_pct,
                        format_duration_editorial(art.seconds)
                    ))
                    .size(10.0)
                    .monospace()
                    .color(TEXT_SECONDARY),
                );
            });
        });
        ui.add_space(3.0);
    }
}

impl AudioPlayerApp {
    fn render_bottom_transport(&mut self, ctx: &egui::Context) {
        let compact = ctx.screen_rect().width() < 920.0;

        egui::TopBottomPanel::bottom("transport_deck")
            .frame(
                egui::Frame::new()
                    .fill(BG_PANEL)
                    .inner_margin(egui::Margin::symmetric(18, 10))
                    .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE)),
            )
            .show(ctx, |ui| {
                // Row 1: Precision Tactile Scrub Rail (>= 24px vertical hit target — P2.2)
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let pos = if self.seeking {
                        self.seek_preview
                    } else {
                        self.status.position
                    };
                    let dur = self.status.duration.max(0.0);

                    ui.add_sized(
                        egui::vec2(48.0, 24.0),
                        egui::Label::new(
                            egui::RichText::new(format_time(pos))
                                .monospace()
                                .size(11.0)
                                .color(TEXT_PRIMARY),
                        ),
                    );

                    let rail_w = (ui.available_width() - 58.0).max(120.0);
                    let (rect, resp) = ui.allocate_exact_size(
                        egui::vec2(rail_w, 24.0),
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

                    // Track background
                    p.line_segment(
                        [egui::pos2(rect.left(), cy), egui::pos2(rect.right(), cy)],
                        egui::Stroke::new(2.0_f32, BORDER_SUBTLE),
                    );
                    let head_x = rect.left() + rect.width() * frac;
                    if frac > 0.0 {
                        p.line_segment(
                            [egui::pos2(rect.left(), cy), egui::pos2(head_x, cy)],
                            egui::Stroke::new(
                                if hovered || resp.dragged() { 3.0_f32 } else { 2.5_f32 },
                                ACCENT_SIGNAL,
                            ),
                        );
                    }
                    // Hover ghost marker & scrub time preview
                    if let Some(hpos) = resp.hover_pos() {
                        if dur > 0.0 && !resp.dragged() {
                            let h_frac =
                                ((hpos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
                            let hx = rect.left() + rect.width() * h_frac;
                            p.line_segment(
                                [egui::pos2(hx, cy - 5.0), egui::pos2(hx, cy + 5.0)],
                                egui::Stroke::new(1.0_f32, TEXT_MUTED),
                            );
                        }
                    }

                    // Tactile playhead thumb
                    let thumb_size = if hovered || resp.dragged() {
                        egui::vec2(6.0, 14.0)
                    } else {
                        egui::vec2(4.0, 12.0)
                    };
                    p.rect_filled(
                        egui::Rect::from_center_size(egui::pos2(head_x, cy), thumb_size),
                        egui::CornerRadius::same(1),
                        TEXT_PRIMARY,
                    );

                    if let Some(pointer) = resp.interact_pointer_pos() {
                        let new_frac =
                            ((pointer.x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64;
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
                                ((hpos.x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64;
                            resp.on_hover_text(format!("Seek to {}", format_time(h_frac * dur)));
                        }
                    }

                    ui.add_sized(
                        egui::vec2(48.0, 24.0),
                        egui::Label::new(
                            egui::RichText::new(format_time(dur))
                                .monospace()
                                .size(11.0)
                                .color(TEXT_MUTED),
                        ),
                    );
                });

                ui.add_space(6.0);

                // Row 2: Ergonomic Transport Cluster + Custom 24px Volume Rail + Compact Hardware Readout (P1.1, P2.2)
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    // Stop moved safely away from between Pause & Next to prevent accidental stops (P2.2)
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
                        self.wrapped.flush();
                        self.engine.send(AudioCommand::Stop);
                    }

                    v_hairline(ui, 20.0);

                    // Shuffle vector icon toggle
                    let shuf_tip = self
                        .config
                        .hotkeys
                        .tooltip_with_hotkey("Shuffle (Non-Repeating Deck)", HotkeyAction::ToggleShuffle);
                    if icon_button(
                        ui,
                        UiIcon::Shuffle,
                        CONTROL_H_STD,
                        self.config.shuffle,
                        Some(STATUS_ACTIVE),
                        &shuf_tip,
                        "Toggle shuffle",
                    )
                    .clicked()
                    {
                        self.toggle_shuffle(false);
                    }

                    // Core playback group tightly paired: Prev | Primary Play/Pause | Next (P2.2)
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

                    // Repeat vector icon toggle (Off / All / One)
                    let (rep_icon, rep_active, rep_desc) = match self.config.repeat_mode {
                        RepeatMode::Off => (UiIcon::Repeat, false, "Repeat: Off (click to cycle)"),
                        RepeatMode::All => (UiIcon::Repeat, true, "Repeat: All Tracks"),
                        RepeatMode::One => (UiIcon::RepeatOne, true, "Repeat: Single Track"),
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
                        Some(STATUS_ACTIVE),
                        &rep_tip,
                        rep_desc,
                    )
                    .clicked()
                    {
                        self.cycle_repeat_mode(false);
                    }

                    v_hairline(ui, 20.0);

                    // Volume Controls: Vector Mute + Custom >=24px Tactile Volume Slider + Fixed Tabular dB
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
                        Some(STATUS_DANGER),
                        &mute_tip,
                        "Toggle mute",
                    )
                    .clicked()
                    {
                        self.toggle_mute(false);
                    }

                    let vol_w = if compact { 82.0 } else { 114.0 };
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
                        egui::Stroke::new(2.0_f32, BORDER_SUBTLE),
                    );
                    let vx = vrect.left() + vrect.width() * vfrac;
                    if vfrac > 0.0 {
                        vp.line_segment(
                            [egui::pos2(vrect.left(), vcy), egui::pos2(vx, vcy)],
                            egui::Stroke::new(
                                2.5_f32,
                                if vol_enabled { TEXT_PRIMARY } else { TEXT_MUTED },
                            ),
                        );
                    }
                    vp.rect_filled(
                        egui::Rect::from_center_size(
                            egui::pos2(vx, vcy),
                            if vresp.hovered() || vresp.dragged() {
                                egui::vec2(5.0, 14.0)
                            } else {
                                egui::vec2(4.0, 11.0)
                            },
                        ),
                        egui::CornerRadius::same(1),
                        if vol_enabled { TEXT_PRIMARY } else { TEXT_MUTED },
                    );

                    if vol_enabled {
                        let mut vol_changed = false;
                        if let Some(ptr) = vresp.interact_pointer_pos() {
                            if vresp.clicked() || vresp.dragged() {
                                self.config.volume =
                                    ((ptr.x - vrect.left()) / vrect.width()).clamp(0.0, 1.0);
                                vol_changed = true;
                            }
                        }
                        if vresp.hovered() {
                            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
                            if wheel.abs() > 0.5 {
                                self.config.volume =
                                    (self.config.volume + wheel.signum() * 0.03).clamp(0.0, 1.0);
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
                    ui.add_sized(
                        egui::vec2(58.0, CONTROL_H_STD),
                        egui::Label::new(
                            egui::RichText::new(vol_text)
                                .size(10.5)
                                .monospace()
                                .color(TEXT_SECONDARY),
                        ),
                    );

                    // Compact Auto-Volume vector icon toggle (detailed dB lives once in Center Stage — P1.5)
                    let av_mode = self.config.auto_volume.mode;
                    let av_active = av_mode != AutoVolumeMode::Off;
                    let av_accent = if self.status.auto_volume.peak_limited
                        || self.status.auto_volume.analyzing
                    {
                        STATUS_WARN
                    } else {
                        STATUS_ACTIVE
                    };
                    let av_base = match av_mode {
                        AutoVolumeMode::Off => format!(
                            "Auto Adjust Playback Volume: Off\nClick to cycle Off → Song → Album (Target {:.1} LUFS)",
                            self.config.auto_volume.target_lufs
                        ),
                        _ => {
                            let av = &self.status.auto_volume;
                            let detail = if av.bypassed_for_dop {
                                "Bypassed for DoP".to_string()
                            } else if av.analyzing {
                                "Analyzing ITU-R BS.1770-4 loudness…".to_string()
                            } else if let Some(lufs) = av.measured_lufs {
                                format!(
                                    "Measured {:.1} LUFS · Applied {:+.1} dB ({})",
                                    lufs, av.applied_gain_db, av.source_label
                                )
                            } else {
                                "Ready".to_string()
                            };
                            format!(
                                "Auto Adjust Playback Volume: {}\n{}\nClick to cycle Off → Song → Album",
                                av_mode.label(),
                                detail
                            )
                        }
                    };
                    let av_tip = self
                        .config
                        .hotkeys
                        .tooltip_with_hotkey(&av_base, HotkeyAction::CycleAutoVolume);
                    if icon_button(
                        ui,
                        UiIcon::AutoVolume,
                        CONTROL_H_STD,
                        av_active,
                        Some(av_accent),
                        &av_tip,
                        "Cycle Auto Adjust Playback Volume",
                    )
                    .clicked()
                    {
                        self.cycle_auto_volume_mode();
                    }

                    // Right-aligned compact hardware output readout (borderless read-only telemetry — P1.4, P1.5)
                    if !compact && self.status.output_sample_rate > 0 {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            self.render_telemetry_block(ui);
                        });
                    }
                });

                if compact && self.status.output_sample_rate > 0 {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        self.render_telemetry_block(ui);
                    });
                }
            });
    }

    fn render_telemetry_block(&self, ui: &mut egui::Ui) {
        let ch_str = if self.status.source_channels != self.status.output_channels {
            format!(
                "{}→{}CH",
                self.status.source_channels, self.status.output_channels
            )
        } else {
            format!("{}CH", self.status.output_channels)
        };
        let tele = format!(
            "OUT {} · {} · {}",
            format_rate(self.status.output_sample_rate),
            self.status.output_format_label,
            ch_str
        );
        let tip = if self.status.rate_clamped {
            format!(
                "Output DAC: {}\nDriver: {}\nClamped to {} (Target {} exceeds DAC limit)",
                self.status.output_device_name,
                self.status.output_backend_label,
                format_rate(self.status.output_sample_rate),
                format_rate(self.status.desired_sample_rate)
            )
        } else {
            format!(
                "Output DAC: {}\nDriver: {}",
                self.status.output_device_name, self.status.output_backend_label
            )
        };
        let led_col = if self.status.rate_clamped {
            STATUS_WARN
        } else if self.status.state == PlaybackState::Playing {
            ACCENT_SIGNAL
        } else {
            TEXT_MUTED
        };
        let text_col = if self.status.rate_clamped {
            STATUS_WARN
        } else {
            TEXT_SECONDARY
        };
        let galley = ui
            .painter()
            .layout_no_wrap(tele, egui::FontId::monospace(10.5), text_col);
        let pill_w = 10.0 + 6.0 + 7.0 + galley.size().x + 10.0;
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(pill_w, 24.0), egui::Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, egui::CornerRadius::same(RADIUS_CONTROL), BG_WELL);
        p.circle_filled(egui::pos2(rect.left() + 13.0, rect.center().y), 3.0, led_col);
        p.galley(
            egui::pos2(rect.left() + 23.0, rect.center().y - galley.size().y * 0.5),
            galley,
            text_col,
        );
        resp.on_hover_text(tip);
    }

    // ── Precision Painted Instruments (P2.4) ─────────────────────────────────

    fn paint_spectrum_analyzer(&self, ui: &mut egui::Ui, height: f32) {
        let width = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
        let p = ui.painter_at(rect);

        p.rect_filled(rect, egui::CornerRadius::same(RADIUS_CONTROL), BG_WELL);
        p.rect_stroke(
            rect,
            egui::CornerRadius::same(RADIUS_CONTROL),
            egui::Stroke::new(1.0_f32, BORDER_SUBTLE),
            egui::StrokeKind::Inside,
        );

        let left_gutter = 36.0_f32;
        let top_pad = 22.0_f32;
        let bot_pad = 18.0_f32;
        let right_pad = 10.0_f32;
        let plot = egui::Rect::from_min_max(
            egui::pos2(rect.left() + left_gutter, rect.top() + top_pad),
            egui::pos2(rect.right() - right_pad, rect.bottom() - bot_pad),
        );
        let max_h = plot.height().max(12.0);

        // Explicit dBFS unit label positioned cleanly above the 0 dBFS tick with clear separation (P2.4)
        p.text(
            egui::pos2(plot.left() - 5.0, rect.top() + 4.0),
            egui::Align2::RIGHT_TOP,
            "dBFS",
            egui::FontId::monospace(8.5),
            TEXT_MUTED,
        );

        // Uniform 12 dB steps across exact calibrated 0 .. -60 dBFS range (P2.4)
        let db_ticks: [i32; 6] = [0, -12, -24, -36, -48, -60];
        let grid_col = egui::Color32::from_rgb(28, 28, 35);
        for (i, &db) in db_ticks.iter().enumerate() {
            let frac = i as f32 / (db_ticks.len() - 1) as f32;
            let y = plot.top() + frac * max_h;
            p.line_segment(
                [egui::pos2(plot.left(), y), egui::pos2(plot.right(), y)],
                egui::Stroke::new(1.0_f32, grid_col),
            );
            p.text(
                egui::pos2(plot.left() - 5.0, y),
                egui::Align2::RIGHT_CENTER,
                format!("{}", db),
                egui::FontId::monospace(8.5),
                TEXT_MUTED,
            );
        }

        let bar_slot = (plot.width() / SPECTRUM_BANDS as f32).max(2.0);
        let bar_w = (bar_slot * 0.64).max(2.0);

        // Detect hovered frequency band for precision cursor readout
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

        for i in 0..SPECTRUM_BANDS {
            let val = self.spectrum.bands[i].clamp(0.0, 1.0);
            let pk = self.spectrum.peaks[i].clamp(0.0, 1.0);
            let x0 = plot.left() + i as f32 * bar_slot + (bar_slot - bar_w) * 0.5;
            let bar_h = val * max_h;
            let y_top = plot.bottom() - bar_h;
            let is_hov = hovered_band == Some(i);

            if is_hov {
                p.rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(plot.left() + i as f32 * bar_slot, plot.top()),
                        egui::pos2(plot.left() + (i + 1) as f32 * bar_slot, plot.bottom()),
                    ),
                    egui::CornerRadius::ZERO,
                    egui::Color32::from_rgba_unmultiplied(242, 239, 233, 12),
                );
            }

            let col = if val > 0.80 {
                ACCENT_SIGNAL
            } else if val > 0.50 {
                TEXT_PRIMARY
            } else {
                TEXT_SECONDARY
            };
            let draw_col = if is_hov { ACCENT_SIGNAL } else { col };

            if bar_h > 1.0 {
                p.rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(x0, y_top),
                        egui::pos2(x0 + bar_w, plot.bottom()),
                    ),
                    egui::CornerRadius::same(1),
                    draw_col,
                );
            }

            // Falling peak-hold cap
            if pk > 0.015 {
                let pk_y = (plot.bottom() - pk * max_h).clamp(plot.top(), plot.bottom() - 1.0);
                let cap_col = if pk > 0.88 {
                    STATUS_WARN
                } else {
                    ACCENT_SIGNAL
                };
                p.line_segment(
                    [egui::pos2(x0, pk_y), egui::pos2(x0 + bar_w, pk_y)],
                    egui::Stroke::new(1.5_f32, cap_col),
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
            let tx = (plot.left() + plot.width() * frac).clamp(plot.left() + 14.0, plot.right() - 18.0);
            p.text(
                egui::pos2(tx, rect.bottom() - 4.0),
                egui::Align2::CENTER_BOTTOM,
                lbl,
                egui::FontId::monospace(8.5),
                TEXT_MUTED,
            );
        }

        // Optional interactive hover readout (Hz · dBFS · Peak) in top-right corner (P2.4)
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
                egui::FontId::monospace(9.0),
                TEXT_PRIMARY,
            );
        }
    }

    fn paint_horizontal_channel_meters(
        &self,
        ui: &mut egui::Ui,
        ch_count: usize,
        labels: &[String],
    ) {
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
                            .size(10.0)
                            .monospace()
                            .strong()
                            .color(TEXT_SECONDARY),
                    ),
                );
                let meter_w = (ui.available_width() - 62.0).max(80.0);
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(meter_w, 10.0), egui::Sense::hover());
                let p = ui.painter_at(rect);
                p.rect_filled(rect, egui::CornerRadius::same(2), BG_WELL);
                p.rect_stroke(
                    rect,
                    egui::CornerRadius::same(2),
                    egui::Stroke::new(1.0_f32, BORDER_SUBTLE),
                    egui::StrokeKind::Inside,
                );

                let peak_norm = db_to_meter_norm(linear_to_db(peak));
                let rms_norm = db_to_meter_norm(linear_to_db(rms));
                let hold_norm = db_to_meter_norm(linear_to_db(hold));

                if peak_norm > 0.005 {
                    let col = if peak_norm > 0.94 {
                        STATUS_DANGER
                    } else if peak_norm > 0.78 {
                        STATUS_WARN
                    } else {
                        TEXT_SECONDARY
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
                        STATUS_ACTIVE,
                    );
                }

                if hold_norm > 0.01 {
                    let hx = rect.left() + 1.0 + (rect.width() - 2.0) * hold_norm;
                    p.line_segment(
                        [
                            egui::pos2(hx, rect.top() + 1.0),
                            egui::pos2(hx, rect.bottom() - 1.0),
                        ],
                        egui::Stroke::new(2.0_f32, TEXT_PRIMARY),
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
                        .size(10.0)
                        .monospace()
                        .color(TEXT_MUTED),
                    ),
                );
            });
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
                    .fill(BG_CARD)
                    .stroke(egui::Stroke::new(1.0_f32, BORDER_STRONG))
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
                        .rect_filled(led, egui::CornerRadius::same(2), SIGNAL);
                    ui.label(
                        egui::RichText::new("HOTKEYS & SHORTCUTS")
                            .size(13.5)
                            .strong()
                            .color(INK),
                    );

                    // Live Global Engine Status Stamp
                    let total_conflicts =
                        status.failed_actions.len() + status.failed_media_keys.len();
                    let (pill_txt, pill_col) = if !status.supported {
                        ("IN-APP ONLY".to_string(), INK_MUTE)
                    } else if status.suspended {
                        ("RECORDING · PAUSED".to_string(), BRASS)
                    } else if total_conflicts > 0 {
                        (
                            format!(
                                "GLOBAL: {} ACTIVE · {} CONFLICT",
                                status.registered_actions.len() + status.active_media_keys,
                                total_conflicts
                            ),
                            ALERT,
                        )
                    } else if self.config.hotkeys.global_enabled
                        || self.config.hotkeys.media_keys_enabled
                    {
                        (
                            format!(
                                "GLOBAL: {} ACTIVE",
                                status.registered_actions.len() + status.active_media_keys
                            ),
                            MINT,
                        )
                    } else {
                        ("GLOBAL: OFF".to_string(), INK_MUTE)
                    };
                    stamp_tag(ui, &pill_txt, pill_col, pill_col.linear_multiply(0.55));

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
                h_hairline(ui, RULE);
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
                                    .size(11.5)
                                    .color(INK),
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
                                    .size(11.5)
                                    .color(INK),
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
                                    .size(11.5)
                                    .color(INK_DIM),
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
                            .size(10.5)
                            .color(INK_MUTE),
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
                            .size(10.0)
                            .monospace()
                            .color(ALERT),
                        );
                    }
                });

                // ── Active Key Recorder Banner ──
                if let Some((rec_action, rec_scope)) = recording {
                    ui.add_space(SPACE_SM);
                    egui::Frame::new()
                        .fill(WELL)
                        .stroke(egui::Stroke::new(1.0_f32, SIGNAL))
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
                                    .size(11.0)
                                    .monospace()
                                    .strong()
                                    .color(SIGNAL),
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
                                .size(10.5)
                                .color(INK_DIM),
                            );
                            if rec_scope == HotkeyScope::Global {
                                ui.add_space(SPACE_XS);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(swiss_kicker("OR PICK MEDIA KEY:", INK_MUTE));
                                    for code in [
                                        HotkeyCode::MediaPlayPause,
                                        HotkeyCode::MediaNextTrack,
                                        HotkeyCode::MediaPrevTrack,
                                        HotkeyCode::MediaStop,
                                    ] {
                                        if ghost_button(ui, code.label(), Some(BRASS)).clicked() {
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
                            ui.label(swiss_kicker("ACTION", INK_MUTE));
                        },
                    );
                    ui.allocate_ui_with_layout(
                        egui::vec2(162.0, 16.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.label(swiss_kicker("IN-APP SHORTCUT", INK_MUTE));
                        },
                    );
                    ui.allocate_ui_with_layout(
                        egui::vec2(196.0, 16.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.label(swiss_kicker("GLOBAL (SYSTEM-WIDE)", INK_MUTE));
                        },
                    );
                });
                ui.add_space(SPACE_XS);
                h_hairline(ui, RULE);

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
                                        .size(10.0)
                                        .monospace()
                                        .strong()
                                        .color(SIGNAL),
                                );
                                ui.label(swiss_kicker(cat.title(), INK_DIM));
                            });
                            ui.add_space(SPACE_XS);

                            for &action in HotkeyAction::ALL {
                                if action.category() != cat {
                                    continue;
                                }
                                if action == HotkeyAction::TabWrapped
                                    && !self.wrapped.is_edition_active()
                                {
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
                                                        .color(INK),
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
                                                Some(SIGNAL)
                                            } else if !self.config.hotkeys.global_enabled
                                                || !status.supported
                                            {
                                                None
                                            } else if status.is_action_failed(action) {
                                                Some(ALERT)
                                            } else if status.is_action_registered(action) {
                                                Some(MINT)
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
                                h_hairline(ui, egui::Color32::from_rgb(24, 24, 30));
                            }
                        }
                    });

                ui.add_space(SPACE_SM);
                h_hairline(ui, RULE);
                ui.add_space(SPACE_SM);

                // ── Footer ──
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(
                            "Click any keycap to rebind · Green accent = registered globally with OS",
                        )
                        .size(10.5)
                        .color(INK_MUTE),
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
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG_PANEL;
    visuals.window_fill = BG_PANEL;
    visuals.extreme_bg_color = BG_WELL;
    visuals.faint_bg_color = BG_CARD;
    visuals.window_shadow = egui::epaint::Shadow::NONE;
    visuals.popup_shadow = egui::epaint::Shadow::NONE;
    visuals.window_stroke = egui::Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.window_corner_radius = egui::CornerRadius::same(RADIUS_PANEL);

    visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(RADIUS_CONTROL);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, TEXT_SECONDARY);

    visuals.widgets.inactive.bg_fill = BG_CONTROL;
    visuals.widgets.inactive.weak_bg_fill = BG_CONTROL;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(RADIUS_CONTROL);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, TEXT_PRIMARY);

    visuals.widgets.hovered.bg_fill = BG_CONTROL_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_CONTROL_HOVER;
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(RADIUS_CONTROL);
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, TEXT_PRIMARY);

    visuals.widgets.open.bg_fill = BG_CONTROL_HOVER;
    visuals.widgets.open.weak_bg_fill = BG_CONTROL_HOVER;
    visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.widgets.open.corner_radius = egui::CornerRadius::same(RADIUS_CONTROL);
    visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0_f32, TEXT_PRIMARY);

    visuals.widgets.active.bg_fill = BG_CONTROL_HOVER;
    visuals.widgets.active.weak_bg_fill = BG_CONTROL_HOVER;
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.5_f32, ACCENT_SIGNAL);
    visuals.widgets.active.corner_radius = egui::CornerRadius::same(RADIUS_CONTROL);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, TEXT_PRIMARY);

    visuals.selection.bg_fill = egui::Color32::from_rgba_unmultiplied(240, 90, 40, 56);
    visuals.selection.stroke = egui::Stroke::new(1.5_f32, ACCENT_SIGNAL);
    visuals.override_text_color = Some(TEXT_PRIMARY);
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = egui::vec2(SPACE_SM, SPACE_SM);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size.y = CONTROL_H_COMPACT;
    style.visuals.text_cursor.stroke = egui::Stroke::new(1.5_f32, ACCENT_SIGNAL);
    ctx.set_style(style);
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
    RepeatOne,
    VolumeHigh,
    VolumeLow,
    VolumeMuted,
    AutoVolume,
    Search,
    Close,
    Refresh,
    Sliders,
    Lyrics,
    Keyboard,
    JumpDown,
    ChevronLeft,
    ChevronRight,
    Sync,
}

fn paint_ui_icon(painter: &egui::Painter, rect: egui::Rect, icon: UiIcon, color: egui::Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height()) * 0.44;
    let stroke = egui::Stroke::new(1.5_f32, color);

    match icon {
        UiIcon::Play => {
            let pts = vec![
                egui::pos2(c.x - s * 0.52, c.y - s * 0.85),
                egui::pos2(c.x + s * 0.88, c.y),
                egui::pos2(c.x - s * 0.52, c.y + s * 0.85),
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
        UiIcon::Repeat | UiIcon::RepeatOne => {
            let l = c.x - s * 0.82;
            let r = c.x + s * 0.82;
            let t = c.y - s * 0.54;
            let b = c.y + s * 0.54;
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
            if matches!(icon, UiIcon::RepeatOne) {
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
        UiIcon::AutoVolume => {
            // 3 cleanly spaced studio loudness bars beneath a separated target ceiling reference line
            let y_ref = (c.y - s * 0.68).round() + 0.5;
            let y_base = (c.y + s * 0.72).round();
            painter.line_segment(
                [egui::pos2(c.x - s * 0.80, y_ref), egui::pos2(c.x + s * 0.80, y_ref)],
                egui::Stroke::new(1.25_f32, color.linear_multiply(0.75)),
            );
            let bar_w = 2.0_f32;
            let pitch = (s * 0.56).max(4.0);
            for (i, frac) in [-1.0_f32, 0.0, 1.0].into_iter().zip([0.52_f32, 0.86, 0.66]) {
                let bx = (c.x + i * pitch).round();
                let top = y_base - (y_base - (y_ref + 2.5)).max(3.0) * frac;
                painter.rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(bx - bar_w * 0.5, top),
                        egui::pos2(bx + bar_w * 0.5, y_base),
                    ),
                    egui::CornerRadius::same(1),
                    color,
                );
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
        UiIcon::ChevronLeft => {
            painter.line_segment(
                [egui::pos2(c.x + s * 0.25, c.y - s * 0.62), egui::pos2(c.x - s * 0.35, c.y)],
                stroke,
            );
            painter.line_segment(
                [egui::pos2(c.x - s * 0.35, c.y), egui::pos2(c.x + s * 0.25, c.y + s * 0.62)],
                stroke,
            );
        }
        UiIcon::ChevronRight => {
            painter.line_segment(
                [egui::pos2(c.x - s * 0.25, c.y - s * 0.62), egui::pos2(c.x + s * 0.35, c.y)],
                stroke,
            );
            painter.line_segment(
                [egui::pos2(c.x + s * 0.35, c.y), egui::pos2(c.x - s * 0.25, c.y + s * 0.62)],
                stroke,
            );
        }
        UiIcon::Sync => {
            let r = s * 0.62;
            let mut top_arc = Vec::with_capacity(9);
            let mut bot_arc = Vec::with_capacity(9);
            for i in 0..=8 {
                let t = i as f32 / 8.0;
                let a1 = -2.65 + t * 2.15;
                top_arc.push(egui::pos2(c.x + r * a1.cos(), c.y + r * a1.sin()));
                let a2 = 0.48 + t * 2.15;
                bot_arc.push(egui::pos2(c.x + r * a2.cos(), c.y + r * a2.sin()));
            }
            if let (Some(&t_end), Some(&b_end)) = (top_arc.last(), bot_arc.last()) {
                painter.add(egui::Shape::line(top_arc, stroke));
                painter.add(egui::Shape::line(bot_arc, stroke));
                painter.line_segment([t_end, t_end + egui::vec2(-s * 0.32, -s * 0.14)], stroke);
                painter.line_segment([t_end, t_end + egui::vec2(-s * 0.04, -s * 0.34)], stroke);
                painter.line_segment([b_end, b_end + egui::vec2(s * 0.32, s * 0.14)], stroke);
                painter.line_segment([b_end, b_end + egui::vec2(s * 0.04, s * 0.34)], stroke);
            }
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
    let active_col = accent.unwrap_or(STATUS_ACTIVE);

    let bg = if resp.is_pointer_button_down_on() {
        BG_WELL
    } else if active {
        blend_tint(if hovered { BG_CONTROL_HOVER } else { BG_CONTROL }, active_col, 0.12)
    } else if hovered {
        BG_CONTROL_HOVER
    } else {
        BG_CONTROL
    };
    let border = if focused {
        ACCENT_SIGNAL
    } else if active {
        active_col.linear_multiply(0.85)
    } else if hovered {
        BORDER_STRONG
    } else {
        BORDER_SUBTLE
    };
    let fg = if active {
        active_col
    } else if hovered {
        TEXT_PRIMARY
    } else {
        TEXT_SECONDARY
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

/// Strictly the ONE primary vermilion solid CTA in Sonora: Play / Pause transport control.
fn primary_play_button(ui: &mut egui::Ui, playing: bool, tooltip: &str) -> egui::Response {
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(96.0, CONTROL_H_STD), egui::Sense::click());
    let label = if playing { "PAUSE" } else { "PLAY" };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));

    let hovered = resp.hovered();
    let focused = resp.has_focus();
    let fill = if resp.is_pointer_button_down_on() {
        ACCENT_SIGNAL.linear_multiply(0.88)
    } else if hovered {
        ACCENT_SIGNAL_HOVER
    } else {
        ACCENT_SIGNAL
    };
    let border = if focused { TEXT_PRIMARY } else { fill };

    let p = ui.painter();
    p.rect(
        rect,
        egui::CornerRadius::same(RADIUS_CONTROL),
        fill,
        egui::Stroke::new(if focused { 1.5_f32 } else { 1.0_f32 }, border),
        egui::StrokeKind::Inside,
    );

    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 24.0, rect.center().y),
        egui::vec2(12.0, 12.0),
    );
    paint_ui_icon(
        p,
        icon_rect,
        if playing { UiIcon::Pause } else { UiIcon::Play },
        BG_CHASSIS,
    );

    p.text(
        egui::pos2(rect.left() + 38.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::monospace(11.0),
        BG_CHASSIS,
    );

    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(tooltip)
}

/// Paint GPU-interpolated vertical fade masks over top/bottom edges of a scroll region.
fn paint_vertical_fade_mask(
    painter: &egui::Painter,
    rect: egui::Rect,
    bg: egui::Color32,
    top_fade_h: f32,
    bottom_fade_h: f32,
) {
    let opaque = egui::Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), 255);
    let clear = egui::Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), 0);

    let paint_grad = |r: egui::Rect, c_top: egui::Color32, c_bot: egui::Color32| {
        if r.height() <= 0.5 || r.width() <= 0.5 {
            return;
        }
        let mut mesh = egui::epaint::Mesh::default();
        let uv = egui::epaint::WHITE_UV;
        mesh.vertices.push(egui::epaint::Vertex { pos: r.left_top(), uv, color: c_top });
        mesh.vertices.push(egui::epaint::Vertex { pos: r.right_top(), uv, color: c_top });
        mesh.vertices.push(egui::epaint::Vertex { pos: r.right_bottom(), uv, color: c_bot });
        mesh.vertices.push(egui::epaint::Vertex { pos: r.left_bottom(), uv, color: c_bot });
        mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
        painter.add(egui::Shape::mesh(mesh));
    };

    if top_fade_h > 0.5 {
        let top_r = egui::Rect::from_min_max(
            rect.left_top(),
            egui::pos2(rect.right(), (rect.top() + top_fade_h).min(rect.bottom())),
        );
        paint_grad(top_r, opaque, clear);
    }
    if bottom_fade_h > 0.5 {
        let bot_r = egui::Rect::from_min_max(
            egui::pos2(rect.left(), (rect.bottom() - bottom_fade_h).max(rect.top())),
            rect.right_bottom(),
        );
        paint_grad(bot_r, clear, opaque);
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
        ACCENT_SIGNAL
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
        .size(10.0)
        .monospace()
        .strong()
        .color(color)
}

/// Primary elevated module card: BG_CARD, 1px hairline border, 6px panel radius.
fn styled_group(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::group(ui.style())
        .fill(BG_CARD)
        .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(egui::CornerRadius::same(RADIUS_PANEL))
        .inner_margin(egui::Margin::symmetric(16, 12))
}

/// Nested recessed control/instrument well: BG_WELL, 1px hairline border, 6px panel radius.
fn styled_sub_group(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::group(ui.style())
        .fill(BG_WELL)
        .stroke(egui::Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(egui::CornerRadius::same(RADIUS_PANEL))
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
                    .size(10.0)
                    .monospace()
                    .strong()
                    .color(ACCENT_SIGNAL),
            );
            ui.label(
                egui::RichText::new("/")
                    .size(10.0)
                    .monospace()
                    .color(TEXT_MUTED),
            );
            ui.label(swiss_kicker(title, TEXT_SECONDARY));
        });
        ui.add_space(6.0);
        h_hairline(ui, BORDER_SUBTLE);
        ui.add_space(10.0);
        add_body(ui);
    });
}

/// Confirm / commit action button (used only inside dialogs/forms; Play/Pause is the sole solid orange CTA).
fn primary_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    secondary_button(ui, text, Some(ACCENT_SIGNAL))
}

/// Unified dark outlined secondary button: BG_CONTROL fill, 1px hairline, 3px radius, 28px height.
fn secondary_button(
    ui: &mut egui::Ui,
    text: &str,
    accent: Option<egui::Color32>,
) -> egui::Response {
    let fg = accent.unwrap_or(TEXT_PRIMARY);
    let border = accent.map(|c| c.linear_multiply(0.8)).unwrap_or(BORDER_SUBTLE);
    let resp = ui.add(
        egui::Button::new(
            egui::RichText::new(text)
                .size(10.5)
                .monospace()
                .strong()
                .color(fg),
        )
        .min_size(egui::vec2(0.0, CONTROL_H_COMPACT))
        .fill(BG_CONTROL)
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
        TEXT_PRIMARY
    } else {
        TEXT_SECONDARY
    };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), egui::FontId::monospace(10.0), fg);
    let dot_w = if dot_accent.is_some() { 12.0 } else { 0.0 };
    let w = 10.0 + dot_w + galley.size().x + 10.0;
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(w, CONTROL_H_COMPACT), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));

    let hovered = resp.hovered();
    let focused = resp.has_focus();
    let bg = if resp.is_pointer_button_down_on() {
        BG_WELL
    } else if hovered {
        BG_CONTROL_HOVER
    } else {
        BG_CONTROL
    };
    let border = if focused {
        ACCENT_SIGNAL
    } else if let Some(col) = dot_accent {
        if hovered {
            col
        } else {
            col.linear_multiply(0.55)
        }
    } else if hovered {
        BORDER_STRONG
    } else {
        BORDER_SUBTLE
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
        if hovered { TEXT_PRIMARY } else { fg },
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
    let fg = accent.unwrap_or(TEXT_SECONDARY);
    let border = accent.map(|c| c.linear_multiply(0.7)).unwrap_or(BORDER_SUBTLE);
    let resp = ui.add(
        egui::Button::new(egui::RichText::new(text).size(10.5).monospace().color(fg))
            .min_size(egui::vec2(0.0, CONTROL_H_COMPACT))
            .fill(BG_CONTROL)
            .stroke(egui::Stroke::new(1.0_f32, border))
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL)),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Segmented / underlined navigation tab with strong contrast and crisp 2px active indicator.
fn nav_tab_button(ui: &mut egui::Ui, label: &str, active: bool) -> egui::Response {
    let fg = if active { TEXT_PRIMARY } else { TEXT_SECONDARY };
    let fill = if active { BG_CONTROL } else { egui::Color32::TRANSPARENT };
    let mut rt = egui::RichText::new(label).size(10.5).monospace().color(fg);
    if active {
        rt = rt.strong();
    }
    let resp = ui.add(
        egui::Button::new(rt)
            .min_size(egui::vec2(0.0, CONTROL_H_COMPACT))
            .fill(fill)
            .stroke(egui::Stroke::NONE)
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL)),
    );
    if active {
        let r = resp.rect;
        ui.painter().line_segment(
            [
                egui::pos2(r.left() + 6.0, r.bottom() - 1.0),
                egui::pos2(r.right() - 6.0, r.bottom() - 1.0),
            ],
            egui::Stroke::new(2.0_f32, ACCENT_SIGNAL),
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
    let (fg, fill, border) = if selected {
        (TEXT_PRIMARY, blend_tint(BG_CONTROL_HOVER, accent, 0.12), accent)
    } else {
        (TEXT_SECONDARY, BG_CONTROL, BORDER_SUBTLE)
    };
    let mut rt = egui::RichText::new(text).size(10.5).monospace().color(fg);
    if selected {
        rt = rt.strong();
    }
    let resp = ui.add(
        egui::Button::new(rt)
            .min_size(egui::vec2(0.0, CONTROL_H_COMPACT))
            .fill(fill)
            .stroke(egui::Stroke::new(1.0_f32, border))
            .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL)),
    );
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Borderless / recessed read-only telemetry stamp — visually distinct from interactive buttons.
fn stamp_tag(ui: &mut egui::Ui, text: &str, fg: egui::Color32, _border: egui::Color32) {
    egui::Frame::new()
        .fill(BG_WELL)
        .corner_radius(egui::CornerRadius::same(RADIUS_CONTROL))
        .stroke(egui::Stroke::NONE)
        .inner_margin(egui::Margin::symmetric(7, 3))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(text)
                    .size(9.5)
                    .monospace()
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
        egui::Stroke::new(1.0_f32, RULE),
    );
}

fn paint_vertical_vu(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    peak: f32,
    rms: f32,
    hold: f32,
) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, egui::CornerRadius::same(3), WELL);
    p.rect_stroke(
        rect,
        egui::CornerRadius::same(3),
        egui::Stroke::new(1.0_f32, RULE),
        egui::StrokeKind::Inside,
    );

    let peak_n = db_to_meter_norm(linear_to_db(peak));
    let rms_n = db_to_meter_norm(linear_to_db(rms));
    let hold_n = db_to_meter_norm(linear_to_db(hold));
    let inner_h = (rect.height() - 2.0).max(1.0);

    if peak_n > 0.005 {
        let col = if peak_n > 0.92 {
            ALERT
        } else if peak_n > 0.75 {
            SIGNAL
        } else {
            BRASS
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
            MINT,
        );
    }

    if hold_n > 0.01 {
        let y = rect.bottom() - 1.0 - inner_h * hold_n;
        p.line_segment(
            [
                egui::pos2(rect.left() + 2.0, y),
                egui::pos2(rect.right() - 2.0, y),
            ],
            egui::Stroke::new(2.0_f32, INK),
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
        SIGNAL
    } else if let Some(col) = accent {
        col
    } else if bound {
        INK
    } else {
        INK_MUTE
    };
    let bg = if recording {
        egui::Color32::from_rgb(32, 18, 13)
    } else if bound {
        WELL
    } else {
        SURFACE_ALT
    };
    let border = if recording {
        SIGNAL
    } else if let Some(col) = accent {
        col.linear_multiply(0.75)
    } else if bound {
        RULE_STRONG
    } else {
        RULE
    };
    ui.add_sized(
        egui::vec2(width, 24.0),
        egui::Button::new(
            egui::RichText::new(text)
                .size(10.5)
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
