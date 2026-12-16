//! True Windows WASAPI Exclusive Mode output backend for both bit-exact PCM
//! (44.1 – 768 kHz) and Direct DSD (DoP v1.1).
//!
//! Opens the selected audio endpoint in `AUDCLNT_SHAREMODE_EXCLUSIVE` with
//! event-driven scheduling, bypassing the Windows Audio Engine mixer completely
//! so audiophile DACs (FiiO, Topping, SMSL, iFi, Chord, RME, etc.) switch
//! hardware sample rates automatically and receive bit-exact PCM or DoP frames.

#![cfg(target_os = "windows")]

use anyhow::{anyhow, Result};
use crossbeam_channel::bounded;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use windows::core::GUID;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioClient, IAudioRenderClient, IMMDevice, IMMDeviceEnumerator,
    MMDeviceEnumerator, AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED, AUDCLNT_E_DEVICE_INVALIDATED,
    AUDCLNT_SHAREMODE_EXCLUSIVE, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, DEVICE_STATE_ACTIVE,
    WAVEFORMATEX, WAVEFORMATEXTENSIBLE, WAVEFORMATEXTENSIBLE_0, WAVE_FORMAT_PCM,
};
use windows::Win32::Media::KernelStreaming::{KSDATAFORMAT_SUBTYPE_PCM, WAVE_FORMAT_EXTENSIBLE};

/// `KSDATAFORMAT_SUBTYPE_IEEE_FLOAT` (`00000003-0000-0010-8000-00aa00389b71`, `ksmedia.h`).
const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: GUID =
    GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);
use windows::Win32::System::Com::StructuredStorage::PropVariantClear;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentThread, SetEvent, SetThreadPriority, WaitForSingleObject,
    THREAD_PRIORITY_TIME_CRITICAL,
};

use super::dsd::{dop_silence_i24, f32_to_exact_dop_i24};
use super::ringbuf::AudioRingBuffer;
use super::{output_soft_clip, CallbackControl};

/// Physical sample wire packing negotiated with the DAC in WASAPI Exclusive Mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExclusiveSampleWire {
    /// 32-bit container (4 bytes/sample, little-endian), 24-bit valid left-aligned (`v24 << 8`).
    Int24In32,
    /// 32-bit signed integer PCM (4 bytes/sample, little-endian).
    Int32,
    /// 24-bit packed signed integer PCM (3 bytes/sample, little-endian).
    Int24Packed,
    /// 32-bit IEEE floating-point PCM (4 bytes/sample, little-endian) — PCM mode only.
    Float32,
    /// 16-bit signed integer PCM (2 bytes/sample, little-endian) — PCM fallback only.
    Int16,
}

impl ExclusiveSampleWire {
    fn label(self) -> &'static str {
        match self {
            Self::Int24In32 => "24-in-32 bit int (Exclusive)",
            Self::Int32 => "32-bit int (Exclusive)",
            Self::Int24Packed => "24-bit int (Exclusive)",
            Self::Float32 => "32-bit float (Exclusive)",
            Self::Int16 => "16-bit int (Exclusive)",
        }
    }

    fn bytes_per_sample(self) -> usize {
        match self {
            Self::Int24In32 | Self::Int32 | Self::Float32 => 4,
            Self::Int24Packed => 3,
            Self::Int16 => 2,
        }
    }
}

/// Active handle to a running Windows WASAPI Exclusive Mode stream (PCM or DoP v1.1).
/// Dropping this handle cleanly stops the render thread and releases Exclusive Mode.
pub struct WasapiExclusiveStream {
    pub sample_rate: u32,
    pub channels: u16,
    pub format_label: String,
    pub device_name: String,
    stop_flag: Arc<AtomicBool>,
    wake_event_raw: usize,
    thread: Option<JoinHandle<()>>,
}

impl Drop for WasapiExclusiveStream {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if self.wake_event_raw != 0 {
            unsafe {
                let _ = SetEvent(HANDLE(self.wake_event_raw as isize));
            }
        }
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}

struct OpenReply {
    sample_rate: u32,
    channels: u16,
    format_label: String,
    device_name: String,
    wake_event_raw: usize,
}

impl WasapiExclusiveStream {
    /// Open `selected_device` in Windows WASAPI Exclusive Mode for bit-exact **DoP v1.1**.
    /// Strictly requires exact `sample_rate`, `channels`, and `>= 24-bit` integer PCM.
    pub(crate) fn open_dop(
        selected_device: Option<&str>,
        sample_rate: u32,
        channels: u16,
        ring: Arc<AudioRingBuffer>,
        ctrl: Arc<CallbackControl>,
    ) -> Result<Self> {
        Self::open_inner(selected_device, sample_rate, channels, true, ring, ctrl)
    }

    /// Open `selected_device` in Windows WASAPI Exclusive Mode for **PCM** playback.
    /// Probes exact `desired_rate` & `desired_channels` first, falling back cleanly to the
    /// closest hardware-supported Exclusive rate/channel count (so Sonora's 64-bit resampler
    /// and ITU-R BS.775 router can match the DAC cleanly).
    pub(crate) fn open_pcm(
        selected_device: Option<&str>,
        desired_rate: u32,
        desired_channels: u16,
        ring: Arc<AudioRingBuffer>,
        ctrl: Arc<CallbackControl>,
    ) -> Result<Self> {
        Self::open_inner(
            selected_device,
            desired_rate,
            desired_channels,
            false,
            ring,
            ctrl,
        )
    }

    fn open_inner(
        selected_device: Option<&str>,
        desired_rate: u32,
        desired_channels: u16,
        is_dop: bool,
        ring: Arc<AudioRingBuffer>,
        ctrl: Arc<CallbackControl>,
    ) -> Result<Self> {
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop_flag);
        let target_dev = selected_device.map(|s| s.to_string());
        let (tx, rx) = bounded::<Result<OpenReply, String>>(1);

        let thread_name = if is_dop {
            "sonora-wasapi-dop"
        } else {
            "sonora-wasapi-pcm"
        };

        let handle = thread::Builder::new()
            .name(thread_name.into())
            .spawn(move || {
                run_wasapi_exclusive_thread(
                    target_dev.as_deref(),
                    desired_rate,
                    desired_channels,
                    is_dop,
                    ring,
                    ctrl,
                    stop_thread,
                    tx,
                );
            })
            .map_err(|e| anyhow!("Failed to spawn WASAPI Exclusive thread: {}", e))?;

        match rx.recv() {
            Ok(Ok(reply)) => Ok(Self {
                sample_rate: reply.sample_rate,
                channels: reply.channels,
                format_label: reply.format_label,
                device_name: reply.device_name,
                stop_flag,
                wake_event_raw: reply.wake_event_raw,
                thread: Some(handle),
            }),
            Ok(Err(msg)) => {
                let _ = handle.join();
                Err(anyhow!(msg))
            }
            Err(_) => {
                let _ = handle.join();
                Err(anyhow!("WASAPI Exclusive thread terminated unexpectedly"))
            }
        }
    }
}

struct ComGuard;
impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}

struct HandleGuard(HANDLE);
impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() && self.0 .0 != 0 {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

fn channel_mask_for(channels: u16) -> u32 {
    match channels {
        1 => 0x0000_0004, // FC
        2 => 0x0000_0003, // FL | FR
        3 => 0x0000_0007, // FL | FR | FC
        4 => 0x0000_0033, // FL | FR | BL | BR
        5 => 0x0000_0037, // FL | FR | FC | BL | BR
        6 => 0x0000_003F, // 5.1
        7 => 0x0000_013F, // 6.1
        8 => 0x0000_063F, // 7.1
        _ => 0,
    }
}

fn build_extensible_format(
    sample_rate: u32,
    channels: u16,
    container_bits: u16,
    valid_bits: u16,
    is_float: bool,
) -> WAVEFORMATEXTENSIBLE {
    let block_align = channels * (container_bits / 8);
    let avg_bytes_per_sec = sample_rate * block_align as u32;
    WAVEFORMATEXTENSIBLE {
        Format: WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_EXTENSIBLE as u16,
            nChannels: channels,
            nSamplesPerSec: sample_rate,
            nAvgBytesPerSec: avg_bytes_per_sec,
            nBlockAlign: block_align,
            wBitsPerSample: container_bits,
            cbSize: 22,
        },
        Samples: WAVEFORMATEXTENSIBLE_0 {
            wValidBitsPerSample: valid_bits,
        },
        dwChannelMask: channel_mask_for(channels),
        SubFormat: if is_float {
            KSDATAFORMAT_SUBTYPE_IEEE_FLOAT
        } else {
            KSDATAFORMAT_SUBTYPE_PCM
        },
    }
}

fn build_legacy_pcm(sample_rate: u32, channels: u16, container_bits: u16) -> WAVEFORMATEX {
    let block_align = channels * (container_bits / 8);
    let avg_bytes_per_sec = sample_rate * block_align as u32;
    WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: channels,
        nSamplesPerSec: sample_rate,
        nAvgBytesPerSec: avg_bytes_per_sec,
        nBlockAlign: block_align,
        wBitsPerSample: container_bits,
        cbSize: 0,
    }
}

enum NegotiatedFormat {
    Extensible(WAVEFORMATEXTENSIBLE, ExclusiveSampleWire, u32, u16),
    Legacy(WAVEFORMATEX, ExclusiveSampleWire, u32, u16),
}

impl NegotiatedFormat {
    fn as_wfex_ptr(&self) -> *const WAVEFORMATEX {
        match self {
            Self::Extensible(ext, _, _, _) => &ext.Format as *const WAVEFORMATEX,
            Self::Legacy(wf, _, _, _) => wf as *const WAVEFORMATEX,
        }
    }

    fn wire(&self) -> ExclusiveSampleWire {
        match self {
            Self::Extensible(_, w, _, _) | Self::Legacy(_, w, _, _) => *w,
        }
    }

    fn sample_rate(&self) -> u32 {
        match self {
            Self::Extensible(_, _, r, _) | Self::Legacy(_, _, r, _) => *r,
        }
    }

    fn channels(&self) -> u16 {
        match self {
            Self::Extensible(_, _, _, c) | Self::Legacy(_, _, _, c) => *c,
        }
    }
}

unsafe fn get_device_friendly_name(device: &IMMDevice) -> String {
    let Ok(store) = device.OpenPropertyStore(STGM_READ) else {
        return "Audio Output".to_string();
    };
    let Ok(mut prop) = store.GetValue(&PKEY_Device_FriendlyName) else {
        return "Audio Output".to_string();
    };
    let name = prop.to_string();
    let _ = PropVariantClear(&mut prop);
    if name.trim().is_empty() {
        "Audio Output".to_string()
    } else {
        name
    }
}

unsafe fn find_mm_device(
    enumerator: &IMMDeviceEnumerator,
    selected_device: Option<&str>,
) -> Result<(IMMDevice, String), String> {
    if let Some(wanted) = selected_device {
        let collection = enumerator
            .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
            .map_err(|e| format!("EnumAudioEndpoints failed: {}", e))?;
        let count = collection
            .GetCount()
            .map_err(|e| format!("Device collection count failed: {}", e))?;
        let mut partial_match: Option<(IMMDevice, String)> = None;
        for i in 0..count {
            if let Ok(dev) = collection.Item(i) {
                let name = get_device_friendly_name(&dev);
                if name == wanted {
                    return Ok((dev, name));
                }
                if partial_match.is_none()
                    && (name.eq_ignore_ascii_case(wanted)
                        || name.contains(wanted)
                        || wanted.contains(&name))
                {
                    partial_match = Some((dev, name));
                }
            }
        }
        if let Some(found) = partial_match {
            return Ok(found);
        }
    }

    let dev = enumerator
        .GetDefaultAudioEndpoint(eRender, eConsole)
        .map_err(|e| format!("No active default audio endpoint: {}", e))?;
    let name = get_device_friendly_name(&dev);
    Ok((dev, name))
}

unsafe fn try_formats_for_rate_ch(
    audio_client: &IAudioClient,
    sample_rate: u32,
    channels: u16,
    is_dop: bool,
) -> Option<NegotiatedFormat> {
    let mut candidates: Vec<NegotiatedFormat> = Vec::with_capacity(8);
    if is_dop {
        // DoP v1.1 strictly requires >= 24-bit integer PCM (never float, never 16-bit)
        candidates.push(NegotiatedFormat::Extensible(
            build_extensible_format(sample_rate, channels, 32, 24, false),
            ExclusiveSampleWire::Int24In32,
            sample_rate,
            channels,
        ));
        candidates.push(NegotiatedFormat::Extensible(
            build_extensible_format(sample_rate, channels, 32, 32, false),
            ExclusiveSampleWire::Int32,
            sample_rate,
            channels,
        ));
        candidates.push(NegotiatedFormat::Extensible(
            build_extensible_format(sample_rate, channels, 24, 24, false),
            ExclusiveSampleWire::Int24Packed,
            sample_rate,
            channels,
        ));
        if channels <= 2 {
            candidates.push(NegotiatedFormat::Legacy(
                build_legacy_pcm(sample_rate, channels, 32),
                ExclusiveSampleWire::Int32,
                sample_rate,
                channels,
            ));
            candidates.push(NegotiatedFormat::Legacy(
                build_legacy_pcm(sample_rate, channels, 24),
                ExclusiveSampleWire::Int24Packed,
                sample_rate,
                channels,
            ));
        }
    } else {
        // PCM Exclusive: prefer 32-bit int -> 24-in-32 -> 24-bit packed -> 32-bit float -> 16-bit int
        candidates.push(NegotiatedFormat::Extensible(
            build_extensible_format(sample_rate, channels, 32, 32, false),
            ExclusiveSampleWire::Int32,
            sample_rate,
            channels,
        ));
        candidates.push(NegotiatedFormat::Extensible(
            build_extensible_format(sample_rate, channels, 32, 24, false),
            ExclusiveSampleWire::Int24In32,
            sample_rate,
            channels,
        ));
        candidates.push(NegotiatedFormat::Extensible(
            build_extensible_format(sample_rate, channels, 24, 24, false),
            ExclusiveSampleWire::Int24Packed,
            sample_rate,
            channels,
        ));
        candidates.push(NegotiatedFormat::Extensible(
            build_extensible_format(sample_rate, channels, 32, 32, true),
            ExclusiveSampleWire::Float32,
            sample_rate,
            channels,
        ));
        candidates.push(NegotiatedFormat::Extensible(
            build_extensible_format(sample_rate, channels, 16, 16, false),
            ExclusiveSampleWire::Int16,
            sample_rate,
            channels,
        ));
        if channels <= 2 {
            candidates.push(NegotiatedFormat::Legacy(
                build_legacy_pcm(sample_rate, channels, 32),
                ExclusiveSampleWire::Int32,
                sample_rate,
                channels,
            ));
            candidates.push(NegotiatedFormat::Legacy(
                build_legacy_pcm(sample_rate, channels, 24),
                ExclusiveSampleWire::Int24Packed,
                sample_rate,
                channels,
            ));
            candidates.push(NegotiatedFormat::Legacy(
                build_legacy_pcm(sample_rate, channels, 16),
                ExclusiveSampleWire::Int16,
                sample_rate,
                channels,
            ));
        }
    }

    for cand in candidates {
        let hr = audio_client.IsFormatSupported(
            AUDCLNT_SHAREMODE_EXCLUSIVE,
            cand.as_wfex_ptr(),
            None,
        );
        if hr.is_ok() {
            return Some(cand);
        }
    }
    None
}

/// Build an ordered list of candidate hardware sample rates for PCM Exclusive negotiation:
/// exact `desired_rate` first, then closest rates in the same integer clock family (44.1k vs 48k),
/// preferring equal-or-higher rates before downsampling.
fn build_pcm_rate_candidates(desired_rate: u32) -> Vec<u32> {
    const STANDARD: &[u32] = &[
        44_100, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000, 705_600, 768_000,
    ];
    let is_441_family = desired_rate.is_multiple_of(44_100) || desired_rate.is_multiple_of(11_025);
    let mut rates: Vec<u32> = STANDARD.to_vec();
    if !rates.contains(&desired_rate) {
        rates.push(desired_rate);
    }
    rates.sort_by_key(|&r| {
        if r == desired_rate {
            return (0u8, 0u8, 0u8, 0u32);
        }
        let same_family = r.is_multiple_of(44_100) == is_441_family;
        let is_upsample = r >= desired_rate;
        let dist = r.abs_diff(desired_rate);
        (
            1u8,
            if same_family { 0u8 } else { 1u8 },
            if is_upsample { 0u8 } else { 1u8 },
            dist,
        )
    });
    rates
}

unsafe fn negotiate_exclusive_format(
    audio_client: &IAudioClient,
    desired_rate: u32,
    desired_channels: u16,
    is_dop: bool,
) -> Result<NegotiatedFormat, String> {
    if is_dop {
        return try_formats_for_rate_ch(audio_client, desired_rate, desired_channels, true)
            .ok_or_else(|| {
                format!(
                    "DAC does not support {} Hz / {}ch 24-or-32 bit integer PCM in WASAPI Exclusive Mode",
                    desired_rate, desired_channels
                )
            });
    }

    // Channel fallback order: exact desired channels -> 6ch (if 8ch) -> stereo (2ch)
    let mut ch_candidates = vec![desired_channels];
    if desired_channels == 8 {
        ch_candidates.push(6);
    }
    if desired_channels != 2 {
        ch_candidates.push(2);
    }

    let rate_candidates = build_pcm_rate_candidates(desired_rate);
    for &ch in &ch_candidates {
        for &rate in &rate_candidates {
            if let Some(fmt) = try_formats_for_rate_ch(audio_client, rate, ch, false) {
                return Ok(fmt);
            }
        }
    }

    Err(format!(
        "No compatible WASAPI Exclusive PCM format found on DAC (requested {} Hz / {}ch)",
        desired_rate, desired_channels
    ))
}

#[inline(always)]
fn write_dop_sample_wire(dst: &mut [u8], wire: ExclusiveSampleWire, signed24: i32) {
    match wire {
        ExclusiveSampleWire::Int24In32 | ExclusiveSampleWire::Int32 => {
            let word = (signed24 << 8).to_le_bytes();
            dst[0] = word[0]; // 0x00 LSB pad
            dst[1] = word[1]; // DSD byte 1
            dst[2] = word[2]; // DSD byte 0
            dst[3] = word[3]; // DoP marker (0x05 or 0xFA)
        }
        ExclusiveSampleWire::Int24Packed => {
            dst[0] = (signed24 & 0xFF) as u8;
            dst[1] = ((signed24 >> 8) & 0xFF) as u8;
            dst[2] = ((signed24 >> 16) & 0xFF) as u8;
        }
        ExclusiveSampleWire::Float32 | ExclusiveSampleWire::Int16 => {}
    }
}

#[inline(always)]
fn write_pcm_sample_wire(dst: &mut [u8], wire: ExclusiveSampleWire, sample: f32) {
    let clamped = sample.clamp(-1.0, 1.0);
    match wire {
        ExclusiveSampleWire::Int32 => {
            let v = (clamped as f64 * 2_147_483_647.0).round() as i32;
            dst[..4].copy_from_slice(&v.to_le_bytes());
        }
        ExclusiveSampleWire::Int24In32 => {
            let v24 = (clamped as f64 * 8_388_607.0).round() as i32;
            dst[..4].copy_from_slice(&(v24 << 8).to_le_bytes());
        }
        ExclusiveSampleWire::Int24Packed => {
            let v24 = (clamped as f64 * 8_388_607.0).round() as i32;
            dst[0] = (v24 & 0xFF) as u8;
            dst[1] = ((v24 >> 8) & 0xFF) as u8;
            dst[2] = ((v24 >> 16) & 0xFF) as u8;
        }
        ExclusiveSampleWire::Float32 => {
            dst[..4].copy_from_slice(&clamped.to_le_bytes());
        }
        ExclusiveSampleWire::Int16 => {
            let v16 = (clamped * 32_767.0).round() as i16;
            dst[..2].copy_from_slice(&v16.to_le_bytes());
        }
    }
}

fn fill_dop_silence_buffer(
    dst: &mut [u8],
    frames: usize,
    channels: usize,
    wire: ExclusiveSampleWire,
    marker_toggle: &mut bool,
) {
    let bps = wire.bytes_per_sample();
    let frame_stride = channels * bps;
    for f in 0..frames {
        let silent24 = dop_silence_i24(*marker_toggle);
        *marker_toggle = !*marker_toggle;
        let f_off = f * frame_stride;
        for c in 0..channels {
            let off = f_off + c * bps;
            write_dop_sample_wire(&mut dst[off..off + bps], wire, silent24);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn run_wasapi_exclusive_thread(
    selected_device: Option<&str>,
    desired_rate: u32,
    desired_channels: u16,
    is_dop: bool,
    ring: Arc<AudioRingBuffer>,
    ctrl: Arc<CallbackControl>,
    stop_flag: Arc<AtomicBool>,
    tx: crossbeam_channel::Sender<Result<OpenReply, String>>,
) {
    let com_hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if com_hr.is_err() {
        let _ = tx.send(Err(format!("COM initialization failed: {:?}", com_hr)));
        return;
    }
    let _com_guard = ComGuard;

    let setup = unsafe { setup_wasapi_client(selected_device, desired_rate, desired_channels, is_dop) };
    let (
        audio_client,
        render_client,
        event_guard,
        buffer_frames,
        wire,
        actual_rate,
        actual_channels,
        device_name,
    ) = match setup {
        Ok(v) => v,
        Err(e) => {
            let _ = tx.send(Err(e));
            return;
        }
    };

    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
    }

    let ch_usize = actual_channels as usize;
    let bps = wire.bytes_per_sample();
    let frame_stride = ch_usize * bps;
    let mut marker_toggle = false;
    let ramp_coeff =
        (1.0 - (-1.0 / (actual_rate.max(8_000) as f32 * 0.045)).exp()).clamp(0.0001, 1.0);
    let mut smooth_auto_gain = ctrl.target_auto_gain();

    // Pre-fill initial hardware buffer (valid DoP silence for DSD, clean zeros for PCM)
    unsafe {
        if let Ok(ptr) = render_client.GetBuffer(buffer_frames) {
            let slice =
                std::slice::from_raw_parts_mut(ptr, (buffer_frames as usize) * frame_stride);
            if is_dop {
                fill_dop_silence_buffer(
                    slice,
                    buffer_frames as usize,
                    ch_usize,
                    wire,
                    &mut marker_toggle,
                );
            } else {
                slice.fill(0);
            }
            let _ = render_client.ReleaseBuffer(buffer_frames, 0);
        }
        if let Err(e) = audio_client.Start() {
            let _ = tx.send(Err(format!("WASAPI Exclusive Start failed: {}", e)));
            return;
        }
    }

    let _ = tx.send(Ok(OpenReply {
        sample_rate: actual_rate,
        channels: actual_channels,
        format_label: wire.label().to_string(),
        device_name,
        wake_event_raw: event_guard.0 .0 as usize,
    }));

    let total_samples = (buffer_frames as usize) * ch_usize;
    let mut scratch = vec![0.0f32; total_samples];

    while !stop_flag.load(Ordering::Acquire) {
        let wait_res = unsafe { WaitForSingleObject(event_guard.0, 100) };
        if stop_flag.load(Ordering::Acquire) {
            break;
        }
        if wait_res != WAIT_OBJECT_0 {
            continue;
        }

        let ptr = match unsafe { render_client.GetBuffer(buffer_frames) } {
            Ok(p) => p,
            Err(e) => {
                if e.code() == AUDCLNT_E_DEVICE_INVALIDATED {
                    log::warn!("WASAPI Exclusive DAC disconnected during playback");
                    break;
                }
                continue;
            }
        };

        let dst = unsafe {
            std::slice::from_raw_parts_mut(ptr, (buffer_frames as usize) * frame_stride)
        };

        if !ctrl.playing.load(Ordering::Relaxed) {
            if is_dop {
                fill_dop_silence_buffer(
                    dst,
                    buffer_frames as usize,
                    ch_usize,
                    wire,
                    &mut marker_toggle,
                );
            } else {
                dst.fill(0);
                smooth_auto_gain = ctrl.target_auto_gain();
            }
        } else {
            let got = ring.pop_frames(&mut scratch[..total_samples], ch_usize);
            let got_frames = got / ch_usize;

            if is_dop {
                for f in 0..got_frames {
                    let f_in = f * ch_usize;
                    let f_out = f * frame_stride;
                    for c in 0..ch_usize {
                        let v24 = f32_to_exact_dop_i24(scratch[f_in + c]);
                        if c == 0 {
                            let marker_byte = ((v24 >> 16) & 0xFF) as u8;
                            marker_toggle = marker_byte != 0xFA;
                        }
                        let off = f_out + c * bps;
                        write_dop_sample_wire(&mut dst[off..off + bps], wire, v24);
                    }
                }
                if got_frames < buffer_frames as usize {
                    let rem_frames = buffer_frames as usize - got_frames;
                    let rem_off = got_frames * frame_stride;
                    fill_dop_silence_buffer(
                        &mut dst[rem_off..],
                        rem_frames,
                        ch_usize,
                        wire,
                        &mut marker_toggle,
                    );
                }
            } else {
                let user_gain = ctrl.effective_user_gain();
                let target_auto = ctrl.target_auto_gain();
                let soft_clip = ctrl.soft_clip.load(Ordering::Relaxed);
                for f in 0..got_frames {
                    smooth_auto_gain += (target_auto - smooth_auto_gain) * ramp_coeff;
                    let total_gain = user_gain * smooth_auto_gain;
                    let f_in = f * ch_usize;
                    let f_out = f * frame_stride;
                    for c in 0..ch_usize {
                        let s = output_soft_clip(scratch[f_in + c] * total_gain, soft_clip);
                        let off = f_out + c * bps;
                        write_pcm_sample_wire(&mut dst[off..off + bps], wire, s);
                    }
                }
                if got_frames < buffer_frames as usize {
                    dst[(got_frames * frame_stride)..].fill(0);
                }
            }

            if got_frames == 0 && ctrl.eof_reached.load(Ordering::Acquire) {
                ctrl.track_finished.store(true, Ordering::Release);
                ctrl.playing.store(false, Ordering::Relaxed);
            }
            if got_frames > 0 {
                ctrl.played_frames
                    .fetch_add(got_frames as u64, Ordering::Relaxed);
            }
        }

        if let Err(e) = unsafe { render_client.ReleaseBuffer(buffer_frames, 0) } {
            if e.code() == AUDCLNT_E_DEVICE_INVALIDATED {
                break;
            }
        }
    }

    unsafe {
        let _ = audio_client.Stop();
    }
}

#[allow(clippy::type_complexity)]
unsafe fn setup_wasapi_client(
    selected_device: Option<&str>,
    desired_rate: u32,
    desired_channels: u16,
    is_dop: bool,
) -> Result<
    (
        IAudioClient,
        IAudioRenderClient,
        HandleGuard,
        u32,
        ExclusiveSampleWire,
        u32,
        u16,
        String,
    ),
    String,
> {
    let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        .map_err(|e| format!("MMDeviceEnumerator creation failed: {}", e))?;

    let (device, device_name) = find_mm_device(&enumerator, selected_device)?;

    let mut audio_client: IAudioClient = device
        .Activate(CLSCTX_ALL, None)
        .map_err(|e| format!("IAudioClient activation failed on '{}': {}", device_name, e))?;

    let negotiated = negotiate_exclusive_format(&audio_client, desired_rate, desired_channels, is_dop)?;
    let wire = negotiated.wire();
    let actual_rate = negotiated.sample_rate();
    let actual_channels = negotiated.channels();

    let mut default_period: i64 = 0;
    let mut min_period: i64 = 0;
    audio_client
        .GetDevicePeriod(Some(&mut default_period), Some(&mut min_period))
        .map_err(|e| format!("GetDevicePeriod failed: {}", e))?;

    // Target ~10–20 ms hardware period for rock-solid jitter-free Exclusive playback
    let period = default_period.max(100_000);

    let init_res = audio_client.Initialize(
        AUDCLNT_SHAREMODE_EXCLUSIVE,
        AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
        period,
        period,
        negotiated.as_wfex_ptr(),
        None,
    );

    if let Err(e) = init_res {
        if e.code() == AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED {
            // Standard XMOS / FiiO / Thesycon USB DAC alignment retry per Microsoft WASAPI docs
            let aligned_frames = audio_client
                .GetBufferSize()
                .map_err(|e2| format!("GetBufferSize alignment query failed: {}", e2))?;
            let aligned_hns =
                ((10_000_000.0 * aligned_frames as f64 / actual_rate as f64) + 0.5) as i64;
            drop(audio_client);

            audio_client = device
                .Activate(CLSCTX_ALL, None)
                .map_err(|e2| format!("IAudioClient re-activation failed: {}", e2))?;
            audio_client
                .Initialize(
                    AUDCLNT_SHAREMODE_EXCLUSIVE,
                    AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
                    aligned_hns,
                    aligned_hns,
                    negotiated.as_wfex_ptr(),
                    None,
                )
                .map_err(|e2| {
                    format!(
                        "WASAPI Exclusive Initialize (aligned) failed on '{}': {}",
                        device_name, e2
                    )
                })?;
        } else {
            return Err(format!(
                "WASAPI Exclusive Initialize failed on '{}' (check mmsys.cpl -> Properties -> Advanced -> Allow exclusive control): {}",
                device_name, e
            ));
        }
    }

    let event_handle = CreateEventW(None, false, false, None)
        .map_err(|e| format!("CreateEventW failed: {}", e))?;
    let event_guard = HandleGuard(event_handle);

    audio_client
        .SetEventHandle(event_guard.0)
        .map_err(|e| format!("SetEventHandle failed: {}", e))?;

    let buffer_frames = audio_client
        .GetBufferSize()
        .map_err(|e| format!("GetBufferSize failed: {}", e))?;
    if buffer_frames == 0 {
        return Err("WASAPI Exclusive reported 0 buffer frames".to_string());
    }

    let render_client: IAudioRenderClient = audio_client
        .GetService()
        .map_err(|e| format!("GetService<IAudioRenderClient> failed: {}", e))?;

    Ok((
        audio_client,
        render_client,
        event_guard,
        buffer_frames,
        wire,
        actual_rate,
        actual_channels,
        device_name,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pcm_rate_candidates_prefer_exact_then_same_clock_family() {
        let c44 = build_pcm_rate_candidates(44_100);
        assert_eq!(c44[0], 44_100);
        assert_eq!(c44[1], 88_200);
        assert_eq!(c44[2], 176_400);

        let c384 = build_pcm_rate_candidates(384_000);
        assert_eq!(c384[0], 384_000);
        assert_eq!(c384[1], 768_000);
        assert_eq!(c384[2], 192_000);
    }

    #[test]
    fn pcm_wire_packing_handles_int24in32_and_int24packed() {
        let mut buf4 = [0u8; 4];
        write_pcm_sample_wire(&mut buf4, ExclusiveSampleWire::Int24In32, 1.0);
        assert_eq!(buf4, [0x00, 0xFF, 0xFF, 0x7F]);

        let mut buf3 = [0u8; 3];
        write_pcm_sample_wire(&mut buf3, ExclusiveSampleWire::Int24Packed, -1.0);
        assert_eq!(buf3, [0x01, 0x00, 0x80]);
    }
}
