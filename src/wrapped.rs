use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use chrono::{Datelike, Local, NaiveDate, Timelike, Utc};
use serde::{Deserialize, Serialize};

use crate::audio::decoder::TrackInfo;
use crate::audio::PlaybackState;
use crate::config::{format_rate, AppConfig};
use crate::playlists::{PlaylistEntry, PlaylistLibrary};

pub const SYNC_UDP_PORT: u16 = 45871;
pub const SYNC_TCP_PORT_START: u16 = 45872;
pub const SYNC_TCP_PORT_END: u16 = 45876;
pub const SYNC_WIRE_HEADER: &str = "SONORA_SYNC_V1";
const MAX_SYNC_PAYLOAD_BYTES: u64 = 32 * 1024 * 1024;
const CHECKPOINT_INTERVAL_SECS: f64 = 20.0;
const MIN_SESSION_SECS: f64 = 10.0;
const SHORT_CLIP_MIN_SECS: f64 = 4.0;
const QUALIFYING_PLAY_SECS: f64 = 30.0;

pub const EDITION_WINDOW_DAYS: u32 = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WrappedPeriod {
    Last90Days,
    CurrentYear,
    Last30Days,
    AllTime,
}

impl WrappedPeriod {
    pub fn default_for_date(date: NaiveDate) -> Self {
        match date.month() {
            12 | 1 => Self::CurrentYear,
            _ => Self::Last90Days,
        }
    }

    pub fn default_now() -> Self {
        Self::default_for_date(Local::now().date_naive())
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Last90Days => "90d",
            Self::CurrentYear => "year",
            Self::Last30Days => "30d",
            Self::AllTime => "all",
        }
    }

    pub fn from_key(key: &str) -> Self {
        match key.trim().to_ascii_lowercase().as_str() {
            "90d" | "quarter" | "3m" => Self::Last90Days,
            "30d" | "month" | "last30" => Self::Last30Days,
            "all" | "alltime" | "all_time" => Self::AllTime,
            _ => Self::CurrentYear,
        }
    }

    pub fn label_for_year(self, year: i32) -> String {
        match self {
            Self::Last90Days => "3-MONTH EDITION".to_string(),
            Self::CurrentYear => format!("{} ARCHIVE", year),
            Self::Last30Days => "LAST 30 DAYS".to_string(),
            Self::AllTime => "COMPLETE ARCHIVE".to_string(),
        }
    }

    pub fn chip_label(self, year: i32) -> String {
        match self {
            Self::Last90Days => "3 MONTHS".to_string(),
            Self::CurrentYear => format!("{}", year),
            Self::Last30Days => "30 DAYS".to_string(),
            Self::AllTime => "ALL TIME".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WrappedEditionWindow {
    pub is_active: bool,
    pub edition_code: String,
    pub window_badge: String,
    pub closes_date: String,
    pub days_remaining: u32,
    pub next_release_date: String,
    pub days_until_next: i64,
}

fn month_abbrev(month: u32) -> &'static str {
    match month {
        3 => "MAR",
        6 => "JUN",
        9 => "SEP",
        _ => "DEC",
    }
}

fn edition_quarter_code(month: u32, year: i32) -> String {
    let q = match month {
        3 => "Q1",
        6 => "Q2",
        9 => "Q3",
        _ => "Q4",
    };
    format!("{} · {} {}", q, month_abbrev(month), year)
}

/// Pure quarterly edition schedule: visible 7 days every 3 months on the 1st–7th
/// of March, June, September, and December.
pub fn edition_window_at(date: NaiveDate) -> WrappedEditionWindow {
    let m = date.month();
    let d = date.day();
    let y = date.year();
    let is_quarter_month = matches!(m, 3 | 6 | 9 | 12);

    if is_quarter_month && d <= EDITION_WINDOW_DAYS {
        let days_remaining = EDITION_WINDOW_DAYS - d + 1;
        let badge = if days_remaining == 1 {
            "EDITION ACTIVE · FINAL DAY".to_string()
        } else {
            format!("EDITION ACTIVE · {}D LEFT", days_remaining)
        };
        return WrappedEditionWindow {
            is_active: true,
            edition_code: edition_quarter_code(m, y),
            window_badge: badge,
            closes_date: format!("{:04}-{:02}-{:02}", y, m, EDITION_WINDOW_DAYS),
            days_remaining,
            next_release_date: format!("{:04}-{:02}-01", y, m),
            days_until_next: 0,
        };
    }

    let (next_y, next_m) = if m < 3 {
        (y, 3)
    } else if m < 6 {
        (y, 6)
    } else if m < 9 {
        (y, 9)
    } else if m < 12 {
        (y, 12)
    } else {
        (y + 1, 3)
    };
    let next_date = NaiveDate::from_ymd_opt(next_y, next_m, 1).unwrap_or(date);
    let days_until = next_date.signed_duration_since(date).num_days().max(1);
    let next_str = next_date.format("%Y-%m-%d").to_string();

    WrappedEditionWindow {
        is_active: false,
        edition_code: edition_quarter_code(next_m, next_y),
        window_badge: format!("OPENS {} ({}D)", next_str, days_until),
        closes_date: String::new(),
        days_remaining: 0,
        next_release_date: next_str,
        days_until_next: days_until,
    }
}

pub fn current_edition_window() -> WrappedEditionWindow {
    let mut win = edition_window_at(Local::now().date_naive());
    if let Ok(raw) = std::env::var("SONORA_WRAPPED_FORCE_WINDOW") {
        let v = raw.trim().to_ascii_lowercase();
        if v == "0" || v == "false" || v == "off" {
            win.is_active = false;
        } else if v == "1" || v == "true" || v == "on" {
            win.is_active = true;
            if win.days_remaining == 0 {
                win.days_remaining = EDITION_WINDOW_DAYS;
                win.window_badge = format!("EDITION ACTIVE · {}D LEFT", EDITION_WINDOW_DAYS);
            }
        }
    }
    win
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ListenEvent {
    pub id: String,
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
    pub started_at_unix: i64,
    pub updated_at_unix: i64,
    pub local_date: String,
    pub local_hour: u8,
    pub local_weekday: u8,
    pub listened_secs: f64,
    pub track_duration_secs: f64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub file_hint: String,
    pub format: String,
    pub codec: String,
    pub sample_rate: u32,
    pub output_sample_rate: u32,
    pub bit_depth: u16,
    pub channels: u16,
    pub is_dsd: bool,
    pub is_hires: bool,
    pub bit_perfect: bool,
    pub upsampled: bool,
    pub eq_active: bool,
    pub output_device: String,
    pub is_demo: bool,
}

impl Default for ListenEvent {
    fn default() -> Self {
        Self {
            id: String::new(),
            device_id: String::new(),
            device_name: String::new(),
            platform: current_platform_name().to_string(),
            started_at_unix: 0,
            updated_at_unix: 0,
            local_date: String::new(),
            local_hour: 0,
            local_weekday: 0,
            listened_secs: 0.0,
            track_duration_secs: 0.0,
            title: String::new(),
            artist: String::new(),
            album: String::new(),
            file_hint: String::new(),
            format: String::new(),
            codec: String::new(),
            sample_rate: 0,
            output_sample_rate: 0,
            bit_depth: 16,
            channels: 2,
            is_dsd: false,
            is_hires: false,
            bit_perfect: false,
            upsampled: false,
            eq_active: false,
            output_device: String::new(),
            is_demo: false,
        }
    }
}

impl ListenEvent {
    fn is_qualifying_play(&self) -> bool {
        self.listened_secs >= QUALIFYING_PLAY_SECS
            || (self.track_duration_secs >= SHORT_CLIP_MIN_SECS
                && self.listened_secs >= self.track_duration_secs * 0.5)
    }

    fn is_recordable(&self) -> bool {
        self.listened_secs >= MIN_SESSION_SECS
            || (self.track_duration_secs >= SHORT_CLIP_MIN_SECS
                && self.listened_secs >= self.track_duration_secs * 0.5)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WrappedStore {
    pub version: u32,
    pub device_id: String,
    pub device_name: String,
    pub auto_sync_lan: bool,
    pub known_peers: Vec<String>,
    pub last_synced_unix: Option<i64>,
    pub last_synced_peer: Option<String>,
    pub next_seq: u64,
    pub events: Vec<ListenEvent>,
    #[serde(skip)]
    pub storage_path: Option<PathBuf>,
}

impl Default for WrappedStore {
    fn default() -> Self {
        Self {
            version: 1,
            device_id: generate_device_id(),
            device_name: detect_device_name(),
            auto_sync_lan: true,
            known_peers: Vec::new(),
            last_synced_unix: None,
            last_synced_peer: None,
            next_seq: 1,
            events: Vec::new(),
            storage_path: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncBundle {
    pub magic: String,
    pub version: u32,
    pub sender_device_id: String,
    pub sender_device_name: String,
    pub sender_platform: String,
    pub exported_at_unix: i64,
    pub events: Vec<ListenEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergeSummary {
    pub added_events: usize,
    pub updated_events: usize,
    pub total_events: usize,
    pub peer_name: String,
}

impl WrappedStore {
    pub fn load() -> Self {
        let path = AppConfig::wrapped_history_path();
        Self::load_from_path(&path)
    }

    pub fn load_from_path(path: &Path) -> Self {
        if let Ok(raw) = fs::read_to_string(path) {
            if let Ok(mut store) = serde_json::from_str::<Self>(&raw) {
                if store.device_id.trim().is_empty() {
                    store.device_id = generate_device_id();
                }
                if store.device_name.trim().is_empty() {
                    store.device_name = detect_device_name();
                }
                if store.next_seq == 0 {
                    store.next_seq = 1;
                }
                store.storage_path = Some(path.to_path_buf());
                store.deduplicate_and_sort();
                return store;
            }
        }
        Self {
            storage_path: Some(path.to_path_buf()),
            ..Self::default()
        }
    }

    pub fn save(&self) {
        if let Some(ref path) = self.storage_path {
            self.save_to_path(path);
        }
    }

    pub fn save_to_path(&self, path: &Path) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let tmp = path.with_extension("json.tmp");
            if fs::write(&tmp, &json).is_ok() {
                if fs::rename(&tmp, path).is_err() {
                    let _ = fs::write(path, &json);
                    let _ = fs::remove_file(&tmp);
                }
            } else {
                let _ = fs::write(path, &json);
            }
        }
    }

    pub fn to_sync_bundle(&self) -> SyncBundle {
        SyncBundle {
            magic: SYNC_WIRE_HEADER.to_string(),
            version: 1,
            sender_device_id: self.device_id.clone(),
            sender_device_name: self.device_name.clone(),
            sender_platform: current_platform_name().to_string(),
            exported_at_unix: Utc::now().timestamp(),
            events: self.events.clone(),
        }
    }

    pub fn deduplicate_and_sort(&mut self) {
        let mut by_id: HashMap<String, ListenEvent> = HashMap::with_capacity(self.events.len());
        for ev in self.events.drain(..) {
            if ev.id.is_empty() {
                continue;
            }
            match by_id.get_mut(&ev.id) {
                Some(existing) => {
                    if should_replace_event(existing, &ev) {
                        *existing = ev;
                    }
                }
                None => {
                    by_id.insert(ev.id.clone(), ev);
                }
            }
        }
        self.events = by_id.into_values().collect();
        self.events
            .sort_by(|a, b| a.started_at_unix.cmp(&b.started_at_unix).then_with(|| a.id.cmp(&b.id)));
    }

    /// Upsert a single local session event (used for live checkpointing and final flush).
    pub fn upsert_local_event(&mut self, event: ListenEvent) {
        if event.id.is_empty() {
            return;
        }
        if let Some(existing) = self.events.iter_mut().find(|e| e.id == event.id) {
            if should_replace_event(existing, &event) {
                *existing = event;
            }
        } else {
            self.events.push(event);
            self.events.sort_by(|a, b| {
                a.started_at_unix
                    .cmp(&b.started_at_unix)
                    .then_with(|| a.id.cmp(&b.id))
            });
        }
    }

    /// CRDT state-based merge: retain maximum `listened_secs` per globally unique session `id`.
    pub fn merge_events(&mut self, incoming: &[ListenEvent], peer_name: &str) -> MergeSummary {
        let mut index_by_id: HashMap<String, usize> = self
            .events
            .iter()
            .enumerate()
            .map(|(i, e)| (e.id.clone(), i))
            .collect();

        let mut added_events = 0usize;
        let mut updated_events = 0usize;

        for ev in incoming {
            if ev.id.trim().is_empty() || !ev.is_recordable() {
                continue;
            }
            if let Some(&pos) = index_by_id.get(&ev.id) {
                if should_replace_event(&self.events[pos], ev) {
                    self.events[pos] = ev.clone();
                    updated_events += 1;
                }
            } else {
                let pos = self.events.len();
                index_by_id.insert(ev.id.clone(), pos);
                self.events.push(ev.clone());
                added_events += 1;
            }
        }

        if added_events > 0 || updated_events > 0 {
            self.events.sort_by(|a, b| {
                a.started_at_unix
                    .cmp(&b.started_at_unix)
                    .then_with(|| a.id.cmp(&b.id))
            });
        }

        MergeSummary {
            added_events,
            updated_events,
            total_events: self.events.len(),
            peer_name: if peer_name.trim().is_empty() {
                "Peer Device".to_string()
            } else {
                peer_name.trim().to_string()
            },
        }
    }

    pub fn remember_peer(&mut self, addr: &str) {
        let trimmed = addr.trim();
        if trimmed.is_empty() {
            return;
        }
        if !self.known_peers.iter().any(|p| p.eq_ignore_ascii_case(trimmed)) {
            self.known_peers.push(trimmed.to_string());
            if self.known_peers.len() > 12 {
                self.known_peers.remove(0);
            }
        }
    }
}

fn should_replace_event(existing: &ListenEvent, candidate: &ListenEvent) -> bool {
    if candidate.listened_secs > existing.listened_secs + 0.05 {
        return true;
    }
    if (candidate.listened_secs - existing.listened_secs).abs() <= 0.05
        && candidate.updated_at_unix > existing.updated_at_unix
    {
        return true;
    }
    false
}

pub fn current_platform_name() -> &'static str {
    #[cfg(target_os = "android")]
    {
        "android"
    }
    #[cfg(not(target_os = "android"))]
    {
        "desktop"
    }
}

fn detect_device_name() -> String {
    #[cfg(target_os = "android")]
    {
        "Sonora Android".to_string()
    }
    #[cfg(not(target_os = "android"))]
    {
        let env_host = std::env::var("COMPUTERNAME")
            .or_else(|_| std::env::var("HOSTNAME"))
            .unwrap_or_default();
        let clean = env_host.trim();
        if clean.is_empty() {
            "Sonora Desktop".to_string()
        } else {
            format!("{} (Desktop)", clean)
        }
    }
}

fn generate_device_id() -> String {
    let now_nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u128;
    let mixed = now_nanos ^ (pid.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    format!("{}-{:012x}", current_platform_name(), mixed & 0xFFFF_FFFF_FFFF)
}

// ── Playback Session Tracker ──────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct TrackSnapshotInput {
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
    pub source_sample_rate: u32,
    pub output_sample_rate: u32,
    pub bit_depth: u16,
    pub channels: u16,
    pub format: String,
    pub codec: String,
    pub is_dsd: bool,
    pub is_hires: bool,
    pub bit_perfect: bool,
    pub upsampled: bool,
    pub eq_active: bool,
    pub output_device: String,
    pub is_demo: bool,
}

impl TrackSnapshotInput {
    pub fn from_track_info(
        info: &TrackInfo,
        output_sample_rate: u32,
        bit_perfect: bool,
        upsampled: bool,
        eq_active: bool,
        output_device: &str,
    ) -> Self {
        let is_demo = crate::audio::demo::demo_spec_for_path(&info.file_path).is_some();
        Self {
            path: info.file_path.to_string_lossy().to_string(),
            title: info.title.clone(),
            artist: info.artist.clone(),
            album: info.album.clone(),
            duration: info.duration,
            source_sample_rate: info.sample_rate,
            output_sample_rate: if output_sample_rate > 0 {
                output_sample_rate
            } else {
                info.sample_rate
            },
            bit_depth: info.bit_depth,
            channels: info.channels,
            format: info.format.clone(),
            codec: info.codec.clone(),
            is_dsd: info.is_dsd,
            is_hires: info.is_hires(),
            bit_perfect,
            upsampled,
            eq_active,
            output_device: output_device.trim().to_string(),
            is_demo,
        }
    }
}

#[derive(Debug, Clone)]
struct ActiveSession {
    identity_key: String,
    event: ListenEvent,
    last_position: f64,
    last_checkpoint_secs: f64,
    persisted: bool,
}

#[derive(Debug, Default)]
pub struct PlaybackSessionTracker {
    active: Option<ActiveSession>,
}

impl PlaybackSessionTracker {
    pub fn tick(
        &mut self,
        state: PlaybackState,
        position: f64,
        dt_secs: f64,
        track: Option<&TrackSnapshotInput>,
        store: &mut WrappedStore,
    ) -> bool {
        let mut dirty = false;

        let Some(track) = track else {
            if self.finalize_active(store) {
                dirty = true;
            }
            return dirty;
        };

        let next_key = session_identity_key(&track.path, &track.title, &track.artist);
        let loop_restarted = self
            .active
            .as_ref()
            .map(|a| {
                a.identity_key == next_key
                    && state == PlaybackState::Playing
                    && a.last_position > 15.0
                    && (0.0..3.0).contains(&position)
                    && a.event.listened_secs >= MIN_SESSION_SECS
            })
            .unwrap_or(false);

        let changed_track = self
            .active
            .as_ref()
            .map(|a| a.identity_key != next_key)
            .unwrap_or(false);

        if (changed_track || loop_restarted) && self.finalize_active(store) {
            dirty = true;
        }

        if state == PlaybackState::Stopped || state == PlaybackState::Finished {
            if self.finalize_active(store) {
                dirty = true;
            }
            return dirty;
        }

        if state == PlaybackState::Playing {
            let dt = dt_secs.clamp(0.0, 2.0);
            if self.active.is_none() {
                self.active = Some(Self::new_session(next_key, track, position, store));
            }
            if let Some(ref mut act) = self.active {
                act.event.listened_secs += dt;
                act.event.updated_at_unix = Utc::now().timestamp();
                act.last_position = position;
                // Keep live hardware/DSP telemetry fresh for the active session
                if track.output_sample_rate > act.event.output_sample_rate {
                    act.event.output_sample_rate = track.output_sample_rate;
                }
                if !track.output_device.is_empty() {
                    act.event.output_device = track.output_device.clone();
                }
                act.event.bit_perfect = act.event.bit_perfect && track.bit_perfect;
                act.event.upsampled = act.event.upsampled || track.upsampled;
                act.event.eq_active = act.event.eq_active || track.eq_active;

                let reached_min = act.event.is_recordable();
                let since_checkpoint = act.event.listened_secs - act.last_checkpoint_secs;
                if reached_min && (!act.persisted || since_checkpoint >= CHECKPOINT_INTERVAL_SECS) {
                    act.persisted = true;
                    act.last_checkpoint_secs = act.event.listened_secs;
                    store.upsert_local_event(act.event.clone());
                    dirty = true;
                }
            }
        } else if state == PlaybackState::Paused {
            // Do not accumulate time while paused, but checkpoint if a recordable session is pending
            if let Some(ref mut act) = self.active {
                act.last_position = position;
                if act.event.is_recordable()
                    && (!act.persisted
                        || (act.event.listened_secs - act.last_checkpoint_secs) >= 3.0)
                {
                    act.event.updated_at_unix = Utc::now().timestamp();
                    act.persisted = true;
                    act.last_checkpoint_secs = act.event.listened_secs;
                    store.upsert_local_event(act.event.clone());
                    dirty = true;
                }
            }
        }

        dirty
    }

    pub fn finalize_active(&mut self, store: &mut WrappedStore) -> bool {
        let Some(mut act) = self.active.take() else {
            return false;
        };
        if act.event.is_recordable() {
            act.event.updated_at_unix = Utc::now().timestamp();
            store.upsert_local_event(act.event);
            return true;
        }
        false
    }

    fn new_session(
        identity_key: String,
        track: &TrackSnapshotInput,
        position: f64,
        store: &mut WrappedStore,
    ) -> ActiveSession {
        let seq = store.next_seq;
        store.next_seq = store.next_seq.saturating_add(1);
        let now_utc = Utc::now();
        let now_local = Local::now();
        let started_unix = now_utc.timestamp();
        let started_ms = now_utc.timestamp_millis();
        let event_id = format!("{}-{}-{}", store.device_id, started_ms, seq);

        let clean_title = normalized_display_title(&track.title, &track.path);
        let file_hint = Path::new(&track.path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&track.path)
            .to_string();

        ActiveSession {
            identity_key,
            event: ListenEvent {
                id: event_id,
                device_id: store.device_id.clone(),
                device_name: store.device_name.clone(),
                platform: current_platform_name().to_string(),
                started_at_unix: started_unix,
                updated_at_unix: started_unix,
                local_date: now_local.format("%Y-%m-%d").to_string(),
                local_hour: now_local.hour().min(23) as u8,
                local_weekday: now_local.weekday().num_days_from_monday().min(6) as u8,
                listened_secs: 0.0,
                track_duration_secs: track.duration.max(0.0),
                title: clean_title,
                artist: track.artist.trim().to_string(),
                album: track.album.trim().to_string(),
                file_hint,
                format: track.format.clone(),
                codec: track.codec.clone(),
                sample_rate: track.source_sample_rate,
                output_sample_rate: track.output_sample_rate,
                bit_depth: track.bit_depth,
                channels: track.channels,
                is_dsd: track.is_dsd,
                is_hires: track.is_hires,
                bit_perfect: track.bit_perfect,
                upsampled: track.upsampled,
                eq_active: track.eq_active,
                output_device: track.output_device.clone(),
                is_demo: track.is_demo,
            },
            last_position: position,
            last_checkpoint_secs: 0.0,
            persisted: false,
        }
    }
}

fn session_identity_key(path: &str, title: &str, artist: &str) -> String {
    if !path.trim().is_empty() {
        return format!("p:{}", path.trim());
    }
    format!(
        "m:{}::{}",
        title.trim().to_ascii_lowercase(),
        artist.trim().to_ascii_lowercase()
    )
}

fn normalized_display_title(title: &str, file_hint: &str) -> String {
    let trimmed = title.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    clean_file_stem(file_hint)
        .unwrap_or_else(|| "Untitled Track".to_string())
}

fn clean_file_stem(file_hint: &str) -> Option<String> {
    let p = Path::new(file_hint);
    let stem = p.file_stem()?.to_str()?.trim();
    if stem.is_empty() {
        return None;
    }
    // Strip Android SAF import prefix "<8hex>_<name>" when comparing or displaying filenames
    if let Some((prefix, rest)) = stem.split_once('_') {
        if (prefix.len() == 8 || prefix.len() == 10)
            && prefix.chars().all(|c| c.is_ascii_hexdigit())
            && !rest.trim().is_empty()
        {
            return Some(rest.trim().to_string());
        }
    }
    Some(stem.to_string())
}

// ── Wrapped Report Analytics ──────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankedTrack {
    pub rank: usize,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub spec_badge: String,
    pub play_count: usize,
    pub seconds: f64,
    pub share_pct: f32,
    pub file_hint: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankedArtist {
    pub rank: usize,
    pub name: String,
    pub play_count: usize,
    pub seconds: f64,
    pub share_pct: f32,
    pub distinct_tracks: usize,
    pub top_track: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankedAlbum {
    pub rank: usize,
    pub title: String,
    pub artist: String,
    pub seconds: f64,
    pub share_pct: f32,
    pub distinct_tracks: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FidelityBreakdown {
    pub dsd_secs: f64,
    pub hires_lossless_secs: f64,
    pub cd_lossless_secs: f64,
    pub standard_lossy_secs: f64,
    pub dsd_pct: f32,
    pub hires_pct: f32,
    pub cd_pct: f32,
    pub lossy_pct: f32,
    pub lossless_total_pct: f32,
    pub peak_source_spec: String,
    pub peak_output_rate_hz: u32,
    pub peak_output_label: String,
    pub bit_perfect_pct: f32,
    pub upsampled_pct: f32,
    pub eq_active_pct: f32,
    pub primary_dac: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceContribution {
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
    pub seconds: f64,
    pub event_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecentSessionRow {
    pub date_time: String,
    pub title: String,
    pub artist: String,
    pub platform: String,
    pub spec_badge: String,
    pub duration_secs: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WrappedReport {
    pub period_key: String,
    pub period_label: String,
    pub is_sample: bool,
    pub total_seconds: f64,
    pub total_sessions: usize,
    pub qualifying_plays: usize,
    pub unique_tracks: usize,
    pub unique_artists: usize,
    pub unique_albums: usize,
    pub active_days: usize,
    pub longest_streak_days: usize,
    pub peak_date: Option<(String, f64)>,
    pub hourly_seconds: Vec<f64>, // length 24
    pub peak_hour: u8,
    pub chronology_tag: String,
    pub weekday_seconds: Vec<f64>, // length 7
    pub peak_weekday_label: String,
    pub top_tracks: Vec<RankedTrack>,
    pub top_artists: Vec<RankedArtist>,
    pub top_albums: Vec<RankedAlbum>,
    pub fidelity: FidelityBreakdown,
    pub devices_merged: Vec<DeviceContribution>,
    pub recent_sessions: Vec<RecentSessionRow>,
    pub archetype_code: String,
    pub archetype_title: String,
    pub archetype_note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveredPeer {
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
    pub addr: String,
    pub event_count: usize,
    pub last_seen_unix: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WrappedSyncStatus {
    pub local_device_id: String,
    pub local_device_name: String,
    pub local_platform: String,
    pub lan_endpoint: Option<String>,
    pub tcp_port: u16,
    pub total_stored_events: usize,
    pub auto_sync_lan: bool,
    pub discovered_peers: Vec<DiscoveredPeer>,
    pub known_peers: Vec<String>,
    pub last_sync_message: Option<String>,
    pub last_synced_unix: Option<i64>,
    pub sync_in_progress: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WrappedUiPayload {
    pub edition: WrappedEditionWindow,
    pub report: WrappedReport,
    pub sync: WrappedSyncStatus,
}

pub fn build_report(store: &WrappedStore, period: WrappedPeriod) -> WrappedReport {
    let now_local = Local::now();
    let current_year = now_local.year();
    let now_unix = Utc::now().timestamp();
    let ninety_days_ago_unix = now_unix - 90 * 86_400;
    let thirty_days_ago_unix = now_unix - 30 * 86_400;
    let year_prefix = format!("{:04}-", current_year);

    let filtered: Vec<&ListenEvent> = store
        .events
        .iter()
        .filter(|e| {
            if !e.is_recordable() {
                return false;
            }
            match period {
                WrappedPeriod::Last90Days => e.started_at_unix >= ninety_days_ago_unix,
                WrappedPeriod::CurrentYear => e.local_date.starts_with(&year_prefix),
                WrappedPeriod::Last30Days => e.started_at_unix >= thirty_days_ago_unix,
                WrappedPeriod::AllTime => true,
            }
        })
        .collect();

    if filtered.is_empty() {
        return WrappedReport {
            period_key: period.key().to_string(),
            period_label: period.label_for_year(current_year),
            is_sample: false,
            total_seconds: 0.0,
            total_sessions: 0,
            qualifying_plays: 0,
            unique_tracks: 0,
            unique_artists: 0,
            unique_albums: 0,
            active_days: 0,
            longest_streak_days: 0,
            peak_date: None,
            hourly_seconds: vec![0.0; 24],
            peak_hour: 0,
            chronology_tag: "NO SIGNAL RECORDED".to_string(),
            weekday_seconds: vec![0.0; 7],
            peak_weekday_label: "—".to_string(),
            top_tracks: Vec::new(),
            top_artists: Vec::new(),
            top_albums: Vec::new(),
            fidelity: FidelityBreakdown::default(),
            devices_merged: Vec::new(),
            recent_sessions: Vec::new(),
            archetype_code: "STANDBY".to_string(),
            archetype_title: "Awaiting Session Data".to_string(),
            archetype_note: "Play audio for 10+ seconds to begin logging local studio history."
                .to_string(),
        };
    }

    let mut total_seconds = 0.0_f64;
    let total_sessions = filtered.len();
    let mut qualifying_plays = 0usize;

    let mut day_secs: BTreeMap<String, f64> = BTreeMap::new();
    let mut hourly_seconds = vec![0.0_f64; 24];
    let mut weekday_seconds = vec![0.0_f64; 7];

    struct TrackAgg {
        title: String,
        artist: String,
        album: String,
        spec_badge: String,
        file_hint: String,
        play_count: usize,
        session_count: usize,
        seconds: f64,
    }
    struct ArtistAgg {
        name: String,
        play_count: usize,
        session_count: usize,
        seconds: f64,
        track_secs: HashMap<String, (String, f64)>,
    }
    struct AlbumAgg {
        title: String,
        artist: String,
        seconds: f64,
        tracks: BTreeSet<String>,
    }

    let mut tracks_map: HashMap<String, TrackAgg> = HashMap::new();
    let mut artists_map: HashMap<String, ArtistAgg> = HashMap::new();
    let mut albums_map: HashMap<String, AlbumAgg> = HashMap::new();
    let mut devices_map: HashMap<String, DeviceContribution> = HashMap::new();
    let mut dac_secs: HashMap<String, f64> = HashMap::new();

    let mut dsd_secs = 0.0_f64;
    let mut hires_lossless_secs = 0.0_f64;
    let mut cd_lossless_secs = 0.0_f64;
    let mut standard_lossy_secs = 0.0_f64;
    let mut bit_perfect_secs = 0.0_f64;
    let mut upsampled_secs = 0.0_f64;
    let mut eq_active_secs = 0.0_f64;
    let mut peak_source_score = 0_u64;
    let mut peak_source_spec = String::new();
    let mut peak_output_rate_hz = 0_u32;

    for ev in &filtered {
        let dur = ev.listened_secs.max(0.0);
        total_seconds += dur;
        let is_q = ev.is_qualifying_play();
        if is_q {
            qualifying_plays += 1;
        }

        if !ev.local_date.is_empty() {
            *day_secs.entry(ev.local_date.clone()).or_insert(0.0) += dur;
        }
        hourly_seconds[(ev.local_hour as usize).min(23)] += dur;
        weekday_seconds[(ev.local_weekday as usize).min(6)] += dur;

        let disp_title = normalized_display_title(&ev.title, &ev.file_hint);
        let disp_artist = if ev.artist.trim().is_empty() {
            "Unattributed Artist".to_string()
        } else {
            ev.artist.trim().to_string()
        };
        let disp_album = normalize_album_title(&ev.album, &disp_title);

        let track_key = format!(
            "{}::{}",
            disp_title.to_ascii_lowercase(),
            disp_artist.to_ascii_lowercase()
        );
        let artist_key = disp_artist.to_ascii_lowercase();
        let album_key = format!(
            "{}::{}",
            disp_album.to_ascii_lowercase(),
            artist_key
        );

        let badge = format_spec_badge(ev);
        let t_agg = tracks_map.entry(track_key.clone()).or_insert_with(|| TrackAgg {
            title: disp_title.clone(),
            artist: disp_artist.clone(),
            album: disp_album.clone(),
            spec_badge: badge.clone(),
            file_hint: ev.file_hint.clone(),
            play_count: 0,
            session_count: 0,
            seconds: 0.0,
        });
        t_agg.seconds += dur;
        t_agg.session_count += 1;
        if is_q {
            t_agg.play_count += 1;
        }
        if t_agg.spec_badge.is_empty() && !badge.is_empty() {
            t_agg.spec_badge = badge.clone();
        }
        if t_agg.file_hint.is_empty() && !ev.file_hint.is_empty() {
            t_agg.file_hint = ev.file_hint.clone();
        }

        let a_agg = artists_map.entry(artist_key).or_insert_with(|| ArtistAgg {
            name: disp_artist.clone(),
            play_count: 0,
            session_count: 0,
            seconds: 0.0,
            track_secs: HashMap::new(),
        });
        a_agg.seconds += dur;
        a_agg.session_count += 1;
        if is_q {
            a_agg.play_count += 1;
        }
        let tr_entry = a_agg
            .track_secs
            .entry(track_key.clone())
            .or_insert_with(|| (disp_title.clone(), 0.0));
        tr_entry.1 += dur;

        let alb_agg = albums_map.entry(album_key).or_insert_with(|| AlbumAgg {
            title: disp_album,
            artist: disp_artist.clone(),
            seconds: 0.0,
            tracks: BTreeSet::new(),
        });
        alb_agg.seconds += dur;
        alb_agg.tracks.insert(track_key);

        let dev_entry = devices_map
            .entry(ev.device_id.clone())
            .or_insert_with(|| DeviceContribution {
                device_id: ev.device_id.clone(),
                device_name: if ev.device_name.trim().is_empty() {
                    ev.platform.to_uppercase()
                } else {
                    ev.device_name.clone()
                },
                platform: ev.platform.clone(),
                seconds: 0.0,
                event_count: 0,
            });
        dev_entry.seconds += dur;
        dev_entry.event_count += 1;

        if !ev.output_device.trim().is_empty() {
            *dac_secs.entry(ev.output_device.trim().to_string()).or_insert(0.0) += dur;
        }

        // Fidelity classification
        if ev.is_dsd {
            dsd_secs += dur;
        } else if is_lossless_format(&ev.format, &ev.codec) {
            if ev.is_hires || ev.sample_rate > 48_000 || ev.bit_depth >= 24 {
                hires_lossless_secs += dur;
            } else {
                cd_lossless_secs += dur;
            }
        } else {
            standard_lossy_secs += dur;
        }

        if ev.bit_perfect {
            bit_perfect_secs += dur;
        }
        if ev.upsampled {
            upsampled_secs += dur;
        }
        if ev.eq_active {
            eq_active_secs += dur;
        }

        let src_score = if ev.is_dsd {
            1_000_000_000_u64 + ev.sample_rate as u64
        } else {
            (ev.sample_rate as u64) * (ev.bit_depth.max(1) as u64)
        };
        if src_score > peak_source_score {
            peak_source_score = src_score;
            peak_source_spec = if ev.is_dsd {
                format!(
                    "{} · {}",
                    if ev.codec.is_empty() { "DSD" } else { &ev.codec },
                    format_rate(ev.sample_rate)
                )
            } else {
                format!(
                    "{} / {}-bit {}",
                    format_rate(ev.sample_rate),
                    ev.bit_depth.max(16),
                    clean_format_tag(&ev.format, &ev.codec)
                )
            };
        }
        if ev.output_sample_rate > peak_output_rate_hz {
            peak_output_rate_hz = ev.output_sample_rate;
        }
    }

    let mut top_tracks_vec: Vec<TrackAgg> = tracks_map.into_values().collect();
    top_tracks_vec.sort_by(|a, b| {
        b.seconds
            .partial_cmp(&a.seconds)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.play_count.cmp(&a.play_count))
    });
    let unique_tracks = top_tracks_vec.len();
    let top_tracks: Vec<RankedTrack> = top_tracks_vec
        .into_iter()
        .take(25)
        .enumerate()
        .map(|(i, t)| RankedTrack {
            rank: i + 1,
            title: t.title,
            artist: t.artist,
            album: t.album,
            spec_badge: t.spec_badge,
            play_count: if t.play_count > 0 {
                t.play_count
            } else {
                t.session_count
            },
            seconds: t.seconds,
            share_pct: pct(t.seconds, total_seconds),
            file_hint: t.file_hint,
        })
        .collect();

    let mut top_artists_vec: Vec<ArtistAgg> = artists_map.into_values().collect();
    top_artists_vec.sort_by(|a, b| {
        b.seconds
            .partial_cmp(&a.seconds)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let unique_artists = top_artists_vec.len();
    let top_artists: Vec<RankedArtist> = top_artists_vec
        .into_iter()
        .take(15)
        .enumerate()
        .map(|(i, a)| {
            let distinct_tracks = a.track_secs.len();
            let top_track = a
                .track_secs
                .into_values()
                .max_by(|x, y| {
                    x.1.partial_cmp(&y.1)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(t, _)| t)
                .unwrap_or_default();
            RankedArtist {
                rank: i + 1,
                name: a.name,
                play_count: if a.play_count > 0 {
                    a.play_count
                } else {
                    a.session_count
                },
                seconds: a.seconds,
                share_pct: pct(a.seconds, total_seconds),
                distinct_tracks,
                top_track,
            }
        })
        .collect();

    let mut top_albums_vec: Vec<AlbumAgg> = albums_map.into_values().collect();
    top_albums_vec.sort_by(|a, b| {
        b.seconds
            .partial_cmp(&a.seconds)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let unique_albums = top_albums_vec.len();
    let top_albums: Vec<RankedAlbum> = top_albums_vec
        .into_iter()
        .take(15)
        .enumerate()
        .map(|(i, a)| RankedAlbum {
            rank: i + 1,
            title: a.title,
            artist: a.artist,
            seconds: a.seconds,
            share_pct: pct(a.seconds, total_seconds),
            distinct_tracks: a.tracks.len(),
        })
        .collect();

    let mut devices_merged: Vec<DeviceContribution> = devices_map.into_values().collect();
    devices_merged.sort_by(|a, b| {
        b.seconds
            .partial_cmp(&a.seconds)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let active_days = day_secs.len();
    let longest_streak_days = compute_longest_streak(&day_secs);
    let peak_date = day_secs
        .iter()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(d, s)| (d.clone(), *s));

    let peak_hour = hourly_seconds
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(h, _)| h as u8)
        .unwrap_or(0);
    let chronology_tag = format_chronology_tag(peak_hour);

    let peak_weekday = weekday_seconds
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.partial_cmp(b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(w, _)| w)
        .unwrap_or(0);
    let peak_weekday_label = match peak_weekday {
        0 => "MONDAY",
        1 => "TUESDAY",
        2 => "WEDNESDAY",
        3 => "THURSDAY",
        4 => "FRIDAY",
        5 => "SATURDAY",
        _ => "SUNDAY",
    }
    .to_string();

    let primary_dac = dac_secs
        .into_iter()
        .max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(n, _)| n)
        .unwrap_or_else(|| "System Output".to_string());

    let dsd_pct = pct(dsd_secs, total_seconds);
    let hires_pct = pct(hires_lossless_secs, total_seconds);
    let cd_pct = pct(cd_lossless_secs, total_seconds);
    let lossy_pct = (100.0 - dsd_pct - hires_pct - cd_pct).max(0.0);
    let lossless_total_pct = pct(dsd_secs + hires_lossless_secs + cd_lossless_secs, total_seconds);

    let fidelity = FidelityBreakdown {
        dsd_secs,
        hires_lossless_secs,
        cd_lossless_secs,
        standard_lossy_secs,
        dsd_pct,
        hires_pct,
        cd_pct,
        lossy_pct,
        lossless_total_pct,
        peak_source_spec: if peak_source_spec.is_empty() {
            "PCM".to_string()
        } else {
            peak_source_spec
        },
        peak_output_rate_hz,
        peak_output_label: if peak_output_rate_hz > 0 {
            format_rate(peak_output_rate_hz)
        } else {
            "48 kHz".to_string()
        },
        bit_perfect_pct: pct(bit_perfect_secs, total_seconds),
        upsampled_pct: pct(upsampled_secs, total_seconds),
        eq_active_pct: pct(eq_active_secs, total_seconds),
        primary_dac,
    };

    let recent_sessions: Vec<RecentSessionRow> = filtered
        .iter()
        .rev()
        .take(20)
        .map(|ev| RecentSessionRow {
            date_time: format!("{} · {:02}:00", ev.local_date, ev.local_hour),
            title: normalized_display_title(&ev.title, &ev.file_hint),
            artist: if ev.artist.trim().is_empty() {
                "Unattributed Artist".to_string()
            } else {
                ev.artist.trim().to_string()
            },
            platform: ev.platform.to_uppercase(),
            spec_badge: format_spec_badge(ev),
            duration_secs: ev.listened_secs,
        })
        .collect();

    let (archetype_code, archetype_title, archetype_note) = classify_listener_profile(
        total_seconds,
        unique_tracks,
        unique_artists,
        peak_hour,
        &fidelity,
        &devices_merged,
        top_albums.first().map(|a| a.distinct_tracks).unwrap_or(0),
    );

    WrappedReport {
        period_key: period.key().to_string(),
        period_label: period.label_for_year(current_year),
        is_sample: false,
        total_seconds,
        total_sessions,
        qualifying_plays,
        unique_tracks,
        unique_artists,
        unique_albums,
        active_days,
        longest_streak_days,
        peak_date,
        hourly_seconds,
        peak_hour,
        chronology_tag,
        weekday_seconds,
        peak_weekday_label,
        top_tracks,
        top_artists,
        top_albums,
        fidelity,
        devices_merged,
        recent_sessions,
        archetype_code,
        archetype_title,
        archetype_note,
    }
}

impl WrappedReport {
    pub fn illustrative_sample(period: WrappedPeriod) -> Self {
        let current_year = Local::now().year();
        let hours = [
            1400.0, 920.0, 310.0, 120.0, 80.0, 110.0, 290.0, 640.0, 1280.0, 1890.0, 2240.0,
            2450.0, 1980.0, 1740.0, 2110.0, 2650.0, 2890.0, 3120.0, 3480.0, 4050.0, 4620.0,
            5180.0, 5640.0, 3310.0,
        ];
        Self {
            period_key: period.key().to_string(),
            period_label: period.label_for_year(current_year),
            is_sample: true,
            total_seconds: 51_420.0, // 14h 17m
            total_sessions: 142,
            qualifying_plays: 128,
            unique_tracks: 48,
            unique_artists: 19,
            unique_albums: 14,
            active_days: 27,
            longest_streak_days: 9,
            peak_date: Some((format!("{:04}-11-18", current_year), 4_860.0)),
            hourly_seconds: hours.to_vec(),
            peak_hour: 22,
            chronology_tag: "NOCTURNAL · 22:00 PEAK".to_string(),
            weekday_seconds: vec![6200.0, 5800.0, 6900.0, 7100.0, 8400.0, 9600.0, 7420.0],
            peak_weekday_label: "SATURDAY".to_string(),
            top_tracks: vec![
                RankedTrack {
                    rank: 1,
                    title: "Aerials".to_string(),
                    artist: "System Of A Down".to_string(),
                    album: "Toxicity".to_string(),
                    spec_badge: "FLAC 44.1K/16".to_string(),
                    play_count: 19,
                    seconds: 4_310.0,
                    share_pct: 8.4,
                    file_hint: "Aerials.flac".to_string(),
                },
                RankedTrack {
                    rank: 2,
                    title: "So What".to_string(),
                    artist: "Miles Davis".to_string(),
                    album: "Kind of Blue (Mono / Stereo Master)".to_string(),
                    spec_badge: "FLAC 192K/24".to_string(),
                    play_count: 11,
                    seconds: 3_940.0,
                    share_pct: 7.7,
                    file_hint: "So What.flac".to_string(),
                },
                RankedTrack {
                    rank: 3,
                    title: "Nude".to_string(),
                    artist: "Radiohead".to_string(),
                    album: "In Rainbows".to_string(),
                    spec_badge: "FLAC 96K/24".to_string(),
                    play_count: 14,
                    seconds: 3_420.0,
                    share_pct: 6.7,
                    file_hint: "Nude.flac".to_string(),
                },
                RankedTrack {
                    rank: 4,
                    title: "Kiara".to_string(),
                    artist: "Bonobo".to_string(),
                    album: "Black Sands".to_string(),
                    spec_badge: "FLAC 44.1K/24".to_string(),
                    play_count: 12,
                    seconds: 2_860.0,
                    share_pct: 5.6,
                    file_hint: "Kiara.flac".to_string(),
                },
                RankedTrack {
                    rank: 5,
                    title: "Keith Don't Go (Live)".to_string(),
                    artist: "Nils Lofgren".to_string(),
                    album: "Acoustic Live".to_string(),
                    spec_badge: "DSD128".to_string(),
                    play_count: 8,
                    seconds: 2_610.0,
                    share_pct: 5.1,
                    file_hint: "Keith Dont Go.dsf".to_string(),
                },
            ],
            top_artists: vec![
                RankedArtist {
                    rank: 1,
                    name: "Miles Davis".to_string(),
                    play_count: 26,
                    seconds: 11_840.0,
                    share_pct: 23.0,
                    distinct_tracks: 6,
                    top_track: "So What".to_string(),
                },
                RankedArtist {
                    rank: 2,
                    name: "System Of A Down".to_string(),
                    play_count: 29,
                    seconds: 8_210.0,
                    share_pct: 16.0,
                    distinct_tracks: 5,
                    top_track: "Aerials".to_string(),
                },
                RankedArtist {
                    rank: 3,
                    name: "Radiohead".to_string(),
                    play_count: 21,
                    seconds: 6_480.0,
                    share_pct: 12.6,
                    distinct_tracks: 5,
                    top_track: "Nude".to_string(),
                },
                RankedArtist {
                    rank: 4,
                    name: "Bonobo".to_string(),
                    play_count: 17,
                    seconds: 5_190.0,
                    share_pct: 10.1,
                    distinct_tracks: 4,
                    top_track: "Kiara".to_string(),
                },
                RankedArtist {
                    rank: 5,
                    name: "Nils Lofgren".to_string(),
                    play_count: 12,
                    seconds: 4_120.0,
                    share_pct: 8.0,
                    distinct_tracks: 3,
                    top_track: "Keith Don't Go (Live)".to_string(),
                },
            ],
            top_albums: vec![
                RankedAlbum {
                    rank: 1,
                    title: "Kind of Blue".to_string(),
                    artist: "Miles Davis".to_string(),
                    seconds: 9_420.0,
                    share_pct: 18.3,
                    distinct_tracks: 5,
                },
                RankedAlbum {
                    rank: 2,
                    title: "Toxicity".to_string(),
                    artist: "System Of A Down".to_string(),
                    seconds: 7_640.0,
                    share_pct: 14.9,
                    distinct_tracks: 4,
                },
                RankedAlbum {
                    rank: 3,
                    title: "In Rainbows".to_string(),
                    artist: "Radiohead".to_string(),
                    seconds: 6_110.0,
                    share_pct: 11.9,
                    distinct_tracks: 4,
                },
                RankedAlbum {
                    rank: 4,
                    title: "Black Sands".to_string(),
                    artist: "Bonobo".to_string(),
                    seconds: 4_890.0,
                    share_pct: 9.5,
                    distinct_tracks: 3,
                },
                RankedAlbum {
                    rank: 5,
                    title: "Acoustic Live".to_string(),
                    artist: "Nils Lofgren".to_string(),
                    seconds: 3_760.0,
                    share_pct: 7.3,
                    distinct_tracks: 2,
                },
            ],
            fidelity: FidelityBreakdown {
                dsd_secs: 6_170.0,
                hires_lossless_secs: 24_680.0,
                cd_lossless_secs: 18_510.0,
                standard_lossy_secs: 2_060.0,
                dsd_pct: 12.0,
                hires_pct: 48.0,
                cd_pct: 36.0,
                lossy_pct: 4.0,
                lossless_total_pct: 96.0,
                peak_source_spec: "DSD128 · 5.6448 MHz".to_string(),
                peak_output_rate_hz: 384_000,
                peak_output_label: "384 kHz".to_string(),
                bit_perfect_pct: 58.0,
                upsampled_pct: 42.0,
                eq_active_pct: 18.0,
                primary_dac: "FiiO Q series DAC · WASAPI".to_string(),
            },
            devices_merged: vec![
                DeviceContribution {
                    device_id: "sample-desktop".to_string(),
                    device_name: "Studio Workstation (Desktop)".to_string(),
                    platform: "desktop".to_string(),
                    seconds: 34_965.0,
                    event_count: 94,
                },
                DeviceContribution {
                    device_id: "sample-android".to_string(),
                    device_name: "Sonora Android".to_string(),
                    platform: "android".to_string(),
                    seconds: 16_455.0,
                    event_count: 48,
                },
            ],
            recent_sessions: Vec::new(),
            archetype_code: "PROFILE 04 · HI-RES ARCHIVIST".to_string(),
            archetype_title: "Nocturnal Hi-Res Specialist".to_string(),
            archetype_note: "60% DSD and 24-bit studio masters, concentrated around 22:00 across two synced decks.".to_string(),
        }
    }
}

fn pct(part: f64, total: f64) -> f32 {
    if total <= 0.0 {
        0.0
    } else {
        ((part / total) * 100.0).clamp(0.0, 100.0) as f32
    }
}

fn normalize_album_title(raw_album: &str, track_title: &str) -> String {
    let trimmed = raw_album.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("unknown album") {
        format!("{} — Single", track_title)
    } else {
        trimmed.to_string()
    }
}

fn is_lossless_format(format: &str, codec: &str) -> bool {
    let f = format.trim().to_ascii_uppercase();
    let c = codec.trim().to_ascii_uppercase();
    const LOSSLESS: &[&str] = &[
        "FLAC", "WAV", "WAVE", "PCM", "AIFF", "AIF", "ALAC", "WAVPACK", "WV", "APE", "TAK", "TTA",
        "DSD", "DSF", "DFF", "MLP", "TRUEHD", "S16", "S24", "S32", "F32",
    ];
    LOSSLESS.iter().any(|k| f.contains(k) || c.contains(k))
}

fn clean_format_tag(format: &str, codec: &str) -> String {
    let f = format.trim();
    let c = codec.trim();
    if f.is_empty() && c.is_empty() {
        "PCM".to_string()
    } else if f.is_empty() {
        c.to_uppercase()
    } else if c.is_empty() || f.eq_ignore_ascii_case(c) {
        f.to_uppercase()
    } else {
        format!("{} · {}", f.to_uppercase(), c.to_uppercase())
    }
}

fn format_spec_badge(ev: &ListenEvent) -> String {
    if ev.is_dsd {
        let code = if ev.codec.trim().is_empty() {
            "DSD".to_string()
        } else {
            ev.codec.trim().to_uppercase()
        };
        if ev.channels > 2 {
            format!("{} · {}CH", code, ev.channels)
        } else {
            code
        }
    } else if ev.sample_rate > 0 {
        let fmt = if ev.format.trim().is_empty() {
            "PCM".to_string()
        } else {
            ev.format.trim().to_uppercase()
        };
        let sr = if ev.sample_rate >= 1000 {
            let k = ev.sample_rate as f64 / 1000.0;
            if (k - k.round()).abs() < 0.05 {
                format!("{}K", k.round() as u32)
            } else {
                format!("{:.1}K", k)
            }
        } else {
            format!("{}HZ", ev.sample_rate)
        };
        if ev.channels > 2 {
            format!("{} {}/{} · {}CH", fmt, sr, ev.bit_depth.max(16), ev.channels)
        } else {
            format!("{} {}/{}", fmt, sr, ev.bit_depth.max(16))
        }
    } else {
        clean_format_tag(&ev.format, &ev.codec)
    }
}

fn compute_longest_streak(day_secs: &BTreeMap<String, f64>) -> usize {
    let mut dates: Vec<NaiveDate> = day_secs
        .keys()
        .filter_map(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
        .collect();
    dates.sort_unstable();
    dates.dedup();
    if dates.is_empty() {
        return 0;
    }
    let mut best = 1usize;
    let mut cur = 1usize;
    for w in dates.windows(2) {
        if w[1].signed_duration_since(w[0]).num_days() == 1 {
            cur += 1;
            best = best.max(cur);
        } else {
            cur = 1;
        }
    }
    best
}

fn format_chronology_tag(peak_hour: u8) -> String {
    let band = match peak_hour {
        0..=4 => "LATE NIGHT",
        5..=11 => "MORNING",
        12..=16 => "AFTERNOON",
        17..=20 => "EVENING",
        _ => "NOCTURNAL",
    };
    format!("{} · {:02}:00 PEAK", band, peak_hour)
}

fn classify_listener_profile(
    total_seconds: f64,
    unique_tracks: usize,
    unique_artists: usize,
    peak_hour: u8,
    fidelity: &FidelityBreakdown,
    devices: &[DeviceContribution],
    top_album_tracks: usize,
) -> (String, String, String) {
    let hires_share = fidelity.dsd_pct + fidelity.hires_pct;
    if hires_share >= 45.0 {
        return (
            "CLASSIFICATION 01 · MASTERING SUITE".to_string(),
            if peak_hour >= 21 || peak_hour <= 3 {
                "Nocturnal Hi-Res Specialist".to_string()
            } else {
                "Hi-Res & DSD Reference Listener".to_string()
            },
            format!(
                "{:.0}% of runtime spent in DSD and high-rate PCM sources across {} unique recordings.",
                hires_share, unique_tracks
            ),
        );
    }
    if fidelity.bit_perfect_pct >= 65.0 {
        return (
            "CLASSIFICATION 02 · DIRECT SIGNAL".to_string(),
            "Bit-Perfect Purist".to_string(),
            format!(
                "{:.0}% of playback delivered unaltered without software resampling or EQ.",
                fidelity.bit_perfect_pct
            ),
        );
    }
    if devices.len() >= 2 && devices[1].seconds >= total_seconds * 0.15 {
        return (
            "CLASSIFICATION 03 · DUAL DECK".to_string(),
            "Synced Desktop & Mobile Listener".to_string(),
            format!(
                "Listening split cleanly across {} paired Sonora devices with {:.0}% lossless playback.",
                devices.len(),
                fidelity.lossless_total_pct
            ),
        );
    }
    if top_album_tracks >= 4 {
        return (
            "CLASSIFICATION 04 · LONG FORM".to_string(),
            "Full-Album Preservationist".to_string(),
            format!(
                "Consistent multi-track album sessions spanning {} artists at {:.0}% lossless fidelity.",
                unique_artists, fidelity.lossless_total_pct
            ),
        );
    }
    if peak_hour >= 21 || peak_hour <= 3 {
        return (
            "CLASSIFICATION 05 · AFTER HOURS".to_string(),
            "Nocturnal Studio Session".to_string(),
            format!(
                "Listening peaks around {:02}:00, led by {} distinct recordings in local rotation.",
                peak_hour, unique_tracks
            ),
        );
    }
    (
        "CLASSIFICATION 06 · SELECTOR".to_string(),
        "Focused Library Rotation".to_string(),
        format!(
            "{} tracks across {} artists logged locally at {:.0}% lossless fidelity.",
            unique_tracks, unique_artists, fidelity.lossless_total_pct
        ),
    )
}

/// Resolve RankedTrack records back to matching local PlaylistEntry items on this device.
pub fn resolve_top_playlist_entries(
    report: &WrappedReport,
    library: &PlaylistLibrary,
) -> Vec<PlaylistEntry> {
    let mut by_meta: HashMap<(String, String), &PlaylistEntry> = HashMap::new();
    let mut by_title_only: HashMap<String, &PlaylistEntry> = HashMap::new();
    let mut by_stem: HashMap<String, &PlaylistEntry> = HashMap::new();

    for pl in &library.playlists {
        for tr in &pl.tracks {
            let t_key = tr.title.trim().to_ascii_lowercase();
            let a_key = tr.artist.trim().to_ascii_lowercase();
            if !t_key.is_empty() {
                by_meta.entry((t_key.clone(), a_key)).or_insert(tr);
                by_title_only.entry(t_key).or_insert(tr);
            }
            if let Some(stem) = clean_file_stem(&tr.path.to_string_lossy()) {
                by_stem.entry(stem.to_ascii_lowercase()).or_insert(tr);
            }
        }
    }

    let mut resolved = Vec::new();
    let mut seen_paths = BTreeSet::new();
    for rt in &report.top_tracks {
        let t_key = rt.title.trim().to_ascii_lowercase();
        let a_key = rt.artist.trim().to_ascii_lowercase();
        let matched = by_meta
            .get(&(t_key.clone(), a_key))
            .copied()
            .or_else(|| {
                clean_file_stem(&rt.file_hint)
                    .and_then(|s| by_stem.get(&s.to_ascii_lowercase()).copied())
            })
            .or_else(|| by_title_only.get(&t_key).copied());

        if let Some(entry) = matched {
            if seen_paths.insert(entry.path.clone()) {
                resolved.push(entry.clone());
            }
        }
    }
    resolved
}

// ── Cross-Device Wi-Fi LAN + Bundle Sync Engine ──────────────────────────────

struct SyncRuntimeState {
    tcp_port: u16,
    lan_ip: Option<Ipv4Addr>,
    peers: BTreeMap<String, DiscoveredPeer>,
    peer_last_sync: HashMap<String, (usize, Instant)>,
    last_sync_message: Option<String>,
    sync_in_progress: bool,
}

impl SyncRuntimeState {
    fn new() -> Self {
        Self {
            tcp_port: 0,
            lan_ip: detect_lan_ipv4(),
            peers: BTreeMap::new(),
            peer_last_sync: HashMap::new(),
            last_sync_message: None,
            sync_in_progress: false,
        }
    }
}

pub struct WrappedEngine {
    store: Arc<Mutex<WrappedStore>>,
    tracker: Mutex<PlaybackSessionTracker>,
    sync_state: Arc<Mutex<SyncRuntimeState>>,
    stop_flag: Arc<AtomicBool>,
    workers: Mutex<Vec<JoinHandle<()>>>,
}

impl WrappedEngine {
    pub fn new() -> Arc<Self> {
        Self::with_options(true)
    }

    pub fn new_offline_for_test(store: WrappedStore) -> Arc<Self> {
        Arc::new(Self {
            store: Arc::new(Mutex::new(store)),
            tracker: Mutex::new(PlaybackSessionTracker::default()),
            sync_state: Arc::new(Mutex::new(SyncRuntimeState::new())),
            stop_flag: Arc::new(AtomicBool::new(true)),
            workers: Mutex::new(Vec::new()),
        })
    }

    fn with_options(start_network: bool) -> Arc<Self> {
        let store = Arc::new(Mutex::new(WrappedStore::load()));
        let sync_state = Arc::new(Mutex::new(SyncRuntimeState::new()));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let engine = Arc::new(Self {
            store,
            tracker: Mutex::new(PlaybackSessionTracker::default()),
            sync_state,
            stop_flag,
            workers: Mutex::new(Vec::new()),
        });
        if start_network {
            engine.start_network_workers();
        }
        engine
    }

    fn start_network_workers(self: &Arc<Self>) {
        // 1. Bind TCP listener on 45872..=45876
        let mut bound_listener: Option<(TcpListener, u16)> = None;
        for port in SYNC_TCP_PORT_START..=SYNC_TCP_PORT_END {
            if let Ok(listener) = TcpListener::bind(SocketAddr::from(([0, 0, 0, 0], port))) {
                let _ = listener.set_nonblocking(true);
                bound_listener = Some((listener, port));
                break;
            }
        }

        if let Some((listener, port)) = bound_listener {
            if let Ok(mut st) = self.sync_state.lock() {
                st.tcp_port = port;
            }
            let eng = Arc::clone(self);
            let h = thread::Builder::new()
                .name("sonora-wrapped-tcp".into())
                .spawn(move || eng.run_tcp_server(listener))
                .ok();
            if let Some(handle) = h {
                self.workers.lock().unwrap().push(handle);
            }
        }

        // 2. UDP beacon + auto-discovery worker
        let eng = Arc::clone(self);
        if let Ok(handle) = thread::Builder::new()
            .name("sonora-wrapped-udp".into())
            .spawn(move || eng.run_udp_discovery())
        {
            self.workers.lock().unwrap().push(handle);
        }
    }

    fn run_tcp_server(&self, listener: TcpListener) {
        while !self.stop_flag.load(Ordering::Relaxed) {
            match listener.accept() {
                Ok((stream, _peer_addr)) => {
                    let store = Arc::clone(&self.store);
                    let sync_state = Arc::clone(&self.sync_state);
                    let _ = thread::Builder::new()
                        .name("sonora-wrapped-rx".into())
                        .spawn(move || {
                            if let Ok(summary) = handle_incoming_sync_stream(stream, &store) {
                                if let Ok(mut st) = sync_state.lock() {
                                    st.last_sync_message = Some(format!(
                                        "SYNCED {} (+{} / ~{} SESSIONS)",
                                        summary.peer_name.to_uppercase(),
                                        summary.added_events,
                                        summary.updated_events
                                    ));
                                }
                            }
                        });
                }
                Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(160));
                }
                Err(_) => {
                    thread::sleep(Duration::from_millis(250));
                }
            }
        }
    }

    fn run_udp_discovery(self: Arc<Self>) {
        let sock = match UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], SYNC_UDP_PORT))) {
            Ok(s) => s,
            Err(_) => {
                // Fallback ephemeral UDP socket so this device can still send discovery beacons
                match UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], 0))) {
                    Ok(s) => s,
                    Err(_) => return,
                }
            }
        };
        let _ = sock.set_broadcast(true);
        let _ = sock.set_read_timeout(Some(Duration::from_millis(250)));

        let mut last_beacon = Instant::now() - Duration::from_secs(10);
        let mut buf = [0u8; 2048];

        while !self.stop_flag.load(Ordering::Relaxed) {
            if last_beacon.elapsed() >= Duration::from_secs(4) {
                self.send_udp_beacon(&sock);
                last_beacon = Instant::now();
            }

            if let Ok((len, src_addr)) = sock.recv_from(&mut buf) {
                if let Ok(msg) = std::str::from_utf8(&buf[..len]) {
                    self.handle_udp_beacon(msg, src_addr);
                }
            }

            // Prune stale LAN peers unseen for > 30 seconds
            let now_unix = Utc::now().timestamp();
            if let Ok(mut st) = self.sync_state.lock() {
                st.peers.retain(|_, p| now_unix - p.last_seen_unix <= 30);
            }
        }
    }

    fn send_udp_beacon(&self, sock: &UdpSocket) {
        let (dev_id, dev_name, evt_count) = {
            let st = self.store.lock().unwrap();
            (
                st.device_id.clone(),
                st.device_name.replace('|', " "),
                st.events.len(),
            )
        };
        let (tcp_port, lan_ip) = {
            let mut st = self.sync_state.lock().unwrap();
            if st.lan_ip.is_none() {
                st.lan_ip = detect_lan_ipv4();
            }
            (st.tcp_port, st.lan_ip)
        };
        if tcp_port == 0 {
            return;
        }
        let payload = format!(
            "SONORA_BEACON_V1|{}|{}|{}|{}|{}",
            dev_id,
            tcp_port,
            evt_count,
            current_platform_name(),
            dev_name
        );
        let _ = sock.send_to(
            payload.as_bytes(),
            SocketAddr::from((Ipv4Addr::BROADCAST, SYNC_UDP_PORT)),
        );
        if let Some(ip) = lan_ip {
            let o = ip.octets();
            let directed = Ipv4Addr::new(o[0], o[1], o[2], 255);
            let _ = sock.send_to(
                payload.as_bytes(),
                SocketAddr::from((directed, SYNC_UDP_PORT)),
            );
        }
    }

    fn handle_udp_beacon(self: &Arc<Self>, msg: &str, src_addr: SocketAddr) {
        let parts: Vec<&str> = msg.trim().splitn(6, '|').collect();
        if parts.len() < 6 || parts[0] != "SONORA_BEACON_V1" {
            return;
        }
        let peer_id = parts[1].trim().to_string();
        let peer_port: u16 = parts[2].trim().parse().unwrap_or(0);
        let peer_events: usize = parts[3].trim().parse().unwrap_or(0);
        let peer_platform = parts[4].trim().to_string();
        let peer_name = parts[5].trim().to_string();

        if peer_id.is_empty() || peer_port == 0 {
            return;
        }

        let (local_id, auto_sync, local_events) = {
            let st = self.store.lock().unwrap();
            (st.device_id.clone(), st.auto_sync_lan, st.events.len())
        };
        if peer_id == local_id {
            return;
        }

        let peer_endpoint = format!("{}:{}", src_addr.ip(), peer_port);
        let now_unix = Utc::now().timestamp();

        let should_auto_sync = {
            let mut st = self.sync_state.lock().unwrap();
            st.peers.insert(
                peer_id.clone(),
                DiscoveredPeer {
                    device_id: peer_id.clone(),
                    device_name: peer_name,
                    platform: peer_platform,
                    addr: peer_endpoint.clone(),
                    event_count: peer_events,
                    last_seen_unix: now_unix,
                },
            );

            if !auto_sync || st.sync_in_progress {
                false
            } else {
                let recently_tried = st
                    .peer_last_sync
                    .get(&peer_id)
                    .map(|(last_cnt, ts)| {
                        ts.elapsed() < Duration::from_secs(25)
                            || (*last_cnt == peer_events && peer_events == local_events)
                    })
                    .unwrap_or(false);
                !recently_tried && (peer_events > 0 || local_events > 0)
            }
        };

        if should_auto_sync {
            {
                let mut st = self.sync_state.lock().unwrap();
                st.peer_last_sync
                    .insert(peer_id, (peer_events, Instant::now()));
            }
            self.trigger_sync(Some(&peer_endpoint));
        }
    }

    pub fn tick_playback(
        &self,
        state: PlaybackState,
        position: f64,
        dt_secs: f64,
        track: Option<&TrackSnapshotInput>,
    ) {
        let mut store = self.store.lock().unwrap();
        let mut tracker = self.tracker.lock().unwrap();
        if tracker.tick(state, position, dt_secs, track, &mut store) {
            store.save();
        }
    }

    pub fn flush(&self) {
        let mut store = self.store.lock().unwrap();
        let mut tracker = self.tracker.lock().unwrap();
        if tracker.finalize_active(&mut store) {
            store.save();
        }
    }

    pub fn report(&self, period: WrappedPeriod, force_sample: bool) -> WrappedReport {
        if force_sample {
            return WrappedReport::illustrative_sample(period);
        }
        let store = self.store.lock().unwrap();
        build_report(&store, period)
    }

    pub fn is_edition_active(&self) -> bool {
        current_edition_window().is_active
    }

    pub fn edition_window(&self) -> WrappedEditionWindow {
        current_edition_window()
    }

    pub fn ui_payload(&self, period: WrappedPeriod, force_sample: bool) -> WrappedUiPayload {
        WrappedUiPayload {
            edition: current_edition_window(),
            report: self.report(period, force_sample),
            sync: self.sync_status_snapshot(),
        }
    }

    pub fn sync_status_snapshot(&self) -> WrappedSyncStatus {
        let store = self.store.lock().unwrap();
        let mut st = self.sync_state.lock().unwrap();
        if st.lan_ip.is_none() {
            st.lan_ip = detect_lan_ipv4();
        }
        let lan_endpoint = match (st.lan_ip, st.tcp_port) {
            (Some(ip), p) if p > 0 => Some(format!("{}:{}", ip, p)),
            _ => None,
        };
        WrappedSyncStatus {
            local_device_id: store.device_id.clone(),
            local_device_name: store.device_name.clone(),
            local_platform: current_platform_name().to_string(),
            lan_endpoint,
            tcp_port: st.tcp_port,
            total_stored_events: store.events.len(),
            auto_sync_lan: store.auto_sync_lan,
            discovered_peers: st.peers.values().cloned().collect(),
            known_peers: store.known_peers.clone(),
            last_sync_message: st.last_sync_message.clone(),
            last_synced_unix: store.last_synced_unix,
            sync_in_progress: st.sync_in_progress,
        }
    }

    pub fn set_auto_sync_lan(&self, enabled: bool) {
        let mut store = self.store.lock().unwrap();
        store.auto_sync_lan = enabled;
        store.save();
    }

    pub fn export_bundle_json(&self) -> String {
        self.flush();
        let store = self.store.lock().unwrap();
        serde_json::to_string_pretty(&store.to_sync_bundle()).unwrap_or_else(|_| "{}".to_string())
    }

    pub fn import_bundle_json(&self, raw: &str) -> Result<MergeSummary, String> {
        let bundle = parse_sync_bundle(raw)?;
        let mut store = self.store.lock().unwrap();
        let summary = store.merge_events(&bundle.events, &bundle.sender_device_name);
        store.last_synced_unix = Some(Utc::now().timestamp());
        store.last_synced_peer = Some(summary.peer_name.clone());
        store.save();
        if let Ok(mut st) = self.sync_state.lock() {
            st.last_sync_message = Some(format!(
                "IMPORTED {} (+{} / ~{} SESSIONS)",
                summary.peer_name.to_uppercase(),
                summary.added_events,
                summary.updated_events
            ));
        }
        Ok(summary)
    }

    pub fn looks_like_sync_bundle_file(path: &Path) -> bool {
        if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| !e.eq_ignore_ascii_case("json"))
            .unwrap_or(true)
        {
            return false;
        }
        let Ok(mut f) = fs::File::open(path) else {
            return false;
        };
        let mut head = vec![0u8; 512];
        let n = f.read(&mut head).unwrap_or(0);
        let prefix = String::from_utf8_lossy(&head[..n]);
        prefix.contains(SYNC_WIRE_HEADER) || (prefix.contains("\"events\"") && prefix.contains("\"listened_secs\""))
    }

    pub fn trigger_sync(self: &Arc<Self>, target_addr: Option<&str>) {
        // Always broadcast an immediate discovery beacon in case a peer just came online
        if let Ok(sock) = UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], 0))) {
            let _ = sock.set_broadcast(true);
            self.send_udp_beacon(&sock);
        }

        let explicit = target_addr.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        {
            let mut st = self.sync_state.lock().unwrap();
            if st.sync_in_progress && explicit.is_none() {
                return;
            }
            st.sync_in_progress = true;
            if explicit.is_some() {
                st.last_sync_message = Some("CONNECTING TO PEER…".to_string());
            } else {
                st.last_sync_message = Some("SCANNING LOCAL WI-FI PEERS…".to_string());
            }
        }

        let eng = Arc::clone(self);
        let _ = thread::Builder::new()
            .name("sonora-wrapped-sync".into())
            .spawn(move || {
                let mut targets: Vec<String> = Vec::new();
                if let Some(addr) = explicit.clone() {
                    let normalized = normalize_peer_endpoint(&addr);
                    if let Ok(mut s) = eng.store.lock() {
                        s.remember_peer(&normalized);
                        s.save();
                    }
                    targets.push(normalized);
                } else {
                    if let Ok(st) = eng.sync_state.lock() {
                        for p in st.peers.values() {
                            if !targets.contains(&p.addr) {
                                targets.push(p.addr.clone());
                            }
                        }
                    }
                    if let Ok(s) = eng.store.lock() {
                        for kp in &s.known_peers {
                            let norm = normalize_peer_endpoint(kp);
                            if !targets.contains(&norm) {
                                targets.push(norm);
                            }
                        }
                    }
                }

                if targets.is_empty() {
                    if let Ok(mut st) = eng.sync_state.lock() {
                        st.sync_in_progress = false;
                        st.last_sync_message = Some(
                            "NO PEERS DISCOVERED YET · OPEN WRAPPED SYNC ON OTHER DEVICE OR ENTER IP:PORT"
                                .to_string(),
                        );
                    }
                    return;
                }

                let mut synced_ok = 0usize;
                let mut total_added = 0usize;
                let mut total_updated = 0usize;
                let mut last_peer = String::new();
                let mut last_err = String::new();

                for addr in targets {
                    match sync_with_tcp_peer(&addr, &eng.store) {
                        Ok(sum) => {
                            synced_ok += 1;
                            total_added += sum.added_events;
                            total_updated += sum.updated_events;
                            last_peer = sum.peer_name;
                        }
                        Err(err) => {
                            last_err = format!("{} ({})", addr, err);
                        }
                    }
                }

                if let Ok(mut st) = eng.sync_state.lock() {
                    st.sync_in_progress = false;
                    if synced_ok > 0 {
                        st.last_sync_message = Some(format!(
                            "SYNCED {} (+{} / ~{} SESSIONS)",
                            last_peer.to_uppercase(),
                            total_added,
                            total_updated
                        ));
                    } else if !last_err.is_empty() {
                        st.last_sync_message = Some(format!("SYNC FAILED · {}", last_err));
                    }
                }
            });
    }
}

impl Drop for WrappedEngine {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
    }
}

fn normalize_peer_endpoint(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.contains(':') {
        trimmed.to_string()
    } else {
        format!("{}:{}", trimmed, SYNC_TCP_PORT_START)
    }
}

fn parse_sync_bundle(raw: &str) -> Result<SyncBundle, String> {
    if let Ok(bundle) = serde_json::from_str::<SyncBundle>(raw) {
        return Ok(bundle);
    }
    if let Ok(store) = serde_json::from_str::<WrappedStore>(raw) {
        return Ok(store.to_sync_bundle());
    }
    Err("Unrecognized Sonora sync JSON format".to_string())
}

pub fn handle_incoming_sync_stream(
    mut stream: TcpStream,
    store: &Arc<Mutex<WrappedStore>>,
) -> Result<MergeSummary, String> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let mut header = String::new();
    let payload_line = {
        let mut reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?).take(MAX_SYNC_PAYLOAD_BYTES);
        reader.read_line(&mut header).map_err(|e| e.to_string())?;
        if header.trim() != SYNC_WIRE_HEADER {
            return Err("Invalid sync header".to_string());
        }
        let mut body = String::new();
        reader.read_line(&mut body).map_err(|e| e.to_string())?;
        body
    };

    let incoming: SyncBundle = serde_json::from_str(payload_line.trim()).map_err(|e| e.to_string())?;

    let (summary, reply_json) = {
        let mut st = store.lock().unwrap();
        let sum = st.merge_events(&incoming.events, &incoming.sender_device_name);
        st.last_synced_unix = Some(Utc::now().timestamp());
        st.last_synced_peer = Some(sum.peer_name.clone());
        st.save();
        let json = serde_json::to_string(&st.to_sync_bundle()).map_err(|e| e.to_string())?;
        (sum, json)
    };

    writeln!(stream, "{}", SYNC_WIRE_HEADER).map_err(|e| e.to_string())?;
    writeln!(stream, "{}", reply_json).map_err(|e| e.to_string())?;
    let _ = stream.flush();

    Ok(summary)
}

pub fn sync_with_tcp_peer(
    endpoint: &str,
    store: &Arc<Mutex<WrappedStore>>,
) -> Result<MergeSummary, String> {
    let normalized = normalize_peer_endpoint(endpoint);
    let sock_addr = normalized
        .to_socket_addrs()
        .map_err(|e| e.to_string())?
        .next()
        .ok_or_else(|| "Could not resolve peer address".to_string())?;

    let mut stream =
        TcpStream::connect_timeout(&sock_addr, Duration::from_millis(2500)).map_err(|e| e.to_string())?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(5)));

    let outbound_json = {
        let st = store.lock().unwrap();
        serde_json::to_string(&st.to_sync_bundle()).map_err(|e| e.to_string())?
    };

    writeln!(stream, "{}", SYNC_WIRE_HEADER).map_err(|e| e.to_string())?;
    writeln!(stream, "{}", outbound_json).map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())?;

    let mut reader = BufReader::new(stream).take(MAX_SYNC_PAYLOAD_BYTES);
    let mut header = String::new();
    reader.read_line(&mut header).map_err(|e| e.to_string())?;
    if header.trim() != SYNC_WIRE_HEADER {
        return Err("Unexpected peer reply header".to_string());
    }
    let mut body = String::new();
    reader.read_line(&mut body).map_err(|e| e.to_string())?;
    let reply_bundle: SyncBundle =
        serde_json::from_str(body.trim()).map_err(|e| e.to_string())?;

    let mut st = store.lock().unwrap();
    let summary = st.merge_events(&reply_bundle.events, &reply_bundle.sender_device_name);
    st.last_synced_unix = Some(Utc::now().timestamp());
    st.last_synced_peer = Some(summary.peer_name.clone());
    st.remember_peer(&normalized);
    st.save();
    Ok(summary)
}

fn detect_lan_ipv4() -> Option<Ipv4Addr> {
    let sock = UdpSocket::bind(SocketAddr::from(([0, 0, 0, 0], 0))).ok()?;
    sock.connect(SocketAddr::from(([8, 8, 8, 8], 80))).ok()?;
    match sock.local_addr().ok()?.ip() {
        IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_unspecified() => Some(v4),
        _ => None,
    }
}

pub fn format_duration_editorial(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        return "0m".to_string();
    }
    let total_mins = (seconds / 60.0).round() as u64;
    let hrs = total_mins / 60;
    let mins = total_mins % 60;
    if hrs > 0 {
        format!("{}h {:02}m", hrs, mins)
    } else if total_mins > 0 {
        format!("{}m", total_mins)
    } else {
        format!("{}s", seconds.round() as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_event(
        id: &str,
        device_id: &str,
        platform: &str,
        title: &str,
        artist: &str,
        secs: f64,
        date: &str,
    ) -> ListenEvent {
        ListenEvent {
            id: id.to_string(),
            device_id: device_id.to_string(),
            device_name: device_id.to_string(),
            platform: platform.to_string(),
            started_at_unix: Utc::now().timestamp(),
            updated_at_unix: Utc::now().timestamp(),
            local_date: date.to_string(),
            local_hour: 22,
            local_weekday: 5,
            listened_secs: secs,
            track_duration_secs: 220.0,
            title: title.to_string(),
            artist: artist.to_string(),
            album: "Toxicity".to_string(),
            file_hint: format!("{}.flac", title),
            format: "FLAC".to_string(),
            codec: "FLAC".to_string(),
            sample_rate: 96_000,
            output_sample_rate: 192_000,
            bit_depth: 24,
            channels: 2,
            is_dsd: false,
            is_hires: true,
            bit_perfect: false,
            upsampled: true,
            eq_active: false,
            output_device: "Reference DAC".to_string(),
            is_demo: false,
        }
    }

    #[test]
    fn crdt_merge_keeps_max_duration_and_is_idempotent() {
        let dir = std::env::temp_dir().join("sonora_wrapped_test_crdt");
        let _ = fs::create_dir_all(&dir);
        let year = Local::now().format("%Y-%m-%d").to_string();

        let mut store_a = WrappedStore {
            device_id: "desktop-1".into(),
            ..Default::default()
        };
        let e1_short = mk_event("e1", "desktop-1", "desktop", "Aerials", "System Of A Down", 45.0, &year);
        let e2 = mk_event("e2", "desktop-1", "desktop", "Nude", "Radiohead", 180.0, &year);
        store_a.upsert_local_event(e1_short);
        store_a.upsert_local_event(e2);

        let e1_longer = mk_event("e1", "desktop-1", "desktop", "Aerials", "System Of A Down", 210.0, &year);
        let e3 = mk_event("e3", "android-1", "android", "Aerials", "System Of A Down", 190.0, &year);

        let s1 = store_a.merge_events(&[e1_longer.clone(), e3.clone()], "Phone");
        assert_eq!(s1.added_events, 1);
        assert_eq!(s1.updated_events, 1);
        assert_eq!(store_a.events.len(), 3);
        let merged_e1 = store_a.events.iter().find(|e| e.id == "e1").unwrap();
        assert!((merged_e1.listened_secs - 210.0).abs() < 0.01);

        // Re-merging exact same events is a no-op
        let s2 = store_a.merge_events(&[e1_longer, e3], "Phone");
        assert_eq!(s2.added_events, 0);
        assert_eq!(s2.updated_events, 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cross_os_paths_aggregate_and_tracker_ignores_seeks() {
        let year = Local::now().format("%Y-%m-%d").to_string();
        let mut store = WrappedStore::default();
        let mut ev_win = mk_event("w1", "win", "desktop", "Aerials", "System Of A Down", 120.0, &year);
        ev_win.file_hint = r"C:\Music\SOAD\Aerials.flac".to_string();
        let mut ev_and = mk_event("a1", "and", "android", "Aerials", "System Of A Down", 140.0, &year);
        ev_and.file_hint = "/data/user/0/com.sonora.hiresplayer/files/imported_audio/1a2b3c4d_Aerials.flac".to_string();

        store.merge_events(&[ev_win, ev_and], "Sync");
        let report = build_report(&store, WrappedPeriod::CurrentYear);
        assert_eq!(report.unique_tracks, 1);
        assert_eq!(report.top_tracks[0].play_count, 2);
        assert!((report.top_tracks[0].seconds - 260.0).abs() < 0.01);
        assert_eq!(report.devices_merged.len(), 2);

        // Tracker test: seeking far forward does NOT inflate elapsed time
        let mut tracker = PlaybackSessionTracker::default();
        let ti = TrackSnapshotInput {
            path: "/music/test.flac".into(),
            title: "So What".into(),
            artist: "Miles Davis".into(),
            album: "Kind of Blue".into(),
            duration: 540.0,
            source_sample_rate: 192_000,
            output_sample_rate: 192_000,
            bit_depth: 24,
            channels: 2,
            format: "FLAC".into(),
            codec: "FLAC".into(),
            is_dsd: false,
            is_hires: true,
            bit_perfect: true,
            upsampled: false,
            eq_active: false,
            output_device: "DAC".into(),
            is_demo: false,
        };
        for step in 0..12 {
            // Even if track position jumps from 10s -> 400s, dt=1.0s each tick
            let pos = if step < 5 { step as f64 } else { 400.0 + step as f64 };
            tracker.tick(PlaybackState::Playing, pos, 1.0, Some(&ti), &mut store);
        }
        // RepeatMode::One wrap should finalize the first 12s play and start a new one
        tracker.tick(PlaybackState::Playing, 0.5, 1.0, Some(&ti), &mut store);
        tracker.finalize_active(&mut store);
        let so_what_sessions: Vec<&ListenEvent> = store
            .events
            .iter()
            .filter(|e| e.title == "So What")
            .collect();
        assert_eq!(so_what_sessions.len(), 1);
        assert!((so_what_sessions[0].listened_secs - 12.0).abs() < 0.1);
    }

    #[test]
    fn loopback_tcp_sync_converges_both_stores() {
        let year = Local::now().format("%Y-%m-%d").to_string();
        let mut desktop = WrappedStore {
            device_id: "desktop-test".into(),
            device_name: "Workstation".into(),
            ..Default::default()
        };
        desktop.upsert_local_event(mk_event("d1", "desktop-test", "desktop", "Aerials", "System Of A Down", 150.0, &year));

        let mut phone = WrappedStore {
            device_id: "android-test".into(),
            device_name: "Pixel".into(),
            ..Default::default()
        };
        phone.upsert_local_event(mk_event("m1", "android-test", "android", "So What", "Miles Davis", 240.0, &year));

        let desktop_arc = Arc::new(Mutex::new(desktop));
        let phone_arc = Arc::new(Mutex::new(phone));

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let addr = listener.local_addr().unwrap().to_string();

        let srv_store = Arc::clone(&phone_arc);
        let handle = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            handle_incoming_sync_stream(stream, &srv_store).unwrap()
        });

        let client_sum = sync_with_tcp_peer(&addr, &desktop_arc).unwrap();
        let srv_sum = handle.join().unwrap();

        assert_eq!(client_sum.added_events, 1);
        assert_eq!(srv_sum.added_events, 1);
        assert_eq!(desktop_arc.lock().unwrap().events.len(), 2);
        assert_eq!(phone_arc.lock().unwrap().events.len(), 2);
    }

    #[test]
    fn quarterly_edition_window_active_first_seven_days_every_three_months() {
        let active_dates = [
            NaiveDate::from_ymd_opt(2026, 3, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 3, 7).unwrap(),
            NaiveDate::from_ymd_opt(2026, 6, 4).unwrap(),
            NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 12, 2).unwrap(),
            NaiveDate::from_ymd_opt(2026, 12, 7).unwrap(),
        ];
        for d in active_dates {
            let w = edition_window_at(d);
            assert!(w.is_active, "expected {} to be active", d);
            assert!((1..=7).contains(&w.days_remaining));
        }

        let dec2 = edition_window_at(NaiveDate::from_ymd_opt(2026, 12, 2).unwrap());
        assert_eq!(dec2.days_remaining, 6);
        assert_eq!(dec2.closes_date, "2026-12-07");
        assert_eq!(dec2.edition_code, "Q4 · DEC 2026");

        let dec8 = edition_window_at(NaiveDate::from_ymd_opt(2026, 12, 8).unwrap());
        assert!(!dec8.is_active);
        assert_eq!(dec8.next_release_date, "2027-03-01");
        assert_eq!(dec8.edition_code, "Q1 · MAR 2027");
        assert_eq!(dec8.days_until_next, 83);

        let inactive_dates = [
            NaiveDate::from_ymd_opt(2026, 1, 15).unwrap(),
            NaiveDate::from_ymd_opt(2026, 2, 28).unwrap(),
            NaiveDate::from_ymd_opt(2026, 3, 8).unwrap(),
            NaiveDate::from_ymd_opt(2026, 5, 31).unwrap(),
            NaiveDate::from_ymd_opt(2026, 6, 8).unwrap(),
            NaiveDate::from_ymd_opt(2026, 9, 8).unwrap(),
            NaiveDate::from_ymd_opt(2026, 11, 30).unwrap(),
        ];
        for d in inactive_dates {
            let w = edition_window_at(d);
            assert!(!w.is_active, "expected {} to be inactive", d);
            assert!(w.days_until_next >= 1);
        }
    }
}
