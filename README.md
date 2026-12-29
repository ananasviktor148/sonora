<div align="center">

# SONORA · ATELIER R1

**Studio-Grade Hi-Res Audio Player for Windows & Android**

[![Rust](https://img.shields.io/badge/Built%20in-Rust%202021-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![Version](https://img.shields.io/badge/Release-v1.2.4-E45224?style=flat-square)](https://github.com/ananasviktor148/sonora/releases)
[![Windows](https://img.shields.io/badge/Windows-x64%20Native-0078D6?style=flat-square&logo=windows)](https://github.com/ananasviktor148/sonora/releases)
[![Android](https://img.shields.io/badge/Android-ARM64%20API%2026%2B-3DDC84?style=flat-square&logo=android)](https://github.com/ananasviktor148/sonora/releases)
[![DSD](https://img.shields.io/badge/DSD-DSD64%20%E2%80%93%20DSD512%20%2B%20DoP%20v1.1-E85D04?style=flat-square)](#native-dsd-engine--dop-v11)
[![DSP](https://img.shields.io/badge/DSP-64--Bit%20Float%20Pipeline-2B9348?style=flat-square)](#audio-signal-pipeline)

*Braun / Dieter Rams Atelier R1 Light & Dark UI (OS Theme Sync) · Universal PCM & Native DSD512 · 64-Bit Sinc Upsampler · Peace Equalizer APO Studio · 1.0–7.1 Surround · Custom DSP & Extension Plugins · ITU-R BS.1770-4 Loudness · Synced Lyrics · Built-In Auto-Updater*

<br />

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/now-playing-dark.png" />
  <source media="(prefers-color-scheme: light)" srcset="docs/images/now-playing.png" />
  <img src="docs/images/now-playing.png" alt="Sonora Atelier R1 — Now Playing Studio View" width="100%" />
</picture>

</div>

---

## Visual Tour

### 01 · Playing — Atelier R1 Light & Dark, Ink Curve FFT & Floating Command Dock
Inspired by Braun / Dieter Rams tactile industrial hardware, **Atelier R1** automatically syncs with your OS Light/Dark theme (`AUTO / LIGHT / DARK`). The main studio deck surfaces your live signal chain (`IN → DSP → OUT`), a calibrated `0..-60 dBFS` **Ink Curve** 2048-pt FFT spectrum analyzer with vermilion peak-hold markers, an 8-channel Peak/RMS meter bridge, a visible **Playlists Deck** with **Play Next & Up Next Queue** (right-click or hover `NEXT`), a synchronized **Lyrics Studio** sidebar (with `FOLLOW` lock and auto-scroll-to-top on every track), in-app **Post-Update Patch Notes**, and the **Variant D Floating Command Dock** featuring 3-state Repeat (`Off` → `Loop` → `Repeat 1 Time`).

<table>
  <tr>
    <td width="50%">
      <img src="docs/images/now-playing.png" alt="Sonora Atelier R1 — Light Mode (Warm Alabaster)" width="100%" />
      <p align="center"><sub><b>Atelier Light</b> · Warm Matte Alabaster (<code>#ECEAE4</code>)</sub></p>
    </td>
    <td width="50%">
      <img src="docs/images/now-playing-dark.png" alt="Sonora Atelier R1 — Dark Mode (Anodized Black)" width="100%" />
      <p align="center"><sub><b>Atelier Dark</b> · Anodized Black (<code>#151513</code>)</sub></p>
    </td>
  </tr>
</table>

### 02 · Upsampler, WASAPI Exclusive & DSD — Quick Profiles & Bit-Exact Output
Pick one of three one-click **Quick Audio Profiles** (*Bit-Perfect*, *Hi-Res Smooth*, or *Studio Max*) or adjust plain-English controls for **Upsampling**, **Auto-Level Volume** (`ITU-R BS.1770-4 / EBU R128`), **DSD Playback**, and **Windows WASAPI Exclusive Mode (Bit-Exact)** for both PCM (`44.1 – 768 kHz`) and Direct DSD (**DoP v1.1**). Expand the **Advanced Audio Engine** drawer anytime for full control over integer-family (`2×/4×/8×`) and fixed rates up to **768 kHz** (**192 kHz** on Android), `64–512`-tap windowed-sinc filters, ultrasonic DSD LPF (`24–50 kHz`), headroom trim, and target LUFS.

<p align="center">
  <img src="docs/images/upsampler-dsd.png" alt="Sonora Upsampler and DSD Engine" width="96%" />
</p>

### 03 · Multi-Channel — 64-Bit Surround Upmixer, ITU-R BS.775 Downmix Matrix & Discrete Mixer
Play `1.0` through `7.1` PCM and multi-channel SACD DSD tracks via native multi-channel passthrough, normalized **ITU-R BS.775** stereo downmix, or **Headphone Spatial Crossfeed**. Expand stereo or `5.1` tracks in real time with the **64-Bit Psychoacoustic Upmixer** (`4.0 Quad`, `5.1 Surround`, `7.1 Surround` — *Studio Surround M/S*, *Concert Hall*, or *Multi-Channel Stereo* with 24 dB/oct Linkwitz-Riley LFE crossover and Haas surround delay). Trim Center, Surround, and LFE (`.1`) levels independently and isolate or mute any channel in real time on the live 4/6/8-channel console meter strip.

<p align="center">
  <img src="docs/images/multichannel.png" alt="Sonora Multi-Channel Routing and Mixer" width="96%" />
</p>

### 04 · Equalizer — Peace Equalizer APO Parametric Studio (64-Bit Biquad)
A full **Peace / Equalizer APO**-inspired parametric workstation powered by 64-bit double-precision Direct Form II biquads:
- **10 core octave bands (`31 Hz – 16 kHz`)** + **unlimited custom frequency bands (`20 Hz – 20 kHz`)** with per-band **Filter Type** (`PK`, `LSC`, `HSC`, `LP`, `HP`, `BP`, `NO`), exact **Hz**, **Q factor**, **Channel target** (`All / Left / Right`), and individual **On/Off**.
- **True Analytical Biquad Magnitude Curve** (`20 Hz – 20 kHz`) + **Prevent Clipping (`NO-CLIP ON`)** automatic preamp calculation from exact peak magnitude.
- **Instant A / B Compare** (`A`, `B`, `A→B`), **Equalizer APO / AutoEQ `.txt` Import & Export**, 10 built-in studio/headphone presets (including *Harman Over-Ear* & *De-Ess*), plus **L/R Balance**, **Mono Sum**, and **Swap L/R**.

<p align="center">
  <img src="docs/images/equalizer.png" alt="Sonora Peace Parametric Equalizer Studio" width="96%" />
</p>

### 05 · Plugins — Custom 64-Bit DSP Rack & App Extensions
Load self-contained plugin folders (`manifest.json`) on both **Windows** and **Android** — zero recompilation needed for declarative 64-bit DSP graphs, or drop in compiled native **C-ABI v1** `.dll`/`.so` processors. Reorder signal inserts live, tweak auto-generated parameter sliders in real time, install the built-in 3-plugin **Studio Pack** in one click, or scaffold new plugin templates right inside the UI.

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
        │                                             Peace Parametric 64-Bit Equalizer
        │                                             10-Band + Custom Filters · No-Clip · L/R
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

### Atelier R1 Adaptive Light & Dark UI
- **Live OS Theme Sync (`AUTO / LIGHT / DARK`)**: Automatically follows Windows (`AppsUseLightTheme`) and Android (`isSystemInDarkTheme()`) system appearance, with instant one-click manual override.
- **Variant D Floating Command Dock**: Circular Braun vermilion Play/Pause, wide precision seek rail with hover time preview, linear volume slider, clickable `DSP ON` indicator, and 3-state Repeat (`Off` → `Loop` → `Repeat 1 Time` with an in-loop `1` badge that auto-resets after one replay).
- **Visible Playlists Deck**: Always-accessible playlist switcher at the top of the sidebar with track counts, drag-and-drop file/folder/M3U8 import, and non-repeating Fisher-Yates `ShuffleDeck`.

### Built-In Auto-Updater (Desktop)
- **Automatic GitHub Releases Checks**: Quietly checks `ananasviktor148/sonora` releases in the background on startup (throttled to every 6 hours) with zero impact on audio playback.
- **Background Download & Silent In-Place Upgrade**: Streams HTTPS Windows installers (`Sonora-Setup-*.exe`) from trusted GitHub release hosts with live progress, verifies the published SHA-256 digest and minisign signature, and lets you click **Install & Restart** to upgrade and relaunch Sonora automatically. Background download is off by default.
- **Full Control**: Click the top-bar `v1.0.0` badge anytime to check manually, read release notes, skip a version, or toggle auto-check / background download.

### Universal Format & Decoder Engine
- **Native Rust PCM (Symphonia)**: Gapless-ready decoding for `FLAC`, `WAV`, `ALAC`, `AIFF`, `CAF`, `MP3`, `AAC`, `M4A`, `OGG/Vorbis`, and `MKV/WebM`.
- **Universal FFmpeg Fallback (Desktop)**: Automatically decodes `Opus`, `WavPack (.wv)`, `Monkey's Audio (.ape)`, `WMA`, `AC-3`, `DTS`, `TrueHD`, DST-compressed `DFF`, and media containers whenever `ffmpeg` is available on `PATH`.
- **5 Built-In Studio Reference Tracks**: Playable out-of-the-box reference catalog (`192 kHz/24-bit`, `352.8 kHz/32-bit`, `DSD64`, `5.1 DSD128`, and `7.1` spatial mixes with synced lyrics) to test every DSP stage immediately.

### 64-Bit Hi-Res Sinc Upsampler, WASAPI Exclusive & Native DSD Engine
- **Windows WASAPI Exclusive Mode (PCM & DoP v1.1)**: Event-driven `AUDCLNT_SHAREMODE_EXCLUSIVE` backend bypasses the Windows mixer completely, negotiates `32-bit` / `24-in-32 bit` / `24-bit` integer PCM, switches DAC hardware sample rates per track automatically (with XMOS/FiiO buffer-alignment retry), and safely falls back to Hi-Res PCM or Shared Mode if exclusive control is unavailable.
- **Quick Profiles + Pro Engine**: Choose *Bit-Perfect*, *Hi-Res Smooth*, or *Studio Max* in one click, or open the **Advanced Audio Engine** drawer for `2×/4×/8×` integer oversampling, fixed rates up to `768 kHz`, `64–512`-tap Blackman-Harris 2 Cubic filters, selectable roll-off, headroom trim (`0` to `-6 dB`), and soft-clip peak limiting.
- **Native DSD64 – DSD512 & DoP v1.1**: Direct `.dsf` / `.dff` decoding via byte-LUT linear-phase FIR decimation (`88.2 / 176.4 / 352.8 kHz DXD`), selectable ultrasonic LPF (`24–50 kHz`), `+6 dB` SACD gain compensation, and bit-exact **DoP v1.1** passthrough over WASAPI Exclusive Mode with phase-locked `0x69` DSD silence padding.

### Auto Adjust Playback Volume (AudioGate Loudness Engine)
- Non-destructive **Off**, **Song**, and **Album** modes backed by **ITU-R BS.1770-4 / EBU R128** multi-channel K-weighted integrated loudness & peak analysis, embedded `REPLAYGAIN_*` / `R128_*` tag priority, `-1.0 dBFS` anti-clipping ceiling, click-free `45 ms` gain ramping, and persistent disk caching.

### Synchronized Lyrics Studio
- Loads `.lrc`, Enhanced LRC, `.srt`, `.vtt`, and `.txt` (UTF-8 / UTF-16 BOM), or fetches synced lyrics from **LRCLIB** and custom plugin lyrics providers.
- Includes an inline lyrics editor with live **Timestamp Stamper**, sync offset (`±500 ms`), sidecar saving, tag embedding, `FOLLOW` auto-scroll lock, and automatic scroll-to-top when starting a new song.

### Configurable In-App & System-Wide Global Hotkeys
- Live rebinding modal (`F1` or `KEYS` button) with automatic duplicate resolution, Windows system-wide background shortcuts (`RegisterHotKey`), hardware media keys (`Play/Pause`, `Next`, `Prev`, `Stop`), and Android `MediaSession` controls.

---

## Custom Plugin System

Plugins live in self-contained folders inside your Sonora `plugins/` directory (click **OPEN FOLDER** in **Plugins** on Desktop, or manage them in the Plugins tab on Android). Every plugin is defined by a `manifest.json`.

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
- **`hooks.now_playing_file`**: Writes formatted track telemetry (e.g. for OBS/stream overlays) on track start, pause, and stop. Paths must stay inside the plugin folder.
- **`hooks.webhook_url`**: Sends JSON playback event payloads asynchronously over HTTPS only.
- **`hooks.command`** *(Desktop)*: Launches a custom CLI command with templated arguments. Enabling native libraries, command hooks, or webhooks asks for confirmation.
- **`metadata_rules`**: Substring/regex cleanup rules applied to track metadata.

---

## Downloads

Prebuilt installers are published under **[GitHub Releases](https://github.com/ananasviktor148/sonora/releases)** (and Windows desktop installs check for updates automatically):

| Platform | Artifact | Notes |
|---|---|---|
| **Windows (x64)** | `Sonora-Setup-1.2.4-x64.exe` | Inno Setup 6 installer with Atelier R1 hardware dial icon, Start Menu/Desktop shortcuts, optional Hi-Res file associations, and silent auto-update relaunch |
| **Android (`arm64-v8a`)** | `Sonora-1.2.4-arm64.apk` | Android 8.0+ (API 26+), Atelier R1 Jetpack Compose UI + native `libsonora_core.so` engine |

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
Output: `dist/Sonora-Setup-1.2.4-x64.exe`.

Release artifacts must also publish `.sha256` and `.minisig` sidecars. See [docs/UPDATE_SIGNING.md](docs/UPDATE_SIGNING.md).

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
| `S` / `R` / `A` / `E` / `L` | — | Toggle Shuffle / Cycle Repeat (`Off → Loop → 1×`) / Cycle Auto Volume / Toggle EQ / Toggle Lyrics |
| `Ctrl+O` / `Ctrl+Shift+O` / `Ctrl+Shift+N` | — | Add Files / Add Folder / New Playlist |
| `Ctrl+F` or `/` | — | Filter Playlist |
| `1`–`5` | — | Switch Views (`Playing`, `Upsampler`, `Multi-Channel`, `EQ`, `Plugins`) |
| `F1` | — | Open Hotkeys & Global Shortcuts Settings |
