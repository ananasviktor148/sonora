#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;

use sonora_core::{audio, config, hotkeys, lyrics, playlists, plugins, updater};

use std::path::PathBuf;
use std::sync::Arc;

fn main() -> eframe::Result {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let cli_paths: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .collect();

    let icon = build_app_icon();

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1380.0, 860.0])
            .with_min_inner_size([720.0, 560.0])
            .with_decorations(false)
            .with_taskbar(true)
            .with_resizable(true)
            .with_drag_and_drop(true)
            .with_icon(Arc::new(icon))
            .with_title("Sonora Hi-Res Audio Player"),
        ..Default::default()
    };

    eframe::run_native(
        "Sonora Hi-Res Audio Player",
        options,
        Box::new(move |cc| {
            let mut app = app::AudioPlayerApp::new(cc);
            if !cli_paths.is_empty() {
                app.open_initial_paths(cli_paths);
            }
            Ok(Box::new(app))
        }),
    )
}

/// Decode the embedded Atelier R1 hardware dial icon (`installer/sonora_icon.png`) for the
/// Windows taskbar, Alt+Tab switcher, and native window icon.
fn build_app_icon() -> eframe::egui::IconData {
    const ICON_PNG: &[u8] = include_bytes!("../installer/sonora_icon.png");
    if let Ok(img) = image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png) {
        let rgba_img = img.to_rgba8();
        let (width, height) = rgba_img.dimensions();
        return eframe::egui::IconData {
            rgba: rgba_img.into_raw(),
            width,
            height,
        };
    }

    // Minimal fallback if PNG decode ever fails
    eframe::egui::IconData {
        rgba: vec![228, 82, 36, 255],
        width: 1,
        height: 1,
    }
}
