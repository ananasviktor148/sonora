pub mod audio;
pub mod config;
pub mod hotkeys;
pub mod lyrics;
pub mod playlists;
pub mod plugins;
pub mod update_trust;
pub mod updater;

#[cfg(target_os = "android")]
pub mod android_jni;
