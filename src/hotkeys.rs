use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

// ── Hotkey Domain Types (Cross-Platform) ─────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HotkeyCategory {
    Transport,
    Audio,
    Navigation,
}

impl HotkeyCategory {
    pub const ALL: &'static [Self] = &[Self::Transport, Self::Audio, Self::Navigation];

    pub fn index_label(self) -> &'static str {
        match self {
            Self::Transport => "01",
            Self::Audio => "02",
            Self::Navigation => "03",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Transport => "TRANSPORT & PLAYBACK",
            Self::Audio => "VOLUME & AUDIO ENGINE",
            Self::Navigation => "LIBRARY & NAVIGATION",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HotkeyScope {
    Local,
    Global,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum HotkeyAction {
    // 01 · Transport & Playback
    PlayPause,
    Stop,
    NextTrack,
    PrevTrack,
    SeekForward,
    SeekBackward,
    SeekForwardLong,
    SeekBackwardLong,

    // 02 · Volume & Audio Engine
    VolumeUp,
    VolumeDown,
    ToggleMute,
    ToggleShuffle,
    CycleRepeat,
    CycleAutoVolume,
    ToggleEq,

    // 03 · Library & Navigation
    OpenFiles,
    OpenFolder,
    NewPlaylist,
    FocusSearch,
    ToggleLyrics,
    TabNowPlaying,
    TabUpsampler,
    TabMultiChannel,
    TabEqualizer,
    TabPlugins,
    ShowHotkeys,
}

impl HotkeyAction {
    pub const ALL: &'static [Self] = &[
        Self::PlayPause,
        Self::Stop,
        Self::NextTrack,
        Self::PrevTrack,
        Self::SeekForward,
        Self::SeekBackward,
        Self::SeekForwardLong,
        Self::SeekBackwardLong,
        Self::VolumeUp,
        Self::VolumeDown,
        Self::ToggleMute,
        Self::ToggleShuffle,
        Self::CycleRepeat,
        Self::CycleAutoVolume,
        Self::ToggleEq,
        Self::OpenFiles,
        Self::OpenFolder,
        Self::NewPlaylist,
        Self::FocusSearch,
        Self::ToggleLyrics,
        Self::TabNowPlaying,
        Self::TabUpsampler,
        Self::TabMultiChannel,
        Self::TabEqualizer,
        Self::TabPlugins,
        Self::ShowHotkeys,
    ];

    pub fn category(self) -> HotkeyCategory {
        match self {
            Self::PlayPause
            | Self::Stop
            | Self::NextTrack
            | Self::PrevTrack
            | Self::SeekForward
            | Self::SeekBackward
            | Self::SeekForwardLong
            | Self::SeekBackwardLong => HotkeyCategory::Transport,

            Self::VolumeUp
            | Self::VolumeDown
            | Self::ToggleMute
            | Self::ToggleShuffle
            | Self::CycleRepeat
            | Self::CycleAutoVolume
            | Self::ToggleEq => HotkeyCategory::Audio,

            Self::OpenFiles
            | Self::OpenFolder
            | Self::NewPlaylist
            | Self::FocusSearch
            | Self::ToggleLyrics
            | Self::TabNowPlaying
            | Self::TabUpsampler
            | Self::TabMultiChannel
            | Self::TabEqualizer
            | Self::TabPlugins
            | Self::ShowHotkeys => HotkeyCategory::Navigation,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::PlayPause => "Play / Pause",
            Self::Stop => "Stop Playback",
            Self::NextTrack => "Next Track",
            Self::PrevTrack => "Previous Track",
            Self::SeekForward => "Seek Forward (+5s)",
            Self::SeekBackward => "Seek Backward (-5s)",
            Self::SeekForwardLong => "Seek Forward (+30s)",
            Self::SeekBackwardLong => "Seek Backward (-30s)",
            Self::VolumeUp => "Volume Up (+5%)",
            Self::VolumeDown => "Volume Down (-5%)",
            Self::ToggleMute => "Mute / Unmute",
            Self::ToggleShuffle => "Toggle Shuffle",
            Self::CycleRepeat => "Cycle Repeat Mode",
            Self::CycleAutoVolume => "Cycle Auto Volume",
            Self::ToggleEq => "Toggle 10-Band EQ",
            Self::OpenFiles => "Add Audio Files",
            Self::OpenFolder => "Add Music Folder",
            Self::NewPlaylist => "Create New Playlist",
            Self::FocusSearch => "Filter Playlist",
            Self::ToggleLyrics => "Toggle Lyrics Panel",
            Self::TabNowPlaying => "Tab 01 · Playing",
            Self::TabUpsampler => "Tab 02 · Upsampler & DSD",
            Self::TabMultiChannel => "Tab 03 · Multi-Channel",
            Self::TabEqualizer => "Tab 04 · Equalizer",
            Self::TabPlugins => "Tab 05 · Plugins",
            Self::ShowHotkeys => "Hotkeys Settings",
        }
    }

    pub fn allows_key_repeat(self) -> bool {
        matches!(
            self,
            Self::SeekForward
                | Self::SeekBackward
                | Self::SeekForwardLong
                | Self::SeekBackwardLong
                | Self::VolumeUp
                | Self::VolumeDown
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum HotkeyCode {
    // Letters
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    // Digits
    Num0,
    Num1,
    Num2,
    Num3,
    Num4,
    Num5,
    Num6,
    Num7,
    Num8,
    Num9,
    // Function keys
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    // Navigation & Commands
    Space,
    Enter,
    Tab,
    Backspace,
    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    // Punctuation
    Minus,
    Equals,
    Comma,
    Period,
    Slash,
    Semicolon,
    Quote,
    OpenBracket,
    CloseBracket,
    Backslash,
    Backtick,
    // Hardware Media Keys
    MediaPlayPause,
    MediaNextTrack,
    MediaPrevTrack,
    MediaStop,
}

impl HotkeyCode {
    pub fn label(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::C => "C",
            Self::D => "D",
            Self::E => "E",
            Self::F => "F",
            Self::G => "G",
            Self::H => "H",
            Self::I => "I",
            Self::J => "J",
            Self::K => "K",
            Self::L => "L",
            Self::M => "M",
            Self::N => "N",
            Self::O => "O",
            Self::P => "P",
            Self::Q => "Q",
            Self::R => "R",
            Self::S => "S",
            Self::T => "T",
            Self::U => "U",
            Self::V => "V",
            Self::W => "W",
            Self::X => "X",
            Self::Y => "Y",
            Self::Z => "Z",
            Self::Num0 => "0",
            Self::Num1 => "1",
            Self::Num2 => "2",
            Self::Num3 => "3",
            Self::Num4 => "4",
            Self::Num5 => "5",
            Self::Num6 => "6",
            Self::Num7 => "7",
            Self::Num8 => "8",
            Self::Num9 => "9",
            Self::F1 => "F1",
            Self::F2 => "F2",
            Self::F3 => "F3",
            Self::F4 => "F4",
            Self::F5 => "F5",
            Self::F6 => "F6",
            Self::F7 => "F7",
            Self::F8 => "F8",
            Self::F9 => "F9",
            Self::F10 => "F10",
            Self::F11 => "F11",
            Self::F12 => "F12",
            Self::Space => "Space",
            Self::Enter => "Enter",
            Self::Tab => "Tab",
            Self::Backspace => "Bksp",
            Self::Insert => "Ins",
            Self::Delete => "Del",
            Self::Home => "Home",
            Self::End => "End",
            Self::PageUp => "PgUp",
            Self::PageDown => "PgDn",
            Self::ArrowLeft => "←",
            Self::ArrowRight => "→",
            Self::ArrowUp => "↑",
            Self::ArrowDown => "↓",
            Self::Minus => "-",
            Self::Equals => "=",
            Self::Comma => ",",
            Self::Period => ".",
            Self::Slash => "/",
            Self::Semicolon => ";",
            Self::Quote => "'",
            Self::OpenBracket => "[",
            Self::CloseBracket => "]",
            Self::Backslash => "\\",
            Self::Backtick => "`",
            Self::MediaPlayPause => "Media Play",
            Self::MediaNextTrack => "Media Next",
            Self::MediaPrevTrack => "Media Prev",
            Self::MediaStop => "Media Stop",
        }
    }

    /// Keys that are safe to register globally without Ctrl/Alt/Shift modifiers.
    pub fn is_safe_unmodified_global(self) -> bool {
        matches!(
            self,
            Self::F1
                | Self::F2
                | Self::F3
                | Self::F4
                | Self::F5
                | Self::F6
                | Self::F7
                | Self::F8
                | Self::F9
                | Self::F10
                | Self::F11
                | Self::F12
                | Self::MediaPlayPause
                | Self::MediaNextTrack
                | Self::MediaPrevTrack
                | Self::MediaStop
        )
    }

    pub fn is_media_key(self) -> bool {
        matches!(
            self,
            Self::MediaPlayPause
                | Self::MediaNextTrack
                | Self::MediaPrevTrack
                | Self::MediaStop
        )
    }

    #[cfg(target_os = "windows")]
    pub fn to_win32_vk(self) -> u32 {
        match self {
            Self::A => 0x41,
            Self::B => 0x42,
            Self::C => 0x43,
            Self::D => 0x44,
            Self::E => 0x45,
            Self::F => 0x46,
            Self::G => 0x47,
            Self::H => 0x48,
            Self::I => 0x49,
            Self::J => 0x4A,
            Self::K => 0x4B,
            Self::L => 0x4C,
            Self::M => 0x4D,
            Self::N => 0x4E,
            Self::O => 0x4F,
            Self::P => 0x50,
            Self::Q => 0x51,
            Self::R => 0x52,
            Self::S => 0x53,
            Self::T => 0x54,
            Self::U => 0x55,
            Self::V => 0x56,
            Self::W => 0x57,
            Self::X => 0x58,
            Self::Y => 0x59,
            Self::Z => 0x5A,
            Self::Num0 => 0x30,
            Self::Num1 => 0x31,
            Self::Num2 => 0x32,
            Self::Num3 => 0x33,
            Self::Num4 => 0x34,
            Self::Num5 => 0x35,
            Self::Num6 => 0x36,
            Self::Num7 => 0x37,
            Self::Num8 => 0x38,
            Self::Num9 => 0x39,
            Self::F1 => 0x70,
            Self::F2 => 0x71,
            Self::F3 => 0x72,
            Self::F4 => 0x73,
            Self::F5 => 0x74,
            Self::F6 => 0x75,
            Self::F7 => 0x76,
            Self::F8 => 0x77,
            Self::F9 => 0x78,
            Self::F10 => 0x79,
            Self::F11 => 0x7A,
            Self::F12 => 0x7B,
            Self::Space => 0x20,
            Self::Enter => 0x0D,
            Self::Tab => 0x09,
            Self::Backspace => 0x08,
            Self::Insert => 0x2D,
            Self::Delete => 0x2E,
            Self::Home => 0x24,
            Self::End => 0x23,
            Self::PageUp => 0x21,
            Self::PageDown => 0x22,
            Self::ArrowLeft => 0x25,
            Self::ArrowUp => 0x26,
            Self::ArrowRight => 0x27,
            Self::ArrowDown => 0x28,
            Self::Minus => 0xBD,        // VK_OEM_MINUS
            Self::Equals => 0xBB,       // VK_OEM_PLUS
            Self::Comma => 0xBC,        // VK_OEM_COMMA
            Self::Period => 0xBE,       // VK_OEM_PERIOD
            Self::Slash => 0xBF,        // VK_OEM_2
            Self::Semicolon => 0xBA,    // VK_OEM_1
            Self::Quote => 0xDE,        // VK_OEM_7
            Self::OpenBracket => 0xDB,  // VK_OEM_4
            Self::CloseBracket => 0xDD, // VK_OEM_6
            Self::Backslash => 0xDC,    // VK_OEM_5
            Self::Backtick => 0xC0,     // VK_OEM_3
            Self::MediaNextTrack => 0xB0,
            Self::MediaPrevTrack => 0xB1,
            Self::MediaStop => 0xB2,
            Self::MediaPlayPause => 0xB3,
        }
    }

    #[cfg(not(target_os = "android"))]
    pub fn from_egui_key(key: eframe::egui::Key) -> Option<Self> {
        use eframe::egui::Key;
        match key {
            Key::A => Some(Self::A),
            Key::B => Some(Self::B),
            Key::C => Some(Self::C),
            Key::D => Some(Self::D),
            Key::E => Some(Self::E),
            Key::F => Some(Self::F),
            Key::G => Some(Self::G),
            Key::H => Some(Self::H),
            Key::I => Some(Self::I),
            Key::J => Some(Self::J),
            Key::K => Some(Self::K),
            Key::L => Some(Self::L),
            Key::M => Some(Self::M),
            Key::N => Some(Self::N),
            Key::O => Some(Self::O),
            Key::P => Some(Self::P),
            Key::Q => Some(Self::Q),
            Key::R => Some(Self::R),
            Key::S => Some(Self::S),
            Key::T => Some(Self::T),
            Key::U => Some(Self::U),
            Key::V => Some(Self::V),
            Key::W => Some(Self::W),
            Key::X => Some(Self::X),
            Key::Y => Some(Self::Y),
            Key::Z => Some(Self::Z),
            Key::Num0 => Some(Self::Num0),
            Key::Num1 => Some(Self::Num1),
            Key::Num2 => Some(Self::Num2),
            Key::Num3 => Some(Self::Num3),
            Key::Num4 => Some(Self::Num4),
            Key::Num5 => Some(Self::Num5),
            Key::Num6 => Some(Self::Num6),
            Key::Num7 => Some(Self::Num7),
            Key::Num8 => Some(Self::Num8),
            Key::Num9 => Some(Self::Num9),
            Key::F1 => Some(Self::F1),
            Key::F2 => Some(Self::F2),
            Key::F3 => Some(Self::F3),
            Key::F4 => Some(Self::F4),
            Key::F5 => Some(Self::F5),
            Key::F6 => Some(Self::F6),
            Key::F7 => Some(Self::F7),
            Key::F8 => Some(Self::F8),
            Key::F9 => Some(Self::F9),
            Key::F10 => Some(Self::F10),
            Key::F11 => Some(Self::F11),
            Key::F12 => Some(Self::F12),
            Key::Space => Some(Self::Space),
            Key::Enter => Some(Self::Enter),
            Key::Tab => Some(Self::Tab),
            Key::Backspace => Some(Self::Backspace),
            Key::Insert => Some(Self::Insert),
            Key::Delete => Some(Self::Delete),
            Key::Home => Some(Self::Home),
            Key::End => Some(Self::End),
            Key::PageUp => Some(Self::PageUp),
            Key::PageDown => Some(Self::PageDown),
            Key::ArrowLeft => Some(Self::ArrowLeft),
            Key::ArrowRight => Some(Self::ArrowRight),
            Key::ArrowUp => Some(Self::ArrowUp),
            Key::ArrowDown => Some(Self::ArrowDown),
            Key::Minus => Some(Self::Minus),
            Key::Equals | Key::Plus => Some(Self::Equals),
            Key::Comma => Some(Self::Comma),
            Key::Period => Some(Self::Period),
            Key::Slash | Key::Questionmark => Some(Self::Slash),
            Key::Semicolon | Key::Colon => Some(Self::Semicolon),
            Key::Quote => Some(Self::Quote),
            Key::OpenBracket | Key::OpenCurlyBracket => Some(Self::OpenBracket),
            Key::CloseBracket | Key::CloseCurlyBracket => Some(Self::CloseBracket),
            Key::Backslash | Key::Pipe => Some(Self::Backslash),
            Key::Backtick => Some(Self::Backtick),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HotkeyCombo {
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub shift: bool,
    pub key: HotkeyCode,
}

impl HotkeyCombo {
    pub const fn new(ctrl: bool, alt: bool, shift: bool, key: HotkeyCode) -> Self {
        Self {
            ctrl,
            alt,
            shift,
            key,
        }
    }

    pub const fn plain(key: HotkeyCode) -> Self {
        Self {
            ctrl: false,
            alt: false,
            shift: false,
            key,
        }
    }

    pub fn has_modifier(self) -> bool {
        self.ctrl || self.alt || self.shift
    }

    /// Global hotkeys must include a modifier unless they are function or media keys,
    /// preventing accidental hijacking of normal typing across the OS.
    pub fn is_valid_global(self) -> bool {
        self.has_modifier() || self.key.is_safe_unmodified_global()
    }

    /// Display label with breathing room for keycap pills (e.g. `Ctrl + Alt + Space`).
    pub fn display_label(self) -> String {
        let mut parts = Vec::with_capacity(4);
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        parts.push(self.key.label());
        parts.join(" + ")
    }

    /// Compact label for inline tooltips (e.g. `Ctrl+Alt+Space`).
    pub fn compact_label(self) -> String {
        let mut parts = Vec::with_capacity(4);
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        parts.push(self.key.label());
        parts.join("+")
    }

    #[cfg(not(target_os = "android"))]
    pub fn matches_egui_event(self, key: eframe::egui::Key, mods: eframe::egui::Modifiers) -> bool {
        let Some(code) = HotkeyCode::from_egui_key(key) else {
            return false;
        };
        let ctrl = mods.ctrl || mods.command;
        code == self.key && ctrl == self.ctrl && mods.alt == self.alt && mods.shift == self.shift
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyBinding {
    pub local: Option<HotkeyCombo>,
    pub global: Option<HotkeyCombo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyConfig {
    /// Enable system-wide global hotkeys when Sonora is unfocused or minimized.
    pub global_enabled: bool,
    /// Automatically bind dedicated hardware media keys (Play/Pause, Next, Prev, Stop).
    pub media_keys_enabled: bool,
    /// Display a compact status toast when toggling modes via hotkeys.
    pub show_toast_on_hotkey: bool,
    /// Per-action local and global bindings.
    #[serde(deserialize_with = "deserialize_bindings_tolerant")]
    pub bindings: BTreeMap<HotkeyAction, HotkeyBinding>,
}

fn deserialize_bindings_tolerant<'de, D>(
    deserializer: D,
) -> Result<BTreeMap<HotkeyAction, HotkeyBinding>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw: BTreeMap<String, serde_json::Value> = serde::Deserialize::deserialize(deserializer)?;
    let mut out = BTreeMap::new();
    for (k, v) in raw {
        if let (Ok(action), Ok(binding)) = (
            serde_json::from_value::<HotkeyAction>(serde_json::Value::String(k)),
            serde_json::from_value::<HotkeyBinding>(v),
        ) {
            out.insert(action, binding);
        }
    }
    Ok(out)
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            global_enabled: true,
            media_keys_enabled: true,
            show_toast_on_hotkey: true,
            bindings: Self::default_bindings(),
        }
    }
}

impl HotkeyConfig {
    pub fn default_bindings() -> BTreeMap<HotkeyAction, HotkeyBinding> {
        use HotkeyAction::*;
        use HotkeyCode::*;

        let mut map = BTreeMap::new();

        // 01 · Transport & Playback
        map.insert(
            PlayPause,
            HotkeyBinding {
                local: Some(HotkeyCombo::plain(Space)),
                global: Some(HotkeyCombo::new(true, true, false, Space)),
            },
        );
        map.insert(
            Stop,
            HotkeyBinding {
                local: Some(HotkeyCombo::plain(X)),
                global: None,
            },
        );
        map.insert(
            NextTrack,
            HotkeyBinding {
                local: Some(HotkeyCombo::plain(N)),
                global: Some(HotkeyCombo::new(true, true, false, ArrowRight)),
            },
        );
        map.insert(
            PrevTrack,
            HotkeyBinding {
                local: Some(HotkeyCombo::plain(P)),
                global: Some(HotkeyCombo::new(true, true, false, ArrowLeft)),
            },
        );
        map.insert(
            SeekForward,
            HotkeyBinding {
                local: Some(HotkeyCombo::plain(ArrowRight)),
                global: None,
            },
        );
        map.insert(
            SeekBackward,
            HotkeyBinding {
                local: Some(HotkeyCombo::plain(ArrowLeft)),
                global: None,
            },
        );
        map.insert(
            SeekForwardLong,
            HotkeyBinding {
                local: Some(HotkeyCombo::new(false, false, true, ArrowRight)),
                global: None,
            },
        );
        map.insert(
            SeekBackwardLong,
            HotkeyBinding {
                local: Some(HotkeyCombo::new(false, false, true, ArrowLeft)),
                global: None,
            },
        );

        // 02 · Volume & Audio Engine
        map.insert(
            VolumeUp,
            HotkeyBinding {
                local: Some(HotkeyCombo::plain(ArrowUp)),
                global: Some(HotkeyCombo::new(true, true, false, ArrowUp)),
            },
        );
        map.insert(
            VolumeDown,
            HotkeyBinding {
                local: Some(HotkeyCombo::plain(ArrowDown)),
                global: Some(HotkeyCombo::new(true, true, false, ArrowDown)),
            },
        );
        map.insert(
            ToggleMute,
            HotkeyBinding {
                local: Some(HotkeyCombo::plain(M)),
                global: Some(HotkeyCombo::new(true, true, true, M)),
            },
        );
        map.insert(
            ToggleShuffle,
            HotkeyBinding {
                local: Some(HotkeyCombo::plain(S)),
                global: None,
            },
        );
        map.insert(
            CycleRepeat,
            HotkeyBinding {
                local: Some(HotkeyCombo::plain(R)),
                global: None,
            },
        );
        map.insert(
            CycleAutoVolume,
            HotkeyBinding {
                local: Some(HotkeyCombo::plain(A)),
                global: None,
            },
        );
        map.insert(
            ToggleEq,
            HotkeyBinding {
                local: Some(HotkeyCombo::plain(E)),
                global: None,
            },
        );

        // 03 · Library & Navigation
        map.insert(
            OpenFiles,
            HotkeyBinding {
                local: Some(HotkeyCombo::new(true, false, false, O)),
                global: None,
            },
        );
        map.insert(
            OpenFolder,
            HotkeyBinding {
                local: Some(HotkeyCombo::new(true, false, true, O)),
                global: None,
            },
        );
        map.insert(
            NewPlaylist,
            HotkeyBinding {
                local: Some(HotkeyCombo::new(true, false, true, N)),
                global: None,
            },
        );
        map.insert(
            FocusSearch,
            HotkeyBinding {
                local: Some(HotkeyCombo::new(true, false, false, F)),
                global: None,
            },
        );
        map.insert(
            ToggleLyrics,
            HotkeyBinding {
                local: Some(HotkeyCombo::plain(L)),
                global: None,
            },
        );
        map.insert(
            TabNowPlaying,
            HotkeyBinding {
                local: Some(HotkeyCombo::plain(Num1)),
                global: None,
            },
        );
        map.insert(
            TabUpsampler,
            HotkeyBinding {
                local: Some(HotkeyCombo::plain(Num2)),
                global: None,
            },
        );
        map.insert(
            TabMultiChannel,
            HotkeyBinding {
                local: Some(HotkeyCombo::plain(Num3)),
                global: None,
            },
        );
        map.insert(
            TabEqualizer,
            HotkeyBinding {
                local: Some(HotkeyCombo::plain(Num4)),
                global: None,
            },
        );
        map.insert(
            TabPlugins,
            HotkeyBinding {
                local: Some(HotkeyCombo::plain(Num5)),
                global: None,
            },
        );
        map.insert(
            ShowHotkeys,
            HotkeyBinding {
                local: Some(HotkeyCombo::plain(F1)),
                global: None,
            },
        );

        map
    }

    /// Fill in default bindings for any actions added in newer versions without touching
    /// actions already present in the user's saved config (even if explicitly cleared to None).
    pub fn ensure_all_actions_present(&mut self) {
        let defaults = Self::default_bindings();
        for (action, binding) in defaults {
            self.bindings.entry(action).or_insert(binding);
        }
    }

    pub fn binding(&self, action: HotkeyAction) -> HotkeyBinding {
        self.bindings.get(&action).copied().unwrap_or_default()
    }

    /// Set a local or global binding. If another action already held the same combo in the same
    /// scope, that action's binding is cleared and returned so callers can inform the user.
    pub fn set_binding(
        &mut self,
        action: HotkeyAction,
        scope: HotkeyScope,
        combo: Option<HotkeyCombo>,
    ) -> Option<HotkeyAction> {
        let mut displaced = None;
        if let Some(target_combo) = combo {
            for (&other_action, binding) in self.bindings.iter_mut() {
                if other_action == action {
                    continue;
                }
                let slot = match scope {
                    HotkeyScope::Local => &mut binding.local,
                    HotkeyScope::Global => &mut binding.global,
                };
                if *slot == Some(target_combo) {
                    *slot = None;
                    displaced = Some(other_action);
                }
            }
        }

        let entry = self.bindings.entry(action).or_default();
        match scope {
            HotkeyScope::Local => entry.local = combo,
            HotkeyScope::Global => entry.global = combo,
        }
        displaced
    }

    pub fn reset_defaults(&mut self) {
        *self = Self::default();
    }

    /// Format a UI tooltip appending the currently configured local (and optional global) shortcuts.
    pub fn tooltip_with_hotkey(&self, base: &str, action: HotkeyAction) -> String {
        let b = self.binding(action);
        match (b.local, if self.global_enabled { b.global } else { None }) {
            (Some(loc), Some(glob)) => {
                format!(
                    "{} ({} · Global: {})",
                    base,
                    loc.compact_label(),
                    glob.compact_label()
                )
            }
            (Some(loc), None) => format!("{} ({})", base, loc.compact_label()),
            (None, Some(glob)) => format!("{} (Global: {})", base, glob.compact_label()),
            (None, None) => base.to_string(),
        }
    }
}

// ── Desktop Global Hotkey Manager (Win32 RegisterHotKey + Non-Win Fallback) ──

#[cfg(not(target_os = "android"))]
pub mod manager {
    use super::{HotkeyAction, HotkeyCode, HotkeyCombo};

    #[derive(Debug, Clone, Default)]
    pub struct GlobalHotkeyStatus {
        pub supported: bool,
        pub suspended: bool,
        pub registered_actions: Vec<HotkeyAction>,
        pub failed_actions: Vec<(HotkeyAction, HotkeyCombo)>,
        pub active_media_keys: usize,
        pub failed_media_keys: Vec<HotkeyCode>,
    }

    impl GlobalHotkeyStatus {
        pub fn is_action_registered(&self, action: HotkeyAction) -> bool {
            self.registered_actions.contains(&action)
        }

        pub fn is_action_failed(&self, action: HotkeyAction) -> bool {
            self.failed_actions.iter().any(|(a, _)| *a == action)
        }
    }

    #[cfg(target_os = "windows")]
    mod win32 {
        use std::collections::{HashMap, HashSet};
        use std::sync::Arc;
        use std::thread::{self, JoinHandle};

        use crossbeam_channel::{bounded, unbounded, Receiver, Sender};
        use parking_lot::Mutex;

        use super::GlobalHotkeyStatus;
        use crate::hotkeys::{HotkeyAction, HotkeyCode, HotkeyCombo, HotkeyConfig};

        const WM_QUIT: u32 = 0x0012;
        const WM_HOTKEY: u32 = 0x0312;
        const WM_APP_RELOAD: u32 = 0x8001;
        const PM_NOREMOVE: u32 = 0x0000;

        const MOD_ALT: u32 = 0x0001;
        const MOD_CONTROL: u32 = 0x0002;
        const MOD_SHIFT: u32 = 0x0004;
        const MOD_NOREPEAT: u32 = 0x4000;

        #[repr(C)]
        #[derive(Clone, Copy)]
        struct WinPoint {
            x: i32,
            y: i32,
        }

        #[repr(C)]
        #[derive(Clone, Copy)]
        struct WinMsg {
            hwnd: isize,
            message: u32,
            w_param: usize,
            l_param: isize,
            time: u32,
            pt: WinPoint,
        }

        #[link(name = "user32")]
        extern "system" {
            fn RegisterHotKey(hwnd: isize, id: i32, fs_modifiers: u32, vk: u32) -> i32;
            fn UnregisterHotKey(hwnd: isize, id: i32) -> i32;
            fn GetMessageW(
                msg: *mut WinMsg,
                hwnd: isize,
                msg_filter_min: u32,
                msg_filter_max: u32,
            ) -> i32;
            fn PeekMessageW(
                msg: *mut WinMsg,
                hwnd: isize,
                msg_filter_min: u32,
                msg_filter_max: u32,
                remove_msg: u32,
            ) -> i32;
            fn PostThreadMessageW(id_thread: u32, msg: u32, w_param: usize, l_param: isize) -> i32;
        }

        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentThreadId() -> u32;
        }

        struct DesiredState {
            config: HotkeyConfig,
            suspended: bool,
        }

        pub struct GlobalHotkeyManager {
            rx: Receiver<HotkeyAction>,
            desired: Arc<Mutex<DesiredState>>,
            status: Arc<Mutex<GlobalHotkeyStatus>>,
            thread_id: u32,
            handle: Option<JoinHandle<()>>,
        }

        impl GlobalHotkeyManager {
            pub fn new(config: &HotkeyConfig, wakeup: Arc<dyn Fn() + Send + Sync>) -> Self {
                let (tx, rx) = unbounded::<HotkeyAction>();
                let (ready_tx, ready_rx) = bounded::<u32>(1);

                let desired = Arc::new(Mutex::new(DesiredState {
                    config: config.clone(),
                    suspended: false,
                }));
                let status = Arc::new(Mutex::new(GlobalHotkeyStatus {
                    supported: true,
                    ..Default::default()
                }));

                let desired_bg = Arc::clone(&desired);
                let status_bg = Arc::clone(&status);

                let handle = thread::Builder::new()
                    .name("sonora-global-hotkeys".to_string())
                    .spawn(move || {
                        run_win32_hotkey_loop(tx, ready_tx, desired_bg, status_bg, wakeup);
                    })
                    .ok();

                let thread_id = ready_rx.recv().unwrap_or(0);

                Self {
                    rx,
                    desired,
                    status,
                    thread_id,
                    handle,
                }
            }

            pub fn sync(&mut self, config: &HotkeyConfig) {
                {
                    let mut d = self.desired.lock();
                    d.config = config.clone();
                }
                self.post_reload();
            }

            pub fn set_suspended(&mut self, suspended: bool) {
                let changed = {
                    let mut d = self.desired.lock();
                    if d.suspended == suspended {
                        false
                    } else {
                        d.suspended = suspended;
                        true
                    }
                };
                if changed {
                    self.post_reload();
                }
            }

            fn post_reload(&self) {
                if self.thread_id != 0 {
                    // SAFETY: Posting an application-defined message to our own hotkey thread.
                    unsafe {
                        PostThreadMessageW(self.thread_id, WM_APP_RELOAD, 0, 0);
                    }
                }
            }

            pub fn drain_events(&self) -> Vec<HotkeyAction> {
                let mut out = Vec::new();
                while let Ok(action) = self.rx.try_recv() {
                    out.push(action);
                }
                out
            }

            pub fn status(&self) -> GlobalHotkeyStatus {
                self.status.lock().clone()
            }
        }

        impl Drop for GlobalHotkeyManager {
            fn drop(&mut self) {
                if self.thread_id != 0 {
                    // SAFETY: Signals the hotkey thread's GetMessageW loop to exit cleanly.
                    unsafe {
                        PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
                    }
                }
                if let Some(handle) = self.handle.take() {
                    let _ = handle.join();
                }
            }
        }

        fn combo_to_win32_mods(combo: HotkeyCombo, action: HotkeyAction) -> u32 {
            let mut mods = 0u32;
            if combo.ctrl {
                mods |= MOD_CONTROL;
            }
            if combo.alt {
                mods |= MOD_ALT;
            }
            if combo.shift {
                mods |= MOD_SHIFT;
            }
            if !action.allows_key_repeat() {
                mods |= MOD_NOREPEAT;
            }
            mods
        }

        fn unregister_all(registered: &mut HashMap<i32, HotkeyAction>) {
            for &id in registered.keys() {
                // SAFETY: Unregisters hotkey previously registered on this thread.
                unsafe {
                    UnregisterHotKey(0, id);
                }
            }
            registered.clear();
        }

        fn apply_registrations(
            desired: &DesiredState,
            registered: &mut HashMap<i32, HotkeyAction>,
            status_slot: &Arc<Mutex<GlobalHotkeyStatus>>,
        ) {
            unregister_all(registered);

            let mut next_status = GlobalHotkeyStatus {
                supported: true,
                suspended: desired.suspended,
                ..Default::default()
            };

            if desired.suspended {
                *status_slot.lock() = next_status;
                return;
            }

            let mut next_id: i32 = 1;
            let mut claimed_combos: HashSet<HotkeyCombo> = HashSet::new();

            // 1. Register user-configured global shortcuts
            if desired.config.global_enabled {
                for &action in HotkeyAction::ALL {
                    let Some(combo) = desired.config.binding(action).global else {
                        continue;
                    };
                    if !combo.is_valid_global() {
                        next_status.failed_actions.push((action, combo));
                        continue;
                    }
                    let mods = combo_to_win32_mods(combo, action);
                    let vk = combo.key.to_win32_vk();
                    // SAFETY: Registers a thread-scoped global hotkey on this thread's message queue.
                    let ok = unsafe { RegisterHotKey(0, next_id, mods, vk) } != 0;
                    if ok {
                        registered.insert(next_id, action);
                        claimed_combos.insert(combo);
                        next_status.registered_actions.push(action);
                        next_id += 1;
                    } else {
                        next_status.failed_actions.push((action, combo));
                    }
                }
            }

            // 2. Register standard hardware media keys when enabled
            if desired.config.media_keys_enabled {
                let media_bindings = [
                    (HotkeyCode::MediaPlayPause, HotkeyAction::PlayPause),
                    (HotkeyCode::MediaNextTrack, HotkeyAction::NextTrack),
                    (HotkeyCode::MediaPrevTrack, HotkeyAction::PrevTrack),
                    (HotkeyCode::MediaStop, HotkeyAction::Stop),
                ];

                for (code, action) in media_bindings {
                    let combo = HotkeyCombo::plain(code);
                    if claimed_combos.contains(&combo) {
                        // Already explicitly bound by user global table
                        next_status.active_media_keys += 1;
                        continue;
                    }
                    let mods = MOD_NOREPEAT;
                    let vk = code.to_win32_vk();
                    // SAFETY: Registers standard hardware media key on this thread's message queue.
                    let ok = unsafe { RegisterHotKey(0, next_id, mods, vk) } != 0;
                    if ok {
                        registered.insert(next_id, action);
                        claimed_combos.insert(combo);
                        next_status.active_media_keys += 1;
                        next_id += 1;
                    } else {
                        next_status.failed_media_keys.push(code);
                    }
                }
            }

            *status_slot.lock() = next_status;
        }

        fn run_win32_hotkey_loop(
            tx: Sender<HotkeyAction>,
            ready_tx: Sender<u32>,
            desired: Arc<Mutex<DesiredState>>,
            status: Arc<Mutex<GlobalHotkeyStatus>>,
            wakeup: Arc<dyn Fn() + Send + Sync>,
        ) {
            let mut msg = WinMsg {
                hwnd: 0,
                message: 0,
                w_param: 0,
                l_param: 0,
                time: 0,
                pt: WinPoint { x: 0, y: 0 },
            };

            // SAFETY: Calling PeekMessageW forces Windows to initialize this thread's message queue
            // before we publish our thread ID for PostThreadMessageW calls.
            unsafe {
                PeekMessageW(&mut msg, 0, 0, 0, PM_NOREMOVE);
            }

            let mut registered: HashMap<i32, HotkeyAction> = HashMap::new();
            {
                let d = desired.lock();
                apply_registrations(&d, &mut registered, &status);
            }

            // SAFETY: Returns the OS thread identifier for the current thread.
            let tid = unsafe { GetCurrentThreadId() };
            let _ = ready_tx.send(tid);
            (wakeup)();

            loop {
                // SAFETY: Blocks until the next message arrives on this thread's queue.
                let ret = unsafe { GetMessageW(&mut msg, 0, 0, 0) };
                if ret <= 0 {
                    break;
                }

                match msg.message {
                    WM_HOTKEY => {
                        let id = msg.w_param as i32;
                        if let Some(&action) = registered.get(&id) {
                            let _ = tx.send(action);
                            (wakeup)();
                        }
                    }
                    WM_APP_RELOAD => {
                        let d = desired.lock();
                        apply_registrations(&d, &mut registered, &status);
                        drop(d);
                        (wakeup)();
                    }
                    _ => {}
                }
            }

            unregister_all(&mut registered);
        }
    }

    #[cfg(not(target_os = "windows"))]
    mod fallback {
        use std::sync::Arc;

        use crossbeam_channel::{unbounded, Receiver};
        use parking_lot::Mutex;

        use super::GlobalHotkeyStatus;
        use crate::hotkeys::{HotkeyAction, HotkeyConfig};

        pub struct GlobalHotkeyManager {
            rx: Receiver<HotkeyAction>,
            status: Arc<Mutex<GlobalHotkeyStatus>>,
        }

        impl GlobalHotkeyManager {
            pub fn new(_config: &HotkeyConfig, _wakeup: Arc<dyn Fn() + Send + Sync>) -> Self {
                let (_tx, rx) = unbounded();
                Self {
                    rx,
                    status: Arc::new(Mutex::new(GlobalHotkeyStatus {
                        supported: false,
                        ..Default::default()
                    })),
                }
            }

            pub fn sync(&mut self, _config: &HotkeyConfig) {}

            pub fn set_suspended(&mut self, suspended: bool) {
                self.status.lock().suspended = suspended;
            }

            pub fn drain_events(&self) -> Vec<HotkeyAction> {
                let mut out = Vec::new();
                while let Ok(action) = self.rx.try_recv() {
                    out.push(action);
                }
                out
            }

            pub fn status(&self) -> GlobalHotkeyStatus {
                self.status.lock().clone()
            }
        }
    }

    #[cfg(target_os = "windows")]
    pub use win32::GlobalHotkeyManager;

    #[cfg(not(target_os = "windows"))]
    pub use fallback::GlobalHotkeyManager;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_hotkey_config_covers_all_actions_without_local_or_global_collisions() {
        let cfg = HotkeyConfig::default();
        let mut seen_local = std::collections::HashSet::new();
        let mut seen_global = std::collections::HashSet::new();

        for &action in HotkeyAction::ALL {
            assert!(
                cfg.bindings.contains_key(&action),
                "missing default binding for {:?}",
                action
            );
            let b = cfg.binding(action);
            if let Some(loc) = b.local {
                assert!(
                    seen_local.insert(loc),
                    "duplicate default local hotkey {:?} on {:?}",
                    loc,
                    action
                );
            }
            if let Some(glob) = b.global {
                assert!(
                    glob.is_valid_global(),
                    "unsafe default global hotkey {:?} on {:?}",
                    glob,
                    action
                );
                assert!(
                    seen_global.insert(glob),
                    "duplicate default global hotkey {:?} on {:?}",
                    glob,
                    action
                );
            }
        }
    }

    #[test]
    fn set_binding_resolves_duplicate_by_displacing_previous_owner() {
        let mut cfg = HotkeyConfig::default();
        let space = HotkeyCombo::plain(HotkeyCode::Space);
        let displaced = cfg.set_binding(HotkeyAction::NextTrack, HotkeyScope::Local, Some(space));
        assert_eq!(displaced, Some(HotkeyAction::PlayPause));
        assert_eq!(cfg.binding(HotkeyAction::PlayPause).local, None);
        assert_eq!(cfg.binding(HotkeyAction::NextTrack).local, Some(space));
    }

    #[test]
    fn global_safety_rejects_bare_letters_and_allows_modifiers_function_and_media_keys() {
        assert!(!HotkeyCombo::plain(HotkeyCode::Space).is_valid_global());
        assert!(!HotkeyCombo::plain(HotkeyCode::M).is_valid_global());
        assert!(!HotkeyCombo::plain(HotkeyCode::ArrowRight).is_valid_global());
        assert!(HotkeyCombo::plain(HotkeyCode::F9).is_valid_global());
        assert!(HotkeyCombo::plain(HotkeyCode::MediaPlayPause).is_valid_global());
        assert!(HotkeyCombo::new(true, true, false, HotkeyCode::Space).is_valid_global());
    }

    #[test]
    fn hotkey_config_roundtrips_json_and_fills_missing_actions() {
        let mut cfg = HotkeyConfig::default();
        cfg.bindings.remove(&HotkeyAction::ShowHotkeys);
        cfg.set_binding(HotkeyAction::Stop, HotkeyScope::Local, None);

        let json = serde_json::to_string(&cfg).expect("serialize");
        let mut loaded: HotkeyConfig = serde_json::from_str(&json).expect("deserialize");
        loaded.ensure_all_actions_present();

        // Explicitly cleared action stays cleared
        assert_eq!(loaded.binding(HotkeyAction::Stop).local, None);
        // Missing action from older config receives default
        assert_eq!(
            loaded.binding(HotkeyAction::ShowHotkeys).local,
            Some(HotkeyCombo::plain(HotkeyCode::F1))
        );
    }

    #[test]
    fn hotkey_config_ignores_retired_tab_wrapped_action() {
        let legacy_json = r#"{
            "global_enabled": false,
            "media_keys_enabled": true,
            "show_toast_on_hotkey": true,
            "bindings": {
                "PlayPause": { "local": { "ctrl": false, "alt": false, "shift": false, "key": "K" }, "global": null },
                "TabWrapped": { "local": { "ctrl": false, "alt": false, "shift": false, "key": "Num5" }, "global": null }
            }
        }"#;
        let mut loaded: HotkeyConfig =
            serde_json::from_str(legacy_json).expect("deserialize legacy config");
        loaded.ensure_all_actions_present();

        assert!(!loaded.global_enabled);
        assert_eq!(
            loaded.binding(HotkeyAction::PlayPause).local,
            Some(HotkeyCombo::plain(HotkeyCode::K))
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn win32_global_hotkey_manager_registers_suspends_and_shuts_down_cleanly() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        let wakes = Arc::new(AtomicUsize::new(0));
        let wakes_bg = Arc::clone(&wakes);

        let mut cfg = HotkeyConfig {
            global_enabled: true,
            media_keys_enabled: false,
            show_toast_on_hotkey: false,
            bindings: BTreeMap::new(),
        };
        // Pick an unlikely-to-collide chord for CI/desktop safety
        cfg.set_binding(
            HotkeyAction::PlayPause,
            HotkeyScope::Global,
            Some(HotkeyCombo::new(true, true, true, HotkeyCode::F12)),
        );

        let mut mgr = manager::GlobalHotkeyManager::new(
            &cfg,
            Arc::new(move || {
                wakes_bg.fetch_add(1, Ordering::Relaxed);
            }),
        );

        let st = mgr.status();
        assert!(st.supported);
        assert!(!st.suspended);
        assert!(
            st.is_action_registered(HotkeyAction::PlayPause)
                || st.is_action_failed(HotkeyAction::PlayPause)
        );

        mgr.set_suspended(true);
        // Wait briefly for the Win32 worker thread to process WM_APP_RELOAD
        for _ in 0..40 {
            if mgr.status().suspended {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(mgr.status().suspended);

        mgr.set_suspended(false);
        for _ in 0..40 {
            if !mgr.status().suspended {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!mgr.status().suspended);
        assert!(wakes.load(Ordering::Relaxed) >= 1);

        // Drop joins the Win32 message thread cleanly via WM_QUIT
        drop(mgr);
    }
}
