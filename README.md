<div align="center">

# SONORA

**Studio-Grade Hi-Res Audio Player for Windows & Android**

[![Rust](https://img.shields.io/badge/Built%20in-Rust%202021-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Windows](https://img.shields.io/badge/Windows-x64%20Native-0078D6?style=flat-square&logo=windows)](https://github.com/ananasviktor148/sonora/releases)
[![Android](https://img.shields.io/badge/Android-ARM64%20API%2026%2B-3DDC84?style=flat-square&logo=android)](https://github.com/ananasviktor148/sonora/releases)
[![DSD](https://img.shields.io/badge/DSD-DSD64%20%E2%80%93%20DSD512%20%2B%20DoP%20v1.1-E85D04?style=flat-square)](#native-dsd-engine--dop-v11)
[![DSP](https://img.shields.io/badge/DSP-64--Bit%20Float%20Pipeline-2B9348?style=flat-square)](#audio-signal-pipeline)

*Universal PCM & Native DSD512 playback · 64-bit Sinc Upsampler · 1.0–7.1 Surround · 10-Band Biquad EQ · Custom DSP & Extension Plugins · ITU-R BS.1770-4 Loudness · Synchronized Lyrics Studio*

<br />

<img src="docs/images/now-playing.png" alt="Sonora — Now Playing Studio View" width="100%" />

</div>

---

## Visual Tour

### 01 · Playing — Signal Path, 2048-pt FFT Spectrum & Synchronized Lyrics
The main studio deck surfaces your entire audio chain at a glance (`IN → DSP → OUT`, with live DAC sample-rate clamp detection), paired with a calibrated `0..-60 dBFS` 48-band FFT spectrum analyzer with peak-hold caps, an 8-channel Peak/RMS meter bridge, virtualized playlists, and a synchronized Lyrics Studio sidebar with `FOLLOW` auto-scroll lock and automatic scroll-to-top on every new track.

<p align="center">
  <img src="docs/images/now-playing.png" alt="Sonora Now Playing View" width="96%" />
</p>

### 02 · Upsampler & DSD — 64-Bit Sinc Oversampling & Native DSD64–DSD512
Switch seamlessly between **Bit-Perfect Bypass**, integer-family oversampling (`2×`, `4×`, `8×`), or fixed target rates up to **768 kHz** on desktop (**192 kHz** on Android) using 64-bit floating-point windowed-sinc filters (`64–512` taps). Native `.dsf` and `.dff` files decode directly via a byte-LUT linear-phase Blackman-Harris FIR decimator (`88.2 / 176.4 / 352.8 kHz` DXD) or bit-exact **DoP v1.1** (`0x05/0xFA`), alongside the **ITU-R BS.1770-4 / EBU R128 Auto Adjust Playback Volume** engine.

<p align="center">
  <img src="docs/images/upsampler-dsd.png" alt="Sonora Upsampler and DSD Engine" width="96%" />
</p>

### 04 · Equalizer — 10-Band 64-Bit Biquad EQ
Sculpt your headphone or speaker curve across **10 octave bands (`31 Hz – 16 kHz`)** plus dedicated digital **Preamp** using 64-bit double-precision Direct Form II biquads. Choose from 8 tuned studio presets (*Flat, Audiophile Warm, Studio Reference, Vocal Clarity, Deep Bass, Classical Hall, Jazz Club, Electronic*) or toggle instant bit-transparent bypass (`E`).

<p align="center">
  <img src="docs/images/equalizer.png" alt="Sonora 10-Band 64-Bit Equalizer" width="96%" />
</p>

### 05 · Plugins — Custom 64-Bit DSP Rack & App Extensions
Load self-contained plugin folders (`manifest.json`) on both **Windows** and **Android** — no recompilation needed for declarative DSP graphs, or drop in compiled native **C-ABI v1** `.dll`/`.so` processors. Reorder signal inserts live, tweak generated parameter sliders in real time, install the built-in 3-plugin **Studio Pack** in one click, or scaffold new plugin templates right inside the UI.

<p align="center">
  <img src="docs/images/plugins.png" alt="Sonora Custom Plugin Host" width="96%" />
</p>

---

## Audio Signal Pipeline

Sonora processes audio through a lock-free, real-time 64-bit floating-point pipeline shared between Windows (`cpal` / WASAPI) and Android (`libsonora_core.so` / 32-bit float `AudioTrack`):

```text
┌───────────────────────────────────────────────────────────────────────────┐
│  DECODER LAYER                                                            │
│  • Native Rust Symphonia (FLAC, WAV, ALAC, AIFF, CAF, MP3, AAC, OGG, MKV) │
│  • Native Rust DSD Engine (DSF / DFF · DSD64 – DSD512 · Byte-LUT FIR/DoP) │
│  • Universal FFmpeg Fallback (Opus, WavPack, APE, WMA, AC-3, DTS, TrueHD) │
└────────────────────────────────────┬──────────────────────────────────────┘
                                     ▼
        ┌─────────────────── [ Bit-Exact DoP v1.1? ] ──────────────────┐
        │ YES (bit-transparent)                                     NO │
        ▼                                                              ▼
   Raw 0x05/0xFA                                      64-Bit Sinc Upsampler (rubato)
   DoP Stream                                         Bypass / 2×–8× / up to 768 kHz
        │                                                              │
        │                                                              ▼
        │                                             Multi-Channel Matrix (1.0–7.1)
        │                                             ITU-R BS.775 Downmix · Crossfeed · M/S
        │                                                              │
        │                                                              ▼
        │                                             10-Band 64-Bit Biquad Equalizer
        │                                                              │
        │                                                              ▼
        │                                             Custom Plugin DSP Chain (64-bit)
        │                                             Declarative Graphs & Native C-ABI v1
        │                                                              │
        │                                                              ▼
        │                                             Auto Adjust Volume (BS.1770-4 / R128)
        │                                             Headroom Trim · Soft-Clip Limiter
        └──────────────────────────────┬───────────────────────────────┘
                                       ▼
                        32-Bit Float / Native DAC Output
```

---

## Full Feature Breakdown

### Universal Format & Decoder Engine
- **Native Rust PCM (Symphonia)**: Gapless-ready decoding for `FLAC`, `WAV`, `ALAC`, `AIFF`, `CAF`, `MP3`, `AAC`, `M4A`, `OGG/Vorbis`, and `MKV/WebM`.
- **Universal FFmpeg Fallback (Desktop)**: Automatically decodes `Opus`, `WavPack (.wv)`, `Monkey's Audio (.ape)`, `WMA`, `AC-3`, `DTS`, `TrueHD`, DST-compressed `DFF`, and media containers whenever `ffmpeg` is available on `PATH`.
- **5 Built-In Studio Reference Tracks**: Playable out-of-the-box reference catalog (including `192 kHz/24-bit`, `352.8 kHz/32-bit`, `DSD64`, `5.1 DSD128`, and `7.1` spatial mixes with synced lyrics) to test every DSP stage immediately.

### 64-Bit Hi-Res Sinc Upsampler
- Modes: **Bypass (Bit-Perfect)**, **2× / 4× / 8× Integer-Family Oversampling**, or **Fixed Rate** (`44.1` through `768 kHz` on desktop; up to `192 kHz` on Android).
- Filter quality from **64-tap Fast** to **512-tap Reference Blackman-Harris 2 Cubic** with selectable roll-off (**Sharp**, **Balanced**, **Gentle**).
- Digital headroom attenuation (`0.0` to `-6.0 dB`) and optional **Soft-Clip Peak Limiter** to prevent inter-sample clipping.

### Native DSD Engine & DoP v1.1
- Direct `.dsf` and uncompressed `.dff` support from **DSD64 (2.8 MHz)** up to **DSD512 (22.6 MHz)**, including multi-channel SACD layouts.
- High-speed **byte-LUT linear-phase Blackman-Harris FIR decimator** outputting `88.2 kHz`, `176.4 kHz`, or `352.8 kHz (DXD Studio)` 32-bit float PCM.
- Selectable ultrasonic low-pass filter (`24 / 30 / 40 / 50 kHz`), **+6 dB SACD Gain Compensation**, and **bit-exact DoP v1.1** passthrough on desktop DACs (automatically bypassing all post-DSP stages).

### Auto Adjust Playback Volume (AudioGate Loudness Engine)
- Three non-destructive real-time modes: **Off**, **Song** (per-track leveling), and **Album** (preserves album track-to-track dynamics).
- Full **ITU-R BS.1770-4 / EBU R128** multi-channel K-weighted integrated loudness & peak analyzer with embedded `REPLAYGAIN_*` / `R128_*` tag priority.
- `-1.0 dBFS` anti-clipping ceiling, click-free `45 ms` gain ramping, and persistent disk loudness cache.

### Multi-Channel Surround (`1.0 – 7.1`)
- Native multi-channel passthrough or **ITU-R BS.775** normalized stereo downmix (`Auto`, `Stereo`, `Passthrough`).
- Independent **Center**, **Surround**, and **LFE** gain trimmers, **Headphone Spatial Crossfeed**, per-channel **Mute / Solo**, and live 8-channel Peak / RMS VU meters.

### Synchronized Lyrics Studio
- Load `.lrc`, Enhanced LRC, `.srt`, `.vtt`, or `.txt` (automatic UTF-8 / UTF-16 BOM decoding), or fetch synced lyrics via **LRCLIB** (plus custom plugin lyrics providers).
- Inline lyrics editor with a live **Timestamp Stamper**, sync offset fine-tuning (`±500 ms`), sidecar file saving, and tag embedding on desktop.
- Smooth `FOLLOW` auto-scroll lock that automatically resets to the top whenever a new song starts.

### Persistent Playlists & Non-Repeating Shuffle
- Create, switch, rename, duplicate, reorder, and delete playlists; right-click or use menus to copy tracks across playlists.
- Drag-and-drop audio files, folders, lyrics, and `.m3u` / `.m3u8` playlists (full import & export).
- Fisher-Yates **`ShuffleDeck`** with playback history ensures every track plays once per cycle without repeats.

### Configurable In-App & System-Wide Global Hotkeys
- Live rebinding modal (`F1` or `KEYS` button) with collision resolution.
- Windows system-wide background shortcuts (`RegisterHotKey`), hardware media keys (`Play/Pause`, `Next`, `Prev`, `Stop`), and Android hardware/Bluetooth `MediaSession` controls.

---

## Custom Plugin System

Plugins live in self-contained folders inside your Sonora `plugins/` directory (click **OPEN FOLDER** in `05 · PLUGINS` on Desktop, or manage them in `06 · PLUGINS` on Android). Every plugin is defined by a `manifest.json`.

### Declarative 64-Bit DSP Graph Example (`manifest.json`)
Zero-compilation real-time DSP graphs support `gain`, `biquad` (`low_pass`, `high_pass`, `band_pass`, `notch`, `peaking`, `low_shelf`, `high_shelf`), `tube_saturate`, `tape_saturate`, `stereo_width`, `compressor`, `delay`, `dc_block`, and `dry_wet`:

```json
{
  "id": "studio-tube-warmth",
  "name": "Studio Tube Warmth",
  "version": "1.0.0",
  "author": "Your Name",
  "description": "Even-order triode harmonic warmth with parallel dry/wet blend.",
  "kind": "dsp",
  "parameters": [
    { "id": "drive", "label": "Tube Drive", "unit": "%", "min": 0.0, "max": 100.0, "default": 28.0, "step": 1.0 },
    { "id": "mix", "label": "Parallel Mix", "unit": "%", "min": 0.0, "max": 100.0, "default": 45.0, "step": 1.0 }
  ],
  "dsp": {
    "runtime": "graph",
    "stages": [
      { "op": "tube_saturate", "drive": 28.0, "drive_param": "drive" },
      { "op": "dc_block" },
      { "op": "dry_wet", "mix": 45.0, "mix_param": "mix" }
    ]
  }
}
```

### Native C-ABI DSP Plugins (`API v1`)
Set `"runtime": "native"` and `"entry": "my_fx.dll"` (Windows) or `"libmy_fx.so"` (Android/Unix), and export these C symbols:

| Symbol | Signature | Required |
|---|---|---|
| `sonora_dsp_api_version` | `extern "C" fn() -> u32` *(must return `1`)* | Yes |
| `sonora_dsp_create` | `extern "C" fn(sample_rate: u32, channels: u16) -> *mut c_void` | Yes |
| `sonora_dsp_process` | `extern "C" fn(ctx: *mut c_void, interleaved: *mut f32, frames: u32, channels: u16)` | Yes |
| `sonora_dsp_destroy` | `extern "C" fn(ctx: *mut c_void)` | Yes |
| `sonora_dsp_set_param` | `extern "C" fn(ctx: *mut c_void, index: u32, value: f32)` | Optional |
| `sonora_dsp_reset` | `extern "C" fn(ctx: *mut c_void)` | Optional |

### App Extensions
Extensions (`"kind": "extension"` or `"hybrid"`) can define:
- **`lyrics_provider`**: Custom HTTP endpoint using `{artist}`, `{title}`, and `{album}` placeholders.
- **`hooks.now_playing_file`**: Writes formatted track telemetry (e.g. for OBS/stream overlays) on track start, pause, and stop.
- **`hooks.webhook_url`**: Sends JSON playback event payloads asynchronously.
- **`hooks.command`** *(Desktop)*: Launches a custom CLI command with templated arguments.
- **`metadata_rules`**: Regex/substring cleanup rules applied to track metadata.

---

## Downloads

Prebuilt installers are published under **[GitHub Releases](https://github.com/ananasviktor148/sonora/releases)**:

| Platform | Artifact | Notes |
|---|---|---|
| **Windows (x64)** | `Sonora-Setup-1.0.0-x64.exe` | Inno Setup 6 installer with Start Menu/Desktop shortcuts & optional Hi-Res file associations |
| **Android (`arm64-v8a`)** | `Sonora-1.0.0-arm64.apk` | Android 8.0+ (API 26+), Jetpack Compose UI + native `libsonora_core.so` engine |

---

## Building from Source

### Windows PC (Rust)
```bash
cargo test
cargo build --release
```
To package the Windows installer with **Inno Setup 6**:
```bash
iscc installer\SonoraSetup.iss
```
Output: `dist/Sonora-Setup-1.0.0-x64.exe`.

### Android APK (`arm64-v8a`)
1. Install the Android ARM64 Rust target (`rustup target add aarch64-linux-android`), **JDK 17**, and the **Android SDK/NDK**.
2. Configure your Android NDK linker in `.cargo/config.toml` and compile the native engine:
   ```bash
   cargo build --target aarch64-linux-android --lib --release
   ```
3. Copy `target/aarch64-linux-android/release/libsonora_core.so` to `android/app/src/main/jniLibs/arm64-v8a/libsonora_core.so`.
4. Build the release APK:
   ```bash
   cd android
   .\gradlew.bat assembleRelease
   ```

---

## Keyboard Shortcuts (Desktop)

All bindings can be inspected and customized live via **`F1`** or the top-bar **`KEYS`** button. Hardware Media Keys (`Play/Pause`, `Next`, `Prev`, `Stop`) are also supported globally.

| In-App | Default Global | Action |
|---|---|---|
| `Space` | `Ctrl+Alt+Space` | Play / Pause |
| `X` | — | Stop Playback |
| `N` / `P` | `Ctrl+Alt+Right` / `Ctrl+Alt+Left` | Next / Previous Track |
| `Left` / `Right` (`Shift+Left` / `Shift+Right`) | — | Seek `-5s` / `+5s` (`-30s` / `+30s`) |
| `Up` / `Down` | `Ctrl+Alt+Up` / `Ctrl+Alt+Down` | Volume `+5%` / `-5%` |
| `M` | `Ctrl+Alt+Shift+M` | Mute / Unmute |
| `S` / `R` / `A` / `E` / `L` | — | Toggle Shuffle / Cycle Repeat / Cycle Auto Volume / Toggle EQ / Toggle Lyrics |
| `Ctrl+O` / `Ctrl+Shift+O` / `Ctrl+Shift+N` | — | Add Files / Add Folder / New Playlist |
| `Ctrl+F` or `/` | — | Filter Playlist |
| `1`–`5` | — | Switch Views (`01 · Playing` … `05 · Plugins`) |
| `F1` | — | Open Hotkeys & Global Shortcuts Settings |
