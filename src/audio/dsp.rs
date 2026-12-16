use std::f64::consts::PI;

use anyhow::Result;
use rubato::{
    Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
};

use crate::audio::ringbuf::VISUALIZER_FFT_SIZE;
use crate::config::{
    DownmixMode, EqChannelTarget, EqFilterType, EqSettings, FilterRolloff, MultiChannelSettings,
    ResamplerQuality, UpmixAlgorithm, UpmixMode, EQ_FREQUENCIES,
};

// ── 1. High-Precision Streaming Upsampler / Resampler (64-bit float internal) ──

pub struct StreamingUpsampler {
    resampler: SincFixedIn<f64>,
    channels: usize,
    chunk_size: usize,
    sinc_half_len: usize,
    ratio: f64,
    initial_delay_to_skip: usize,
    total_input_frames: u64,
    total_output_frames: u64,
    input_buffers: Vec<Vec<f64>>,
}

impl StreamingUpsampler {
    pub fn new(
        input_rate: u32,
        output_rate: u32,
        channels: usize,
        quality: ResamplerQuality,
        rolloff: FilterRolloff,
    ) -> Result<Self> {
        let ratio = output_rate as f64 / input_rate as f64;
        let chunk_size = 1024;
        let sinc_len = quality.sinc_len();

        let (interp, window) = match quality {
            ResamplerQuality::Fast => (SincInterpolationType::Linear, WindowFunction::Blackman),
            ResamplerQuality::High => (SincInterpolationType::Linear, WindowFunction::Blackman2),
            ResamplerQuality::Audiophile | ResamplerQuality::Reference => (
                SincInterpolationType::Cubic,
                WindowFunction::BlackmanHarris2,
            ),
        };

        let params = SincInterpolationParameters {
            sinc_len,
            f_cutoff: rolloff.f_cutoff(),
            interpolation: interp,
            oversampling_factor: quality.oversampling_factor(),
            window,
        };

        let resampler = SincFixedIn::<f64>::new(ratio, 2.0, params, chunk_size, channels)?;
        let initial_delay_to_skip = resampler.output_delay();

        Ok(Self {
            resampler,
            channels,
            chunk_size,
            sinc_half_len: sinc_len / 2,
            ratio,
            initial_delay_to_skip,
            total_input_frames: 0,
            total_output_frames: 0,
            input_buffers: vec![Vec::with_capacity(chunk_size * 2); channels],
        })
    }

    pub fn reset(&mut self) {
        self.resampler.reset();
        self.initial_delay_to_skip = self.resampler.output_delay();
        self.total_input_frames = 0;
        self.total_output_frames = 0;
        for buf in &mut self.input_buffers {
            buf.clear();
        }
    }

    /// Push planar `f32` audio and receive any complete resampled planar `f32` frames.
    pub fn process(&mut self, input: &[Vec<f32>]) -> Result<Vec<Vec<f32>>> {
        if input.is_empty() || input[0].is_empty() {
            return Ok(vec![Vec::new(); self.channels]);
        }

        self.total_input_frames += input[0].len() as u64;
        for ch in 0..self.channels {
            if ch < input.len() {
                self.input_buffers[ch].extend(input[ch].iter().map(|&s| s as f64));
            }
        }

        let mut output_all = vec![Vec::new(); self.channels];

        while self.input_buffers[0].len() >= self.chunk_size {
            let chunk: Vec<Vec<f64>> = self
                .input_buffers
                .iter_mut()
                .map(|buf| buf.drain(..self.chunk_size).collect())
                .collect();

            let resampled = self.resampler.process(&chunk, None)?;
            let got = resampled[0].len();
            let skip = self.initial_delay_to_skip.min(got);
            self.initial_delay_to_skip -= skip;
            self.total_output_frames += (got - skip) as u64;

            for ch in 0..self.channels {
                output_all[ch].extend(resampled[ch][skip..].iter().map(|&s| s as f32));
            }
        }

        Ok(output_all)
    }

    /// Flush remaining buffered samples and internal sinc filter group delay at EOF,
    /// returning sample-accurate tail frames.
    pub fn flush(&mut self) -> Result<Vec<Vec<f32>>> {
        let expected_total = (self.total_input_frames as f64 * self.ratio).round() as u64;
        let needed = expected_total.saturating_sub(self.total_output_frames) as usize;
        if needed == 0 {
            return Ok(vec![Vec::new(); self.channels]);
        }

        let mut output_all = vec![Vec::new(); self.channels];

        // Pad remaining input with enough zeros to drain filter delay completely
        let pad_zeros = self.sinc_half_len + self.chunk_size;
        for buf in &mut self.input_buffers {
            buf.resize(buf.len() + pad_zeros, 0.0);
        }

        while output_all[0].len() < needed && self.input_buffers[0].len() >= self.chunk_size {
            let chunk: Vec<Vec<f64>> = self
                .input_buffers
                .iter_mut()
                .map(|buf| buf.drain(..self.chunk_size).collect())
                .collect();
            let resampled = self.resampler.process(&chunk, None)?;
            let got = resampled[0].len();
            let skip = self.initial_delay_to_skip.min(got);
            self.initial_delay_to_skip -= skip;
            for ch in 0..self.channels {
                output_all[ch].extend(resampled[ch][skip..].iter().map(|&s| s as f32));
            }
        }

        for (out_ch, in_buf) in output_all.iter_mut().zip(self.input_buffers.iter_mut()) {
            out_ch.truncate(needed);
            in_buf.clear();
        }
        self.total_output_frames += output_all[0].len() as u64;

        Ok(output_all)
    }
}

// ── 2. 10-Band Audiophile 64-bit Biquad Equalizer ────────────────────────────

#[derive(Clone, Copy)]
struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl Default for Biquad {
    fn default() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }
}

impl Biquad {
    fn set_identity(&mut self) {
        self.b0 = 1.0;
        self.b1 = 0.0;
        self.b2 = 0.0;
        self.a1 = 0.0;
        self.a2 = 0.0;
    }

    fn set_peaking(&mut self, fs: f64, freq: f64, q: f64, gain_db: f64) {
        if gain_db.abs() < 0.01 || freq >= fs * 0.48 {
            self.set_identity();
            return;
        }
        let a = 10.0f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq / fs;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;

        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }

    fn set_low_shelf(&mut self, fs: f64, freq: f64, gain_db: f64) {
        if gain_db.abs() < 0.01 || freq >= fs * 0.48 {
            self.set_identity();
            return;
        }
        let a = 10.0f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq / fs;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() * 0.5 * ((a + 1.0 / a) * (1.0 / 0.9 - 1.0) + 2.0).sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha;

        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }

    fn set_high_shelf(&mut self, fs: f64, freq: f64, gain_db: f64) {
        if gain_db.abs() < 0.01 || freq >= fs * 0.48 {
            self.set_identity();
            return;
        }
        let a = 10.0f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq / fs;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() * 0.5 * ((a + 1.0 / a) * (1.0 / 0.9 - 1.0) + 2.0).sqrt();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let b0 = a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha);
        let b1 = -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0);
        let b2 = a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha);
        let a0 = (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        let a1 = 2.0 * ((a - 1.0) - (a + 1.0) * cos_w0);
        let a2 = (a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha;

        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }

    fn set_low_pass(&mut self, fs: f64, freq: f64, q: f64) {
        if freq >= fs * 0.48 {
            self.set_identity();
            return;
        }
        let w0 = 2.0 * PI * freq / fs;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.1));
        let b0 = (1.0 - cos_w0) * 0.5;
        let b1 = 1.0 - cos_w0;
        let b2 = (1.0 - cos_w0) * 0.5;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha;
        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }

    fn set_high_pass(&mut self, fs: f64, freq: f64, q: f64) {
        if freq <= 5.0 || freq >= fs * 0.48 {
            self.set_identity();
            return;
        }
        let w0 = 2.0 * PI * freq / fs;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.1));
        let b0 = (1.0 + cos_w0) * 0.5;
        let b1 = -(1.0 + cos_w0);
        let b2 = (1.0 + cos_w0) * 0.5;
        let a0 = 1.0 + alpha;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha;
        self.b0 = b0 / a0;
        self.b1 = b1 / a0;
        self.b2 = b2 / a0;
        self.a1 = a1 / a0;
        self.a2 = a2 / a0;
    }

    fn set_band_pass(&mut self, fs: f64, freq: f64, q: f64) {
        if freq >= fs * 0.48 {
            self.set_identity();
            return;
        }
        let w0 = 2.0 * PI * freq / fs;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.1));
        let a0 = 1.0 + alpha;
        self.b0 = alpha / a0;
        self.b1 = 0.0;
        self.b2 = -alpha / a0;
        self.a1 = (-2.0 * cos_w0) / a0;
        self.a2 = (1.0 - alpha) / a0;
    }

    fn set_notch(&mut self, fs: f64, freq: f64, q: f64) {
        if freq >= fs * 0.48 {
            self.set_identity();
            return;
        }
        let w0 = 2.0 * PI * freq / fs;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q.max(0.1));
        let a0 = 1.0 + alpha;
        self.b0 = 1.0 / a0;
        self.b1 = (-2.0 * cos_w0) / a0;
        self.b2 = 1.0 / a0;
        self.a1 = (-2.0 * cos_w0) / a0;
        self.a2 = (1.0 - alpha) / a0;
    }

    /// Analytical magnitude squared |H(e^{jw})|^2 at frequency `freq` Hz.
    fn mag_sq(&self, fs: f64, freq: f64) -> f64 {
        let w = 2.0 * PI * freq / fs;
        let cw = w.cos();
        let sw = w.sin();
        let c2w = (2.0 * w).cos();
        let s2w = (2.0 * w).sin();
        let nr = self.b0 + self.b1 * cw + self.b2 * c2w;
        let ni = -(self.b1 * sw + self.b2 * s2w);
        let dr = 1.0 + self.a1 * cw + self.a2 * c2w;
        let di = -(self.a1 * sw + self.a2 * s2w);
        let num = nr * nr + ni * ni;
        let den = (dr * dr + di * di).max(1e-24);
        num / den
    }

    #[inline(always)]
    fn process(&mut self, x: f64) -> f64 {
        // Direct Form II Transposed for minimal quantization noise
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }

    fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }
}

pub struct TenBandEq {
    sample_rate: u32,
    channels: usize,
    filters: Vec<[Biquad; 10]>,
    custom_filters: Vec<Vec<Biquad>>,
    preamp_lin: f64,
    last_settings: EqSettings,
}

impl TenBandEq {
    pub fn new(sample_rate: u32, channels: usize, settings: &EqSettings) -> Self {
        let mut eq = Self {
            sample_rate,
            channels,
            filters: vec![[Biquad::default(); 10]; channels],
            custom_filters: vec![vec![Biquad::default(); settings.custom_bands.len()]; channels],
            preamp_lin: 1.0,
            last_settings: EqSettings::default(),
        };
        eq.update(sample_rate, channels, settings);
        eq
    }

    pub fn update(&mut self, sample_rate: u32, channels: usize, settings: &EqSettings) {
        let custom_len = settings.custom_bands.len();
        if self.channels != channels {
            self.channels = channels;
            self.filters = vec![[Biquad::default(); 10]; channels];
            self.custom_filters = vec![vec![Biquad::default(); custom_len]; channels];
        } else if self.sample_rate == sample_rate && self.last_settings == *settings {
            return;
        }
        self.sample_rate = sample_rate;
        self.last_settings = settings.clone();

        let fs = sample_rate.max(8000) as f64;
        for ch_filters in &mut self.filters {
            for (idx, bq) in ch_filters.iter_mut().enumerate() {
                let freq = EQ_FREQUENCIES[idx];
                let gain = settings.bands_db[idx].clamp(-24.0, 24.0) as f64;
                match idx {
                    0 => bq.set_low_shelf(fs, freq, gain),
                    9 => bq.set_high_shelf(fs, freq, gain),
                    _ => bq.set_peaking(fs, freq, 1.414, gain),
                }
            }
        }

        if self.custom_filters.len() != channels {
            self.custom_filters
                .resize_with(channels, || vec![Biquad::default(); custom_len]);
        }
        for (ch, ch_custom) in self.custom_filters.iter_mut().enumerate() {
            if ch_custom.len() != custom_len {
                ch_custom.resize(custom_len, Biquad::default());
            }
            for (bq, band) in ch_custom.iter_mut().zip(settings.custom_bands.iter()) {
                let target_match = match band.channel {
                    EqChannelTarget::All => true,
                    EqChannelTarget::Left => ch == 0,
                    EqChannelTarget::Right => ch == 1,
                };
                if !band.enabled || !target_match {
                    bq.set_identity();
                    continue;
                }
                let f = band.freq_hz.clamp(20.0, 20_000.0) as f64;
                let q = band.q.clamp(0.1, 18.0) as f64;
                let g = band.gain_db.clamp(-24.0, 24.0) as f64;
                match band.filter_type {
                    EqFilterType::Peak => bq.set_peaking(fs, f, q, g),
                    EqFilterType::LowShelf => bq.set_low_shelf(fs, f, g),
                    EqFilterType::HighShelf => bq.set_high_shelf(fs, f, g),
                    EqFilterType::LowPass => bq.set_low_pass(fs, f, q),
                    EqFilterType::HighPass => bq.set_high_pass(fs, f, q),
                    EqFilterType::BandPass => bq.set_band_pass(fs, f, q),
                    EqFilterType::Notch => bq.set_notch(fs, f, q),
                }
            }
        }

        // Peace "Prevent Clipping" Auto-Preamp: evaluate combined magnitude peak across 20..20kHz
        let mut eff_preamp_db = settings.preamp_db as f64;
        if settings.prevent_clipping && !self.filters.is_empty() {
            let mut max_boost_db = 0.0f64;
            let log_min = 20.0f64.ln();
            let log_max = (fs * 0.45).clamp(100.0, 20_000.0).ln();
            for step in 0..96 {
                let f = (log_min + (log_max - log_min) * (step as f64 / 95.0)).exp();
                for ch in 0..self.filters.len().min(2) {
                    let mut mag2 = 1.0f64;
                    for bq in &self.filters[ch] {
                        mag2 *= bq.mag_sq(fs, f);
                    }
                    if let Some(cb) = self.custom_filters.get(ch) {
                        for bq in cb {
                            mag2 *= bq.mag_sq(fs, f);
                        }
                    }
                    let db = 10.0 * mag2.max(1e-24).log10();
                    if db > max_boost_db {
                        max_boost_db = db;
                    }
                }
            }
            if eff_preamp_db + max_boost_db > 0.0 {
                eff_preamp_db = -max_boost_db - 0.1;
            }
        }
        self.preamp_lin = 10.0f64.powf(eff_preamp_db / 20.0);
    }

    pub fn reset(&mut self) {
        for ch_filters in &mut self.filters {
            for bq in ch_filters.iter_mut() {
                bq.reset();
            }
        }
        for ch_custom in &mut self.custom_filters {
            for bq in ch_custom.iter_mut() {
                bq.reset();
            }
        }
    }

    pub fn process_in_place(&mut self, planar: &mut [Vec<f32>], settings: &EqSettings) {
        if !settings.enabled {
            return;
        }
        let preamp = self.preamp_lin;
        let bal = settings.balance.clamp(-1.0, 1.0) as f64;
        let bal_l = if bal > 0.0 { 1.0 - bal } else { 1.0 };
        let bal_r = if bal < 0.0 { 1.0 + bal } else { 1.0 };

        for (ch, channel) in planar.iter_mut().enumerate() {
            let Some(filters) = self.filters.get_mut(ch) else {
                continue;
            };
            let ch_gain = preamp * match ch {
                0 => bal_l,
                1 => bal_r,
                _ => 1.0,
            };
            let custom = self.custom_filters.get_mut(ch);
            if let Some(custom_bqs) = custom {
                for sample in channel.iter_mut() {
                    let mut x = (*sample as f64) * ch_gain;
                    for bq in filters.iter_mut() {
                        x = bq.process(x);
                    }
                    for bq in custom_bqs.iter_mut() {
                        x = bq.process(x);
                    }
                    *sample = x as f32;
                }
            } else {
                for sample in channel.iter_mut() {
                    let mut x = (*sample as f64) * ch_gain;
                    for bq in filters.iter_mut() {
                        x = bq.process(x);
                    }
                    *sample = x as f32;
                }
            }
        }

        // Peace Stereo Effects: Swap L/R and Mono Sum
        if planar.len() >= 2 {
            let frames = planar[0].len().min(planar[1].len());
            if settings.swap_lr {
                for i in 0..frames {
                    let tmp = planar[0][i];
                    planar[0][i] = planar[1][i];
                    planar[1][i] = tmp;
                }
            }
            if settings.mono {
                for i in 0..frames {
                    let m = 0.5 * (planar[0][i] + planar[1][i]);
                    planar[0][i] = m;
                    planar[1][i] = m;
                }
            }
        }
    }
}

// ── 3. Multi-Channel Matrix Router, ITU-R BS.775 Downmixer & Crossfeed ───────

#[derive(Debug, Clone, Default)]
pub struct ChannelMuteSolo {
    pub muted: [bool; 8],
    pub solo: [bool; 8],
}

pub struct MultiChannelRouter {
    /// Simple 1-pole low-pass crossfeed filter state for Headphone Spatial mode
    xf_l: f32,
    xf_r: f32,
    /// 64-bit Upmixer DSP state (LR4 LFE crossover, band-limited surrounds & Haas delay lines)
    upmix_fs: u32,
    upmix_lfe_hz: f32,
    upmix_algo: UpmixAlgorithm,
    lfe_lp1: Biquad,
    lfe_lp2: Biquad,
    sur_hp_l: Biquad,
    sur_hp_r: Biquad,
    sur_lp_l: Biquad,
    sur_lp_r: Biquad,
    delay_l: Vec<f32>,
    delay_r: Vec<f32>,
    delay_pos: usize,
}

impl Default for MultiChannelRouter {
    fn default() -> Self {
        Self::new()
    }
}

impl MultiChannelRouter {
    pub fn new() -> Self {
        Self {
            xf_l: 0.0,
            xf_r: 0.0,
            upmix_fs: 0,
            upmix_lfe_hz: 0.0,
            upmix_algo: UpmixAlgorithm::StudioSurround,
            lfe_lp1: Biquad::default(),
            lfe_lp2: Biquad::default(),
            sur_hp_l: Biquad::default(),
            sur_hp_r: Biquad::default(),
            sur_lp_l: Biquad::default(),
            sur_lp_r: Biquad::default(),
            delay_l: Vec::new(),
            delay_r: Vec::new(),
            delay_pos: 0,
        }
    }

    pub fn reset(&mut self) {
        self.xf_l = 0.0;
        self.xf_r = 0.0;
        self.lfe_lp1.reset();
        self.lfe_lp2.reset();
        self.sur_hp_l.reset();
        self.sur_hp_r.reset();
        self.sur_lp_l.reset();
        self.sur_lp_r.reset();
        self.delay_l.fill(0.0);
        self.delay_r.fill(0.0);
        self.delay_pos = 0;
    }

    fn sync_upmix_filters(&mut self, sample_rate: u32, settings: &MultiChannelSettings) {
        let sr = sample_rate.max(8_000);
        let lfe_hz = settings.upmix_lfe_crossover_hz.clamp(40.0, 160.0);
        let algo = settings.upmix_algorithm;
        let max_delay_len = ((sr as f64 * 0.045).ceil() as usize).max(64);

        if self.delay_l.len() != max_delay_len {
            self.delay_l = vec![0.0f32; max_delay_len];
            self.delay_r = vec![0.0f32; max_delay_len];
            self.delay_pos = 0;
        }

        if self.upmix_fs != sr
            || (self.upmix_lfe_hz - lfe_hz).abs() > 0.25
            || self.upmix_algo != algo
        {
            let fs = sr as f64;
            let q_butter = std::f64::consts::FRAC_1_SQRT_2;
            // Cascaded 2nd-order Butterworth = 24 dB/oct Linkwitz-Riley (LR4) LFE crossover
            self.lfe_lp1.set_low_pass(fs, lfe_hz as f64, q_butter);
            self.lfe_lp2.set_low_pass(fs, lfe_hz as f64, q_butter);

            let (sur_hp, sur_lp) = match algo {
                UpmixAlgorithm::StudioSurround => (100.0, 7_000.0),
                UpmixAlgorithm::ConcertHall => (90.0, 5_500.0),
                UpmixAlgorithm::MultiStereo => (20.0, fs * 0.49),
            };
            self.sur_hp_l.set_high_pass(fs, sur_hp, q_butter);
            self.sur_hp_r.set_high_pass(fs, sur_hp, q_butter);
            self.sur_lp_l.set_low_pass(fs, sur_lp, q_butter);
            self.sur_lp_r.set_low_pass(fs, sur_lp, q_butter);

            self.upmix_fs = sr;
            self.upmix_lfe_hz = lfe_hz;
            self.upmix_algo = algo;
        }
    }

    /// Psychoacoustic 64-bit multi-channel upmixer (`1.0/2.0 -> 4.0 / 5.1 / 7.1`, and `5.1 -> 7.1`).
    ///
    /// Uses constant-power Mid/Side center extraction (`FC`), cascaded 24 dB/oct Linkwitz-Riley
    /// subwoofer bass management (`LFE`), band-limited decorrelated surrounds (`SL/SR`), and
    /// sample-accurate Haas delay lines (`BL/BR`) so the front soundstage stays razor-focused.
    #[allow(clippy::needless_range_loop)]
    pub fn upmix_planar(
        &mut self,
        planar: &[Vec<f32>],
        sample_rate: u32,
        settings: &MultiChannelSettings,
    ) -> Vec<Vec<f32>> {
        let in_ch = planar.len();
        if in_ch == 0 {
            return Vec::new();
        }
        let target_ch = settings.upmix_mode.target_channels(in_ch as u16) as usize;
        if settings.upmix_mode == UpmixMode::Off || target_ch <= in_ch {
            return planar.to_vec();
        }
        let frames = planar[0].len();
        if frames == 0 {
            return vec![Vec::new(); target_ch];
        }

        self.sync_upmix_filters(sample_rate, settings);

        let dlen = self.delay_l.len();
        let base_delay_ms = match settings.upmix_algorithm {
            UpmixAlgorithm::ConcertHall => settings.upmix_surround_delay_ms.clamp(0.0, 25.0) + 4.0,
            _ => settings.upmix_surround_delay_ms.clamp(0.0, 25.0),
        };
        let side_delay = ((sample_rate as f32 * base_delay_ms / 1000.0).round() as usize)
            .min(dlen.saturating_sub(2));
        let back_delay = ((sample_rate as f32 * (base_delay_ms + 6.0) / 1000.0).round() as usize)
            .min(dlen.saturating_sub(2));

        let sur_gain = db_to_lin(settings.upmix_surround_level_db.clamp(-12.0, 3.0));
        let cw = settings.upmix_center_width.clamp(0.0, 1.0);

        // Case 1: Native 5.1 -> 7.1 surround expansion (FL, FR, FC, LFE preserved 1:1)
        if in_ch == 6 && target_ch == 8 {
            let mut out = vec![vec![0.0f32; frames]; 8];
            out[0].copy_from_slice(&planar[0]);
            out[1].copy_from_slice(&planar[1]);
            out[2].copy_from_slice(&planar[2]);
            out[3].copy_from_slice(&planar[3]);
            let back_extra = ((sample_rate as f32 * 0.006).round() as usize)
                .min(dlen.saturating_sub(2));
            for f in 0..frames {
                let in_sl = planar[4][f];
                let in_sr = planar[5][f];
                self.delay_l[self.delay_pos] = in_sl;
                self.delay_r[self.delay_pos] = in_sr;
                let back_idx = (self.delay_pos + dlen - back_extra) % dlen;
                let d_sl = self.delay_l[back_idx];
                let d_sr = self.delay_r[back_idx];
                self.delay_pos = (self.delay_pos + 1) % dlen;

                // 7.1 layout: FL(0), FR(1), FC(2), LFE(3), BL(4), BR(5), SL(6), SR(7)
                out[6][f] = in_sl * 0.78;
                out[7][f] = in_sr * 0.78;
                out[4][f] = (d_sl * 0.76 - d_sr * 0.14) * sur_gain.min(1.0);
                out[5][f] = (d_sr * 0.76 - d_sl * 0.14) * sur_gain.min(1.0);
            }
            return out;
        }

        // Case 2: 1.0 / 2.0 / 4.0 -> 4.0 Quad, 5.1 Surround, or 7.1 Surround
        let mut out = vec![vec![0.0f32; frames]; target_ch];
        let is_multi_stereo = settings.upmix_algorithm == UpmixAlgorithm::MultiStereo;
        let is_concert = settings.upmix_algorithm == UpmixAlgorithm::ConcertHall;

        for f in 0..frames {
            let l = planar[0][f];
            let r = if in_ch >= 2 { planar[1][f] } else { l };
            let mid = 0.5 * (l + r);
            let side = 0.5 * (l - r);

            // 24 dB/oct Linkwitz-Riley LFE channel
            let lfe = self.lfe_lp2.process(self.lfe_lp1.process(mid as f64)) as f32;

            // Energy-conserving front / center extraction
            let (fl, fr, fc) = if target_ch == 4 {
                (l, r, 0.0)
            } else if is_multi_stereo {
                let c_amt = (1.0 - cw * 0.5) * 0.65;
                (l, r, mid * c_amt)
            } else {
                let c_amt = 1.0 - cw * 0.85;
                let fc_val = mid * c_amt * std::f32::consts::FRAC_1_SQRT_2;
                let steer = mid * (c_amt * 0.52);
                (l - steer, r - steer, fc_val)
            };

            // Surround ambience extraction + band-limiting + Haas delay
            let (raw_sl, raw_sr) = if in_ch == 4 {
                (planar[2][f], planar[3][f])
            } else if is_multi_stereo {
                (l, r)
            } else if is_concert {
                (
                    side * 1.05 + l * 0.35 - r * 0.15,
                    -side * 1.05 + r * 0.35 - l * 0.15,
                )
            } else {
                (side * 0.88 + l * 0.24, -side * 0.88 + r * 0.24)
            };

            let filt_sl = if is_multi_stereo {
                raw_sl
            } else {
                self.sur_lp_l.process(self.sur_hp_l.process(raw_sl as f64)) as f32
            };
            let filt_sr = if is_multi_stereo {
                raw_sr
            } else {
                self.sur_lp_r.process(self.sur_hp_r.process(raw_sr as f64)) as f32
            };

            self.delay_l[self.delay_pos] = filt_sl;
            self.delay_r[self.delay_pos] = filt_sr;
            let side_idx = (self.delay_pos + dlen - side_delay) % dlen;
            let back_idx = (self.delay_pos + dlen - back_delay) % dlen;
            let sl_del = self.delay_l[side_idx] * sur_gain;
            let sr_del = self.delay_r[side_idx] * sur_gain;
            let bl_del = self.delay_l[back_idx] * sur_gain;
            let br_del = self.delay_r[back_idx] * sur_gain;
            self.delay_pos = (self.delay_pos + 1) % dlen;

            match target_ch {
                4 => {
                    // 4.0 Quad: FL, FR, SL, SR
                    out[0][f] = fl;
                    out[1][f] = fr;
                    out[2][f] = sl_del;
                    out[3][f] = sr_del;
                }
                6 => {
                    // 5.1: FL, FR, FC, LFE, SL, SR
                    out[0][f] = fl;
                    out[1][f] = fr;
                    out[2][f] = fc;
                    out[3][f] = lfe;
                    out[4][f] = sl_del;
                    out[5][f] = sr_del;
                }
                _ => {
                    // 7.1: FL(0), FR(1), FC(2), LFE(3), BL(4), BR(5), SL(6), SR(7)
                    out[0][f] = fl;
                    out[1][f] = fr;
                    out[2][f] = fc;
                    out[3][f] = lfe;
                    out[6][f] = sl_del * 0.80;
                    out[7][f] = sr_del * 0.80;
                    out[4][f] = if is_multi_stereo {
                        bl_del * 0.80
                    } else {
                        bl_del * 0.78 - br_del * 0.14
                    };
                    out[5][f] = if is_multi_stereo {
                        br_del * 0.80
                    } else {
                        br_del * 0.78 - bl_del * 0.14
                    };
                }
            }
        }

        out
    }

    /// Apply per-channel mute/solo directly to source planar buffers (before metering/downmix).
    pub fn apply_mute_solo(planar: &mut [Vec<f32>], ms: &ChannelMuteSolo) {
        let any_solo = ms.solo.iter().take(planar.len().min(8)).any(|&s| s);
        for (ch, buf) in planar.iter_mut().enumerate() {
            let silenced = if ch < 8 {
                if any_solo {
                    !ms.solo[ch]
                } else {
                    ms.muted[ch]
                }
            } else {
                any_solo
            };
            if silenced {
                buf.fill(0.0);
            }
        }
    }

    /// DoP-safe channel mute/solo: replaces silenced channel frames with valid
    /// alternating `0x056969` / `0xFA6969` DSD silence so the DAC never loses DoP lock.
    pub fn apply_mute_solo_dop(planar: &mut [Vec<f32>], ms: &ChannelMuteSolo) {
        let any_solo = ms.solo.iter().take(planar.len().min(8)).any(|&s| s);
        for (ch, buf) in planar.iter_mut().enumerate() {
            let silenced = if ch < 8 {
                if any_solo {
                    !ms.solo[ch]
                } else {
                    ms.muted[ch]
                }
            } else {
                any_solo
            };
            if silenced {
                for s in buf.iter_mut() {
                    let v24 = crate::audio::dsd::f32_to_exact_dop_i24(*s);
                    let is_fa = ((v24 >> 16) & 0xFF) == 0xFA;
                    *s = crate::audio::dsd::dop_silence_f32(is_fa);
                }
            }
        }
    }

    /// Route/downmix planar source channels (`in_ch × frames`) into interleaved `f32`
    /// output samples matching `out_channels`, with headroom & optional soft clipping.
    #[allow(clippy::needless_range_loop)]
    pub fn mix_to_interleaved(
        &mut self,
        planar: &[Vec<f32>],
        out_channels: usize,
        settings: &MultiChannelSettings,
        headroom_db: f32,
        soft_clip: bool,
        bypass_gain_for_dop: bool,
    ) -> Vec<f32> {
        let in_ch = planar.len();
        if in_ch == 0 || out_channels == 0 {
            return Vec::new();
        }
        let frames = planar[0].len();
        if frames == 0 {
            return Vec::new();
        }

        let mut interleaved = vec![0.0f32; frames * out_channels];

        // Bit-perfect DoP passthrough: never scale, downmix, or clip!
        if bypass_gain_for_dop {
            for f in 0..frames {
                let base = f * out_channels;
                for c in 0..out_channels {
                    interleaved[base + c] = if c < in_ch { planar[c][f] } else { 0.0 };
                }
            }
            return interleaved;
        }

        let headroom = db_to_lin(headroom_db.clamp(-12.0, 0.0));
        let force_stereo = matches!(
            settings.downmix_mode,
            DownmixMode::StereoItu | DownmixMode::HeadphoneSpatial
        );
        let spatial = settings.downmix_mode == DownmixMode::HeadphoneSpatial;

        let c_gain = db_to_lin(settings.center_gain_db);
        let s_gain = db_to_lin(settings.surround_gain_db);
        let lfe_gain = if settings.include_lfe_in_downmix {
            db_to_lin(settings.lfe_gain_db)
        } else {
            0.0
        };

        if (out_channels == 2 && (in_ch > 2 || force_stereo)) || (out_channels == 1 && in_ch > 1) {
            // Downmix to Stereo (2.0) or Mono (1.0) using ITU-R BS.775-1 matrix
            let norm = match in_ch {
                1 => 1.0,
                2 => 1.0,
                3 => 1.0 / (1.0 + c_gain),
                4 => 1.0 / (1.0 + s_gain),
                5 => 1.0 / (1.0 + c_gain + s_gain),
                6 => 1.0 / (1.0 + c_gain + s_gain + lfe_gain),
                7 => 1.0 / (1.0 + c_gain + 1.5 * s_gain + lfe_gain),
                _ => 1.0 / (1.0 + c_gain + 1.414 * s_gain + lfe_gain),
            };

            let xf_amt = if spatial {
                settings.crossfeed_amount.clamp(0.0, 0.5)
            } else {
                0.0
            };

            for f in 0..frames {
                let (mut l, mut r) = match in_ch {
                    1 => {
                        let m = planar[0][f];
                        (m, m)
                    }
                    2 => (planar[0][f], planar[1][f]),
                    3 => {
                        // FL, FR, FC
                        let fc = planar[2][f] * c_gain;
                        (planar[0][f] + fc, planar[1][f] + fc)
                    }
                    4 => {
                        // FL, FR, BL/SL, BR/SR
                        let sl = planar[2][f] * s_gain;
                        let sr = planar[3][f] * s_gain;
                        (planar[0][f] + sl, planar[1][f] + sr)
                    }
                    5 => {
                        // FL, FR, FC, SL, SR
                        let fc = planar[2][f] * c_gain;
                        let sl = planar[3][f] * s_gain;
                        let sr = planar[4][f] * s_gain;
                        (planar[0][f] + fc + sl, planar[1][f] + fc + sr)
                    }
                    6 => {
                        // Standard 5.1: FL(0), FR(1), FC(2), LFE(3), SL/BL(4), SR/BR(5)
                        let fc = planar[2][f] * c_gain;
                        let lfe = planar[3][f] * lfe_gain;
                        let sl = planar[4][f] * s_gain;
                        let sr = planar[5][f] * s_gain;
                        if spatial {
                            // Subtle spacious rear decorrelation for headphones
                            (
                                planar[0][f] + fc + lfe + sl - 0.12 * sr,
                                planar[1][f] + fc + lfe + sr - 0.12 * sl,
                            )
                        } else {
                            (planar[0][f] + fc + lfe + sl, planar[1][f] + fc + lfe + sr)
                        }
                    }
                    7 => {
                        // 6.1: FL(0), FR(1), FC(2), LFE(3), BC(4), SL(5), SR(6)
                        let fc = planar[2][f] * c_gain;
                        let lfe = planar[3][f] * lfe_gain;
                        let bc = planar[4][f] * s_gain * 0.707;
                        let sl = planar[5][f] * s_gain;
                        let sr = planar[6][f] * s_gain;
                        (
                            planar[0][f] + fc + lfe + sl + bc,
                            planar[1][f] + fc + lfe + sr + bc,
                        )
                    }
                    _ => {
                        // 7.1+: FL(0), FR(1), FC(2), LFE(3), BL(4), BR(5), SL(6), SR(7)
                        let fc = planar[2][f] * c_gain;
                        let lfe = planar[3][f] * lfe_gain;
                        let bl = planar[4][f] * s_gain * 0.707;
                        let br = planar[5][f] * s_gain * 0.707;
                        let sl = planar[6][f] * s_gain * 0.707;
                        let sr = planar[7][f] * s_gain * 0.707;
                        let mut extra_l = 0.0f32;
                        let mut extra_r = 0.0f32;
                        for ch in 8..in_ch {
                            let s = planar[ch][f] * 0.35;
                            if ch % 2 == 0 {
                                extra_l += s;
                            } else {
                                extra_r += s;
                            }
                        }
                        if spatial {
                            (
                                planar[0][f] + fc + lfe + sl + bl + extra_l - 0.14 * (sr + br),
                                planar[1][f] + fc + lfe + sr + br + extra_r - 0.14 * (sl + bl),
                            )
                        } else {
                            (
                                planar[0][f] + fc + lfe + sl + bl + extra_l,
                                planar[1][f] + fc + lfe + sr + br + extra_r,
                            )
                        }
                    }
                };

                l *= norm;
                r *= norm;

                // Acoustic Headphone Crossfeed (low-pass filtered interaural bleed)
                if xf_amt > 0.001 {
                    let alpha = 0.15f32; // warm low-frequency acoustic shadow
                    self.xf_l += alpha * (l - self.xf_l);
                    self.xf_r += alpha * (r - self.xf_r);
                    let inv = 1.0 / (1.0 + xf_amt);
                    l = (l + xf_amt * self.xf_r) * inv;
                    r = (r + xf_amt * self.xf_l) * inv;
                }

                l = apply_headroom_and_clip(l * headroom, soft_clip);
                r = apply_headroom_and_clip(r * headroom, soft_clip);

                let base = f * out_channels;
                if out_channels == 1 {
                    interleaved[base] = 0.5 * (l + r);
                } else {
                    interleaved[base] = l;
                    interleaved[base + 1] = r;
                }
            }
        } else if out_channels == 6 && in_ch == 8 {
            // 7.1 -> 5.1 fold-down (combines Back + Side surrounds cleanly)
            for f in 0..frames {
                let base = f * 6;
                interleaved[base] = apply_headroom_and_clip(planar[0][f] * headroom, soft_clip);
                interleaved[base + 1] =
                    apply_headroom_and_clip(planar[1][f] * headroom, soft_clip);
                interleaved[base + 2] =
                    apply_headroom_and_clip(planar[2][f] * headroom, soft_clip);
                interleaved[base + 3] =
                    apply_headroom_and_clip(planar[3][f] * headroom, soft_clip);
                let sl = (planar[4][f] + planar[6][f]) * std::f32::consts::FRAC_1_SQRT_2;
                let sr = (planar[5][f] + planar[7][f]) * std::f32::consts::FRAC_1_SQRT_2;
                interleaved[base + 4] = apply_headroom_and_clip(sl * headroom, soft_clip);
                interleaved[base + 5] = apply_headroom_and_clip(sr * headroom, soft_clip);
            }
        } else {
            // Native 1:1 multi-channel passthrough (or mono->stereo expansion)
            for f in 0..frames {
                let base = f * out_channels;
                if in_ch == 1 && out_channels >= 2 {
                    let s = apply_headroom_and_clip(planar[0][f] * headroom, soft_clip);
                    interleaved[base] = s;
                    interleaved[base + 1] = s;
                } else {
                    for c in 0..out_channels {
                        let raw = if c < in_ch { planar[c][f] } else { 0.0 };
                        interleaved[base + c] =
                            apply_headroom_and_clip(raw * headroom, soft_clip);
                    }
                }
            }
        }

        interleaved
    }
}

#[inline(always)]
fn db_to_lin(db: f32) -> f32 {
    10.0f32.powf(db / 20.0)
}

#[inline(always)]
fn apply_headroom_and_clip(x: f32, soft_clip: bool) -> f32 {
    if soft_clip {
        // Transparent linear region up to 0.96, gentle tanh knee above to avoid harsh digital clipping
        let ax = x.abs();
        if ax <= 0.96 {
            x
        } else {
            let excess = (ax - 0.96) / 0.04;
            let limited = 0.96 + 0.04 * excess.tanh();
            limited.copysign(x)
        }
    } else {
        x.clamp(-1.0, 1.0)
    }
}

// ── 4. Real-Time 48-Band FFT Spectrum Analyzer (Pure Rust) ───────────────────

pub const SPECTRUM_BANDS: usize = 48;

pub struct SpectrumAnalyzer {
    pub bands: [f32; SPECTRUM_BANDS],
    pub peaks: [f32; SPECTRUM_BANDS],
    pub last_sample_rate: u32,
    window: Vec<f32>,
}

impl SpectrumAnalyzer {
    pub const DB_FLOOR: f32 = -60.0;
    pub const MIN_FREQ_HZ: f32 = 24.0;

    pub fn new() -> Self {
        let n = VISUALIZER_FFT_SIZE;
        let window: Vec<f32> = (0..n)
            .map(|i| 0.5 * (1.0 - (2.0 * PI * i as f64 / (n - 1) as f64).cos()) as f32)
            .collect();
        Self {
            bands: [0.0; SPECTRUM_BANDS],
            peaks: [0.0; SPECTRUM_BANDS],
            last_sample_rate: 48_000,
            window,
        }
    }

    pub fn max_freq_hz(&self) -> f32 {
        ((self.last_sample_rate.max(8000) as f32) * 0.5).clamp(4000.0, 22_000.0)
    }

    /// Geometric center frequency (Hz) of spectrum band `b` in `0..SPECTRUM_BANDS`.
    pub fn band_center_hz(&self, band: usize) -> f32 {
        let b = band.min(SPECTRUM_BANDS - 1);
        let log_min = Self::MIN_FREQ_HZ.ln();
        let log_max = self.max_freq_hz().ln();
        let t = (b as f32 + 0.5) / SPECTRUM_BANDS as f32;
        (log_min + (log_max - log_min) * t).exp()
    }

    /// Normalized x fraction (0..1) on the logarithmic frequency axis for a given frequency in Hz.
    pub fn freq_to_norm(&self, hz: f32) -> f32 {
        let log_min = Self::MIN_FREQ_HZ.ln();
        let log_max = self.max_freq_hz().ln();
        ((hz.clamp(Self::MIN_FREQ_HZ, self.max_freq_hz()).ln() - log_min) / (log_max - log_min))
            .clamp(0.0, 1.0)
    }

    /// Current band magnitude in dBFS across `-60..=0`.
    pub fn band_db(&self, band: usize) -> f32 {
        let v = self.bands[band.min(SPECTRUM_BANDS - 1)].clamp(0.0, 1.0);
        Self::DB_FLOOR + v * (-Self::DB_FLOOR)
    }

    /// Current peak-hold magnitude in dBFS across `-60..=0`.
    pub fn peak_db(&self, band: usize) -> f32 {
        let v = self.peaks[band.min(SPECTRUM_BANDS - 1)].clamp(0.0, 1.0);
        Self::DB_FLOOR + v * (-Self::DB_FLOOR)
    }

    pub fn decay_only(&mut self) {
        self.decay_only_with_motion(false);
    }

    pub fn decay_only_with_motion(&mut self, reduced_motion: bool) {
        let band_decay = if reduced_motion { 0.90 } else { 0.85 };
        let peak_step = if reduced_motion { 0.008 } else { 0.015 };
        for i in 0..SPECTRUM_BANDS {
            self.bands[i] *= band_decay;
            self.peaks[i] = (self.peaks[i] - peak_step).max(0.0);
        }
    }

    pub fn analyze(&mut self, samples: &[f32; VISUALIZER_FFT_SIZE], sample_rate: u32) {
        self.analyze_with_motion(samples, sample_rate, false);
    }

    pub fn analyze_with_motion(
        &mut self,
        samples: &[f32; VISUALIZER_FFT_SIZE],
        sample_rate: u32,
        reduced_motion: bool,
    ) {
        self.last_sample_rate = sample_rate.max(8000);
        let n = VISUALIZER_FFT_SIZE;
        let mut re = vec![0.0f32; n];
        let mut im = vec![0.0f32; n];
        for i in 0..n {
            re[i] = samples[i] * self.window[i];
        }

        fft_radix2(&mut re, &mut im);

        let log_min = Self::MIN_FREQ_HZ.ln();
        let log_max = self.max_freq_hz().ln();
        let half_n = n / 2;
        let bin_hz = (self.last_sample_rate as f32) / (n as f32);
        // Hann window coherent gain compensation (~2x) so 0 dBFS sine reads ~0 dBFS
        let scale = 4.0 / (n as f32);

        let attack_new = if reduced_motion { 0.28 } else { 0.65 };
        let release_new = if reduced_motion { 0.10 } else { 0.20 };
        let peak_drop = if reduced_motion { 0.005 } else { 0.010 };

        for b in 0..SPECTRUM_BANDS {
            let f0 = (log_min + (log_max - log_min) * (b as f32 / SPECTRUM_BANDS as f32)).exp();
            let f1 = (log_min + (log_max - log_min) * ((b + 1) as f32 / SPECTRUM_BANDS as f32))
                .exp();

            let bin0 = ((f0 / bin_hz).floor() as usize).clamp(1, half_n - 1);
            let bin1 = ((f1 / bin_hz).ceil() as usize).clamp(bin0 + 1, half_n);

            let mut max_mag = 0.0f32;
            for k in bin0..bin1 {
                let mag = (re[k] * re[k] + im[k] * im[k]).sqrt() * scale;
                if mag > max_mag {
                    max_mag = mag;
                }
            }

            // Calibrated linear dBFS scale across -60 dBFS .. 0 dBFS (uniform 12 dB steps)
            let db = 20.0 * (max_mag.max(1e-6)).log10();
            let norm = ((db - Self::DB_FLOOR) / (-Self::DB_FLOOR)).clamp(0.0, 1.0);

            // Smooth attack / release ballistics
            if norm > self.bands[b] {
                self.bands[b] = self.bands[b] * (1.0 - attack_new) + norm * attack_new;
            } else {
                self.bands[b] = self.bands[b] * (1.0 - release_new) + norm * release_new;
            }

            if self.bands[b] > self.peaks[b] {
                self.peaks[b] = self.bands[b];
            } else {
                self.peaks[b] = (self.peaks[b] - peak_drop).max(self.bands[b]);
            }
        }
    }
}

impl Default for SpectrumAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

/// In-place iterative Cooley-Tukey radix-2 FFT (`re.len()` must be power of two).
fn fft_radix2(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let angle = -2.0 * std::f32::consts::PI / (len as f32);
        let w_re = angle.cos();
        let w_im = angle.sin();
        let mut i = 0;
        while i < n {
            let mut cur_re = 1.0f32;
            let mut cur_im = 0.0f32;
            for k in 0..half {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let t_re = re[i + k + half] * cur_re - im[i + k + half] * cur_im;
                let t_im = re[i + k + half] * cur_im + im[i + k + half] * cur_re;
                re[i + k] = u_re + t_re;
                im[i + k] = u_im + t_im;
                re[i + k + half] = u_re - t_re;
                im[i + k + half] = u_im - t_im;

                let next_re = cur_re * w_re - cur_im * w_im;
                cur_im = cur_re * w_im + cur_im * w_re;
                cur_re = next_re;
            }
            i += len;
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streaming_upsampler_44100_to_176400_preserves_tone_and_ratio() {
        let mut up = StreamingUpsampler::new(
            44_100,
            176_400,
            2,
            ResamplerQuality::Audiophile,
            FilterRolloff::Sharp,
        )
        .unwrap();

        let frames = 4096;
        let sine: Vec<f32> = (0..frames)
            .map(|i| (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 44_100.0).sin() * 0.5)
            .collect();

        let mut out_l = Vec::new();
        for chunk in sine.chunks(512) {
            let res = up.process(&[chunk.to_vec(), chunk.to_vec()]).unwrap();
            out_l.extend_from_slice(&res[0]);
        }
        let tail = up.flush().unwrap();
        out_l.extend_from_slice(&tail[0]);

        // 4x upsampling should produce ~4x frames
        let expected = frames * 4;
        assert!(
            (out_l.len() as isize - expected as isize).abs() < 64,
            "Got {} frames, expected ~{}",
            out_l.len(),
            expected
        );
        let peak = out_l.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
        assert!((peak - 0.5).abs() < 0.05, "Unexpected peak {}", peak);
    }

    #[test]
    fn itu_51_downmix_preserves_center_and_surround_without_clipping() {
        let mut router = MultiChannelRouter::new();
        let settings = MultiChannelSettings {
            downmix_mode: DownmixMode::StereoItu,
            include_lfe_in_downmix: true,
            ..Default::default()
        };

        // 5.1 signal with strong Center (ch2) and Surround Left (ch4)
        let planar = vec![
            vec![0.0f32; 64], // FL
            vec![0.0f32; 64], // FR
            vec![0.8f32; 64], // FC
            vec![0.5f32; 64], // LFE
            vec![0.6f32; 64], // SL
            vec![0.0f32; 64], // SR
        ];

        let stereo = router.mix_to_interleaved(&planar, 2, &settings, 0.0, false, false);
        assert_eq!(stereo.len(), 128);
        let l = stereo[0];
        let r = stereo[1];
        assert!(l > r, "Left should be stronger than right due to SL");
        assert!(r > 0.15, "Right should still carry Center + LFE");
        assert!(l <= 1.0 && r <= 1.0, "Normalized mix must never clip");
    }

    #[test]
    fn ten_band_eq_boosts_target_band_when_enabled() {
        let mut bands = [0.0; 10];
        bands[5] = 6.0; // +6 dB at 1 kHz
        let settings = EqSettings {
            enabled: true,
            bands_db: bands,
            ..Default::default()
        };

        let mut eq = TenBandEq::new(48_000, 1, &settings);
        let signal: Vec<f32> = (0..4096)
            .map(|i| (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / 48_000.0).sin() * 0.25)
            .collect();
        let mut planar = vec![signal.clone()];
        eq.process_in_place(&mut planar, &settings);

        let orig_rms: f32 =
            (signal[1024..].iter().map(|s| s * s).sum::<f32>() / 3072.0).sqrt();
        let eq_rms: f32 =
            (planar[0][1024..].iter().map(|s| s * s).sum::<f32>() / 3072.0).sqrt();
        let gain_db = 20.0 * (eq_rms / orig_rms).log10();
        assert!(
            (gain_db - 6.0).abs() < 0.8,
            "Expected ~+6 dB at 1 kHz, got {:.2} dB",
            gain_db
        );
    }

    #[test]
    fn upmix_stereo_to_51_extracts_center_lfe_and_surrounds() {
        let mut router = MultiChannelRouter::new();
        let settings = MultiChannelSettings {
            upmix_mode: UpmixMode::Surround51,
            upmix_algorithm: UpmixAlgorithm::StudioSurround,
            upmix_center_width: 0.1,
            upmix_surround_level_db: 0.0,
            upmix_lfe_crossover_hz: 80.0,
            upmix_surround_delay_ms: 8.0,
            ..Default::default()
        };

        let fs = 48_000.0f32;
        let n = 4096usize;
        let mut left = vec![0.0f32; n];
        let mut right = vec![0.0f32; n];
        for i in 0..n {
            let t = i as f32 / fs;
            // In-phase 50 Hz sub-bass + in-phase 1 kHz center vocal + out-of-phase 600 Hz ambience
            let sub = (2.0 * std::f32::consts::PI * 50.0 * t).sin() * 0.4;
            let vocal = (2.0 * std::f32::consts::PI * 1000.0 * t).sin() * 0.35;
            let amb = (2.0 * std::f32::consts::PI * 600.0 * t).sin() * 0.25;
            left[i] = sub + vocal + amb;
            right[i] = sub + vocal - amb;
        }

        let up = router.upmix_planar(&[left, right], 48_000, &settings);
        assert_eq!(up.len(), 6);
        let rms = |buf: &[f32]| -> f32 {
            (buf[1024..].iter().map(|s| s * s).sum::<f32>() / (buf.len() - 1024) as f32).sqrt()
        };
        assert!(rms(&up[2]) > 0.20, "FC should extract strong correlated vocal/bass");
        assert!(rms(&up[3]) > 0.20, "LFE should extract strong 50 Hz sub-bass");
        assert!(rms(&up[4]) > 0.12, "SL should extract strong out-of-phase ambience");
        assert!(rms(&up[5]) > 0.12, "SR should extract strong out-of-phase ambience");
    }

    #[test]
    fn upmix_51_to_71_and_stereo_to_71_produce_8_channels() {
        let mut router = MultiChannelRouter::new();
        let settings = MultiChannelSettings {
            upmix_mode: UpmixMode::Surround71,
            upmix_algorithm: UpmixAlgorithm::ConcertHall,
            ..Default::default()
        };

        let stereo = vec![vec![0.25f32; 2048], vec![-0.25f32; 2048]];
        let out71 = router.upmix_planar(&stereo, 48_000, &settings);
        assert_eq!(out71.len(), 8);
        assert!(out71[6].iter().any(|&v| v.abs() > 0.05), "SL active in 7.1");
        assert!(out71[4].iter().any(|&v| v.abs() > 0.05), "BL active in 7.1");

        router.reset();
        let in51 = vec![
            vec![0.2f32; 1024],
            vec![0.2f32; 1024],
            vec![0.3f32; 1024],
            vec![0.1f32; 1024],
            vec![0.4f32; 1024],
            vec![-0.4f32; 1024],
        ];
        let out_from_51 = router.upmix_planar(&in51, 48_000, &settings);
        assert_eq!(out_from_51.len(), 8);
        assert!((out_from_51[2][500] - 0.3).abs() < 1e-5, "Native FC preserved");
        assert!(out_from_51[4].iter().any(|&v| v.abs() > 0.1), "BL derived from SL/SR");
    }

    #[test]
    fn upsampler_thd_check() {
        // Verify 1 kHz sine through 44.1 -> 384 kHz has ultra-low distortion across multiple chunks
        let mut up = StreamingUpsampler::new(
            44_100,
            384_000,
            2,
            ResamplerQuality::Audiophile,
            FilterRolloff::Sharp,
        )
        .unwrap();
        let frames = 8192usize;
        let f_hz = 1000.0f64;
        let sine: Vec<f32> = (0..frames)
            .map(|i| (2.0 * PI * f_hz * i as f64 / 44_100.0).sin() as f32 * 0.5)
            .collect();
        let mut out_l = Vec::new();
        for chunk in sine.chunks(1152) {
            let res = up.process(&[chunk.to_vec(), chunk.to_vec()]).unwrap();
            out_l.extend_from_slice(&res[0]);
        }
        let tail = up.flush().unwrap();
        out_l.extend_from_slice(&tail[0]);

        // Align measurement window to exact integer number of 1 kHz periods (384 samples @ 384 kHz)
        let start = 8064; // 21 * 384
        let periods = (out_l.len().saturating_sub(16_128)) / 384;
        let end = start + periods * 384;
        let n = (end - start) as f64;
        let w = 2.0 * PI * f_hz / 384_000.0;
        let mut s_sin = 0.0;
        let mut s_cos = 0.0;
        for (k, &v) in out_l[start..end].iter().enumerate() {
            let t = (start + k) as f64;
            s_sin += (v as f64) * (w * t).sin();
            s_cos += (v as f64) * (w * t).cos();
        }
        let a = 2.0 * s_sin / n;
        let b = 2.0 * s_cos / n;
        let amp = (a * a + b * b).sqrt();
        let mut err_sq = 0.0;
        for (k, &v) in out_l[start..end].iter().enumerate() {
            let t = (start + k) as f64;
            let ideal = a * (w * t).sin() + b * (w * t).cos();
            let e = (v as f64) - ideal;
            err_sq += e * e;
        }
        let err_rms = (err_sq / n).sqrt();
        let sig_rms = amp / 2.0f64.sqrt();
        let thdn_db = 20.0 * (err_rms / sig_rms).max(1e-15).log10();
        assert!(thdn_db < -110.0, "Expected THD+N < -110 dB, got {:.2} dB", thdn_db);
    }
}
