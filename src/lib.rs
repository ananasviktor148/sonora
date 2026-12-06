pub mod audio;
pub mod config;
pub mod hotkeys;
pub mod lyrics;
pub mod playlists;
pub mod plugins;

#[cfg(target_os = "android")]
pub mod android_jni;
